#include "NucRnCommitHook.h"

#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <string>
#include <string_view>
#include <unordered_map>
#include <unordered_set>
#include <vector>

#include <folly/dynamic.h>
#include <react/featureflags/ReactNativeFeatureFlags.h>
#include <react/renderer/components/view/ViewProps.h>
#include <react/renderer/core/ComponentDescriptor.h>
#include <react/renderer/core/PropsParserContext.h>
#include <react/renderer/core/RawProps.h>
#include <react/renderer/core/ShadowNode.h>
#include <react/renderer/core/ShadowNodeFragment.h>
#include <react/renderer/core/ShadowNodeTraits.h>
#include <react/renderer/mounting/ShadowTree.h>

#include "NucRnBlendMode.h"
#include "NucRnCssViewLogic.h"
#include "NucRnFlatTagMap.h"
#ifdef __ANDROID__
#include <react/renderer/mounting/MountingCoordinator.h>
#include <react/renderer/mounting/MountingOverrideDelegate.h>
#include "NucRnMountPair.h"
#endif
#include "NucRnMotion.h"
#include "NucRnMotionStats.h"
#include "NucRnPropsFastPath.h"
#include "NucRnRegistry.h"
#include "NucRnRuntime.h"
#include "NucRnTargetRegistry.h"
#ifdef NUC_RN_FULL
#include "CssViewShadowNode.h"
#endif

namespace nucss::rnlite {

#ifdef __ANDROID__
using namespace facebook::react;

bool supportsAndroidMountPairs() {
  using Flags = ReactNativeFeatureFlags;
  return needsPreallocDelta(Flags::disableViewPreallocationAndroid(),
                            Flags::enableAccumulatedUpdatesInRawPropsAndroid()) &&
      !Flags::enablePropsUpdateReconciliationAndroid() && !Flags::enableExclusivePropsUpdateAndroid() &&
      !Flags::enableLayoutAnimationsOnAndroid() && !Flags::cxxNativeAnimatedEnabled() &&
      !Flags::useSharedAnimatedBackend() && !Flags::viewTransitionEnabled();
}

namespace {
using MountValues = std::map<std::string, folly::dynamic>;

mount::Host mountHost(const ShadowNode& node) {
  using mount::Host;
  if (node.getComponentName() == ViewComponentName &&
      node.getComponentHandle() == ViewShadowNode::Handle()) return Host::View;
#ifdef NUC_RN_FULL
  if (node.getComponentName() == NucCssViewComponentName &&
      node.getComponentHandle() == CssViewShadowNode::Handle()) return Host::View;
#endif
  const auto name = node.getComponentName();
  const auto& descriptor = node.getComponentDescriptor();
  const auto& family = node.getFamily();
  if (!name || !node.getProps() || &family.getComponentDescriptor() != &descriptor ||
      family.getComponentName() != name || descriptor.getComponentName() != name ||
      node.getComponentHandle() != reinterpret_cast<ComponentHandle>(name) ||
      descriptor.getComponentHandle() != node.getComponentHandle()) return Host::Other;
  const Props& props = *node.getProps();
  return mount::concreteHost(name, typeid(node).name(), typeid(descriptor).name(), typeid(props).name());
}

// RN's getPlatformComponentName inspects ScrollViewProps even when the
// Create may later be skipped. Do not replace a change of manager by a
// property update on an already allocated instance.
mount::Manager mountManager(mount::Host host, const ViewProps& props) {
  if (host != mount::Host::Scroll) return mount::Manager::Default;
  return props.yogaStyle.flexDirection() == facebook::yoga::FlexDirection::Row
      ? mount::Manager::Horizontal : mount::Manager::Vertical;
}

Props::Shared mountCarrier(const ShadowNode& node, mount::Host host,
                           const folly::dynamic& raw, bool initial) {
  if (host == mount::Host::View) return copyAndroidMountProps(node, raw);
  if (host == mount::Host::Other || !raw.isObject()) return {};
  const auto container = node.getContextContainer();
  if (!container) return {};
  PropsParserContext context{node.getSurfaceId(), *container};
  const auto& descriptor = node.getComponentDescriptor();
  const auto reference = descriptor.cloneProps(context, nullptr, RawProps{});
  // Create gets a private typed copy of React's original, even if a later
  // clone drops the source. For Update, Delta reads only rawProps. Start
  // from the descriptor's own default and never parse a partial payload.
  const auto& source = initial ? node.getProps() : reference;
  if (!matchesViewReference<ViewProps>(node.getProps(), reference) ||
      (source == reference) != samePropsOwner(source, reference)) return {};
  auto result = freshViewProps<ViewProps>(source, reference, [&](const Props::Shared& base) {
    return descriptor.cloneProps(context, base, RawProps(folly::dynamic::object()));
  });
  if (!result || !mount::separate(node.getProps(), result)) return {};
  if (initial) {
    const auto* original = dynamic_cast<const ViewProps*>(source.get());
    const auto* copy = dynamic_cast<const ViewProps*>(result.get());
    if (!original || !copy || original->yogaStyle != copy->yogaStyle ||
        original->nativeId != copy->nativeId) return {};
  }
  std::const_pointer_cast<Props>(result)->rawProps = raw;
  return result;
}

// Layout is delivered separately by Fabric. In particular, an Offscreen
// display:none clone must not turn into a second ViewManager write on show.
bool mountSetter(const std::string& key) {
  static const std::unordered_set<std::string_view> skipped{
      "alignItems", "alignSelf", "alignContent", "flex", "flexBasis", "flexDirection",
      "flexGrow", "flexShrink", "flexWrap", "justifyContent", "rowGap", "columnGap",
      "gap", "display", "position", "right", "top", "bottom", "left", "start", "end",
      "width", "height", "minWidth", "maxWidth", "minHeight", "maxHeight",
      "aspectRatio", "direction", "boxSizing",
      "margin", "marginVertical", "marginHorizontal", "marginLeft", "marginRight",
      "marginTop", "marginBottom", "marginStart", "marginEnd", "padding", "paddingVertical",
      "paddingHorizontal", "paddingLeft", "paddingRight", "paddingTop", "paddingBottom",
      "paddingStart", "paddingEnd", "paddingInline", "paddingInlineStart", "paddingInlineEnd",
      "collapsable", "className", "__nucAttrs", "__nucVars",
      "__nucInlineFlags", "__nucInlineKeys", "__nucStyleClassName", "__nucStyleVars",
      "__nucStyleInlineFlags", "__nucStyleInlineKeys"};
  return !skipped.contains(key);
}

MountValues mountValues(const folly::dynamic& raw) {
  MountValues values;
  for (const auto& [key, value] : raw.items()) {
    if (mountSetter(key.getString())) values.emplace(key.getString(), value);
  }
  return values;
}

struct MountOutput {
  std::shared_ptr<const ShadowNode> input;
  std::shared_ptr<const ShadowNode> output;
  SharedDynamic css;
  uint64_t resetVisual{0};
  bool svgReset{false};
};
} // namespace

// One index per MountingCoordinator lifetime. The only nested lock is registry ->
// index, never the reverse. Neither registration nor snapshot construction
// may run under either lock. RN holds its MountingCoordinator mutex during pull.
class AndroidMountPairs final : public MountingOverrideDelegate {
 public:
  explicit AndroidMountPairs(SurfaceId id) : index(id) {}

  void attach(const std::shared_ptr<const MountingCoordinator>& mountingCoordinator,
              const std::shared_ptr<AndroidMountPairs>& self) {
    std::call_once(once_, [&] {
      mountingCoordinator_ = mountingCoordinator;
      mountingCoordinator->setMountingOverrideDelegate(self);
    });
    index.collect();
  }

  void prepare(const MountOutput& output) {
    const auto& node = *output.output;
    const auto host = mountHost(node);
    const auto* view = dynamic_cast<const ViewProps*>(node.getProps().get());
    if (host == mount::Host::Other || !view) return;
    const auto& raw = node.getProps()->rawProps;
    if (!raw.isObject()) return;
    const auto css = output.css ? mountValues(*output.css) : MountValues{};
    auto setters = mountValues(raw);
    if (host == mount::Host::Paragraph) {
      std::erase_if(setters, [host](const auto& item) { return mount::stateTextKey(host, item.first); });
    }
    const folly::dynamic svgDefault(static_cast<int64_t>(kAndroidSvgDefaultColor));
    index.prepare(*output.input, node, css, setters, folly::dynamic(nullptr),
                  [&](const MountValues& writes) {
      folly::dynamic delta = folly::dynamic::object();
      for (const auto& [key, value] : writes) delta[key] = value;
      return mountCarrier(node, host, delta, false);
    }, output.resetVisual, mountManager(host, *view),
       host == mount::Host::Svg && output.svgReset ? &svgDefault : nullptr);
  }

  bool shouldOverridePullTransaction() const override {
    return (index.active() || inputPadding.active()) && !mountingCoordinator_.expired();
  }

  std::optional<MountingTransaction> pullTransaction(
      SurfaceId surface, MountingTransaction::Number number,
      const TransactionTelemetry& telemetry, ShadowViewMutationList mutations) const override {
    if (telemetry.getRevisionNumber() <= 0 && mutations.empty()) return std::nullopt;
    if (telemetry.getRevisionNumber() > 0 && !mountingCoordinator_.expired()) {
      inputPadding.pull(surface, mutations);
      index.pull(surface, mutations);
    }
    return MountingTransaction{surface, number, std::move(mutations), telemetry};
  }

  mutable mount::Index<Props::Shared, MountValues> index;
  mutable mount::InputPaddingUpdates inputPadding;

 private:
  std::once_flag once_;
  std::weak_ptr<const MountingCoordinator> mountingCoordinator_;
};

void revokeAndroidMountPairs(std::shared_ptr<AndroidMountPairs>& pairs) {
  if (pairs) {
    pairs->index.revoke();
    pairs->inputPadding.revoke();
  }
  pairs.reset();
}

bool ownsAndroidMountTag(const std::shared_ptr<AndroidMountPairs>& pairs, Tag tag) {
  return pairs && pairs->index.owns(tag);
}

void captureAndroidMount(
    uint64_t binding, const ShadowNode& node, const ShadowNode* previous,
    const std::function<std::vector<std::string>()>& keys) {
  if (!node.getProps() || !node.getEventEmitter()) return;
  if (!previous && !node.getTraits().check(ShadowNodeTraits::Trait::FormsView)) return;
  const auto host = mountHost(node);
  if (host == mount::Host::Other) return;
  if (host == mount::Host::Image && ReactNativeFeatureFlags::disableImageViewPreallocationAndroid()) return;
  const auto id = node.getSurfaceId();
  const auto tag = node.getTag();
  if (id <= 0 || tag <= 0) return;
  std::shared_ptr<AndroidMountPairs> pairs;
  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard guard(reg.mutex());
    if (binding != reg.mountBinding.load(std::memory_order_acquire)) return;
    auto it = reg.surfaces_.find(id);
    if (previous && it == reg.surfaces_.end()) return;
    auto& surface = reg.surfaces_[id];
    if (!previous) {
      if (surface.committedNodes.contains(tag) || surface.waitingPrealloc.contains(tag) ||
          surface.preallocHistory.occupied(tag)) return;
      if (!surface.mountPairs) surface.mountPairs = std::make_shared<AndroidMountPairs>(id);
    }
    pairs = surface.mountPairs;
  }
  if (!pairs) return;
  if (previous) {
    pairs->index.clone(node, *previous, [&](const MountValues& react) -> std::optional<MountValues> {
      auto actual = keys();
      std::erase_if(actual, [](const auto& key) { return !mountSetter(key); });
      const auto& raw = node.getProps()->rawProps;
      if (!raw.isObject()) return {};
      return mount::follow(react, mountValues(raw), actual);
    });
  } else {
    const auto& raw = node.getProps()->rawProps;
    const auto* view = dynamic_cast<const ViewProps*>(node.getProps().get());
    if (!view || !raw.isObject()) return;
    auto initial = mountCarrier(node, host, raw, true);
    if (!initial) return;
    auto origin = mountValues(raw);
    auto& reg = NucRnRegistry::instance();
    std::lock_guard guard(reg.mutex());
    const auto it = reg.surfaces_.find(id);
    if (binding != reg.mountBinding.load(std::memory_order_acquire) ||
        it == reg.surfaces_.end() || it->second.mountPairs != pairs ||
        it->second.committedNodes.contains(tag) || it->second.waitingPrealloc.contains(tag) ||
        it->second.preallocHistory.occupied(tag)) return;
    pairs->index.create(node, std::move(initial), std::move(origin), mountManager(host, *view));
  }
}
#endif

namespace {

using namespace facebook::react;

#ifdef NUC_RN_FULL
inline bool isFullEngineEnabled() noexcept {
  return (nuc_rn_capabilities() & NUC_RN_CAP_FULL) != 0u;
}
#endif

inline double nowUs() {
  return std::chrono::duration<double, std::micro>(
             std::chrono::steady_clock::now().time_since_epoch())
      .count();
}

inline int64_t packColorForDynamic(uint32_t argb) {
  return static_cast<int64_t>(static_cast<int32_t>(argb));
}

inline bool writeDim(folly::dynamic& obj, const char* key, const NucRnDim& dim) {
  switch (dim.unit) {
    case NUC_RN_DIM_PT:
      obj[key] = static_cast<double>(dim.value);
      return true;
    case NUC_RN_DIM_PERCENT: {
      char buf[48];
      std::snprintf(buf, sizeof(buf), "%.6g%%", static_cast<double>(dim.value));
      obj[key] = std::string(buf);
      return true;
    }
    case NUC_RN_DIM_AUTO:
      obj[key] = "auto";
      return true;
    default:
      return false;
  }
}

inline const char* displayString(uint8_t v) {
  switch (v) {
    case NUC_RN_DISPLAY_NONE:
      return "none";
    case NUC_RN_DISPLAY_CONTENTS:
      return "contents";
    default:
      return "flex";
  }
}

inline const char* positionString(uint8_t v) {
  switch (v) {
    case NUC_RN_POSITION_STATIC:
      return "static";
    case NUC_RN_POSITION_ABSOLUTE:
      return "absolute";
    default:
      return "relative";
  }
}

inline const char* flexDirectionString(uint8_t v) {
  switch (v) {
    case NUC_RN_FLEX_DIR_ROW:
      return "row";
    case NUC_RN_FLEX_DIR_ROW_REVERSE:
      return "row-reverse";
    case NUC_RN_FLEX_DIR_COLUMN_REVERSE:
      return "column-reverse";
    default:
      return "column";
  }
}

inline const char* flexWrapString(uint8_t v) {
  switch (v) {
    case NUC_RN_FLEX_WRAP_WRAP:
      return "wrap";
    case NUC_RN_FLEX_WRAP_WRAP_REVERSE:
      return "wrap-reverse";
    default:
      return "nowrap";
  }
}

inline const char* justifyContentString(uint8_t v) {
  switch (v) {
    case NUC_RN_JUSTIFY_FLEX_END:
      return "flex-end";
    case NUC_RN_JUSTIFY_CENTER:
      return "center";
    case NUC_RN_JUSTIFY_SPACE_BETWEEN:
      return "space-between";
    case NUC_RN_JUSTIFY_SPACE_AROUND:
      return "space-around";
    case NUC_RN_JUSTIFY_SPACE_EVENLY:
      return "space-evenly";
    default:
      return "flex-start";
  }
}

inline const char* alignItemsString(uint8_t v) {
  switch (v) {
    case NUC_RN_ALIGN_ITEMS_FLEX_START:
      return "flex-start";
    case NUC_RN_ALIGN_ITEMS_FLEX_END:
      return "flex-end";
    case NUC_RN_ALIGN_ITEMS_CENTER:
      return "center";
    case NUC_RN_ALIGN_ITEMS_BASELINE:
      return "baseline";
    default:
      return "stretch";
  }
}

inline const char* alignSelfString(uint8_t v) {
  switch (v) {
    case NUC_RN_ALIGN_SELF_FLEX_START:
      return "flex-start";
    case NUC_RN_ALIGN_SELF_FLEX_END:
      return "flex-end";
    case NUC_RN_ALIGN_SELF_CENTER:
      return "center";
    case NUC_RN_ALIGN_SELF_STRETCH:
      return "stretch";
    case NUC_RN_ALIGN_SELF_BASELINE:
      return "baseline";
    default:
      return "auto";
  }
}

inline const char* alignContentString(uint8_t v) {
  switch (v) {
    case NUC_RN_ALIGN_CONTENT_FLEX_END:
      return "flex-end";
    case NUC_RN_ALIGN_CONTENT_CENTER:
      return "center";
    case NUC_RN_ALIGN_CONTENT_STRETCH:
      return "stretch";
    case NUC_RN_ALIGN_CONTENT_SPACE_BETWEEN:
      return "space-between";
    case NUC_RN_ALIGN_CONTENT_SPACE_AROUND:
      return "space-around";
    case NUC_RN_ALIGN_CONTENT_SPACE_EVENLY:
      return "space-evenly";
    default:
      return "flex-start";
  }
}

inline const char* overflowString(uint8_t v) {
  switch (v) {
    case NUC_RN_OVERFLOW_HIDDEN:
      return "hidden";
    case NUC_RN_OVERFLOW_SCROLL:
      return "scroll";
    default:
      return "visible";
  }
}

inline const char* directionString(uint8_t v) {
  switch (v) {
    case NUC_RN_DIRECTION_LTR:
      return "ltr";
    case NUC_RN_DIRECTION_RTL:
      return "rtl";
    default:
      return "inherit";
  }
}

inline const char* boxSizingString(uint8_t v) {
  return (v == NUC_RN_BOX_SIZING_CONTENT_BOX) ? "content-box" : "border-box";
}

inline const char* lineStyleString(uint8_t v) {
  switch (v) {
    case NUC_RN_BORDER_STYLE_DOTTED:
      return "dotted";
    case NUC_RN_BORDER_STYLE_DASHED:
      return "dashed";
    default:
      return "solid";
  }
}

inline const char* pointerEventsString(uint8_t v) {
  switch (v) {
    case NUC_RN_POINTER_EVENTS_NONE:
      return "none";
    case NUC_RN_POINTER_EVENTS_BOX_NONE:
      return "box-none";
    case NUC_RN_POINTER_EVENTS_BOX_ONLY:
      return "box-only";
    default:
      return "auto";
  }
}

inline const char* backfaceString(uint8_t v) {
  return (v == NUC_RN_BACKFACE_HIDDEN) ? "hidden" : "visible";
}

inline const char* resizeModeString(uint8_t v) {
  switch (v) {
    case NUC_RN_OBJECT_FIT_CONTAIN:
      return "contain";
    case NUC_RN_OBJECT_FIT_FILL:
      return "stretch";
    case NUC_RN_OBJECT_FIT_NONE:
      return "center";
    default:
      return "cover";
  }
}

inline const char* textAlignString(uint8_t v) {
  switch (v) {
    case NUC_RN_TEXT_ALIGN_LEFT: return "left";
    case NUC_RN_TEXT_ALIGN_RIGHT: return "right";
    case NUC_RN_TEXT_ALIGN_CENTER: return "center";
    case NUC_RN_TEXT_ALIGN_JUSTIFY: return "justify";
    default: return "auto";
  }
}

inline const char* textTransformString(uint8_t v) {
  switch (v) {
    case NUC_RN_TEXT_TRANSFORM_UPPERCASE: return "uppercase";
    case NUC_RN_TEXT_TRANSFORM_LOWERCASE: return "lowercase";
    case NUC_RN_TEXT_TRANSFORM_CAPITALIZE: return "capitalize";
    default: return "none";
  }
}

inline const char* textDecorationLineString(uint8_t v) {
  const bool u = (v & NUC_RN_TEXT_DECORATION_LINE_UNDERLINE) != 0;
  const bool s = (v & NUC_RN_TEXT_DECORATION_LINE_LINE_THROUGH) != 0;
  if (u && s) return "underline line-through";
  if (u) return "underline";
  if (s) return "line-through";
  return "none";
}

inline const char* textDecorationStyleString(uint8_t v) {
  switch (v) {
    case NUC_RN_TEXT_DECORATION_STYLE_DOUBLE: return "double";
    case NUC_RN_TEXT_DECORATION_STYLE_DOTTED: return "dotted";
    case NUC_RN_TEXT_DECORATION_STYLE_DASHED: return "dashed";
    default: return "solid";
  }
}

inline const char* fontWeightString(uint16_t w) {
  if (w <= 150) return "100";
  if (w <= 250) return "200";
  if (w <= 350) return "300";
  if (w <= 450) return "400";
  if (w <= 550) return "500";
  if (w <= 650) return "600";
  if (w <= 750) return "700";
  if (w <= 850) return "800";
  return "900";
}

inline const char* fontStyleString(uint8_t s) {
  switch (s) {
    case NUC_RN_FONT_STYLE_ITALIC:
      return "italic";
    case NUC_RN_FONT_STYLE_OBLIQUE:
      return "oblique";
    default:
      return "normal";
  }
}

inline bool isUserSelectEnabled(uint8_t v) {
  return (v == NUC_RN_USER_SELECT_TEXT || v == NUC_RN_USER_SELECT_ALL);
}

void writeLayoutProps(
    folly::dynamic& obj,
    const NucRnStylePatch& patch,
    uint64_t mask,
    uint64_t& outApplied) {
  if (mask == 0) {
    return;
  }
  if ((mask & NUC_RN_LAYOUT_DISPLAY) != 0) {
    obj["display"] = displayString(patch.display);
    outApplied |= NUC_RN_LAYOUT_DISPLAY;
  }
  if ((mask & NUC_RN_LAYOUT_POSITION) != 0) {
    obj["position"] = positionString(patch.position);
    outApplied |= NUC_RN_LAYOUT_POSITION;
  }
  if ((mask & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0) {
    obj["flexDirection"] = flexDirectionString(patch.flex_direction);
    outApplied |= NUC_RN_LAYOUT_FLEX_DIRECTION;
  }
  if ((mask & NUC_RN_LAYOUT_FLEX_WRAP) != 0) {
    obj["flexWrap"] = flexWrapString(patch.flex_wrap);
    outApplied |= NUC_RN_LAYOUT_FLEX_WRAP;
  }
  if ((mask & NUC_RN_LAYOUT_JUSTIFY_CONTENT) != 0) {
    obj["justifyContent"] = justifyContentString(patch.justify_content);
    outApplied |= NUC_RN_LAYOUT_JUSTIFY_CONTENT;
  }
  if ((mask & NUC_RN_LAYOUT_ALIGN_ITEMS) != 0) {
    obj["alignItems"] = alignItemsString(patch.align_items);
    outApplied |= NUC_RN_LAYOUT_ALIGN_ITEMS;
  }
  if ((mask & NUC_RN_LAYOUT_ALIGN_SELF) != 0) {
    obj["alignSelf"] = alignSelfString(patch.align_self);
    outApplied |= NUC_RN_LAYOUT_ALIGN_SELF;
  }
  if ((mask & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0) {
    obj["alignContent"] = alignContentString(patch.align_content);
    outApplied |= NUC_RN_LAYOUT_ALIGN_CONTENT;
  }
  if ((mask & NUC_RN_LAYOUT_FLEX_GROW) != 0) {
    obj["flexGrow"] = static_cast<double>(patch.flex_grow);
    outApplied |= NUC_RN_LAYOUT_FLEX_GROW;
  }
  if ((mask & NUC_RN_LAYOUT_FLEX_SHRINK) != 0) {
    obj["flexShrink"] = static_cast<double>(patch.flex_shrink);
    outApplied |= NUC_RN_LAYOUT_FLEX_SHRINK;
  }
  if ((mask & NUC_RN_LAYOUT_FLEX_BASIS) != 0 && writeDim(obj, "flexBasis", patch.flex_basis)) {
    outApplied |= NUC_RN_LAYOUT_FLEX_BASIS;
  }
  if ((mask & NUC_RN_LAYOUT_ROW_GAP) != 0 && writeDim(obj, "rowGap", patch.row_gap)) {
    outApplied |= NUC_RN_LAYOUT_ROW_GAP;
  }
  if ((mask & NUC_RN_LAYOUT_COLUMN_GAP) != 0 && writeDim(obj, "columnGap", patch.column_gap)) {
    outApplied |= NUC_RN_LAYOUT_COLUMN_GAP;
  }
  if ((mask & NUC_RN_LAYOUT_WIDTH) != 0 && writeDim(obj, "width", patch.width)) {
    outApplied |= NUC_RN_LAYOUT_WIDTH;
  }
  if ((mask & NUC_RN_LAYOUT_HEIGHT) != 0 && writeDim(obj, "height", patch.height)) {
    outApplied |= NUC_RN_LAYOUT_HEIGHT;
  }
  if ((mask & NUC_RN_LAYOUT_MIN_WIDTH) != 0 && writeDim(obj, "minWidth", patch.min_width)) {
    outApplied |= NUC_RN_LAYOUT_MIN_WIDTH;
  }
  if ((mask & NUC_RN_LAYOUT_MIN_HEIGHT) != 0 && writeDim(obj, "minHeight", patch.min_height)) {
    outApplied |= NUC_RN_LAYOUT_MIN_HEIGHT;
  }
  if ((mask & NUC_RN_LAYOUT_MAX_WIDTH) != 0 && writeDim(obj, "maxWidth", patch.max_width)) {
    outApplied |= NUC_RN_LAYOUT_MAX_WIDTH;
  }
  if ((mask & NUC_RN_LAYOUT_MAX_HEIGHT) != 0 && writeDim(obj, "maxHeight", patch.max_height)) {
    outApplied |= NUC_RN_LAYOUT_MAX_HEIGHT;
  }
  if ((mask & NUC_RN_LAYOUT_ASPECT_RATIO) != 0) {
    obj["aspectRatio"] = static_cast<double>(patch.aspect_ratio);
    outApplied |= NUC_RN_LAYOUT_ASPECT_RATIO;
  }
  if ((mask & NUC_RN_LAYOUT_PADDING_TOP) != 0 && writeDim(obj, "paddingTop", patch.padding_top)) {
    outApplied |= NUC_RN_LAYOUT_PADDING_TOP;
  }
  if ((mask & NUC_RN_LAYOUT_PADDING_RIGHT) != 0 &&
      writeDim(obj, "paddingRight", patch.padding_right)) {
    outApplied |= NUC_RN_LAYOUT_PADDING_RIGHT;
  }
  if ((mask & NUC_RN_LAYOUT_PADDING_BOTTOM) != 0 &&
      writeDim(obj, "paddingBottom", patch.padding_bottom)) {
    outApplied |= NUC_RN_LAYOUT_PADDING_BOTTOM;
  }
  if ((mask & NUC_RN_LAYOUT_PADDING_LEFT) != 0 &&
      writeDim(obj, "paddingLeft", patch.padding_left)) {
    outApplied |= NUC_RN_LAYOUT_PADDING_LEFT;
  }
  if ((mask & NUC_RN_LAYOUT_MARGIN_TOP) != 0 && writeDim(obj, "marginTop", patch.margin_top)) {
    outApplied |= NUC_RN_LAYOUT_MARGIN_TOP;
  }
  if ((mask & NUC_RN_LAYOUT_MARGIN_RIGHT) != 0 &&
      writeDim(obj, "marginRight", patch.margin_right)) {
    outApplied |= NUC_RN_LAYOUT_MARGIN_RIGHT;
  }
  if ((mask & NUC_RN_LAYOUT_MARGIN_BOTTOM) != 0 &&
      writeDim(obj, "marginBottom", patch.margin_bottom)) {
    outApplied |= NUC_RN_LAYOUT_MARGIN_BOTTOM;
  }
  if ((mask & NUC_RN_LAYOUT_MARGIN_LEFT) != 0 && writeDim(obj, "marginLeft", patch.margin_left)) {
    outApplied |= NUC_RN_LAYOUT_MARGIN_LEFT;
  }
  if ((mask & NUC_RN_LAYOUT_TOP) != 0 && writeDim(obj, "top", patch.top)) {
    outApplied |= NUC_RN_LAYOUT_TOP;
  }
  if ((mask & NUC_RN_LAYOUT_RIGHT) != 0 && writeDim(obj, "right", patch.right)) {
    outApplied |= NUC_RN_LAYOUT_RIGHT;
  }
  if ((mask & NUC_RN_LAYOUT_BOTTOM) != 0 && writeDim(obj, "bottom", patch.bottom)) {
    outApplied |= NUC_RN_LAYOUT_BOTTOM;
  }
  if ((mask & NUC_RN_LAYOUT_LEFT) != 0 && writeDim(obj, "left", patch.left)) {
    outApplied |= NUC_RN_LAYOUT_LEFT;
  }
  if ((mask & NUC_RN_LAYOUT_OVERFLOW) != 0) {
    obj["overflow"] = overflowString(patch.overflow);
    outApplied |= NUC_RN_LAYOUT_OVERFLOW;
  }
  if ((mask & NUC_RN_LAYOUT_DIRECTION) != 0) {
    obj["direction"] = directionString(patch.direction);
    outApplied |= NUC_RN_LAYOUT_DIRECTION;
  }
  if ((mask & NUC_RN_LAYOUT_Z_INDEX) != 0) {
    obj["zIndex"] = static_cast<int64_t>(patch.z_index);
    outApplied |= NUC_RN_LAYOUT_Z_INDEX;
  }
  if ((mask & NUC_RN_LAYOUT_BOX_SIZING) != 0) {
    obj["boxSizing"] = boxSizingString(patch.box_sizing);
    outApplied |= NUC_RN_LAYOUT_BOX_SIZING;
  }
  if ((mask & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0) {
    obj["borderTopWidth"] = static_cast<double>(patch.border_top_width);
    outApplied |= NUC_RN_LAYOUT_BORDER_TOP_WIDTH;
  }
  if ((mask & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0) {
    obj["borderRightWidth"] = static_cast<double>(patch.border_right_width);
    outApplied |= NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH;
  }
  if ((mask & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0) {
    obj["borderBottomWidth"] = static_cast<double>(patch.border_bottom_width);
    outApplied |= NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH;
  }
  if ((mask & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0) {
    obj["borderLeftWidth"] = static_cast<double>(patch.border_left_width);
    outApplied |= NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;
  }
}

void writeVisualProps(
    folly::dynamic& obj,
    const NucRnStylePatch& patch,
    uint32_t ruleFlags,
    uint64_t effPresentVisual,
    uint64_t mask,
    uint64_t resetVisual,
    const Props::Shared& baselineProps,
    uint64_t& outApplied) {
  if (mask == 0 && resetVisual == 0) {
    return;
  }
  const bool skipBackground = (ruleFlags & kTargetFlagSkipBackgroundColor) != 0;
  const bool skipOpacity = (ruleFlags & kTargetFlagSkipOpacity) != 0;

  if (!skipBackground) {
    if ((mask & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0) {
      obj["backgroundColor"] = packColorForDynamic(patch.background_color);
      outApplied |= NUC_RN_VISUAL_BACKGROUND_COLOR;
    }
  }

  if ((mask & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) {
    obj["borderTopColor"] = packColorForDynamic(patch.border_top_color);
    outApplied |= NUC_RN_VISUAL_BORDER_TOP_COLOR;
  }
  if ((mask & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) {
    obj["borderRightColor"] = packColorForDynamic(patch.border_right_color);
    outApplied |= NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
  }
  if ((mask & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) {
    obj["borderBottomColor"] = packColorForDynamic(patch.border_bottom_color);
    outApplied |= NUC_RN_VISUAL_BORDER_BOTTOM_COLOR;
  }
  if ((mask & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) {
    obj["borderLeftColor"] = packColorForDynamic(patch.border_left_color);
    outApplied |= NUC_RN_VISUAL_BORDER_LEFT_COLOR;
  }
  if ((mask & NUC_RN_VISUAL_BORDER_STYLE) != 0) {
    obj["borderStyle"] = lineStyleString(patch.border_style);
    outApplied |= NUC_RN_VISUAL_BORDER_STYLE;
  }
  if ((mask & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0 &&
      writeDim(obj, "borderTopLeftRadius", patch.border_top_left_radius)) {
    outApplied |= NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS;
  }
  if ((mask & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0 &&
      writeDim(obj, "borderTopRightRadius", patch.border_top_right_radius)) {
    outApplied |= NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS;
  }
  if ((mask & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0 &&
      writeDim(obj, "borderBottomRightRadius", patch.border_bottom_right_radius)) {
    outApplied |= NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS;
  }
  if ((mask & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0 &&
      writeDim(obj, "borderBottomLeftRadius", patch.border_bottom_left_radius)) {
    outApplied |= NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;
  }
  if ((mask & NUC_RN_VISUAL_POINTER_EVENTS) != 0) {
    obj["pointerEvents"] = pointerEventsString(patch.pointer_events);
    outApplied |= NUC_RN_VISUAL_POINTER_EVENTS;
  }
  if ((mask & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0) {
    obj["backfaceVisibility"] = backfaceString(patch.backface_visibility);
    outApplied |= NUC_RN_VISUAL_BACKFACE_VISIBILITY;
  }
  if ((mask & NUC_RN_VISUAL_OUTLINE_COLOR) != 0) {
    obj["outlineColor"] = packColorForDynamic(patch.outline_color);
    outApplied |= NUC_RN_VISUAL_OUTLINE_COLOR;
  }
  if ((mask & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0) {
    obj["outlineWidth"] = static_cast<double>(patch.outline_width);
    outApplied |= NUC_RN_VISUAL_OUTLINE_WIDTH;
  }
  if ((mask & NUC_RN_VISUAL_OUTLINE_STYLE) != 0) {
    obj["outlineStyle"] = lineStyleString(patch.outline_style);
    outApplied |= NUC_RN_VISUAL_OUTLINE_STYLE;
  }
  if ((mask & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0) {
    obj["outlineOffset"] = static_cast<double>(patch.outline_offset);
    outApplied |= NUC_RN_VISUAL_OUTLINE_OFFSET;
  }
  if (!skipOpacity &&
      ((mask | resetVisual) & (NUC_RN_VISUAL_OPACITY | NUC_RN_VISUAL_VISIBILITY)) != 0) {
    const bool isHidden =
        ((effPresentVisual & NUC_RN_VISUAL_VISIBILITY) != 0) &&
        (patch.visibility == NUC_RN_VISIBILITY_HIDDEN);
    if (isHidden) {
      obj["opacity"] = 0.0;
      outApplied |= NUC_RN_VISUAL_VISIBILITY;
      if ((effPresentVisual & NUC_RN_VISUAL_OPACITY) != 0) {
        outApplied |= NUC_RN_VISUAL_OPACITY;
      }
    } else if ((effPresentVisual & NUC_RN_VISUAL_OPACITY) != 0) {
      obj["opacity"] = static_cast<double>(patch.opacity);
      outApplied |= NUC_RN_VISUAL_OPACITY;
      if ((effPresentVisual & NUC_RN_VISUAL_VISIBILITY) != 0) {
        outApplied |= NUC_RN_VISUAL_VISIBILITY;
      }
    } else {
      if (baselineProps) {
        if (const auto* baseView = dynamic_cast<const ViewProps*>(baselineProps.get())) {
          obj["opacity"] = static_cast<double>(baseView->opacity);
        } else {
          obj["opacity"] = 1.0;
        }
      } else {
        obj["opacity"] = 1.0;
      }
      if ((effPresentVisual & NUC_RN_VISUAL_VISIBILITY) != 0) {
        outApplied |= NUC_RN_VISUAL_VISIBILITY;
      }
    }
  }
  if ((mask & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0) {
    obj["mixBlendMode"] = blendMode<BlendMode>(patch.mix_blend_mode).name;
    outApplied |= NUC_RN_VISUAL_MIX_BLEND_MODE;
  }
  if ((mask & NUC_RN_VISUAL_TRANSFORM) != 0) {
    folly::dynamic arr = folly::dynamic::array();
    if (patch.transforms != nullptr && patch.transform_len > 0) {
      float mat[16] = {
          1.0f, 0.0f, 0.0f, 0.0f,
          0.0f, 1.0f, 0.0f, 0.0f,
          0.0f, 0.0f, 1.0f, 0.0f,
          0.0f, 0.0f, 0.0f, 1.0f,
      };
      uint8_t matColMask = 0;
      auto flushMatrix = [&]() {
        if (matColMask == 0) {
          return;
        }
        folly::dynamic mArr = folly::dynamic::array();
        for (int k = 0; k < 16; ++k) {
          mArr.push_back(static_cast<double>(mat[k]));
        }
        arr.push_back(folly::dynamic::object("matrix", std::move(mArr)));
        matColMask = 0;
        for (int k = 0; k < 16; ++k) {
          mat[k] = (k % 5 == 0) ? 1.0f : 0.0f;
        }
      };

      for (uint32_t i = 0; i < patch.transform_len; ++i) {
        const auto& op = patch.transforms[i];
        if (op.kind != NUC_RN_TRANSFORM_MATRIX_COL && matColMask != 0) {
          flushMatrix();
        }
        switch (op.kind) {
          case NUC_RN_TRANSFORM_TRANSLATE: {
            if (op.a != 0.0f) {
              folly::dynamic t = folly::dynamic::object();
              NucRnDim dx{op.a, op.x_unit, {0, 0, 0}};
              writeDim(t, "translateX", dx);
              arr.push_back(std::move(t));
            }
            if (op.b != 0.0f) {
              folly::dynamic t = folly::dynamic::object();
              NucRnDim dy{op.b, op.y_unit, {0, 0, 0}};
              writeDim(t, "translateY", dy);
              arr.push_back(std::move(t));
            }
            break;
          }
          case NUC_RN_TRANSFORM_SCALE: {
            if (op.a == op.b) {
              arr.push_back(folly::dynamic::object("scale", static_cast<double>(op.a)));
            } else {
              arr.push_back(folly::dynamic::object("scaleX", static_cast<double>(op.a)));
              arr.push_back(folly::dynamic::object("scaleY", static_cast<double>(op.b)));
            }
            break;
          }
          case NUC_RN_TRANSFORM_ROTATE: {
            if (op.a == 0.0f && op.b == 0.0f && op.c == 0.0f) {
              break;
            }
            if (op.a != 0.0f && op.b == 0.0f && op.c == 0.0f) {
              char deg[48];
              const double angle = (op.a < 0.0f) ? -static_cast<double>(op.d)
                                                 : static_cast<double>(op.d);
              std::snprintf(deg, sizeof(deg), "%.6gdeg", angle);
              arr.push_back(folly::dynamic::object("rotateX", std::string(deg)));
            } else if (op.b != 0.0f && op.a == 0.0f && op.c == 0.0f) {
              char deg[48];
              const double angle = (op.b < 0.0f) ? -static_cast<double>(op.d)
                                                 : static_cast<double>(op.d);
              std::snprintf(deg, sizeof(deg), "%.6gdeg", angle);
              arr.push_back(folly::dynamic::object("rotateY", std::string(deg)));
            } else if (op.c != 0.0f && op.a == 0.0f && op.b == 0.0f) {
              char deg[48];
              const double angle = (op.c < 0.0f) ? -static_cast<double>(op.d)
                                                 : static_cast<double>(op.d);
              std::snprintf(deg, sizeof(deg), "%.6gdeg", angle);
              arr.push_back(folly::dynamic::object("rotate", std::string(deg)));
            } else {
              // Arbitrary 3D axis rotation via Rodrigues 4x4 column-major matrix.
              const double len = std::sqrt(
                  static_cast<double>(op.a) * op.a +
                  static_cast<double>(op.b) * op.b +
                  static_cast<double>(op.c) * op.c);
              if (len > 1e-9) {
                const double x = op.a / len;
                const double y = op.b / len;
                const double z = op.c / len;
                const double rad = static_cast<double>(op.d) * (3.14159265358979323846 / 180.0);
                const double c = std::cos(rad);
                const double s = std::sin(rad);
                const double t = 1.0 - c;
                folly::dynamic mArr = folly::dynamic::array(
                    t * x * x + c, t * x * y + s * z, t * x * z - s * y, 0.0,
                    t * x * y - s * z, t * y * y + c, t * y * z + s * x, 0.0,
                    t * x * z + s * y, t * y * z - s * x, t * z * z + c, 0.0,
                    0.0, 0.0, 0.0, 1.0);
                arr.push_back(folly::dynamic::object("matrix", std::move(mArr)));
              }
            }
            break;
          }
          case NUC_RN_TRANSFORM_SKEW: {
            if (op.a != 0.0f) {
              char deg[48];
              std::snprintf(deg, sizeof(deg), "%.6gdeg", static_cast<double>(op.a));
              arr.push_back(folly::dynamic::object("skewX", std::string(deg)));
            }
            if (op.b != 0.0f) {
              char deg[48];
              std::snprintf(deg, sizeof(deg), "%.6gdeg", static_cast<double>(op.b));
              arr.push_back(folly::dynamic::object("skewY", std::string(deg)));
            }
            break;
          }
          case NUC_RN_TRANSFORM_PERSPECTIVE:
            arr.push_back(folly::dynamic::object("perspective", static_cast<double>(op.a)));
            break;
          case NUC_RN_TRANSFORM_MATRIX_COL:
            if (op.x_unit < 4) {
              const size_t base = static_cast<size_t>(op.x_unit) * 4;
              mat[base + 0] = op.a;
              mat[base + 1] = op.b;
              mat[base + 2] = op.c;
              mat[base + 3] = op.d;
              matColMask |= static_cast<uint8_t>(1u << op.x_unit);
              if (matColMask == 0x0fu) {
                flushMatrix();
              }
            }
            break;
          default:
            break;
        }
      }
      flushMatrix();
    }
    // Always emit `transform` (even when empty for identity ops like translate(0, 0))
    // so an identity transform replaces any prior non-identity transform.
    obj["transform"] = std::move(arr);
    outApplied |= NUC_RN_VISUAL_TRANSFORM;
  }
  if ((mask & NUC_RN_VISUAL_TRANSFORM_ORIGIN) != 0) {
    folly::dynamic origin = folly::dynamic::array();
    folly::dynamic tmp = folly::dynamic::object();
    if (writeDim(tmp, "x", patch.transform_origin.x)) {
      origin.push_back(tmp["x"]);
    } else {
      origin.push_back("50%");
    }
    if (writeDim(tmp, "y", patch.transform_origin.y)) {
      origin.push_back(tmp["y"]);
    } else {
      origin.push_back("50%");
    }
    origin.push_back(static_cast<double>(patch.transform_origin.z));
    obj["transformOrigin"] = std::move(origin);
    outApplied |= NUC_RN_VISUAL_TRANSFORM_ORIGIN;
  }
  if ((mask & NUC_RN_VISUAL_BOX_SHADOW) != 0 && patch.box_shadows != nullptr &&
      patch.box_shadow_len > 0) {
    folly::dynamic shadows = folly::dynamic::array();
    for (uint32_t i = 0; i < patch.box_shadow_len; ++i) {
      const auto& sh = patch.box_shadows[i];
      folly::dynamic s = folly::dynamic::object();
      s["offsetX"] = static_cast<double>(sh.offset_x);
      s["offsetY"] = static_cast<double>(sh.offset_y);
      s["blurRadius"] = static_cast<double>(sh.blur_radius);
      s["spreadDistance"] = static_cast<double>(sh.spread_distance);
      s["color"] = packColorForDynamic(sh.color);
      s["inset"] = (sh.inset != 0);
      shadows.push_back(std::move(s));
    }
    obj["boxShadow"] = std::move(shadows);
    outApplied |= NUC_RN_VISUAL_BOX_SHADOW;
  }
  if ((mask & NUC_RN_VISUAL_FILTER) != 0 && patch.filters != nullptr && patch.filter_len > 0) {
    const bool nativeCssParsing = ReactNativeFeatureFlags::enableNativeCSSParsing();
    folly::dynamic arr = folly::dynamic::array();
    for (uint32_t i = 0; i < patch.filter_len; ++i) {
      const auto& f = patch.filters[i];
      switch (f.kind) {
        case NUC_RN_FILTER_BLUR:
          arr.push_back(folly::dynamic::object("blur", static_cast<double>(f.a)));
          break;
        case NUC_RN_FILTER_BRIGHTNESS:
          arr.push_back(folly::dynamic::object("brightness", static_cast<double>(f.a)));
          break;
        case NUC_RN_FILTER_CONTRAST:
          arr.push_back(folly::dynamic::object("contrast", static_cast<double>(f.a)));
          break;
        case NUC_RN_FILTER_GRAYSCALE:
          arr.push_back(folly::dynamic::object("grayscale", static_cast<double>(f.a)));
          break;
        case NUC_RN_FILTER_HUE_ROTATE:
          arr.push_back(folly::dynamic::object(
              nativeCssParsing ? "hue-rotate" : "hueRotate", static_cast<double>(f.a)));
          break;
        case NUC_RN_FILTER_INVERT:
          arr.push_back(folly::dynamic::object("invert", static_cast<double>(f.a)));
          break;
        case NUC_RN_FILTER_OPACITY:
          arr.push_back(folly::dynamic::object("opacity", static_cast<double>(f.a)));
          break;
        case NUC_RN_FILTER_SATURATE:
          arr.push_back(folly::dynamic::object("saturate", static_cast<double>(f.a)));
          break;
        case NUC_RN_FILTER_SEPIA:
          arr.push_back(folly::dynamic::object("sepia", static_cast<double>(f.a)));
          break;
        case NUC_RN_FILTER_DROP_SHADOW: {
          folly::dynamic ds = folly::dynamic::object();
          ds["offsetX"] = static_cast<double>(f.a);
          ds["offsetY"] = static_cast<double>(f.b);
          ds["standardDeviation"] = static_cast<double>(f.c);
          ds["color"] = packColorForDynamic(f.color);
          arr.push_back(folly::dynamic::object(
              nativeCssParsing ? "drop-shadow" : "dropShadow", std::move(ds)));
          break;
        }
        default:
          break;
      }
    }
    if (!arr.empty()) {
      obj["filter"] = std::move(arr);
      outApplied |= NUC_RN_VISUAL_FILTER;
    }
  }
}

void writeTextProps(
    folly::dynamic& obj,
    const NucRnStylePatch& patch,
    uint32_t kind,
    uint64_t effPresentText,
    uint64_t mask,
    uint64_t resetText,
    uint64_t& outApplied) {
  if (mask == 0 && resetText == 0) {
    return;
  }
  if ((mask & NUC_RN_TEXT_COLOR) != 0) {
    obj["color"] = packColorForDynamic(patch.color);
    outApplied |= NUC_RN_TEXT_COLOR;
  }
  if ((mask & NUC_RN_TEXT_FONT_FAMILY) != 0 && patch.font_family != nullptr &&
      patch.font_family_len > 0) {
    obj["fontFamily"] = NucRnRegistry::instance().fontFamilyLocked(patch);
    outApplied |= NUC_RN_TEXT_FONT_FAMILY;
  }
  if ((mask & NUC_RN_TEXT_FONT_SIZE) != 0) {
    obj["fontSize"] = static_cast<double>(patch.font_size);
    outApplied |= NUC_RN_TEXT_FONT_SIZE;
  }
  if ((mask & NUC_RN_TEXT_FONT_WEIGHT) != 0) {
    obj["fontWeight"] = fontWeightString(patch.font_weight);
    outApplied |= NUC_RN_TEXT_FONT_WEIGHT;
  }
  if ((mask & NUC_RN_TEXT_FONT_STYLE) != 0) {
    obj["fontStyle"] = fontStyleString(patch.font_style);
    outApplied |= NUC_RN_TEXT_FONT_STYLE;
  }
  if ((mask & NUC_RN_TEXT_LINE_HEIGHT) != 0) {
    obj["lineHeight"] = static_cast<double>(patch.line_height);
    outApplied |= NUC_RN_TEXT_LINE_HEIGHT;
  }
  if ((mask & NUC_RN_TEXT_LETTER_SPACING) != 0) {
    obj["letterSpacing"] = static_cast<double>(patch.letter_spacing);
    outApplied |= NUC_RN_TEXT_LETTER_SPACING;
  }
  if ((mask & NUC_RN_TEXT_TEXT_ALIGN) != 0) {
    obj["textAlign"] = textAlignString(patch.text_align);
    outApplied |= NUC_RN_TEXT_TEXT_ALIGN;
  }
  if ((mask & NUC_RN_TEXT_TEXT_TRANSFORM) != 0) {
    obj["textTransform"] = textTransformString(patch.text_transform);
    outApplied |= NUC_RN_TEXT_TEXT_TRANSFORM;
  }
  if ((mask & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0) {
    obj["textDecorationLine"] = textDecorationLineString(patch.text_decoration_line);
    outApplied |= NUC_RN_TEXT_TEXT_DECORATION_LINE;
  }
  if ((mask & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0) {
    obj["textDecorationColor"] = packColorForDynamic(patch.text_decoration_color);
    outApplied |= NUC_RN_TEXT_TEXT_DECORATION_COLOR;
  }
  if ((mask & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0) {
    obj["textDecorationStyle"] = textDecorationStyleString(patch.text_decoration_style);
    outApplied |= NUC_RN_TEXT_TEXT_DECORATION_STYLE;
  }
  if ((mask & NUC_RN_TEXT_TEXT_SHADOW) != 0) {
    obj["textShadowColor"] = packColorForDynamic(patch.text_shadow.color);
    obj["textShadowOffset"] = folly::dynamic::object(
        "width", static_cast<double>(patch.text_shadow.offset_x))(
        "height", static_cast<double>(patch.text_shadow.offset_y));
    obj["textShadowRadius"] = static_cast<double>(patch.text_shadow.radius);
    outApplied |= NUC_RN_TEXT_TEXT_SHADOW;
  }
  if (kind != NUC_RN_KIND_TEXT_SPAN) {
    if ((mask & NUC_RN_TEXT_USER_SELECT) != 0) {
      obj["selectable"] = isUserSelectEnabled(patch.user_select);
      outApplied |= NUC_RN_TEXT_USER_SELECT;
    }
    if (((mask | resetText) & (NUC_RN_TEXT_LINE_CLAMP | NUC_RN_TEXT_TEXT_WRAP_MODE)) != 0) {
      if ((effPresentText & NUC_RN_TEXT_LINE_CLAMP) != 0) {
        obj["numberOfLines"] = static_cast<int64_t>(patch.line_clamp);
        outApplied |= NUC_RN_TEXT_LINE_CLAMP;
        if ((effPresentText & NUC_RN_TEXT_TEXT_WRAP_MODE) != 0) {
          outApplied |= NUC_RN_TEXT_TEXT_WRAP_MODE;
        }
      } else if (
          (effPresentText & NUC_RN_TEXT_TEXT_WRAP_MODE) != 0 &&
          patch.text_wrap_mode == NUC_RN_TEXT_WRAP_NOWRAP) {
        obj["numberOfLines"] = static_cast<int64_t>(1);
        outApplied |= NUC_RN_TEXT_TEXT_WRAP_MODE;
      } else {
        obj["numberOfLines"] = nullptr;
        if ((effPresentText & NUC_RN_TEXT_TEXT_WRAP_MODE) != 0) {
          outApplied |= NUC_RN_TEXT_TEXT_WRAP_MODE;
        }
      }
    }
  }
  if ((mask & NUC_RN_TEXT_FONT_VARIANT) != 0) {
    folly::dynamic variants = folly::dynamic::array();
    if ((patch.font_variant & NUC_RN_FONT_VARIANT_SMALL_CAPS) != 0) {
      variants.push_back("small-caps");
    }
    if ((patch.font_variant & NUC_RN_FONT_VARIANT_OLDSTYLE_NUMS) != 0) {
      variants.push_back("oldstyle-nums");
    }
    if ((patch.font_variant & NUC_RN_FONT_VARIANT_LINING_NUMS) != 0) {
      variants.push_back("lining-nums");
    }
    if ((patch.font_variant & NUC_RN_FONT_VARIANT_TABULAR_NUMS) != 0) {
      variants.push_back("tabular-nums");
    }
    if ((patch.font_variant & NUC_RN_FONT_VARIANT_PROPORTIONAL_NUMS) != 0) {
      variants.push_back("proportional-nums");
    }
    obj["fontVariant"] = std::move(variants);
    outApplied |= NUC_RN_TEXT_FONT_VARIANT;
  }
  if (kind == NUC_RN_KIND_TEXT_INPUT && (mask & NUC_RN_TEXT_PLACEHOLDER_COLOR) != 0) {
    obj["placeholderTextColor"] = packColorForDynamic(patch.placeholder_color);
    outApplied |= NUC_RN_TEXT_PLACEHOLDER_COLOR;
  }
  if (kind != NUC_RN_KIND_TEXT_SPAN && (mask & NUC_RN_TEXT_TEXT_OVERFLOW) != 0) {
    obj["ellipsizeMode"] = (patch.text_overflow == NUC_RN_TEXT_OVERFLOW_ELLIPSIS) ? "tail" : "clip";
    outApplied |= NUC_RN_TEXT_TEXT_OVERFLOW;
  }
}

void channelMasks(CssChannel ch, uint64_t& visualBit, uint64_t& textBit) {
  visualBit = 0;
  textBit = 0;
  switch (ch) {
    case CssChannel::Color:
      textBit = NUC_RN_TEXT_COLOR;
      break;
    case CssChannel::TintColor:
      visualBit = NUC_RN_VISUAL_TINT_COLOR;
      break;
    case CssChannel::BackgroundColor:
      visualBit = NUC_RN_VISUAL_BACKGROUND_COLOR;
      break;
    case CssChannel::BorderColor:
      visualBit = NUC_RN_VISUAL_BORDER_TOP_COLOR;
      break;
    case CssChannel::Opacity:
      visualBit = NUC_RN_VISUAL_OPACITY | NUC_RN_VISUAL_VISIBILITY;
      break;
    case CssChannel::FontSize:
      textBit = NUC_RN_TEXT_FONT_SIZE;
      break;
    case CssChannel::ObjectFit:
      visualBit = NUC_RN_VISUAL_OBJECT_FIT;
      break;
    case CssChannel::None:
      break;
  }
}

void writeChannelValue(
    folly::dynamic& obj,
    const std::string& propName,
    CssChannel ch,
    const NucRnStylePatch& patch,
    uint64_t effPresentVisual,
    const Props::Shared& baselineProps,
    uint64_t& outAppliedVisual,
    uint64_t& outAppliedText) {
  switch (ch) {
    case CssChannel::Color:
      obj[propName] = packColorForDynamic(patch.color);
      outAppliedText |= NUC_RN_TEXT_COLOR;
      break;
    case CssChannel::TintColor:
      obj[propName] = packColorForDynamic(patch.tint_color);
      outAppliedVisual |= NUC_RN_VISUAL_TINT_COLOR;
      break;
    case CssChannel::BackgroundColor:
      obj[propName] = packColorForDynamic(patch.background_color);
      outAppliedVisual |= NUC_RN_VISUAL_BACKGROUND_COLOR;
      break;
    case CssChannel::BorderColor:
      obj[propName] = packColorForDynamic(patch.border_top_color);
      outAppliedVisual |= NUC_RN_VISUAL_BORDER_TOP_COLOR;
      break;
    case CssChannel::Opacity: {
      const bool isHidden =
          ((effPresentVisual & NUC_RN_VISUAL_VISIBILITY) != 0) &&
          (patch.visibility == NUC_RN_VISIBILITY_HIDDEN);
      if (isHidden) {
        obj[propName] = 0.0;
        outAppliedVisual |= NUC_RN_VISUAL_VISIBILITY;
        if ((effPresentVisual & NUC_RN_VISUAL_OPACITY) != 0) {
          outAppliedVisual |= NUC_RN_VISUAL_OPACITY;
        }
      } else if ((effPresentVisual & NUC_RN_VISUAL_OPACITY) != 0) {
        obj[propName] = static_cast<double>(patch.opacity);
        outAppliedVisual |= NUC_RN_VISUAL_OPACITY;
        if ((effPresentVisual & NUC_RN_VISUAL_VISIBILITY) != 0) {
          outAppliedVisual |= NUC_RN_VISUAL_VISIBILITY;
        }
      } else {
        double baseOp = 1.0;
        if (baselineProps) {
          if (const auto* baseView = dynamic_cast<const ViewProps*>(baselineProps.get())) {
            baseOp = static_cast<double>(baseView->opacity);
          }
        }
        obj[propName] = baseOp;
        if ((effPresentVisual & NUC_RN_VISUAL_VISIBILITY) != 0) {
          outAppliedVisual |= NUC_RN_VISUAL_VISIBILITY;
        }
      }
      break;
    }
    case CssChannel::FontSize:
      obj[propName] = static_cast<double>(patch.font_size);
      outAppliedText |= NUC_RN_TEXT_FONT_SIZE;
      break;
    case CssChannel::ObjectFit:
      obj[propName] = resizeModeString(patch.object_fit);
      outAppliedVisual |= NUC_RN_VISUAL_OBJECT_FIT;
      break;
    case CssChannel::None:
      break;
  }
}

void writeResetProps(
    folly::dynamic& obj,
    uint32_t kind,
    uint32_t ruleFlags,
    uint64_t resetLayout,
    uint64_t resetVisual,
    uint64_t resetText,
    uint64_t handledVisualMask,
    uint64_t handledTextMask) {
  const bool skipLayout = (ruleFlags & kTargetFlagSkipLayout) != 0;
  const bool skipStandardVisuals = (ruleFlags & kTargetFlagSkipStandardVisuals) != 0;
  const bool skipBackground = (ruleFlags & kTargetFlagSkipBackgroundColor) != 0;

  if (resetLayout != 0 && !skipLayout && kind != NUC_RN_KIND_TEXT_SPAN) {
    if ((resetLayout & NUC_RN_LAYOUT_DISPLAY) != 0) obj["display"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_POSITION) != 0) obj["position"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0) obj["flexDirection"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_FLEX_WRAP) != 0) obj["flexWrap"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_JUSTIFY_CONTENT) != 0) obj["justifyContent"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_ALIGN_ITEMS) != 0) obj["alignItems"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_ALIGN_SELF) != 0) obj["alignSelf"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0) obj["alignContent"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_FLEX_GROW) != 0) obj["flexGrow"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_FLEX_SHRINK) != 0) obj["flexShrink"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_FLEX_BASIS) != 0) obj["flexBasis"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_ROW_GAP) != 0) obj["rowGap"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_COLUMN_GAP) != 0) obj["columnGap"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_WIDTH) != 0) obj["width"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_HEIGHT) != 0) obj["height"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_MIN_WIDTH) != 0) obj["minWidth"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_MIN_HEIGHT) != 0) obj["minHeight"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_MAX_WIDTH) != 0) obj["maxWidth"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_MAX_HEIGHT) != 0) obj["maxHeight"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_ASPECT_RATIO) != 0) obj["aspectRatio"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_PADDING_TOP) != 0) obj["paddingTop"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_PADDING_RIGHT) != 0) obj["paddingRight"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_PADDING_BOTTOM) != 0) obj["paddingBottom"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_PADDING_LEFT) != 0) obj["paddingLeft"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_MARGIN_TOP) != 0) obj["marginTop"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_MARGIN_RIGHT) != 0) obj["marginRight"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_MARGIN_BOTTOM) != 0) obj["marginBottom"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_MARGIN_LEFT) != 0) obj["marginLeft"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_TOP) != 0) obj["top"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_RIGHT) != 0) obj["right"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_BOTTOM) != 0) obj["bottom"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_LEFT) != 0) obj["left"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_OVERFLOW) != 0) obj["overflow"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_DIRECTION) != 0) obj["direction"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_Z_INDEX) != 0) obj["zIndex"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_BOX_SIZING) != 0) obj["boxSizing"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0) obj["borderTopWidth"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0) obj["borderRightWidth"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0) obj["borderBottomWidth"] = nullptr;
    if ((resetLayout & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0) obj["borderLeftWidth"] = nullptr;
  }

  const uint64_t remResetVisual = resetVisual & ~handledVisualMask;
  if (remResetVisual != 0 && kind != NUC_RN_KIND_TEXT_SPAN) {
    if ((remResetVisual & NUC_RN_VISUAL_POINTER_EVENTS) != 0) obj["pointerEvents"] = nullptr;
    if (!skipStandardVisuals) {
      if (!skipBackground && (remResetVisual & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0) {
        obj["backgroundColor"] = nullptr;
      }
      if ((remResetVisual & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) obj["borderTopColor"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) obj["borderRightColor"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) obj["borderBottomColor"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) obj["borderLeftColor"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_BORDER_STYLE) != 0) {
#if defined(RN_SERIALIZABLE_STATE) && !defined(NUC_RN_FULL)
        obj["borderStyle"] = "solid";
#else
        obj["borderStyle"] = nullptr;
#endif
      }
      if ((remResetVisual & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0) obj["borderTopLeftRadius"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0) obj["borderTopRightRadius"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0) obj["borderBottomRightRadius"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0) obj["borderBottomLeftRadius"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0) obj["backfaceVisibility"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_OUTLINE_COLOR) != 0) obj["outlineColor"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0) obj["outlineWidth"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_OUTLINE_STYLE) != 0) obj["outlineStyle"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0) obj["outlineOffset"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_TRANSFORM) != 0) obj["transform"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_TRANSFORM_ORIGIN) != 0) obj["transformOrigin"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_BOX_SHADOW) != 0) obj["boxShadow"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_FILTER) != 0) obj["filter"] = nullptr;
      if ((remResetVisual & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0) obj["mixBlendMode"] = nullptr;
    }
  }

  const uint64_t remResetText = resetText & ~handledTextMask;
  if (remResetText != 0 &&
      (kind == NUC_RN_KIND_TEXT || kind == NUC_RN_KIND_TEXT_INPUT ||
       kind == NUC_RN_KIND_TEXT_SPAN)) {
    if ((remResetText & NUC_RN_TEXT_COLOR) != 0) obj["color"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_FONT_FAMILY) != 0) obj["fontFamily"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_FONT_SIZE) != 0) obj["fontSize"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_FONT_WEIGHT) != 0) obj["fontWeight"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_FONT_STYLE) != 0) obj["fontStyle"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_LINE_HEIGHT) != 0) obj["lineHeight"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_LETTER_SPACING) != 0) obj["letterSpacing"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_TEXT_ALIGN) != 0) obj["textAlign"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_TEXT_TRANSFORM) != 0) obj["textTransform"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0) obj["textDecorationLine"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0) obj["textDecorationColor"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0) obj["textDecorationStyle"] = nullptr;
    if ((remResetText & NUC_RN_TEXT_TEXT_SHADOW) != 0) {
      obj["textShadowColor"] = nullptr;
      obj["textShadowOffset"] = nullptr;
      obj["textShadowRadius"] = nullptr;
    }
    if ((remResetText & NUC_RN_TEXT_FONT_VARIANT) != 0) obj["fontVariant"] = nullptr;
    if (kind != NUC_RN_KIND_TEXT_SPAN) {
      if ((remResetText & NUC_RN_TEXT_USER_SELECT) != 0) obj["selectable"] = nullptr;
      if ((remResetText & NUC_RN_TEXT_TEXT_OVERFLOW) != 0) obj["ellipsizeMode"] = nullptr;
      if (kind == NUC_RN_KIND_TEXT_INPUT && (remResetText & NUC_RN_TEXT_PLACEHOLDER_COLOR) != 0) {
        obj["placeholderTextColor"] = nullptr;
      }
    }
  }
}

folly::dynamic buildDynamicPatch(
    const NucRnStylePatch& patch,
    uint32_t kind,
    const TargetRule* rule,
    uint64_t effPresentLayout,
    uint64_t effPresentVisual,
    uint64_t effPresentText,
    uint64_t layoutMask,
    uint64_t visualMask,
    uint64_t textMask,
    uint64_t resetLayout,
    uint64_t resetVisual,
    uint64_t resetText,
    const Props::Shared& baselineProps,
    const InlineStyleMasks& effInlineMasks,
    uint64_t impVisual,
    uint64_t impText,
    const std::string& inlineStyleKeys,
    bool isFullReapply,
    bool wantNonCollapsable,
    bool restoreBaselineCollapsable,
    bool baselineCollapsable,
    uint64_t& outAppliedLayout,
    uint64_t& outAppliedVisual,
    uint64_t& outAppliedText) {
  folly::dynamic obj = folly::dynamic::object();
  outAppliedLayout = 0;
  outAppliedVisual = 0;
  outAppliedText = 0;

  const uint32_t ruleFlags = (rule != nullptr) ? rule->flags : kTargetFlagNone;
  uint64_t handledVisualMask = 0;
  uint64_t handledTextMask = 0;

  // 1. Apply declarative target prop mappings from NucRnTargetRegistry.
  if (rule != nullptr && !rule->mappings.empty()) {
    auto isChannelBlocked = [&](CssChannel ch, bool respectInline, const std::string& inlineKey) -> bool {
      if (!respectInline) {
        return false;
      }
      uint64_t vBit = 0;
      uint64_t tBit = 0;
      channelMasks(ch, vBit, tBit);
      if ((impVisual & vBit) != 0 || (impText & tBit) != 0) {
        return false;
      }
      if ((effInlineMasks.visualMask & vBit) != 0 || (effInlineMasks.textMask & tBit) != 0) {
        return true;
      }
      return !inlineKey.empty() && inlineKeysContains(inlineStyleKeys, inlineKey);
    };

    for (const auto& m : rule->mappings) {
      uint64_t primV = 0;
      uint64_t primT = 0;
      channelMasks(m.channel, primV, primT);
      handledVisualMask |= primV;
      handledTextMask |= primT;

      uint64_t fbV = 0;
      uint64_t fbT = 0;
      if (m.fallbackChannel != CssChannel::None) {
        channelMasks(m.fallbackChannel, fbV, fbT);
        handledVisualMask |= fbV;
        handledTextMask |= fbT;
      }

      const bool primBlocked = isChannelBlocked(m.channel, m.respectInlineProp, m.inlineKey);
      const bool primPresent =
          !primBlocked && (((effPresentVisual & primV) != 0) || ((effPresentText & primT) != 0));
      const bool primDirty =
          isFullReapply || ((visualMask & primV) != 0) || ((textMask & primT) != 0);
      const bool primReset = ((resetVisual & primV) != 0) || ((resetText & primT) != 0);

      bool fbBlocked = true;
      bool fbPresent = false;
      bool fbDirty = false;
      bool fbReset = false;
      if (m.fallbackChannel != CssChannel::None) {
        fbBlocked = isChannelBlocked(m.fallbackChannel, m.respectInlineProp, m.inlineKey);
        fbPresent =
            !fbBlocked && (((effPresentVisual & fbV) != 0) || ((effPresentText & fbT) != 0));
        fbDirty = isFullReapply || ((visualMask & fbV) != 0) || ((textMask & fbT) != 0);
        fbReset = ((resetVisual & fbV) != 0) || ((resetText & fbT) != 0);
      }

      if (primPresent) {
        if (primDirty || fbDirty || fbReset) {
          writeChannelValue(
              obj,
              m.propName,
              m.channel,
              patch,
              effPresentVisual,
              baselineProps,
              outAppliedVisual,
              outAppliedText);
        }
      } else if (fbPresent) {
        if (fbDirty || primDirty || primReset) {
          writeChannelValue(
              obj,
              m.propName,
              m.fallbackChannel,
              patch,
              effPresentVisual,
              baselineProps,
              outAppliedVisual,
              outAppliedText);
        }
      } else if ((primReset || fbReset) && !primBlocked) {
        if (m.channel == CssChannel::Opacity) {
          if (m.resetWithNull) {
            double baseOp = 1.0;
            if (baselineProps) {
              if (const auto* baseView = dynamic_cast<const ViewProps*>(baselineProps.get())) {
                baseOp = static_cast<double>(baseView->opacity);
              }
            }
            obj[m.propName] = baseOp;
          }
        } else if (m.resetWithNull) {
          obj[m.propName] = nullptr;
        }
      }
    }
  }

  // 2. Resets for standard (non-mapped) properties.
  writeResetProps(
      obj,
      kind,
      ruleFlags,
      resetLayout,
      resetVisual,
      resetText,
      handledVisualMask,
      handledTextMask);

  // 3. Layout props (skipped for TextSpan or kTargetFlagSkipLayout).
  if ((ruleFlags & kTargetFlagSkipLayout) == 0 && kind != NUC_RN_KIND_TEXT_SPAN) {
    writeLayoutProps(obj, patch, layoutMask, outAppliedLayout);
    if (((layoutMask | resetLayout) &
         (NUC_RN_LAYOUT_FLEX_BASIS | NUC_RN_LAYOUT_FLEX_GROW | NUC_RN_LAYOUT_FLEX_SHRINK)) != 0) {
      if (const auto* baseView =
              baselineProps ? dynamic_cast<const ViewProps*>(baselineProps.get()) : nullptr) {
        const auto& bys = baseView->yogaStyle;
        const auto rec = reconcileYogaFlexShorthand(
            effPresentLayout,
            patch.flex_basis.unit,
            bys.flex().isDefined(),
            bys.flex().isDefined() ? bys.flex().unwrap() : 0.0f,
            bys.flexGrow().isDefined());
        if (rec.clearFlex) {
          obj["flex"] = nullptr;
          if (rec.materializeFlexGrow) {
            obj["flexGrow"] = static_cast<double>(rec.materializedFlexGrow);
          }
        } else if (rec.restoreFlex) {
          obj["flex"] = static_cast<double>(bys.flex().unwrap());
          if (rec.restoreFlexGrow) {
            if (bys.flexGrow().isDefined()) {
              obj["flexGrow"] = static_cast<double>(bys.flexGrow().unwrap());
            } else {
              obj["flexGrow"] = nullptr;
            }
          }
        }
      }
    }
#ifdef RN_SERIALIZABLE_STATE
    // Android's `BorderDrawable` needs the `borderWidth` shorthand for rounded dashed/dotted
    // borders; iOS draws dashed/dotted borders from per-side widths alone and has no
    // `baselineRaw`, so writing `borderWidth` there would risk erasing an inline shorthand or
    // leaving Yoga `Edge::All` set across fast-path resets.
    const folly::dynamic* baselineRaw = nullptr;
    if (baselineProps && baselineProps->rawProps.isObject()) {
      baselineRaw = &baselineProps->rawProps;
    }
    syncBorderWidthShorthand(
        obj,
        baselineRaw,
        patch,
        patch.present_layout_mask & ~effInlineMasks.layoutMask,
        layoutMask | resetLayout,
        effInlineMasks.layoutMask);
#endif
  }

  // 4. Visual props (pointerEvents stays enabled even on kTargetFlagSkipStandardVisuals except TextSpan).
  const uint64_t remVisualMask = visualMask & ~handledVisualMask;
  const uint64_t remResetVisual = resetVisual & ~handledVisualMask;
  if (kind != NUC_RN_KIND_TEXT_SPAN) {
    if ((ruleFlags & kTargetFlagSkipStandardVisuals) != 0) {
      if ((remVisualMask & NUC_RN_VISUAL_POINTER_EVENTS) != 0) {
        obj["pointerEvents"] = pointerEventsString(patch.pointer_events);
        outAppliedVisual |= NUC_RN_VISUAL_POINTER_EVENTS;
      }
    } else {
      writeVisualProps(
          obj,
          patch,
          ruleFlags,
          effPresentVisual & ~handledVisualMask,
          remVisualMask,
          remResetVisual,
          baselineProps,
          outAppliedVisual);
      const folly::dynamic* baselineRaw = nullptr;
#ifdef RN_SERIALIZABLE_STATE
      if (baselineProps && baselineProps->rawProps.isObject()) {
        baselineRaw = &baselineProps->rawProps;
      }
#endif
      const auto* baselineView =
          baselineProps ? dynamic_cast<const ViewProps*>(baselineProps.get()) : nullptr;
      syncBorderColorShorthand(
          obj,
          baselineRaw,
          baselineView,
          patch,
          effPresentVisual & ~handledVisualMask,
          remVisualMask | remResetVisual,
          effInlineMasks.visualMask,
          effInlineMasks.layoutMask);
    }
  }

  // 5. Standard text props for Paragraph, TextInput, and nested TextSpan.
  if (kind == NUC_RN_KIND_TEXT || kind == NUC_RN_KIND_TEXT_INPUT ||
      kind == NUC_RN_KIND_TEXT_SPAN) {
    writeTextProps(
        obj,
        patch,
        kind,
        effPresentText & ~handledTextMask,
        textMask & ~handledTextMask,
        resetText & ~handledTextMask,
        outAppliedText);
  }

  // 6. collapsable guard on View / YogaPassthrough CssView for interactive pseudo-classes.
  if (kind == NUC_RN_KIND_VIEW || kind == NUC_RN_KIND_CSS_VIEW) {
    if (wantNonCollapsable) {
      obj["collapsable"] = false;
    } else if (restoreBaselineCollapsable) {
      obj["collapsable"] = baselineCollapsable;
    }
  }

  return obj;
}

#ifdef __ANDROID__
folly::dynamic buildAndroidPreallocVisualDelta(
    const NucRnStylePatch& patch,
    uint32_t kind,
    const TargetRule* rule,
    uint64_t layoutMask,
    uint64_t visualMask,
    uint64_t textMask,
    const Props::Shared& baselineProps,
    const InlineStyleMasks& effInlineMasks,
    uint64_t impVisual,
    uint64_t impText,
    const std::string& inlineStyleKeys) {
  uint64_t dummyL = 0;
  uint64_t dummyV = 0;
  uint64_t dummyT = 0;
  return buildDynamicPatch(
      patch,
      kind,
      rule,
      layoutMask,
      visualMask,
      textMask,
      layoutMask,
      visualMask,
      textMask,
      /*resetLayout=*/0,
      /*resetVisual=*/0,
      /*resetText=*/0,
      baselineProps,
      effInlineMasks,
      impVisual,
      impText,
      inlineStyleKeys,
      /*isFullReapply=*/true,
      /*wantNonCollapsable=*/false,
      /*restoreBaselineCollapsable=*/false,
      /*baselineCollapsable=*/true,
      dummyL,
      dummyV,
      dummyT);
}
#endif

struct DiffContext {
  SurfaceId surfaceId{0};
  uint64_t commitIndex{0};
  uint32_t visitedNodes{0};
  uint32_t skippedSubtrees{0};
  bool treeOrMetaChanged{false};
  bool disableSkip{false};
  const TargetTable* targetTable{nullptr};
  PendingCommitState* pending{nullptr};
  FlatTagSet seenTags;
  FlatTagSet reapplyTags;
#ifdef __ANDROID__
#ifndef NUC_RN_FULL
  bool swapRtlBorders{false};
  bool rtlRoot{false};
#endif
  FlatTagSet directionRoots;
  FlatTagSet freshReactTags;
  std::vector<std::shared_ptr<const ShadowNode>> pendingMountInputs;
#endif
  FlatTagSet newNodeTags;
  FlatTagSet exactPristineNewTags;
  FlatTagSet rejectedViewBaselines;
  std::vector<std::shared_ptr<const ShadowNode>> removedRoots;
#ifdef NUC_RN_FULL
  FlatTagSet dirtyIslandRootTags;
  std::vector<Tag> dirtyCssViewCandidates;
  std::vector<std::pair<Tag, Tag>> dirtyForeignLeafCandidates;
  // Direct children of a `CssView` that carry non-default inline flex-item Yoga properties
  // (e.g. `<ScrollView style={{ flexGrow: 1, flexShrink: 1 }}>` or `style={{ flex: 1 }}`) and
  // need flex-item suppression if their parent resolves to `YogaBlock`.
  std::vector<std::pair<Tag, Tag>> flexItemChildCandidates;
#endif
};

const CommittedNodeState* findNodeState(
    const SurfaceState& surface,
    const PendingCommitState& pending,
    Tag tag) {
  auto sIt = pending.stagedNodes.find(tag);
  if (sIt != pending.stagedNodes.end()) {
    return &sIt->second;
  }
  auto cIt = surface.committedNodes.find(tag);
  if (cIt != surface.committedNodes.end()) {
    return &cIt->second;
  }
  return nullptr;
}

CommittedNodeState& ensureStagedNode(
    const SurfaceState& surface,
    PendingCommitState& pending,
    Tag tag) {
  auto sIt = pending.stagedNodes.find(tag);
  if (sIt != pending.stagedNodes.end()) {
    return sIt->second;
  }
  auto cIt = surface.committedNodes.find(tag);
  if (cIt != surface.committedNodes.end()) {
    auto [inserted, _] = pending.stagedNodes.emplace(tag, cIt->second);
    return inserted->second;
  }
  auto [inserted, _] = pending.stagedNodes.emplace(tag, CommittedNodeState{});
  return inserted->second;
}

#ifdef NUC_RN_FULL
bool hasNonDefaultFlexItemYogaStyle(const Props::Shared& props) noexcept {
  if (!props) {
    return false;
  }
  const auto* vp = dynamic_cast<const ViewProps*>(props.get());
  if (vp == nullptr) {
    return false;
  }
  const auto& ys = vp->yogaStyle;
  if (ys.flex().isDefined() && ys.flex().unwrap() != 0.0f) {
    return true;
  }
  if (ys.flexGrow().isDefined() && ys.flexGrow().unwrap() != 0.0f) {
    return true;
  }
  if (ys.flexShrink().isDefined() && ys.flexShrink().unwrap() != 0.0f) {
    return true;
  }
  if (!ys.flexBasis().isAuto() && !ys.flexBasis().isUndefined()) {
    return true;
  }
  if (ys.alignSelf() != facebook::yoga::Align::Auto) {
    return true;
  }
  return false;
}

bool isMetaYogaBlock(const NucRnCssViewMeta& meta) noexcept {
  constexpr uint32_t kMask =
      NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH | NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK;
  return (meta.flags & kMask) == kMask;
}
#endif

#ifdef NUC_RN_FULL
struct CachedCssViewMeta {
  NucRnCssViewMeta meta{};
  bool valid{false};
};

bool getCssViewMetaCached(
    NucRnEngine* eng,
    SurfaceId surfaceId,
    Tag tag,
    FlatTagMap<CachedCssViewMeta>& cache,
    NucRnCssViewMeta& outMeta) {
  auto it = cache.find(tag);
  if (it != cache.end()) {
    outMeta = it->second.meta;
    return it->second.valid;
  }
  CachedCssViewMeta entry{};
  entry.meta.struct_size = sizeof(NucRnCssViewMeta);
  if (eng != nullptr && nuc_rn_get_css_view_meta(eng, surfaceId, tag, &entry.meta) > 0) {
    entry.valid = true;
  }
  cache.insert_or_assign(tag, entry);
  outMeta = entry.meta;
  return entry.valid;
}

Tag findEnclosingIslandRootTag(
    NucRnEngine* eng,
    SurfaceId surfaceId,
    const SurfaceState& surface,
    const PendingCommitState& pending,
    FlatTagMap<CachedCssViewMeta>& metaCache,
    Tag startTag) {
  Tag cur = startTag;
  Tag islandRoot = 0;
  int guard = 0;
  while (cur > 0 && guard < 256) {
    const auto* st = findNodeState(surface, pending, cur);
    if (st == nullptr || st->componentKind != NUC_RN_KIND_CSS_VIEW) {
      break;
    }
    if (eng != nullptr) {
      NucRnCssViewMeta meta{};
      if (getCssViewMetaCached(eng, surfaceId, cur, metaCache, meta) &&
          (meta.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH) != 0u) {
        break;
      }
    }
    islandRoot = cur;
    cur = st->parent;
    guard++;
  }
  return islandRoot;
}

// M3: Compares a direct foreign leaf's props, state revision, and descendant props/state (including
// `<RawText>`) so `CssViewShadowNode::layout()` clones without content changes never spuriously
// invalidate Taffy caches on the next commit.
bool foreignLeafContentChanged(
    const ShadowNode& oldNode,
    const ShadowNode& newNode,
    int depth = 0) noexcept {
  if (&oldNode == &newNode) {
    return false;
  }
  if (oldNode.getProps().get() != newNode.getProps().get()) {
    return true;
  }
  const auto& oldState = oldNode.getState();
  const auto& newState = newNode.getState();
  const size_t oldRev = oldState ? oldState->getRevision() : 0u;
  const size_t newRev = newState ? newState->getRevision() : 0u;
  if (oldRev != newRev) {
    return true;
  }
  if (depth >= 8) {
    // Conservative fallback at max recursion depth: treat as changed so deep Text/View mutations
    // are never missed by Taffy cache invalidation.
    return true;
  }
  const auto& oldKids = oldNode.getChildren();
  const auto& newKids = newNode.getChildren();
  if (oldKids.size() != newKids.size()) {
    return true;
  }
  for (size_t i = 0; i < oldKids.size(); ++i) {
    const auto& oc = oldKids[i];
    const auto& nc = newKids[i];
    if (oc.get() == nc.get()) {
      continue;
    }
    if (!oc || !nc) {
      return true;
    }
    if (&oc->getFamily() != &nc->getFamily()) {
      return true;
    }
    if (foreignLeafContentChanged(*oc, *nc, depth + 1)) {
      return true;
    }
  }
  return false;
}

#endif

#if defined(NUC_RN_FULL) || defined(__ANDROID__)
inline NucRnDim yogaStyleLenToNucDim(const facebook::yoga::StyleLength& v) noexcept {
  NucRnDim out{};
  if (v.isPoints()) {
    out.unit = NUC_RN_DIM_PT;
    out.value = v.value().unwrap();
  } else if (v.isPercent()) {
    out.unit = NUC_RN_DIM_PERCENT;
    out.value = v.value().unwrap();
  } else if (v.isAuto()) {
    out.unit = NUC_RN_DIM_AUTO;
  } else {
    out.unit = NUC_RN_DIM_UNDEFINED;
  }
  return out;
}
#endif

#ifdef NUC_RN_FULL
inline NucRnDim yogaStyleSizeToNucDim(const facebook::yoga::StyleSizeLength& v) noexcept {
  NucRnDim out{};
  if (v.isPoints()) {
    out.unit = NUC_RN_DIM_PT;
    out.value = v.value().unwrap();
  } else if (v.isPercent()) {
    out.unit = NUC_RN_DIM_PERCENT;
    out.value = v.value().unwrap();
  } else if (v.isAuto()) {
    out.unit = NUC_RN_DIM_AUTO;
  } else {
    out.unit = NUC_RN_DIM_UNDEFINED;
  }
  return out;
}

inline uint32_t floatBits(float v) noexcept {
  uint32_t bits = 0;
  std::memcpy(&bits, &v, sizeof(bits));
  return bits;
}

bool inlineLayoutEquals(const NucRnInlineLayout& a, const NucRnInlineLayout& b) noexcept {
  if (a.layout_mask != b.layout_mask || a.visual_mask != b.visual_mask) {
    return false;
  }
  const uint64_t m = a.layout_mask;
  if (m == 0u) {
    return true;
  }
  auto dimEq = [&](uint64_t bit, NucRnDim x, NucRnDim y) -> bool {
    return (m & bit) == 0u || (x.unit == y.unit && floatBits(x.value) == floatBits(y.value));
  };
  auto fEq = [&](uint64_t bit, float x, float y) -> bool {
    return (m & bit) == 0u || floatBits(x) == floatBits(y);
  };
  auto u8Eq = [&](uint64_t bit, uint8_t x, uint8_t y) -> bool {
    return (m & bit) == 0u || x == y;
  };
  return dimEq(NUC_RN_LAYOUT_WIDTH, a.width, b.width) &&
      dimEq(NUC_RN_LAYOUT_HEIGHT, a.height, b.height) &&
      dimEq(NUC_RN_LAYOUT_MIN_WIDTH, a.min_width, b.min_width) &&
      dimEq(NUC_RN_LAYOUT_MIN_HEIGHT, a.min_height, b.min_height) &&
      dimEq(NUC_RN_LAYOUT_MAX_WIDTH, a.max_width, b.max_width) &&
      dimEq(NUC_RN_LAYOUT_MAX_HEIGHT, a.max_height, b.max_height) &&
      dimEq(NUC_RN_LAYOUT_FLEX_BASIS, a.flex_basis, b.flex_basis) &&
      dimEq(NUC_RN_LAYOUT_ROW_GAP, a.row_gap, b.row_gap) &&
      dimEq(NUC_RN_LAYOUT_COLUMN_GAP, a.column_gap, b.column_gap) &&
      dimEq(NUC_RN_LAYOUT_PADDING_TOP, a.padding_top, b.padding_top) &&
      dimEq(NUC_RN_LAYOUT_PADDING_RIGHT, a.padding_right, b.padding_right) &&
      dimEq(NUC_RN_LAYOUT_PADDING_BOTTOM, a.padding_bottom, b.padding_bottom) &&
      dimEq(NUC_RN_LAYOUT_PADDING_LEFT, a.padding_left, b.padding_left) &&
      dimEq(NUC_RN_LAYOUT_MARGIN_TOP, a.margin_top, b.margin_top) &&
      dimEq(NUC_RN_LAYOUT_MARGIN_RIGHT, a.margin_right, b.margin_right) &&
      dimEq(NUC_RN_LAYOUT_MARGIN_BOTTOM, a.margin_bottom, b.margin_bottom) &&
      dimEq(NUC_RN_LAYOUT_MARGIN_LEFT, a.margin_left, b.margin_left) &&
      dimEq(NUC_RN_LAYOUT_TOP, a.top, b.top) &&
      dimEq(NUC_RN_LAYOUT_RIGHT, a.right, b.right) &&
      dimEq(NUC_RN_LAYOUT_BOTTOM, a.bottom, b.bottom) &&
      dimEq(NUC_RN_LAYOUT_LEFT, a.left, b.left) &&
      fEq(NUC_RN_LAYOUT_FLEX_GROW, a.flex_grow, b.flex_grow) &&
      fEq(NUC_RN_LAYOUT_FLEX_SHRINK, a.flex_shrink, b.flex_shrink) &&
      fEq(NUC_RN_LAYOUT_ASPECT_RATIO, a.aspect_ratio, b.aspect_ratio) &&
      fEq(NUC_RN_LAYOUT_BORDER_TOP_WIDTH, a.border_top_width, b.border_top_width) &&
      fEq(NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH, a.border_right_width, b.border_right_width) &&
      fEq(NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH, a.border_bottom_width, b.border_bottom_width) &&
      fEq(NUC_RN_LAYOUT_BORDER_LEFT_WIDTH, a.border_left_width, b.border_left_width) &&
      (((m & NUC_RN_LAYOUT_Z_INDEX) == 0u) || a.z_index == b.z_index) &&
      u8Eq(NUC_RN_LAYOUT_DISPLAY, a.display, b.display) &&
      u8Eq(NUC_RN_LAYOUT_POSITION, a.position, b.position) &&
      u8Eq(NUC_RN_LAYOUT_FLEX_DIRECTION, a.flex_direction, b.flex_direction) &&
      u8Eq(NUC_RN_LAYOUT_FLEX_WRAP, a.flex_wrap, b.flex_wrap) &&
      u8Eq(NUC_RN_LAYOUT_JUSTIFY_CONTENT, a.justify_content, b.justify_content) &&
      u8Eq(NUC_RN_LAYOUT_ALIGN_ITEMS, a.align_items, b.align_items) &&
      u8Eq(NUC_RN_LAYOUT_ALIGN_SELF, a.align_self, b.align_self) &&
      u8Eq(NUC_RN_LAYOUT_ALIGN_CONTENT, a.align_content, b.align_content) &&
      u8Eq(NUC_RN_LAYOUT_OVERFLOW, a.overflow, b.overflow) &&
      u8Eq(NUC_RN_LAYOUT_DIRECTION, a.direction, b.direction) &&
      u8Eq(NUC_RN_LAYOUT_BOX_SIZING, a.box_sizing, b.box_sizing);
}

// B4: Extracts React Native inline layout & visual override masks from a node's baseline
// `ViewProps` (combining explicit `__nucInlineKeys` masks with any non-default fields on
// `ViewProps::yogaStyle` / visual props so plain `<CssView style={{ ... }}>` works even without
// `__nucInlineKeys`).
NucRnInlineLayout extractInlineLayoutFromViewProps(
    const ViewProps* vp,
    const InlineStyleMasks& inlineMasks) noexcept {
  NucRnInlineLayout out{};
  out.struct_size = sizeof(NucRnInlineLayout);
  out.visual_mask = inlineMasks.visualMask;
  if (vp == nullptr) {
    return out;
  }

  namespace yg = facebook::yoga;
  static const yg::Style kDefaultYoga{};
  const auto& ys = vp->yogaStyle;
  const uint64_t hintL = inlineMasks.layoutMask;
  const bool rtl = (ys.direction() == yg::Direction::RTL);

  // Yoga edge precedence: logical (`Start`/`End`) > physical (`Left`/`Right`) > axis > `All`.
  auto resolveEdgeLen = [](auto getter, yg::Edge physical, yg::Edge logical, yg::Edge axis) -> yg::StyleLength {
    const auto logVal = getter(logical);
    if (logVal.isDefined()) return logVal;
    const auto physVal = getter(physical);
    if (physVal.isDefined()) return physVal;
    const auto axisVal = getter(axis);
    if (axisVal.isDefined()) return axisVal;
    return getter(yg::Edge::All);
  };

  auto pad = [&](yg::Edge e) { return ys.padding(e); };
  auto mar = [&](yg::Edge e) { return ys.margin(e); };
  auto pos = [&](yg::Edge e) { return ys.position(e); };
  auto bdr = [&](yg::Edge e) { return ys.border(e); };

  if ((hintL & NUC_RN_LAYOUT_DISPLAY) != 0u || ys.display() != kDefaultYoga.display()) {
    out.layout_mask |= NUC_RN_LAYOUT_DISPLAY;
    if (ys.display() == yg::Display::None) out.display = NUC_RN_DISPLAY_NONE;
    else if (ys.display() == yg::Display::Contents) out.display = NUC_RN_DISPLAY_CONTENTS;
    else out.display = NUC_RN_DISPLAY_FLEX;
  }
  if ((hintL & NUC_RN_LAYOUT_POSITION) != 0u || ys.positionType() != kDefaultYoga.positionType()) {
    out.layout_mask |= NUC_RN_LAYOUT_POSITION;
    if (ys.positionType() == yg::PositionType::Static) out.position = NUC_RN_POSITION_STATIC;
    else if (ys.positionType() == yg::PositionType::Absolute) out.position = NUC_RN_POSITION_ABSOLUTE;
    else out.position = NUC_RN_POSITION_RELATIVE;
  }
  if ((hintL & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0u || ys.flexDirection() != kDefaultYoga.flexDirection()) {
    out.layout_mask |= NUC_RN_LAYOUT_FLEX_DIRECTION;
    switch (ys.flexDirection()) {
      case yg::FlexDirection::Row: out.flex_direction = NUC_RN_FLEX_DIR_ROW; break;
      case yg::FlexDirection::RowReverse: out.flex_direction = NUC_RN_FLEX_DIR_ROW_REVERSE; break;
      case yg::FlexDirection::ColumnReverse: out.flex_direction = NUC_RN_FLEX_DIR_COLUMN_REVERSE; break;
      default: out.flex_direction = NUC_RN_FLEX_DIR_COLUMN; break;
    }
  }
  if ((hintL & NUC_RN_LAYOUT_FLEX_WRAP) != 0u || ys.flexWrap() != kDefaultYoga.flexWrap()) {
    out.layout_mask |= NUC_RN_LAYOUT_FLEX_WRAP;
    if (ys.flexWrap() == yg::Wrap::Wrap) out.flex_wrap = NUC_RN_FLEX_WRAP_WRAP;
    else if (ys.flexWrap() == yg::Wrap::WrapReverse) out.flex_wrap = NUC_RN_FLEX_WRAP_WRAP_REVERSE;
    else out.flex_wrap = NUC_RN_FLEX_WRAP_NOWRAP;
  }
  if ((hintL & NUC_RN_LAYOUT_JUSTIFY_CONTENT) != 0u || ys.justifyContent() != kDefaultYoga.justifyContent()) {
    out.layout_mask |= NUC_RN_LAYOUT_JUSTIFY_CONTENT;
    switch (ys.justifyContent()) {
      case yg::Justify::FlexEnd: out.justify_content = NUC_RN_JUSTIFY_FLEX_END; break;
      case yg::Justify::Center: out.justify_content = NUC_RN_JUSTIFY_CENTER; break;
      case yg::Justify::SpaceBetween: out.justify_content = NUC_RN_JUSTIFY_SPACE_BETWEEN; break;
      case yg::Justify::SpaceAround: out.justify_content = NUC_RN_JUSTIFY_SPACE_AROUND; break;
      case yg::Justify::SpaceEvenly: out.justify_content = NUC_RN_JUSTIFY_SPACE_EVENLY; break;
      default: out.justify_content = NUC_RN_JUSTIFY_FLEX_START; break;
    }
  }
  if ((hintL & NUC_RN_LAYOUT_ALIGN_ITEMS) != 0u || ys.alignItems() != kDefaultYoga.alignItems()) {
    out.layout_mask |= NUC_RN_LAYOUT_ALIGN_ITEMS;
    switch (ys.alignItems()) {
      case yg::Align::FlexStart: out.align_items = NUC_RN_ALIGN_ITEMS_FLEX_START; break;
      case yg::Align::FlexEnd: out.align_items = NUC_RN_ALIGN_ITEMS_FLEX_END; break;
      case yg::Align::Center: out.align_items = NUC_RN_ALIGN_ITEMS_CENTER; break;
      case yg::Align::Baseline: out.align_items = NUC_RN_ALIGN_ITEMS_BASELINE; break;
      default: out.align_items = NUC_RN_ALIGN_ITEMS_STRETCH; break;
    }
  }
  if ((hintL & NUC_RN_LAYOUT_ALIGN_SELF) != 0u || ys.alignSelf() != kDefaultYoga.alignSelf()) {
    out.layout_mask |= NUC_RN_LAYOUT_ALIGN_SELF;
    switch (ys.alignSelf()) {
      case yg::Align::FlexStart: out.align_self = NUC_RN_ALIGN_SELF_FLEX_START; break;
      case yg::Align::FlexEnd: out.align_self = NUC_RN_ALIGN_SELF_FLEX_END; break;
      case yg::Align::Center: out.align_self = NUC_RN_ALIGN_SELF_CENTER; break;
      case yg::Align::Stretch: out.align_self = NUC_RN_ALIGN_SELF_STRETCH; break;
      case yg::Align::Baseline: out.align_self = NUC_RN_ALIGN_SELF_BASELINE; break;
      default: out.align_self = NUC_RN_ALIGN_SELF_AUTO; break;
    }
  }
  if ((hintL & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0u || ys.alignContent() != kDefaultYoga.alignContent()) {
    out.layout_mask |= NUC_RN_LAYOUT_ALIGN_CONTENT;
    switch (ys.alignContent()) {
      case yg::Align::FlexEnd: out.align_content = NUC_RN_ALIGN_CONTENT_FLEX_END; break;
      case yg::Align::Center: out.align_content = NUC_RN_ALIGN_CONTENT_CENTER; break;
      case yg::Align::Stretch: out.align_content = NUC_RN_ALIGN_CONTENT_STRETCH; break;
      case yg::Align::SpaceBetween: out.align_content = NUC_RN_ALIGN_CONTENT_SPACE_BETWEEN; break;
      case yg::Align::SpaceAround: out.align_content = NUC_RN_ALIGN_CONTENT_SPACE_AROUND; break;
      case yg::Align::SpaceEvenly: out.align_content = NUC_RN_ALIGN_CONTENT_SPACE_EVENLY; break;
      default: out.align_content = NUC_RN_ALIGN_CONTENT_FLEX_START; break;
    }
  }
  const bool hasExplicitGrow = ys.flexGrow().isDefined();
  const bool hasExplicitShrink = ys.flexShrink().isDefined();
  // Yoga 3.x initializes `flexBasis_` and `dimensions_` (`width`/`height`) to `ofAuto()`, where
  // `isDefined()` is `true` even when no inline prop was passed. Compare against `kDefaultYoga` so
  // unset Yoga defaults never masquerade as inline `auto` overrides wiping out CSS declarations,
  // and ignore the `flex` shorthand's `NUC_RN_LAYOUT_FLEX_BASIS` hint when `ys.flex()` is set so
  // `style={{ flex: 1 }}` expands to `1 0 0pt` (not `1 0 auto`).
  const bool hasExplicitBasis = hasExplicitInlineFlexBasis(
      ys.flexBasis() != kDefaultYoga.flexBasis(),
      hintL,
      ys.flex().isDefined());
  if (hasExplicitGrow) {
    out.layout_mask |= NUC_RN_LAYOUT_FLEX_GROW;
    out.flex_grow = ys.flexGrow().unwrap();
  }
  if (hasExplicitShrink) {
    out.layout_mask |= NUC_RN_LAYOUT_FLEX_SHRINK;
    out.flex_shrink = ys.flexShrink().unwrap();
  }
  if (hasExplicitBasis) {
    const auto d = yogaStyleSizeToNucDim(ys.flexBasis());
    if (d.unit != NUC_RN_DIM_UNDEFINED) {
      out.layout_mask |= NUC_RN_LAYOUT_FLEX_BASIS;
      out.flex_basis = d;
    }
  }
  // Maj-3: Full React Native / Yoga `flex` shorthand expansion (`flex > 0`, `flex == 0`, `flex < 0`).
  if (ys.flex().isDefined()) {
    applyYogaFlexShorthand(
        ys.flex().unwrap(), hasExplicitGrow, hasExplicitShrink, hasExplicitBasis, out);
  }
  {
    const auto rg = ys.gap(yg::Gutter::Row).isDefined()
        ? ys.gap(yg::Gutter::Row)
        : ys.gap(yg::Gutter::All);
    if ((hintL & NUC_RN_LAYOUT_ROW_GAP) != 0u || rg.isDefined()) {
      const auto d = yogaStyleLenToNucDim(rg);
      if (d.unit != NUC_RN_DIM_UNDEFINED) {
        out.layout_mask |= NUC_RN_LAYOUT_ROW_GAP;
        out.row_gap = d;
      }
    }
    const auto cg = ys.gap(yg::Gutter::Column).isDefined()
        ? ys.gap(yg::Gutter::Column)
        : ys.gap(yg::Gutter::All);
    if ((hintL & NUC_RN_LAYOUT_COLUMN_GAP) != 0u || cg.isDefined()) {
      const auto d = yogaStyleLenToNucDim(cg);
      if (d.unit != NUC_RN_DIM_UNDEFINED) {
        out.layout_mask |= NUC_RN_LAYOUT_COLUMN_GAP;
        out.column_gap = d;
      }
    }
  }
  auto copySize = [&](uint64_t bit,
                      const yg::StyleSizeLength& sl,
                      const yg::StyleSizeLength& defSl,
                      NucRnDim& dst) {
    if ((hintL & bit) != 0u || sl != defSl) {
      const auto d = yogaStyleSizeToNucDim(sl);
      if (d.unit != NUC_RN_DIM_UNDEFINED) {
        out.layout_mask |= bit;
        dst = d;
      }
    }
  };
  copySize(
      NUC_RN_LAYOUT_WIDTH,
      ys.dimension(yg::Dimension::Width),
      kDefaultYoga.dimension(yg::Dimension::Width),
      out.width);
  copySize(
      NUC_RN_LAYOUT_HEIGHT,
      ys.dimension(yg::Dimension::Height),
      kDefaultYoga.dimension(yg::Dimension::Height),
      out.height);
  copySize(
      NUC_RN_LAYOUT_MIN_WIDTH,
      ys.minDimension(yg::Dimension::Width),
      kDefaultYoga.minDimension(yg::Dimension::Width),
      out.min_width);
  copySize(
      NUC_RN_LAYOUT_MIN_HEIGHT,
      ys.minDimension(yg::Dimension::Height),
      kDefaultYoga.minDimension(yg::Dimension::Height),
      out.min_height);
  copySize(
      NUC_RN_LAYOUT_MAX_WIDTH,
      ys.maxDimension(yg::Dimension::Width),
      kDefaultYoga.maxDimension(yg::Dimension::Width),
      out.max_width);
  copySize(
      NUC_RN_LAYOUT_MAX_HEIGHT,
      ys.maxDimension(yg::Dimension::Height),
      kDefaultYoga.maxDimension(yg::Dimension::Height),
      out.max_height);

  if ((hintL & NUC_RN_LAYOUT_ASPECT_RATIO) != 0u || ys.aspectRatio().isDefined()) {
    if (ys.aspectRatio().isDefined()) {
      out.layout_mask |= NUC_RN_LAYOUT_ASPECT_RATIO;
      out.aspect_ratio = ys.aspectRatio().unwrap();
    }
  }

  auto copyLen = [&](uint64_t bit, const yg::StyleLength& sl, NucRnDim& dst) {
    if ((hintL & bit) != 0u || sl.isDefined()) {
      const auto d = yogaStyleLenToNucDim(sl);
      if (d.unit != NUC_RN_DIM_UNDEFINED) {
        out.layout_mask |= bit;
        dst = d;
      }
    }
  };
  const yg::Edge leftLogical = rtl ? yg::Edge::End : yg::Edge::Start;
  const yg::Edge rightLogical = rtl ? yg::Edge::Start : yg::Edge::End;
  copyLen(NUC_RN_LAYOUT_PADDING_TOP, resolveEdgeLen(pad, yg::Edge::Top, yg::Edge::Top, yg::Edge::Vertical), out.padding_top);
  copyLen(NUC_RN_LAYOUT_PADDING_RIGHT, resolveEdgeLen(pad, yg::Edge::Right, rightLogical, yg::Edge::Horizontal), out.padding_right);
  copyLen(NUC_RN_LAYOUT_PADDING_BOTTOM, resolveEdgeLen(pad, yg::Edge::Bottom, yg::Edge::Bottom, yg::Edge::Vertical), out.padding_bottom);
  copyLen(NUC_RN_LAYOUT_PADDING_LEFT, resolveEdgeLen(pad, yg::Edge::Left, leftLogical, yg::Edge::Horizontal), out.padding_left);

  copyLen(NUC_RN_LAYOUT_MARGIN_TOP, resolveEdgeLen(mar, yg::Edge::Top, yg::Edge::Top, yg::Edge::Vertical), out.margin_top);
  copyLen(NUC_RN_LAYOUT_MARGIN_RIGHT, resolveEdgeLen(mar, yg::Edge::Right, rightLogical, yg::Edge::Horizontal), out.margin_right);
  copyLen(NUC_RN_LAYOUT_MARGIN_BOTTOM, resolveEdgeLen(mar, yg::Edge::Bottom, yg::Edge::Bottom, yg::Edge::Vertical), out.margin_bottom);
  copyLen(NUC_RN_LAYOUT_MARGIN_LEFT, resolveEdgeLen(mar, yg::Edge::Left, leftLogical, yg::Edge::Horizontal), out.margin_left);

  copyLen(NUC_RN_LAYOUT_TOP, resolveEdgeLen(pos, yg::Edge::Top, yg::Edge::Top, yg::Edge::Vertical), out.top);
  copyLen(NUC_RN_LAYOUT_RIGHT, resolveEdgeLen(pos, yg::Edge::Right, rightLogical, yg::Edge::Horizontal), out.right);
  copyLen(NUC_RN_LAYOUT_BOTTOM, resolveEdgeLen(pos, yg::Edge::Bottom, yg::Edge::Bottom, yg::Edge::Vertical), out.bottom);
  copyLen(NUC_RN_LAYOUT_LEFT, resolveEdgeLen(pos, yg::Edge::Left, leftLogical, yg::Edge::Horizontal), out.left);

  auto copyBorderW = [&](uint64_t bit, const yg::StyleLength& sl, float& dst) {
    if ((hintL & bit) != 0u || sl.isDefined()) {
      if (sl.isPoints()) {
        out.layout_mask |= bit;
        dst = sl.value().unwrap();
      }
    }
  };
  copyBorderW(NUC_RN_LAYOUT_BORDER_TOP_WIDTH, resolveEdgeLen(bdr, yg::Edge::Top, yg::Edge::Top, yg::Edge::Vertical), out.border_top_width);
  copyBorderW(NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH, resolveEdgeLen(bdr, yg::Edge::Right, rightLogical, yg::Edge::Horizontal), out.border_right_width);
  copyBorderW(NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH, resolveEdgeLen(bdr, yg::Edge::Bottom, yg::Edge::Bottom, yg::Edge::Vertical), out.border_bottom_width);
  copyBorderW(NUC_RN_LAYOUT_BORDER_LEFT_WIDTH, resolveEdgeLen(bdr, yg::Edge::Left, leftLogical, yg::Edge::Horizontal), out.border_left_width);

  if ((hintL & NUC_RN_LAYOUT_OVERFLOW) != 0u || ys.overflow() != kDefaultYoga.overflow()) {
    out.layout_mask |= NUC_RN_LAYOUT_OVERFLOW;
    if (ys.overflow() == yg::Overflow::Hidden) out.overflow = NUC_RN_OVERFLOW_HIDDEN;
    else if (ys.overflow() == yg::Overflow::Scroll) out.overflow = NUC_RN_OVERFLOW_SCROLL;
    else out.overflow = NUC_RN_OVERFLOW_VISIBLE;
  }
  if ((hintL & NUC_RN_LAYOUT_DIRECTION) != 0u || ys.direction() != kDefaultYoga.direction()) {
    out.layout_mask |= NUC_RN_LAYOUT_DIRECTION;
    if (ys.direction() == yg::Direction::LTR) out.direction = NUC_RN_DIRECTION_LTR;
    else if (ys.direction() == yg::Direction::RTL) out.direction = NUC_RN_DIRECTION_RTL;
    else out.direction = NUC_RN_DIRECTION_INHERIT;
  }
  if ((hintL & NUC_RN_LAYOUT_Z_INDEX) != 0u || vp->zIndex.has_value()) {
    if (vp->zIndex.has_value()) {
      out.layout_mask |= NUC_RN_LAYOUT_Z_INDEX;
      out.z_index = *vp->zIndex;
    }
  }
  if ((hintL & NUC_RN_LAYOUT_BOX_SIZING) != 0u || ys.boxSizing() != kDefaultYoga.boxSizing()) {
    out.layout_mask |= NUC_RN_LAYOUT_BOX_SIZING;
    out.box_sizing = (ys.boxSizing() == yg::BoxSizing::ContentBox)
        ? NUC_RN_BOX_SIZING_CONTENT_BOX
        : NUC_RN_BOX_SIZING_BORDER_BOX;
  }

  // Unified inline visual detection matching `CssViewComponentView.mm::encodeInlineVisualsFromViewProps`
  // so Rust CSS paint filtering and iOS single-painter `ViewPaint.setInline` never drift.
  // m2: Check `static_cast<bool>` so explicit `'transparent'` (`rgba(0,0,0,0)`) overrides CSS color.
  if (static_cast<bool>(vp->backgroundColor)) {
    out.visual_mask |= NUC_RN_VISUAL_BACKGROUND_COLOR;
  }
  if (vp->opacity != 1.0f) {
    out.visual_mask |= NUC_RN_VISUAL_OPACITY;
  }
  // BL-a: Check `operations` in addition to `matrix` (RN 0.88 leaves `matrix` identity for operations).
  if (!vp->transform.operations.empty() || vp->transform != Transform{}) {
    out.visual_mask |= NUC_RN_VISUAL_TRANSFORM;
  }
  if (!vp->boxShadow.empty() ||
      (isColorMeaningful(vp->shadowColor) && vp->shadowOpacity > 0.0f)) {
    out.visual_mask |= NUC_RN_VISUAL_BOX_SHADOW;
  }
  // Minor-1: Mark `NUC_RN_VISUAL_FILTER` for any non-empty inline `filter` so inline `filter`
  // suppresses normal CSS `filter` and `CssViewComponentView` forwards all ops to `CssPaint.report`.
  if (!vp->filter.empty()) {
    out.visual_mask |= NUC_RN_VISUAL_FILTER;
  }
  if (vp->pointerEvents != PointerEventsMode::Auto) {
    out.visual_mask |= NUC_RN_VISUAL_POINTER_EVENTS;
  }
  // m4: `backfaceVisibility` is managed directly on `self.layer.doubleSided` (not drawn by CssPaint).
  if (vp->outlineWidth > 0.0f) {
    out.visual_mask |= NUC_RN_VISUAL_OUTLINE_WIDTH | NUC_RN_VISUAL_OUTLINE_STYLE;
  }
  if (isColorMeaningful(vp->outlineColor)) {
    out.visual_mask |= NUC_RN_VISUAL_OUTLINE_COLOR;
  }
  if (vp->outlineOffset != 0.0f) {
    out.visual_mask |= NUC_RN_VISUAL_OUTLINE_OFFSET;
  }
  if (vp->mixBlendMode != BlendMode::Normal) {
    out.visual_mask |= NUC_RN_VISUAL_MIX_BLEND_MODE;
  }
  if (vp->borderColors.all.has_value() && static_cast<bool>(*vp->borderColors.all)) {
    out.visual_mask |= NUC_RN_VISUAL_BORDER_TOP_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR |
        NUC_RN_VISUAL_BORDER_BOTTOM_COLOR | NUC_RN_VISUAL_BORDER_LEFT_COLOR;
  } else {
    if (vp->borderColors.top.has_value() && static_cast<bool>(*vp->borderColors.top)) {
      out.visual_mask |= NUC_RN_VISUAL_BORDER_TOP_COLOR;
    }
    if (vp->borderColors.right.has_value() && static_cast<bool>(*vp->borderColors.right)) {
      out.visual_mask |= NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
    }
    if (vp->borderColors.bottom.has_value() && static_cast<bool>(*vp->borderColors.bottom)) {
      out.visual_mask |= NUC_RN_VISUAL_BORDER_BOTTOM_COLOR;
    }
    if (vp->borderColors.left.has_value() && static_cast<bool>(*vp->borderColors.left)) {
      out.visual_mask |= NUC_RN_VISUAL_BORDER_LEFT_COLOR;
    }
  }
  if (vp->borderStyles.all.has_value() || vp->borderStyles.top.has_value() ||
      vp->borderStyles.right.has_value() || vp->borderStyles.bottom.has_value() ||
      vp->borderStyles.left.has_value()) {
    out.visual_mask |= NUC_RN_VISUAL_BORDER_STYLE;
  }
  if (vp->borderRadii.all.has_value()) {
    out.visual_mask |= NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS |
        NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS |
        NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS |
        NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;
  } else {
    if (vp->borderRadii.topLeft.has_value()) out.visual_mask |= NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS;
    if (vp->borderRadii.topRight.has_value()) out.visual_mask |= NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS;
    if (vp->borderRadii.bottomRight.has_value()) out.visual_mask |= NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS;
    if (vp->borderRadii.bottomLeft.has_value()) out.visual_mask |= NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;
  }

  return out;
}
#endif

#if defined(__ANDROID__) && defined(RN_SERIALIZABLE_STATE)
bool usesStockViewProps(const std::string& name) {
  return name == "View" || name == "Paragraph" || name == "SelectableParagraph" || name == "NucCssView";
}

// A metadata-only removal can still carry the CSS clone's typed value.
// Let the component's own parser reset just the missing React declarations.
Props::Shared resetMissingInlineProps(
    const ShadowNode& node, SurfaceId surfaceId, const Props::Shared& incoming,
    const NodeMeta& previous, const NodeMeta& next, const InlineStyleMasks& removed,
    bool freshReactProps) {
  folly::dynamic reset = folly::dynamic::object();
  const auto& keys = previous.inlineStyleKeys;
  for (size_t at = 0; at < keys.size();) {
    const auto end = keys.find(',', at);
    const auto key = keys.substr(at, end - at);
    at = end == std::string::npos ? keys.size() : end + 1;
    if (key.empty() || inlineKeysContains(next.inlineStyleKeys, key) ||
        (freshReactProps && incoming->rawProps.isObject() && incoming->rawProps.count(key))) {
      continue;
    }
    const auto bits = computeInlineStyleMasks(key, 0);
    if ((bits.layoutMask & removed.layoutMask) ||
        (opacityBaselineMask(bits.visualMask) & removed.visualMask) ||
        (bits.textMask & removed.textMask)) {
      reset[key] = nullptr;
    }
  }
  if (reset.empty() || !node.getContextContainer()) return incoming;
  if (freshReactProps && incoming->rawProps.isObject()) reset.update(incoming->rawProps);
  if constexpr (kDistinctViewProps) {
    if (node.getComponentName() && std::strcmp(node.getComponentName(), "View") == 0) {
      return parseStockViewProps(node, incoming, RawProps(std::move(reset)));
    }
  }
  PropsParserContext context{surfaceId, *node.getContextContainer()};
  return node.getComponentDescriptor().cloneProps(context, incoming, RawProps(std::move(reset)));
}
#endif

void diffWalk(
    NucRnRegistry& reg,
    SurfaceState& surface,
    const std::shared_ptr<const ShadowNode>& oldNode,
    const std::shared_ptr<const ShadowNode>& newNode,
    Tag parentTag,
    DiffContext& ctx) {
  if (!newNode) {
    return;
  }
  const char* compName = newNode->getComponentName();
  if (compName != nullptr && std::strcmp(compName, "RawText") == 0) {
    return;
  }

  // B5 critical O(1) subtree skip on ShadowNode* pointer equality.
  if (!ctx.disableSkip && oldNode != nullptr && oldNode.get() == newNode.get()) {
    ctx.skippedSubtrees++;
    return;
  }

  ctx.visitedNodes++;
  const Tag tag = newNode->getTag();
  ctx.seenTags.insert(tag);

  const uint32_t kind =
      (ctx.targetTable != nullptr) ? NucRnTargetRegistry::classify(*ctx.targetTable, compName)
                                   : classifyComponent(compName);
  const auto committedIt = surface.committedNodes.find(tag);
  const bool isNew = (committedIt == surface.committedNodes.end());

  // Resolve B1 metadata bound to this exact ShadowNode* revision (or its Props::Shared when Fabric
  // re-cloned the ShadowNode during a concurrent State rebase — e.g. `:active` `commitSurface()` —
  // or `cloneNodeWithNewChildren`, both of which preserve `newNode->getProps()`).
  // Wave 1a seam #1: if setNodeMeta was not called (e.g. inline style value changed with same keys),
  // inherit the committed NodeMeta (preserving className + inlineStyleMasks!).
  const Props::Shared& incomingProps = newNode->getProps();
  SharedNodeMeta effectiveMeta = emptyNodeMeta();
  bool hasPendingMeta = false;
  if (const SharedNodeMeta* pendingMeta = surface.pendingMeta.lookup(
          tag, newNode.get(), incomingProps, ctx.pending->consumedPendingMeta)) {
    if (*pendingMeta) {
      effectiveMeta = *pendingMeta;
    }
    hasPendingMeta = true;
  }
  if (!hasPendingMeta) {
    if (!isNew) {
      if (committedIt->second.meta) {
        effectiveMeta = committedIt->second.meta;
      }
    } else {
      auto latestIt = surface.latestJsMetaByTag.find(tag);
      if (latestIt != surface.latestJsMetaByTag.end() &&
          (!latestIt->second.hasShadowNode || !latestIt->second.nodeWeak.expired()) &&
          latestIt->second.meta) {
        effectiveMeta = latestIt->second.meta;
      }
    }
  }

  const bool prevPropsMatch =
      (!isNew && committedIt->second.lastAppliedProps.lock() == incomingProps);

  if (isNew) {
    ctx.newNodeTags.insert(tag);
    if (hasPendingMeta &&
        (effectiveMeta->inlineFlags &
         (kInlineFlagPristinePure | kInlineFlagPristineDefaultText)) != 0) {
      ctx.exactPristineNewTags.insert(tag);
    }
  }

  const bool needsUpsert =
      isNew ||
      committedIt->second.parent != parentTag ||
      committedIt->second.componentKind != kind ||
      committedIt->second.syncedMetaVersion != effectiveMeta->version;

  // Detect React overwriting props on an existing node (including same-keys inline style value updates).
  const bool reactUpdatedProps = (!isNew && !prevPropsMatch);
#ifdef __ANDROID__
  const bool freshReactProps = hasFreshReactProps(reactUpdatedProps, oldNode, incomingProps);
  if (freshReactProps) ctx.freshReactTags.insert(tag);
  // A competing root can win without a CSS patch or a reapply. Only inspect
  // changed React inputs of families with a pending first style.
  if ((isNew || freshReactProps) && surface.mountPairs &&
      surface.mountPairs->index.active() && surface.mountPairs->index.hasStyle(*newNode)) {
    ctx.pendingMountInputs.push_back(newNode);
  }
#endif
  const NodeMeta& committedMeta =
      (!isNew && committedIt->second.meta) ? *committedIt->second.meta : *emptyNodeMeta();
  bool inlineMaskChanged =
      (!isNew && hasPendingMeta &&
       (committedMeta.inlineMasks.layoutMask != effectiveMeta->inlineMasks.layoutMask ||
        committedMeta.inlineMasks.visualMask != effectiveMeta->inlineMasks.visualMask ||
        committedMeta.inlineMasks.textMask != effectiveMeta->inlineMasks.textMask));

#if defined(__ANDROID__) && defined(RN_SERIALIZABLE_STATE)
  // Removing a longhand under a shorthand (or vice versa) can leave
  // every cascade bit unchanged even on a metadata-only edit.
  if (!inlineMaskChanged && !isNew && hasPendingMeta) {
    bool overlap = (committedMeta.inlineMasks.layoutMask & kGapAxesMask) == kGapAxesMask &&
        usesStockViewProps(committedIt->second.componentName);
#ifndef NUC_RN_FULL
    overlap |= ((committedMeta.inlineMasks.layoutMask & kBorderWidthSidesMask) == kBorderWidthSidesMask ||
                (committedMeta.inlineMasks.visualMask & kBorderColorSidesMask) == kBorderColorSidesMask) &&
        compName == ViewComponentName && newNode->getComponentHandle() == ViewShadowNode::Handle();
#endif
    inlineMaskChanged = overlap && committedMeta.inlineStyleKeys != effectiveMeta->inlineStyleKeys &&
        !ReactNativeFeatureFlags::enableAccumulatedUpdatesInRawPropsAndroid();
  }
#endif

  if (reactUpdatedProps || inlineMaskChanged) {
    ctx.reapplyTags.insert(tag);
  }
#ifdef NUC_RN_FULL
  // Lazy `CssViewState`: Fabric's `ShadowTree::progressState` is a no-op when React reuses a
  // pre-materialization `CssViewShadowNode` (`state_ == nullptr`) after a main-thread state commit
  // (e.g. `:active`/`:hover`/`:focus`) materialized `mostRecentState`. Mark it for state
  // reconciliation so `applyClones` re-attaches or progresses `mostRecentState` cleanly.
  if (!isNew && kind == NUC_RN_KIND_CSS_VIEW && newNode->getState() == nullptr &&
      ((oldNode != nullptr && oldNode->getState() != nullptr) ||
       newNode->getFamily().getMostRecentState() != nullptr)) {
    ctx.reapplyTags.insert(tag);
  }
#endif

  if (needsUpsert || reactUpdatedProps || inlineMaskChanged ||
      (!isNew && committedIt->second.shadowNativeId != incomingProps->nativeId)) {
    auto& staged = ensureStagedNode(surface, *ctx.pending, tag);
#if defined(__ANDROID__) && defined(RN_SERIALIZABLE_STATE)
    if (kind == NUC_RN_KIND_SVG && ctx.targetTable &&
        isBuiltinAndroidSvg(NucRnTargetRegistry::findRule(*ctx.targetTable, compName))) {
      const auto& raw = incomingProps->rawProps;
      const bool removed = inlineMaskChanged &&
          (committedMeta.inlineMasks.textMask & ~effectiveMeta->inlineMasks.textMask &
           NUC_RN_TEXT_COLOR);
      // Raw props on an unmounted clone can still include the previous CSS.
      const auto react = surface.mountPairs && (isNew || freshReactProps)
          ? surface.mountPairs->index.reactFor(*newNode) : nullptr;
      if (react) {
        stageSvgColor(ctx.pending->stagedSvgColors, tag, react.get(), removed);
      } else {
        stageSvgColor(ctx.pending->stagedSvgColors, tag,
                      (isNew || freshReactProps) && raw.isObject() ? &raw : nullptr, removed);
      }
    }
#endif
    if (isNew) {
      staged.firstSeenCommit = ctx.commitIndex;
#ifdef __ANDROID__
      // Select once, before even a speculative JNI issue can be staged.
      // A missing or rejected source must never trigger a second route.
      const bool formsView = newNode->getTraits().check(ShadowNodeTraits::Trait::FormsView) &&
          !(compName && kind == NUC_RN_KIND_IMAGE && ReactNativeFeatureFlags::disableImageViewPreallocationAndroid() &&
            std::strcmp(compName, "Image") == 0);
      const bool waiting = surface.waitingPrealloc.contains(tag);
      const auto route = surface.mountPairs
          ? surface.mountPairs->index.routeFor(*newNode, formsView, waiting)
          : mount::route(false, false, formsView, false, waiting);
      staged.mountPair = route.pair;
      staged.canStartPrealloc = route.canStartPrealloc;
#endif
      staged.baselineProps = incomingProps;
      if (const auto* vp = dynamic_cast<const ViewProps*>(incomingProps.get())) {
        staged.baselineCollapsable = vp->collapsable;
      }
      staged.componentName = (compName != nullptr) ? compName : "";
    } else if (reactUpdatedProps || inlineMaskChanged) {
      if (reactUpdatedProps) {
        auto& css = staged.applied;
        if ((css.everLayoutMask & ~css.appliedLayoutMask) ||
            (css.everVisualMask & ~css.appliedVisualMask) ||
            (css.everTextMask & ~css.appliedTextMask)) {
          const auto* rule = ctx.targetTable
              ? NucRnTargetRegistry::findRule(*ctx.targetTable, compName) : nullptr;
          auto stale = staleCloneMasks(
              css, committedMeta.inlineMasks, effectiveMeta->inlineMasks, kind,
              effectiveMeta->version != 0, rule && !rule->isCustom);
          // A mapped native prop can change independently of React's style keys.
          if (rule) {
            for (const auto& mapping : rule->mappings) {
              for (auto channel : {mapping.channel, mapping.fallbackChannel}) {
                uint64_t visual, text;
                channelMasks(channel, visual, text);
                stale.visualMask &= ~visual;
                stale.textMask &= ~text;
              }
            }
          }
          if ((stale.layoutMask || stale.visualMask || stale.textMask) && staged.baselineProps) {
            excludeCleanCloneFields(stale, *incomingProps, *staged.baselineProps);
          }
          // Treat stale fields as applied so the baseline survives and reapply resets them.
          css.appliedLayoutMask |= stale.layoutMask;
          css.appliedVisualMask |= stale.visualMask;
          css.appliedTextMask |= stale.textMask;
        }
      }
      uint64_t layout = staged.applied.appliedLayoutMask;
      uint64_t visual = staged.applied.appliedVisualMask;
      uint64_t text = staged.applied.appliedTextMask;
      auto baselineInput = incomingProps;
      bool hasReactDelta = false;
      uint64_t retainedLayout = 0;
      uint64_t retainedColors = 0;
#if defined(__ANDROID__) && defined(RN_SERIALIZABLE_STATE)
#ifndef NUC_RN_FULL
      const auto commonInline = committedMeta.inlineMasks.visualMask &
          effectiveMeta->inlineMasks.visualMask;
      if (ctx.rtlRoot && ctx.swapRtlBorders &&
          (commonInline & (NUC_RN_VISUAL_BORDER_LEFT_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR)) &&
          newNode->getComponentName() == ViewComponentName &&
          newNode->getComponentHandle() == ViewShadowNode::Handle()) {
        const auto& raw = incomingProps->rawProps;
        retainedColors = retainedAndroidBorderColors(
            commonInline, committedMeta.inlineStyleKeys, effectiveMeta->inlineStyleKeys,
            [&](const char* key) { return freshReactProps && raw.isObject() && raw.count(key); });
      }
#endif
      if (kind == NUC_RN_KIND_TEXT_INPUT && (layout & AndroidInputPadding::sides)) {
        hasReactDelta = freshReactProps && !ReactNativeFeatureFlags::enableAccumulatedUpdatesInRawPropsAndroid();
      }
      if ((layout || visual || text || retainedColors) && usesStockViewProps(staged.componentName)) {
        const auto& old = committedMeta.inlineMasks;
        const auto& next = effectiveMeta->inlineMasks;
        const bool tracked = hasPendingMeta && committedMeta.version && effectiveMeta->version;
        const bool deltaMode = !ReactNativeFeatureFlags::enableAccumulatedUpdatesInRawPropsAndroid();
        hasReactDelta = freshReactProps && deltaMode;
        InlineStyleMasks written{};
        if (hasReactDelta && incomingProps->rawProps.isObject()) {
          written = freshInlineMasks(
              next, incomingProps->rawProps.items(),
              [](const auto& key) { return computeInlineStyleMasks(key, 0); },
              [&](const auto& key) { return inlineKeysContains(effectiveMeta->inlineStyleKeys, key); });
        }
#ifndef NUC_RN_FULL
        // A projected pair occupies both React keys even for one CSS edge.
        // Protect the opposite inline baseline until React writes or removes
        // it, without changing which declarations the cascade actually owns.
        if (staged.mirroredBorderPairs & AndroidBorderRoute::widths) {
          layout |= NUC_RN_LAYOUT_BORDER_LEFT_WIDTH | NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH;
        }
        if (staged.mirroredBorderPairs & AndroidBorderRoute::colors) {
          visual |= NUC_RN_VISUAL_BORDER_LEFT_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
        }
#endif
        const auto appliedLayout = layout;
        const auto appliedVisual = visual;
        AndroidShorthandBaseline gaps, widths, colors;
        const auto& raw = incomingProps->rawProps;
        const auto wrote = [&](const char* key) {
          return hasReactDelta && raw.isObject() && raw.count(key);
        };
        if (deltaMode && (layout & kGapAxesMask)) {
          gaps = androidGapBaseline(layout, committedMeta.inlineStyleKeys,
                                    effectiveMeta->inlineStyleKeys, wrote);
        }
#ifndef NUC_RN_FULL
        if (deltaMode && ((layout & kBorderWidthSidesMask) || (visual & kBorderColorSidesMask)) &&
            compName == ViewComponentName && newNode->getComponentHandle() == ViewShadowNode::Handle()) {
          widths = androidBorderBaseline(layout, true, committedMeta.inlineStyleKeys,
                                         effectiveMeta->inlineStyleKeys, wrote);
          colors = androidBorderBaseline(visual, false, committedMeta.inlineStyleKeys,
                                         effectiveMeta->inlineStyleKeys, wrote);
          retainedColors |= colors.retain;
        }
#endif
        retainedLayout = widths.retain | gaps.retain;
        layout = baselineCarryMask(layout, old.layoutMask, next.layoutMask, tracked, written.layoutMask);
        visual = baselineCarryMask(
            visual, opacityBaselineMask(old.visualMask), opacityBaselineMask(next.visualMask),
            tracked, opacityBaselineMask(written.visualMask));
        text = baselineCarryMask(text, old.textMask, next.textMask, tracked, written.textMask);
        layout &= ~(widths.reset | gaps.reset);
        visual &= ~colors.reset;
        if (tracked && inlineMaskChanged) {
          const InlineStyleMasks removed{
              (appliedLayout & old.layoutMask & ~next.layoutMask) | widths.reset | gaps.reset,
              (appliedVisual & opacityBaselineMask(old.visualMask) &
                  ~opacityBaselineMask(next.visualMask)) | colors.reset,
              staged.applied.appliedTextMask & old.textMask & ~next.textMask};
          if (removed.layoutMask || removed.visualMask || removed.textMask) {
            baselineInput = resetMissingInlineProps(
                *newNode, ctx.surfaceId, incomingProps, committedMeta, *effectiveMeta, removed,
                freshReactProps);
          }
        }
      }
#endif
      if (!hasReactDelta && (layout & kGapAxesMask) && hasPendingMeta &&
          committedMeta.inlineStyleKeys != effectiveMeta->inlineStyleKeys) {
        // A changed axis declaration is a React write even when the typed
        // value equals the previous CSS clone (e.g. rowGap: 0 on iOS).
        layout &= ~(inlineGapAxes(committedMeta.inlineStyleKeys) ^
                    inlineGapAxes(effectiveMeta->inlineStyleKeys));
      }
      if (reactUpdatedProps || baselineInput != incomingProps) {
        auto refreshed = baselineInput ? refreshBaselineProps(
            *newNode,
            ctx.surfaceId,
            staged.baselineProps,
            staged.lastAppliedProps.lock(),
            baselineInput,
            layout | retainedLayout,
            visual | retainedColors,
            text,
            // Exact longhand carry is unconditional. A shorthand update
            // writes only the aggregate, even when it covers these bits.
            effectiveMeta->inlineMasks.layoutMask & ~retainedLayout,
            effectiveMeta->inlineMasks.visualMask & ~retainedColors,
            effectiveMeta->inlineMasks.textMask,
            /*hasTrackedInlineMasks=*/effectiveMeta->version != 0,
            hasReactDelta || baselineInput != incomingProps) : nullptr;
        if (refreshed) {
          staged.baselineProps = std::move(refreshed);
        } else {
          // Do not apply against the previous baseline after a failed reset or refresh.
          ctx.rejectedViewBaselines.insert(tag);
        }
      }
      if (const auto* vp = dynamic_cast<const ViewProps*>(incomingProps.get());
          reactUpdatedProps && vp && (!kDistinctViewProps || !ctx.rejectedViewBaselines.contains(tag))) {
        if (!staged.applied.forcedNonCollapsable) {
          staged.baselineCollapsable = vp->collapsable;
        } else if (vp->collapsable) {
          // React explicitly restored/set collapsable=true despite our prior forced false.
          staged.baselineCollapsable = true;
        }
#ifdef RN_SERIALIZABLE_STATE
        else if (vp->rawProps.isObject()) {
          auto cIt = vp->rawProps.find("collapsable");
          if (cIt != vp->rawProps.items().end() && cIt->second.isBool()) {
            staged.baselineCollapsable = cIt->second.getBool();
          }
        }
#endif
      }
    }
    staged.parent = parentTag;
    staged.componentKind = kind;
    if (staged.componentName.empty() && compName != nullptr) {
      staged.componentName = compName;
    }
    staged.shadowNativeId = incomingProps->nativeId;
    staged.meta = effectiveMeta;

#ifdef NUC_RN_FULL
    bool inlineLayoutChanged = false;
    bool nextHasInlineLayout = false;
    NucRnInlineLayout nextInlineLayout{};
    const bool skipExtraction = canSkipInlineLayoutExtraction(
        isNew,
        hasPendingMeta,
        (effectiveMeta->inlineFlags & kInlineFlagPristinePure) != 0,
        effectiveMeta->inlineMasks.layoutMask,
        effectiveMeta->inlineMasks.visualMask,
        staged.hasInlineLayout);
    if (isFullEngineEnabled() && !skipExtraction) {
      bool parentIsCssView = false;
      if (parentTag > 0) {
        const auto* pSt = findNodeState(surface, *ctx.pending, parentTag);
        parentIsCssView = (pSt != nullptr && pSt->componentKind == NUC_RN_KIND_CSS_VIEW);
      }
      if (kind == NUC_RN_KIND_CSS_VIEW || parentIsCssView || staged.hasInlineLayout) {
        const auto* baseVp = dynamic_cast<const ViewProps*>(staged.baselineProps.get());
        nextInlineLayout = extractInlineLayoutFromViewProps(baseVp, effectiveMeta->inlineMasks);
        nextHasInlineLayout =
            (nextInlineLayout.layout_mask != 0u || nextInlineLayout.visual_mask != 0u);
        inlineLayoutChanged =
            (staged.hasInlineLayout != nextHasInlineLayout) ||
            (nextHasInlineLayout && !inlineLayoutEquals(staged.inlineLayout, nextInlineLayout));
      }
    }
#endif

    if (needsUpsert) {
      ctx.pending->undoOps.push_back(
          isNew ? EngineUndoOp::removeInserted(tag)
                : EngineUndoOp::restoreUpserted(tag, committedIt->second));
      ctx.pending->upsertedTags.push_back(tag);

#ifdef NUC_RN_FULL
      if (inlineLayoutChanged) {
        staged.hasInlineLayout = nextHasInlineLayout;
        staged.inlineLayout = nextInlineLayout;
      }
#endif
      staged.syncedMetaVersion = effectiveMeta->version;
      reg.upsertNodeInEngineLocked(ctx.surfaceId, tag, staged, /*freshInsert=*/isNew);
      ctx.treeOrMetaChanged = true;

      // Sync JSX-managed state bits (:disabled, :checked, :invalid) while preserving
      // concurrent native interactive bits (:active, :focus, :hover).
      uint32_t wantJsxBits = 0;
      if ((effectiveMeta->inlineFlags & kInlineFlagDisabled) != 0) {
        wantJsxBits |= NUC_RN_STATE_DISABLED;
      }
      if ((effectiveMeta->inlineFlags & kInlineFlagChecked) != 0) {
        wantJsxBits |= NUC_RN_STATE_CHECKED;
      }
      if ((effectiveMeta->inlineFlags & kInlineFlagInvalid) != 0) {
        wantJsxBits |= NUC_RN_STATE_INVALID;
      }
      uint32_t curBits = 0;
      auto stIt = surface.stateBits.find(tag);
      if (stIt != surface.stateBits.end()) {
        curBits = stIt->second;
      }
      const uint32_t curJsxBits = curBits & kJsxManagedStateMask;
      if (wantJsxBits != curJsxBits) {
        ctx.pending->undoOps.push_back(EngineUndoOp::restoreStateBits(tag, curJsxBits));

        const uint32_t nextBits = (curBits & ~kJsxManagedStateMask) | wantJsxBits;
        ctx.pending->jsxStateChanges[tag] = wantJsxBits;
        reg.setNodeStateLocked(ctx.surfaceId, tag, nextBits, /*bumpEngineEpoch=*/false);
      }
    }
#ifdef NUC_RN_FULL
    else if (inlineLayoutChanged && isFullEngineEnabled()) {
      if (!isNew && committedIt != surface.committedNodes.end()) {
        ctx.pending->undoOps.push_back(
            EngineUndoOp::restoreInlineLayout(tag, committedIt->second));
      }
      staged.hasInlineLayout = nextHasInlineLayout;
      staged.inlineLayout = nextInlineLayout;
      ctx.pending->inlineLayoutChangedTags.push_back(tag);
      nuc_rn_set_inline_layout(
          reg.engineLocked(),
          ctx.surfaceId,
          tag,
          nextHasInlineLayout ? &nextInlineLayout : nullptr);
      ctx.treeOrMetaChanged = true;
    }
#endif
  }

#ifdef __ANDROID__
  // An unchanged input can inherit a new inline direction even if Fabric
  // reuses its entire subtree and the CSS cascade emits no new padding.
  if (!isNew && reactUpdatedProps && !newNode->getChildren().empty() &&
      ((committedMeta.inlineMasks.layoutMask | effectiveMeta->inlineMasks.layoutMask) &
       NUC_RN_LAYOUT_DIRECTION)) {
    const auto* before = dynamic_cast<const ViewProps*>(committedIt->second.baselineProps.get());
    const auto* after = dynamic_cast<const ViewProps*>(incomingProps.get());
    if (before && after && before->yogaStyle.direction() != after->yogaStyle.direction()) {
      ctx.directionRoots.insert(tag);
    }
  }
#endif

  // Diff children against oldNode.
  auto isRawText = [](const std::shared_ptr<const ShadowNode>& n) -> bool {
    const char* name = n ? n->getComponentName() : nullptr;
    return name != nullptr && std::strcmp(name, "RawText") == 0;
  };

  const auto& newChildren = newNode->getChildren();
  std::vector<Tag> newChildTags;
  newChildTags.reserve(newChildren.size());

  auto diffUnordered = [&](const std::vector<std::shared_ptr<const ShadowNode>>& oldChildren) {
    newChildTags.clear();
    std::unordered_map<Tag, std::shared_ptr<const ShadowNode>> oldByTag;
    oldByTag.reserve(oldChildren.size());
    for (const auto& oc : oldChildren) {
      if (!isRawText(oc)) {
        oldByTag.emplace(oc->getTag(), oc);
      }
    }
    for (const auto& nc : newChildren) {
      if (isRawText(nc)) {
        continue;
      }
      const Tag ct = nc->getTag();
      newChildTags.push_back(ct);
      auto oit = oldByTag.find(ct);
      if (oit != oldByTag.end()) {
        auto oc = oit->second;
        oldByTag.erase(oit);
        diffWalk(reg, surface, oc, nc, tag, ctx);
      } else {
        diffWalk(reg, surface, nullptr, nc, tag, ctx);
      }
    }
    for (const auto& [oldTag, oc] : oldByTag) {
      ctx.removedRoots.push_back(oc);
    }
  };

  if (oldNode != nullptr) {
    const auto& oldChildren = oldNode->getChildren();
    bool allSameTagOrder = (oldChildren.size() == newChildren.size());
    if (allSameTagOrder) {
      // Pre-pass checks matching RawText & tag order before recursing so reordered children
      // are never double-walked and elements replaced by RawText are cleanly removed.
      for (size_t i = 0; i < newChildren.size(); ++i) {
        const auto& oc = oldChildren[i];
        const auto& nc = newChildren[i];
        if (oc.get() == nc.get()) {
          continue;
        }
        const bool oldRaw = isRawText(oc);
        const bool newRaw = isRawText(nc);
        if (oldRaw != newRaw) {
          allSameTagOrder = false;
          break;
        }
        if (!newRaw && oc->getTag() != nc->getTag()) {
          allSameTagOrder = false;
          break;
        }
      }
    }
    if (allSameTagOrder) {
      for (size_t i = 0; i < newChildren.size(); ++i) {
        const auto& nc = newChildren[i];
        if (isRawText(nc)) {
          continue;
        }
        newChildTags.push_back(nc->getTag());
        const auto& oc = oldChildren[i];
        if (!ctx.disableSkip && oc.get() == nc.get()) {
          ctx.skippedSubtrees++;
          continue;
        }
        diffWalk(reg, surface, oc, nc, tag, ctx);
      }
    } else {
      diffUnordered(oldChildren);
    }
  } else {
    for (const auto& nc : newChildren) {
      if (isRawText(nc)) {
        continue;
      }
      newChildTags.push_back(nc->getTag());
      diffWalk(reg, surface, nullptr, nc, tag, ctx);
    }
  }

  const auto* curState = findNodeState(surface, *ctx.pending, tag);
  const auto& curChildren =
      (curState != nullptr && curState->children) ? *curState->children : *emptyChildrenList();
  const bool childrenChanged = (isNew || curState == nullptr || curChildren != newChildTags);
  if (childrenChanged) {
    if (!isNew && committedIt != surface.committedNodes.end()) {
      ctx.pending->undoOps.push_back(
          EngineUndoOp::restoreChildren(tag, committedIt->second.children));
    }
    auto& staged = ensureStagedNode(surface, *ctx.pending, tag);
    staged.children = newChildTags.empty()
        ? emptyChildrenList()
        : std::make_shared<const std::vector<Tag>>(std::move(newChildTags));
    ctx.pending->childrenChangedTags.push_back(tag);
    // A node inserted by this commit starts without children in the engine (competing commits that
    // inserted it were rolled back before this one started), so an empty list changes nothing.
    if (!isNew || !staged.children->empty()) {
      nuc_rn_set_children(
          reg.engineLocked(),
          ctx.surfaceId,
          tag,
          staged.children->empty() ? nullptr : staged.children->data(),
          staged.children->size());
    }
    ctx.treeOrMetaChanged = true;
  }

#ifdef NUC_RN_FULL
  if (isFullEngineEnabled()) {
    // Defer island-root resolution until after `nuc_rn_commit` so newly mounted `YogaPassthrough`
    // views are skipped without pre-commit FFI lookups or spurious island-root dirty marks.
    if (kind == NUC_RN_KIND_CSS_VIEW) {
      if (isNew || needsUpsert || childrenChanged || reactUpdatedProps) {
        ctx.dirtyCssViewCandidates.push_back(tag);
      }
    } else if (!isNew && oldNode != nullptr && parentTag > 0 &&
               foreignLeafContentChanged(*oldNode, *newNode)) {
      const auto* parentSt = findNodeState(surface, *ctx.pending, parentTag);
      if (parentSt != nullptr && parentSt->componentKind == NUC_RN_KIND_CSS_VIEW) {
        ctx.dirtyForeignLeafCandidates.emplace_back(tag, parentTag);
      }
    }

    // Track direct children of `<CssView>` carrying inline flex-item props (e.g. `<ScrollView>`
    // with `flexGrow: 1, flexShrink: 1` or `style={{ flex: 1 }}`) so they enter `reapplyTags`
    // before `dirtyPathTags` is built when their parent resolves to `YogaBlock`.
    const bool reparented = (!isNew && committedIt->second.parent != parentTag);
    if (reparented &&
        (committedIt->second.applied.appliedLayoutMask & kYogaBlockChildFlexItemMask) != 0) {
      ctx.reapplyTags.insert(tag);
    }
    if (parentTag > 0 && kind != NUC_RN_KIND_TEXT_SPAN &&
        (isNew || reactUpdatedProps || reparented) &&
        hasNonDefaultFlexItemYogaStyle(incomingProps)) {
      const auto* parentSt = findNodeState(surface, *ctx.pending, parentTag);
      if (parentSt != nullptr && parentSt->componentKind == NUC_RN_KIND_CSS_VIEW) {
        ctx.flexItemChildCandidates.emplace_back(tag, parentTag);
      }
    }
  }
#endif
}

void removeSubtreeStaged(
    NucRnRegistry& reg,
    SurfaceState& surface,
    SurfaceId surfaceId,
    const std::shared_ptr<const ShadowNode>& node,
    const FlatTagSet& seenTags,
    PendingCommitState& pending,
    bool& treeChanged) {
  if (!node) {
    return;
  }
  const char* compName = node->getComponentName();
  if (compName != nullptr && std::strcmp(compName, "RawText") == 0) {
    return;
  }
  const Tag tag = node->getTag();
  if (seenTags.contains(tag)) {
    return;
  }
  // Iterate children in reverse so Rust detach_from_parent pops from the back in O(1).
  const auto& kids = node->getChildren();
  for (auto it = kids.rbegin(); it != kids.rend(); ++it) {
    removeSubtreeStaged(reg, surface, surfaceId, *it, seenTags, pending, treeChanged);
  }
  if (!pending.removedTags.insert(tag).second) {
    return;
  }
  auto cIt = surface.committedNodes.find(tag);
  if (cIt != surface.committedNodes.end()) {
    auto stIt = surface.stateBits.find(tag);
    const uint32_t prevBits = (stIt != surface.stateBits.end()) ? stIt->second : 0u;
    pending.undoOps.push_back(
        EngineUndoOp::restoreRemoved(tag, cIt->second, cIt->second.children, prevBits));
  }
  nuc_rn_remove_node(reg.engineLocked(), surfaceId, tag);
  treeChanged = true;
}

struct PatchCollector {
  FlatTagMap<OwnedStylePatch>& patches;
  DiffContext& diff;
};

void collectPatchCallback(const NucRnStylePatch* patch, void* ctx) {
  if (patch == nullptr || ctx == nullptr) {
    return;
  }
  auto& collector = *static_cast<PatchCollector*>(ctx);
  collector.patches.insert_or_assign(patch->tag, OwnedStylePatch(*patch));
#ifdef __ANDROID__
  if (((patch->changed_layout_mask | patch->reset_layout_mask) & NUC_RN_LAYOUT_DIRECTION) &&
      !collector.diff.newNodeTags.contains(patch->tag)) {
    collector.diff.directionRoots.insert(patch->tag);
  }
#endif
}

#ifdef __ANDROID__
// Inline "inherit" can mask a child's unchanged CSS direction. No patch
// will be emitted for that child even though its physical padding moved.
// Visit each affected branch once, stopping at independent directions.
void revisitInheritedInputs(const SurfaceState& surface, DiffContext& diff) {
  const auto visit = [&](auto&& self, const CommittedNodeState& parent) -> void {
    for (Tag tag : *parent.children) {
      if (diff.directionRoots.contains(tag) || diff.newNodeTags.contains(tag)) continue;
      const auto* child = findNodeState(surface, *diff.pending, tag);
      if (!child || (child->applied.appliedLayoutMask & NUC_RN_LAYOUT_DIRECTION)) continue;
      const auto inlineMask = child->meta->inlineMasks.layoutMask;
      if (inlineMask & NUC_RN_LAYOUT_DIRECTION) {
        const auto* view = dynamic_cast<const ViewProps*>(child->baselineProps.get());
        if (view && view->yogaStyle.direction() != facebook::yoga::Direction::Inherit) continue;
      }
      if (child->componentKind == NUC_RN_KIND_TEXT_INPUT &&
          AndroidInputPadding::needsDirectionUpdate(child->applied.everLayoutMask, inlineMask)) {
        diff.reapplyTags.insert(tag);
      }
      self(self, *child);
    }
  };
  for (Tag tag : diff.directionRoots) {
    if (const auto* root = findNodeState(surface, *diff.pending, tag)) visit(visit, *root);
  }
}

struct PreallocDedupKey {
  uint32_t componentKind{0};
  uint64_t styleHash{0};
  uint64_t preallocLayout{0};
  uint64_t preallocVisual{0};
  uint64_t preallocText{0};
  const void* rulePtr{nullptr};
  const void* baselinePtr{nullptr};

  bool operator==(const PreallocDedupKey& o) const noexcept = default;
};

struct PreallocDedupKeyHash {
  size_t operator()(const PreallocDedupKey& k) const noexcept {
    uint64_t h = k.styleHash ^ (static_cast<uint64_t>(k.componentKind) * 0x9e3779b97f4a7c15ULL);
    h ^= k.preallocLayout * 0xbf58476d1ce4e5b9ULL;
    h ^= k.preallocVisual * 0x94d049bb133111ebULL;
    h ^= k.preallocText * 0x2545f4914f6cdd1dULL;
    h ^= reinterpret_cast<uintptr_t>(k.rulePtr) ^ (reinterpret_cast<uintptr_t>(k.baselinePtr) << 1);
    h ^= (h >> 30);
    return static_cast<size_t>(h);
  }
};
#endif

#ifdef NUC_RN_FULL
struct ByteBufferDedupCache {
  std::unordered_map<uint64_t, std::vector<SharedByteBuffer>> buckets;

  SharedByteBuffer intern(const uint8_t* ptr, size_t len) {
    if (ptr == nullptr || len == 0) {
      return SharedByteBuffer{};
    }
    uint64_t h = 14695981039346656037ULL;
    for (size_t i = 0; i < len; ++i) {
      h ^= ptr[i];
      h *= 1099511628211ULL;
    }
    h ^= static_cast<uint64_t>(len);
    auto& bucket = buckets[h];
    for (const auto& existing : bucket) {
      if (existing && existing->size() == len &&
          std::memcmp(existing->data(), ptr, len) == 0) {
        return existing;
      }
    }
    auto buf = std::make_shared<const std::vector<uint8_t>>(ptr, ptr + len);
    bucket.push_back(buf);
    return buf;
  }
};
#endif

#ifdef __ANDROID__
struct FirstPreallocStyle {
  // Borrowed from newRootShadowNode only until willCommit returns.
  const ShadowNodeFamily* family;
  PendingPreallocPatch patch;
};

// A clone can carry only CSS changes while a separate React update carries
// the new inline value. Never copy unrelated keys such as event handlers.
void restoreAndroidPreallocKeys(
    const PendingPreallocPatch& previous,
    PendingPreallocPatch& next,
    const Props::Shared& updated,
    const Props::Shared& incoming,
    const Props::Shared& baseline) {
#ifdef RN_SERIALIZABLE_STATE
  auto raw = [](const Props::Shared& props) -> const folly::dynamic* {
    return props && props->rawProps.isObject() ? &props->rawProps : nullptr;
  };
  restorePreallocKeys(
      previous, next, raw(updated), raw(incoming), raw(baseline),
      folly::dynamic(folly::dynamic::object()), [&](auto visit) {
        for (const auto& key : previous.props->keys()) visit(key.getString());
      });
#endif
}
#endif

struct CloneStats {
  uint32_t propsCloned{0};
  uint32_t fastPathCloned{0};
  bool needsPreallocPatch{false};
  FastPathCommitCache fastPathCache;
  const FlatTagSet& rejectedViewBaselines;
  explicit CloneStats(const FlatTagSet& rejected) : rejectedViewBaselines(rejected) {}
#ifdef NUC_RN_FULL
  ByteBufferDedupCache byteBufferCache;
#endif
#ifdef __ANDROID__
  bool rtlRoot{false};
#ifndef NUC_RN_FULL
  bool swapRtlBorders{false};
#endif
  std::vector<MountOutput> mountOutputs;
  std::unordered_map<PreallocDedupKey, SharedDynamic, PreallocDedupKeyHash> preallocPropsCache;
  std::vector<FirstPreallocStyle> firstStyles;
  std::vector<const ShadowNodeFamily*> firstStyleBranches;
#endif
};

#ifdef __ANDROID__
// Clones are built bottom up. An ancestor's old props may still describe
// the previous direction, so read its current patch before falling back to
// the typed React baseline. Only walk past nodes that inherit direction.
bool resolveInputRtl(
    NucRnRegistry& reg,
    SurfaceState& surface,
    PendingCommitState& pending,
    SurfaceId surfaceId,
    const FlatTagMap<OwnedStylePatch>& changedPatches,
    const FlatTagSet& reapplyTags,
    const CommittedNodeState& input,
    const NucRnStylePatch& inputPatch,
    uint64_t inputImportantLayout,
    bool rtlRoot) {
  const auto* state = &input;
  const auto* patch = &inputPatch;
  uint64_t importantLayout = inputImportantLayout;
  NucRnStylePatch resolved{};
  while (state && state->parent > 0) {
    const auto* view = dynamic_cast<const ViewProps*>(state->baselineProps.get());
    const auto yoga = view ? view->yogaStyle.direction() : facebook::yoga::Direction::Inherit;
    const auto inlineLayout = state->meta ? state->meta->inlineMasks.layoutMask : 0;
    if (auto rtl = AndroidInputPadding::specifiedRtl(yoga, patch, inlineLayout, importantLayout)) {
      return *rtl;
    }
    const Tag parent = state->parent;
    state = findNodeState(surface, pending, parent);
    if (!state || state->parent <= 0) break;
    patch = nullptr;
    if (auto it = changedPatches.find(parent); it != changedPatches.end()) {
      patch = &it->second.patch;
    } else if (((state->applied.appliedLayoutMask & NUC_RN_LAYOUT_DIRECTION) ||
                reapplyTags.contains(parent)) &&
               nuc_rn_get_resolved(reg.engineLocked(), surfaceId, parent, &resolved) == 1) {
      patch = &resolved;
    }
    importantLayout = 0;
    if (patch && (patch->flags & NUC_RN_PATCH_FLAG_HAS_IMPORTANT) &&
        (patch->present_layout_mask & NUC_RN_LAYOUT_DIRECTION) && state->meta &&
        (state->meta->inlineMasks.layoutMask & NUC_RN_LAYOUT_DIRECTION)) {
      NucRnImportantMasks masks{};
      masks.struct_size = sizeof(masks);
      if (nuc_rn_get_important_masks(reg.engineLocked(), surfaceId, parent, &masks) == 1) {
        importantLayout = masks.layout_mask;
      }
    }
  }
  return rtlRoot;
}
#endif

std::shared_ptr<const ShadowNode> applyClones(
    NucRnRegistry& reg,
    SurfaceState& surface,
    PendingCommitState& pending,
    const TargetTable& targetTable,
    const std::unordered_set<Tag>& pointerBoxNonePromotedTags,
    const std::shared_ptr<const ShadowNode>& node,
    SurfaceId surfaceId,
    uint64_t commitIndex,
    const FlatTagSet& dirtyPathTags,
    const FlatTagMap<OwnedStylePatch>& changedPatches,
    const FlatTagSet& reapplyTags,
#ifdef __ANDROID__
    const FlatTagSet& freshReactTags,
#endif
    const FlatTagSet& newNodeTags,
    const FlatTagSet& exactPristineNewTags,
#ifdef NUC_RN_FULL
    const FlatTagSet& dirtyIslandRootTags,
    FlatTagMap<CachedCssViewMeta>& cssViewMetaCache,
#endif
    CloneStats& stats) {
  if (!node) {
    return node;
  }
  const Tag tag = node->getTag();
  if (!dirtyPathTags.contains(tag)) {
    return node;
  }

#ifdef __ANDROID__
  const auto firstStyleCount = stats.firstStyles.size();
#endif
  std::shared_ptr<std::vector<std::shared_ptr<const ShadowNode>>> newChildren;
  [[maybe_unused]] bool checkedParent = false;
  const auto& children = node->getChildren();
  for (size_t i = 0; i < children.size(); ++i) {
    const auto& child = children[i];
    if (!dirtyPathTags.contains(child->getTag())) {
      continue;
    }
    if constexpr (kDistinctViewProps) {
      // Even a children-only clone reads this node's concrete props. Avoid
      // staging descendant edits if their parent cannot safely carry them.
      if (!checkedParent) {
        const char* name = node->getComponentName();
        if (name && std::strcmp(name, "View") == 0 && !validStockViewNode(*node)) return node;
        checkedParent = true;
      }
    }
    auto clonedChild = applyClones(
        reg,
        surface,
        pending,
        targetTable,
        pointerBoxNonePromotedTags,
        child,
        surfaceId,
        commitIndex,
        dirtyPathTags,
        changedPatches,
        reapplyTags,
#ifdef __ANDROID__
        freshReactTags,
#endif
        newNodeTags,
        exactPristineNewTags,
#ifdef NUC_RN_FULL
        dirtyIslandRootTags,
        cssViewMetaCache,
#endif
        stats);
    if (clonedChild != child) {
      if (!newChildren) {
        newChildren = std::make_shared<std::vector<std::shared_ptr<const ShadowNode>>>(children);
      }
      (*newChildren)[i] = std::move(clonedChild);
    }
  }

#ifdef __ANDROID__
  if (stats.firstStyles.size() != firstStyleCount) {
    stats.firstStyleBranches.push_back(&node->getFamily());
  }
#endif

  Props::Shared newProps;
  State::Shared newState;
  // A rejected CSS clone must still carry successful child edits.
  auto finishClone = [&]() -> std::shared_ptr<const ShadowNode> {
    if (!newProps && !newChildren && !newState) {
      return node;
    }

    return node->clone(ShadowNodeFragment{
        .props = newProps ? newProps : ShadowNodeFragment::propsPlaceholder(),
        .children = newChildren
                        ? std::shared_ptr<const std::vector<std::shared_ptr<const ShadowNode>>>(newChildren)
                        : ShadowNodeFragment::childrenPlaceholder(),
        .state = newState ? newState : ShadowNodeFragment::statePlaceholder(),
    });
  };
  if constexpr (kDistinctViewProps) {
    if (stats.rejectedViewBaselines.contains(tag)) return finishClone();
  }
  auto changedIt = changedPatches.find(tag);
  const bool isChanged = (changedIt != changedPatches.end());
  const bool isReapply = reapplyTags.contains(tag);
  const bool isNew = newNodeTags.contains(tag);
#ifdef __ANDROID__
  const bool freshReactProps = isNew || (isReapply && freshReactTags.contains(tag));
  bool prepareMount = false;
  SharedDynamic mountCss;
  uint64_t mountResetVisual = 0;
  bool mountSvgReset = false;
#endif
#ifdef NUC_RN_FULL
  const bool isDirtyIslandRoot =
      dirtyIslandRootTags.contains(tag);
#endif
  // Never clone RootView's RootProps via CSS (e.g. Tailwind's `* { box-sizing: border-box }`):
  // on RN 0.82–0.86 RootProps(context, sourceProps, rawProps) resets layoutConstraints &
  // layoutContext (viewport size + pointScaleFactor) to empty defaults.
  const bool isRootView =
      (node->getComponentName() != nullptr && std::strcmp(node->getComponentName(), "RootView") == 0);

  if (!isRootView && (isChanged || isReapply)) {
    const NucRnStylePatch* patchPtr = nullptr;
    OwnedStylePatch localOwnedPatch;
#ifdef NUC_RN_FULL
    // Scalar-only edits of `changedPatches` entries, which outlive this node's processing.
    NucRnStylePatch scalarPatch{};
#endif
    bool havePatch = false;
    const auto* existingNode = findNodeState(surface, pending, tag);
    bool refreshWidthSetters = false;
#if defined(__ANDROID__) && !defined(NUC_RN_FULL)
    // A projected View can return to pure inline styling. Do not leave
    // materialized side widths behind on its next React shorthand update.
    refreshWidthSetters = freshReactProps && existingNode && stats.swapRtlBorders &&
        AndroidBorderRoute::refreshWidthSetters(
            existingNode->projectedWidthSetters, node->getProps()->rawProps);
#endif
    if (isChanged) {
      patchPtr = &changedIt->second.patch;
      havePatch = true;
    } else {
      NucRnStylePatch rawPatch{};
      if (nuc_rn_get_resolved(reg.engineLocked(), surfaceId, tag, &rawPatch) != 0) {
        localOwnedPatch = OwnedStylePatch(rawPatch);
        patchPtr = &localOwnedPatch.patch;
        havePatch = true;
      } else if (
          existingNode != nullptr &&
          (refreshWidthSetters || existingNode->applied.appliedLayoutMask != 0 ||
           existingNode->applied.appliedVisualMask != 0 ||
           existingNode->applied.appliedTextMask != 0 ||
           existingNode->applied.forcedNonCollapsable)) {
        // All CSS properties were cleared (e.g. after a rolled-back speculative commit):
        // synthesize a reset-only patch against previously applied masks.
        patchPtr = &localOwnedPatch.patch;
        havePatch = true;
      }
    }

#ifdef NUC_RN_FULL
    bool parentIsYogaPassthrough = false;
    bool parentIsYogaBlock = false;
    if (isFullEngineEnabled()) {
      const Tag pTag = (existingNode != nullptr) ? existingNode->parent : 0;
      if (pTag > 0) {
        const auto* parentSt = findNodeState(surface, pending, pTag);
        if (parentSt != nullptr && parentSt->componentKind == NUC_RN_KIND_CSS_VIEW) {
          NucRnCssViewMeta pMeta{};
          if (getCssViewMetaCached(reg.engineLocked(), surfaceId, pTag, cssViewMetaCache, pMeta)) {
            parentIsYogaPassthrough =
                ((pMeta.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH) != 0u);
            parentIsYogaBlock = isMetaYogaBlock(pMeta);
          }
        }
      }
    }
    if (!havePatch && parentIsYogaBlock && hasNonDefaultFlexItemYogaStyle(node->getProps())) {
      // Unstyled child (e.g. `<ScrollView>` without `className`) under a `YogaBlock` parent:
      // synthesize an empty patch so flex-item suppression runs without mutating `baselineProps`.
      patchPtr = &localOwnedPatch.patch;
      havePatch = true;
    }
#endif

#ifdef NUC_RN_FULL
    bool cssViewIsIslandRoot = false;
    bool cssViewNativePaint = false;
    bool cssViewYogaPassthrough = false;
    bool cssViewYogaBlock = false;
    bool cssViewModeChanged = false;
    if (isFullEngineEnabled()) {
      const uint32_t nodeKind = (existingNode != nullptr)
          ? existingNode->componentKind
          : NucRnTargetRegistry::classify(targetTable, node->getComponentName());
      if (nodeKind == NUC_RN_KIND_CSS_VIEW) {
        if (const auto* cssNode = dynamic_cast<const CssViewShadowNode*>(node.get())) {
          NucRnEngine* eng = reg.engineLocked();
          NucRnCssViewMeta meta{};
          if (getCssViewMetaCached(eng, surfaceId, tag, cssViewMetaCache, meta)) {
            cssViewIsIslandRoot = (meta.is_taffy_island_root != 0u);
            cssViewNativePaint = ((meta.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT) != 0u);
            cssViewYogaPassthrough =
                ((meta.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH) != 0u);
            cssViewYogaBlock = isMetaYogaBlock(meta);
            const bool wantHasZIndex = ((meta.flags & NUC_RN_CSS_VIEW_FLAG_HAS_Z_INDEX) != 0u);
            const State::Shared nodeState = cssNode->getState();
            const State::Shared mostRecentState =
                nodeState ? nodeState : cssNode->getFamily().getMostRecentState();
            const bool hasExistingState = (mostRecentState != nullptr);
            const CssViewState& nodeOwnSt = cssNode->stateDataOrDefault();
            const CssViewState& curSt = mostRecentState
                ? static_cast<const CssViewShadowNode::ConcreteState&>(*mostRecentState).getData()
                : CssViewState::defaultPassthrough();
            cssViewModeChanged =
                (nodeOwnSt.nativePaint != cssViewNativePaint) ||
                (nodeOwnSt.yogaPassthrough != cssViewYogaPassthrough) ||
                (nodeOwnSt.isIslandRoot != cssViewIsIslandRoot) ||
                (curSt.nativePaint != cssViewNativePaint) ||
                (curSt.yogaPassthrough != cssViewYogaPassthrough) ||
                (curSt.isIslandRoot != cssViewIsIslandRoot);
            const bool wantNeedsView = (meta.needs_view != 0u);
            const bool wantHidden = havePatch
                ? (((patchPtr->present_layout_mask & NUC_RN_LAYOUT_DISPLAY) != 0u) &&
                   (patchPtr->display == NUC_RN_DISPLAY_NONE))
                : curSt.hidden;
            // Never set `isContents` (`ForceFlattenView`) on a Taffy island root or Yoga node.
            const bool wantContents = !cssViewIsIslandRoot && !cssViewYogaPassthrough &&
                (havePatch
                     ? (((patchPtr->present_layout_mask & NUC_RN_LAYOUT_DISPLAY) != 0u) &&
                        (patchPtr->display == NUC_RN_DISPLAY_CONTENTS))
                     : curSt.isContents);
            const bool islandDirty =
                cssViewIsIslandRoot &&
                ((meta.layout_dirty != 0u) ||
                 isDirtyIslandRoot ||
                 (havePatch &&
                  ((patchPtr->changed_layout_mask | patchPtr->reset_layout_mask) != 0u)));

            const bool wantState = needsCssViewState(
                hasExistingState,
                cssViewYogaPassthrough,
                cssViewNativePaint,
                cssViewIsIslandRoot,
                wantContents,
                wantHasZIndex,
                meta.z_index,
                meta.paint_rev,
                meta.motion_rev);
            if (wantState) {
              const bool needPaint = (meta.paint_rev > curSt.paintRev);
              const bool needMotion = (meta.motion_rev > curSt.motionRev);
              const bool metaChanged =
                  !curSt.initialized ||
                  (curSt.needsView != wantNeedsView) ||
                  (curSt.isIslandRoot != cssViewIsIslandRoot) ||
                  (curSt.yogaPassthrough != cssViewYogaPassthrough) ||
                  (curSt.nativePaint != cssViewNativePaint) ||
                  (curSt.hasZIndex != wantHasZIndex) ||
                  (curSt.hidden != wantHidden) ||
                  (curSt.isContents != wantContents) ||
                  (curSt.zIndex != meta.z_index) ||
                  (cssViewIsIslandRoot && !curSt.measureCache);

              const auto action = reconcileCssViewStateAction(
                  nodeState != nullptr,
                  mostRecentState != nullptr,
                  wantState,
                  needPaint || needMotion || metaChanged || islandDirty);
              if (action == CssViewStateReconcileAction::UpdateState) {
                CssViewState nextSt = curSt;
                nextSt.initialized = true;
                if (needPaint) {
                  const uint8_t* ptr = nullptr;
                  size_t len = 0;
                  uint64_t rev = 0;
                  if (nuc_rn_get_paint_bytes(eng, surfaceId, tag, &ptr, &len, &rev) == 1 &&
                      rev > curSt.paintRev) {
                    nextSt.paintRev = rev;
                    nextSt.paintBytes = stats.byteBufferCache.intern(ptr, len);
                  }
                }
                if (needMotion) {
                  const uint8_t* ptr = nullptr;
                  size_t len = 0;
                  uint64_t rev = 0;
                  if (nuc_rn_get_motion_bytes(eng, surfaceId, tag, &ptr, &len, &rev) == 1 &&
                      rev > curSt.motionRev) {
                    nextSt.motionRev = rev;
                    nextSt.motionBytes = stats.byteBufferCache.intern(ptr, len);
                    // Stage ack for finalizePendingCommitLocked so speculative rollbacks never drop motion.
                    pending.stagedMotionAcks.emplace_back(tag, rev);
                  }
                }
                nextSt.needsView = wantNeedsView;
                nextSt.isIslandRoot = cssViewIsIslandRoot;
                nextSt.yogaPassthrough = cssViewYogaPassthrough;
                nextSt.nativePaint = cssViewNativePaint;
                nextSt.hasZIndex = wantHasZIndex;
                nextSt.hidden = wantHidden;
                nextSt.isContents = wantContents;
                nextSt.zIndex = meta.z_index;
                if (islandDirty) {
                  nextSt.layoutVersion = curSt.layoutVersion + 1;
                }
                if (cssViewIsIslandRoot && !nextSt.measureCache) {
                  nextSt.measureCache = std::make_shared<CssViewMeasureCache>();
                } else if (!cssViewIsIslandRoot && nextSt.measureCache) {
                  nextSt.measureCache.reset();
                }
                newState = cssNode->makeNextState(std::move(nextSt));
              } else if (action == CssViewStateReconcileAction::ReuseMostRecent) {
                newState = mostRecentState;
              }
            }
          }
        }
      }
    }
#endif

    if (havePatch) {
      auto& staged = ensureStagedNode(surface, pending, tag);
      if (!staged.baselineProps) {
        staged.baselineProps = node->getProps();
      }
      const bool needsPointerPromotion =
          !pointerBoxNonePromotedTags.empty() &&
          pointerBoxNonePromotedTags.find(tag) != pointerBoxNonePromotedTags.end() &&
          (patchPtr->present_visual_mask & NUC_RN_VISUAL_POINTER_EVENTS) != 0 &&
          patchPtr->pointer_events == NUC_RN_POINTER_EVENTS_NONE;
      // The engine does not know about bits that a stale React clone brought back.
      const auto& css = staged.applied;
      const auto& known = *patchPtr;
      const bool missesReset = isReapply &&
          (((css.appliedLayoutMask & ~(known.present_layout_mask | known.reset_layout_mask)) |
            (css.appliedVisualMask & ~(known.present_visual_mask | known.reset_visual_mask)) |
            (css.appliedTextMask & ~(known.present_text_mask | known.reset_text_mask))) != 0);
      if (!isChanged || missesReset || needsPointerPromotion) {
        if (isChanged) {
          localOwnedPatch = changedIt->second;
          patchPtr = &localOwnedPatch.patch;
        }
        if (!isChanged || missesReset) {
          // nuc_rn_get_resolved() populates present_*_mask only; compute reset masks against
          // previously applied CSS bits so cleared styles from aborted commits are never stuck.
          localOwnedPatch.patch.reset_layout_mask |=
              (staged.applied.appliedLayoutMask & ~localOwnedPatch.patch.present_layout_mask);
          localOwnedPatch.patch.reset_visual_mask |=
              (staged.applied.appliedVisualMask & ~localOwnedPatch.patch.present_visual_mask);
          localOwnedPatch.patch.reset_text_mask |=
              (staged.applied.appliedTextMask & ~localOwnedPatch.patch.present_text_mask);
        }
        // CSS pointer-events semantics: an ancestor with `pointer-events: none` that has an
        // interactive descendant with `pointer-events: auto` maps to RN `pointerEvents="box-none"`.
        if (needsPointerPromotion) {
          localOwnedPatch.patch.pointer_events = NUC_RN_POINTER_EVENTS_BOX_NONE;
          localOwnedPatch.patch.changed_visual_mask |= NUC_RN_VISUAL_POINTER_EVENTS;
          if (localOwnedPatch.patch.style_hash != 0) {
            localOwnedPatch.patch.style_hash ^= 0x9e3779b97f4a7c15ULL;
          }
        }
      }

      const NodeMeta& stagedMeta = staged.meta ? *staged.meta : *emptyNodeMeta();
      InlineStyleMasks inlineMasks = stagedMeta.inlineMasks;
      const uint32_t kind = staged.componentKind;
      const TargetRule* rule =
          NucRnTargetRegistry::findRule(targetTable, node->getComponentName());
      if (rule != nullptr && !rule->mappings.empty() && !stagedMeta.inlineStyleKeys.empty()) {
        for (const auto& m : rule->mappings) {
          if (m.respectInlineProp && !m.inlineKey.empty() &&
              inlineKeysContains(stagedMeta.inlineStyleKeys, m.inlineKey)) {
            uint64_t vBit = 0;
            uint64_t tBit = 0;
            channelMasks(m.channel, vBit, tBit);
            inlineMasks.visualMask |= vBit;
            inlineMasks.textMask |= tBit;
            if (m.fallbackChannel != CssChannel::None) {
              uint64_t fbV = 0;
              uint64_t fbT = 0;
              channelMasks(m.fallbackChannel, fbV, fbT);
              inlineMasks.visualMask |= fbV;
              inlineMasks.textMask |= fbT;
            }
          }
        }
      }

      // CSS Cascade 5: `!important` overrides React inline style; zero overhead when absent.
      uint64_t impLayout = 0;
      uint64_t impVisual = 0;
      uint64_t impText = 0;
      if ((patchPtr->flags & NUC_RN_PATCH_FLAG_HAS_IMPORTANT) != 0) {
        NucRnImportantMasks impMasks{};
        impMasks.struct_size = sizeof(NucRnImportantMasks);
        if (nuc_rn_get_important_masks(reg.engineLocked(), surfaceId, tag, &impMasks) == 1) {
          impLayout = impMasks.layout_mask;
          impVisual = impMasks.visual_mask;
          impText = impMasks.text_mask;
        }
      }

#ifdef __ANDROID__
      AndroidInputPadding inputPadding{stats.rtlRoot};
      const bool routeInputPadding = kind == NUC_RN_KIND_TEXT_INPUT &&
          staged.componentName == "AndroidTextInput" &&
          ((patchPtr->present_layout_mask | patchPtr->reset_layout_mask |
            staged.applied.appliedLayoutMask) & AndroidInputPadding::sides);
      if (routeInputPadding) {
        inputPadding.rtl = resolveInputRtl(
            reg, surface, pending, surfaceId, changedPatches, reapplyTags,
            staged, *patchPtr, impLayout, stats.rtlRoot);
        inlineMasks.layoutMask = inputPadding.inlineMask(inlineMasks.layoutMask, stagedMeta.inlineStyleKeys);
      }
#endif

      const InlineStyleMasks effInlineMasks{
          .layoutMask = inlineMasks.layoutMask & ~impLayout,
          .visualMask = inlineMasks.visualMask & ~impVisual,
          .textMask = inlineMasks.textMask & ~impText,
      };

      uint64_t effPresentLayout = patchPtr->present_layout_mask & ~effInlineMasks.layoutMask;
      uint64_t effChangedLayout = patchPtr->changed_layout_mask & ~effInlineMasks.layoutMask;
      uint64_t effResetLayout = patchPtr->reset_layout_mask & ~effInlineMasks.layoutMask;
#ifdef __ANDROID__
      if (routeInputPadding) {
        effChangedLayout |= AndroidInputPadding::remappedSides(
            effPresentLayout, patchPtr->changed_layout_mask, patchPtr->reset_layout_mask);
      }
#endif

      uint64_t effPresentVisual = patchPtr->present_visual_mask & ~effInlineMasks.visualMask;
      uint64_t effChangedVisual = patchPtr->changed_visual_mask & ~effInlineMasks.visualMask;
      uint64_t effResetVisual = patchPtr->reset_visual_mask & ~effInlineMasks.visualMask;

      uint64_t effPresentText = patchPtr->present_text_mask & ~effInlineMasks.textMask;
      uint64_t effChangedText = patchPtr->changed_text_mask & ~effInlineMasks.textMask;
      uint64_t effResetText = patchPtr->reset_text_mask & ~effInlineMasks.textMask;

      // Properties previously applied via `!important` that are now blocked again by inline style
      // must be restored from `staged.baselineProps`.
      uint64_t restoredToInlineLayout =
          staged.applied.appliedLayoutMask & effInlineMasks.layoutMask;
      uint64_t restoredToInlineVisual =
          staged.applied.appliedVisualMask & effInlineMasks.visualMask;
      uint64_t restoredToInlineText =
          staged.applied.appliedTextMask & effInlineMasks.textMask;

#ifdef NUC_RN_FULL
      if (kind == NUC_RN_KIND_CSS_VIEW && isFullEngineEnabled()) {
        effPresentText = 0;
        effChangedText = 0;
        effResetText = 0;
        restoredToInlineText = 0;

        if (!cssViewNativePaint) {
          // CssPaint owns visual properties; reset any previously applied RN visual props back to
          // baseline (pure inline styles) so `Native -> CssPaint` handoff starts clean.
          effPresentVisual = 0;
          effChangedVisual = 0;
          effResetVisual = staged.applied.appliedVisualMask & ~effInlineMasks.visualMask;
          restoredToInlineVisual = staged.applied.appliedVisualMask & effInlineMasks.visualMask;
        } else {
          // Native Paint fast-path: RN `NucCssViewProps` owns simple visual props directly.
          effResetVisual =
              (effResetVisual | (staged.applied.appliedVisualMask & ~effPresentVisual)) &
              ~effInlineMasks.visualMask;
        }

        if (cssViewYogaPassthrough && cssViewYogaBlock) {
          // Strictly-guarded CSS `display: block` / `flow-root` container mapped onto Yoga column:
          // force block-equivalent column container props (overriding CSS & inline flex-container
          // props without mutating `baselineProps`).
          applyYogaBlockContainerOverrides(
              writableStylePatch(patchPtr, localOwnedPatch.patch, scalarPatch),
              effPresentLayout,
              effChangedLayout,
              effResetLayout,
              restoredToInlineLayout,
              staged.applied.appliedLayoutMask,
              effInlineMasks.layoutMask,
              cssViewModeChanged ||
                  ((staged.applied.appliedLayoutMask & kYogaBlockContainerMask) !=
                   kYogaBlockContainerMask));
        } else if (cssViewYogaPassthrough) {
          // Yoga-passthrough flex fast-path: delegate flex container layout directly to Yoga while
          // enforcing web CSS `display: flex` container defaults (`flex-direction: row`,
          // `align-content: stretch`) whenever neither CSS nor inline `style` overrides them.
          // Because `YogaPassthrough` nodes always have a non-Taffy parent, flex-item defaults
          // (`flex-shrink`, `position`) are NOT injected here, keeping outer Yoga sizing 100%
          // consistent with sibling Taffy island roots.
          uint64_t injectedDefaults = 0;
          if ((patchPtr->present_layout_mask & NUC_RN_LAYOUT_FLEX_DIRECTION) == 0 &&
              (effInlineMasks.layoutMask & NUC_RN_LAYOUT_FLEX_DIRECTION) == 0) {
            injectedDefaults |= NUC_RN_LAYOUT_FLEX_DIRECTION;
          }
          if ((patchPtr->present_layout_mask & NUC_RN_LAYOUT_ALIGN_CONTENT) == 0 &&
              (effInlineMasks.layoutMask & NUC_RN_LAYOUT_ALIGN_CONTENT) == 0) {
            injectedDefaults |= NUC_RN_LAYOUT_ALIGN_CONTENT;
          }
          if (injectedDefaults != 0) {
            NucRnStylePatch& writable =
                writableStylePatch(patchPtr, localOwnedPatch.patch, scalarPatch);
            if ((injectedDefaults & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0) {
              writable.flex_direction = NUC_RN_FLEX_DIR_ROW;
            }
            if ((injectedDefaults & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0) {
              writable.align_content = NUC_RN_ALIGN_CONTENT_STRETCH;
            }
            writable.present_layout_mask |= injectedDefaults;
            if (writable.style_hash != 0) {
              writable.style_hash ^=
                  (injectedDefaults * 0x9e3779b97f4a7c15ULL) ^ 0x517cc1b727220a95ULL;
            }
            effPresentLayout |= injectedDefaults;
            effChangedLayout |=
                (injectedDefaults & (~staged.applied.appliedLayoutMask | patchPtr->reset_layout_mask));
          }
          effResetLayout =
              ((effResetLayout & ~injectedDefaults) |
               (staged.applied.appliedLayoutMask & ~effPresentLayout)) &
              ~effInlineMasks.layoutMask;
        } else if (cssViewIsIslandRoot) {
          uint64_t rootMask = kCssViewRootYogaLayoutMask;
          uint64_t extraChangedLayout = 0;
          uint64_t forceYogaLayoutMask = 0;
          // B3 + Maj-2: Unify `box-sizing` between island root and inner CssView.
          adjustCssViewRootContentBox(
              writableStylePatch(patchPtr, localOwnedPatch.patch, scalarPatch),
              rootMask,
              extraChangedLayout,
              forceYogaLayoutMask,
              effInlineMasks.layoutMask,
              staged.hasInlineLayout ? &staged.inlineLayout : nullptr);
          effPresentLayout = (effPresentLayout & rootMask) | forceYogaLayoutMask;
          effChangedLayout =
              ((effChangedLayout | (extraChangedLayout & ~effInlineMasks.layoutMask)) & rootMask) |
              forceYogaLayoutMask;
          // Never mask out `effResetLayout` or `restoredToInlineLayout`: any Yoga layout prop that
          // was previously applied (e.g. before switching to content-box `%` or reparenting) must
          // still be cleanly reset to baseline.
          effResetLayout =
              (effResetLayout | (staged.applied.appliedLayoutMask & ~effPresentLayout)) &
              ~(effInlineMasks.layoutMask & ~forceYogaLayoutMask);
          restoredToInlineLayout &= ~forceYogaLayoutMask;
        } else {
          // Taffy owns the geometry, but nested Yoga leaves inherit this
          // direction during both measurement and final layout.
          effPresentLayout &= NUC_RN_LAYOUT_DIRECTION;
          effChangedLayout &= NUC_RN_LAYOUT_DIRECTION;
          effResetLayout = staged.applied.appliedLayoutMask & ~effPresentLayout &
              ~effInlineMasks.layoutMask;
        }
      } else if (kind == NUC_RN_KIND_TEXT && isFullEngineEnabled()) {
        // Direct `<Text>` child of a `YogaPassthrough` flex `<CssView>` (not `YogaBlock`) receives
        // CSS flex-item defaults (`flex-shrink: 1`, `position: static`) so long text shrinks and
        // wraps identically to Taffy instead of overflowing under RN's `flex-shrink: 0` default.
        uint64_t injectedDefaults = 0;
        if (parentIsYogaPassthrough && !parentIsYogaBlock) {
          if ((patchPtr->present_layout_mask & NUC_RN_LAYOUT_FLEX_SHRINK) == 0 &&
              (effInlineMasks.layoutMask & NUC_RN_LAYOUT_FLEX_SHRINK) == 0) {
            injectedDefaults |= NUC_RN_LAYOUT_FLEX_SHRINK;
          }
          if ((patchPtr->present_layout_mask & NUC_RN_LAYOUT_POSITION) == 0 &&
              (effInlineMasks.layoutMask & NUC_RN_LAYOUT_POSITION) == 0) {
            injectedDefaults |= NUC_RN_LAYOUT_POSITION;
          }
          if (injectedDefaults != 0) {
            NucRnStylePatch& writable =
                writableStylePatch(patchPtr, localOwnedPatch.patch, scalarPatch);
            if ((injectedDefaults & NUC_RN_LAYOUT_FLEX_SHRINK) != 0) {
              writable.flex_shrink = 1.0f;
            }
            if ((injectedDefaults & NUC_RN_LAYOUT_POSITION) != 0) {
              writable.position = NUC_RN_POSITION_STATIC;
            }
            writable.present_layout_mask |= injectedDefaults;
            if (writable.style_hash != 0) {
              writable.style_hash ^=
                  (injectedDefaults * 0x9e3779b97f4a7c15ULL) ^ 0xa24baed4963ee407ULL;
            }
            effPresentLayout |= injectedDefaults;
            effChangedLayout |=
                (injectedDefaults & (~staged.applied.appliedLayoutMask | patchPtr->reset_layout_mask));
          }
        }
        if (injectedDefaults != 0 ||
            (staged.applied.appliedLayoutMask &
             (NUC_RN_LAYOUT_FLEX_SHRINK | NUC_RN_LAYOUT_POSITION)) != 0) {
          effResetLayout =
              ((effResetLayout & ~injectedDefaults) |
               (staged.applied.appliedLayoutMask & ~effPresentLayout)) &
              ~effInlineMasks.layoutMask;
        }
      }

      // Direct-child flex-item suppression for `YogaBlock` parents (applies to every non-TextSpan
      // child, including `<ScrollView style={{ flexGrow: 1, flexShrink: 1 }}>`, `<View>`, `<Text>`,
      // and nested `<CssView>`), and full baseline restoration on `block -> flex` or reparenting.
      if (isFullEngineEnabled() && kind != NUC_RN_KIND_TEXT_SPAN &&
          (parentIsYogaBlock ||
           (staged.applied.appliedLayoutMask & kYogaBlockChildFlexItemMask) != 0)) {
        const bool hasBaselineFlexItem = hasNonDefaultFlexItemYogaStyle(staged.baselineProps);
        if (parentIsYogaBlock) {
          const bool needsSuppress = hasBaselineFlexItem ||
              ((patchPtr->present_layout_mask & kYogaBlockChildFlexItemMask) != 0) ||
              ((effInlineMasks.layoutMask & kYogaBlockChildFlexItemMask) != 0) ||
              ((staged.applied.appliedLayoutMask & kYogaBlockChildFlexItemMask) != 0);
          if (needsSuppress) {
            applyYogaBlockChildSuppression(
                /*parentIsYogaBlock=*/true,
                hasBaselineFlexItem,
                writableStylePatch(patchPtr, localOwnedPatch.patch, scalarPatch),
                effPresentLayout,
                effChangedLayout,
                effResetLayout,
                restoredToInlineLayout,
                staged.applied.appliedLayoutMask,
                effInlineMasks.layoutMask);
          }
        } else {
          NucRnStylePatch dummy{};
          applyYogaBlockChildSuppression(
              /*parentIsYogaBlock=*/false,
              hasBaselineFlexItem,
              dummy,
              effPresentLayout,
              effChangedLayout,
              effResetLayout,
              restoredToInlineLayout,
              staged.applied.appliedLayoutMask,
              effInlineMasks.layoutMask);
        }
      }
#endif
      const auto& patch = *patchPtr;
      const bool anyRestoredToInline =
          (restoredToInlineLayout | restoredToInlineVisual | restoredToInlineText) != 0;

      const bool canUseCollapsableGuard =
          (kind == NUC_RN_KIND_VIEW)
#ifdef NUC_RN_FULL
          || (kind == NUC_RN_KIND_CSS_VIEW && cssViewYogaPassthrough && cssViewNativePaint)
#endif
          ;
      const bool wantNonCollapsable =
          canUseCollapsableGuard &&
          (((patch.flags & NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE) != 0) ||
           ((patch.watched_states &
             (NUC_RN_STATE_ACTIVE | NUC_RN_STATE_FOCUS | NUC_RN_STATE_HOVER)) != 0) ||
           (kind == NUC_RN_KIND_CSS_VIEW &&
            (effPresentVisual & NUC_RN_VISUAL_POINTER_EVENTS) != 0 &&
            patch.pointer_events != NUC_RN_POINTER_EVENTS_AUTO));
      const bool prevForcedNonCollapsable = staged.applied.forcedNonCollapsable;
      const bool collapsableChanged = (wantNonCollapsable != prevForcedNonCollapsable);

      const bool anyReset =
          (effResetLayout != 0 || effResetVisual != 0 || effResetText != 0 || anyRestoredToInline);
      const bool anyPresent =
          (effPresentLayout != 0 || effPresentVisual != 0 || effPresentText != 0 ||
           wantNonCollapsable);
#if defined(__ANDROID__) && !defined(NUC_RN_FULL)
      AndroidBorderRoute androidBorders{};
      const bool hasHorizontalBorders =
          (effPresentLayout & (NUC_RN_LAYOUT_BORDER_LEFT_WIDTH | NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH)) ||
          (effPresentVisual & (NUC_RN_VISUAL_BORDER_LEFT_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR));
      if ((refreshWidthSetters || staged.mirroredBorderPairs ||
           (stats.swapRtlBorders && hasHorizontalBorders)) &&
          kind == NUC_RN_KIND_VIEW && !(rule && rule->isCustom) &&
          node->getComponentName() == ViewComponentName &&
          node->getComponentHandle() == ViewShadowNode::Handle()) {
        bool rtl = patch.direction == NUC_RN_DIRECTION_RTL;
        if (effInlineMasks.layoutMask & NUC_RN_LAYOUT_DIRECTION) {
          if (const auto* base = dynamic_cast<const ViewProps*>(staged.baselineProps.get())) {
            const auto direction = base->yogaStyle.direction();
            if (direction != facebook::yoga::Direction::Inherit) {
              rtl = direction == facebook::yoga::Direction::RTL;
            }
          }
        }
        androidBorders = androidBorderRoute(
            stats.swapRtlBorders, stats.rtlRoot, rtl, staged.mirroredBorderPairs,
            effPresentLayout, effPresentVisual);
        if (refreshWidthSetters && !(androidBorders.mirrored & AndroidBorderRoute::widths)) {
          androidBorders.restore |= AndroidBorderRoute::widths;
        }
        androidBorders.includeRouteChanges(staged.mirroredBorderPairs, effPresentLayout,
                                          effPresentVisual, effChangedLayout, effChangedVisual);
      }
#endif
      const bool anyChanged =
          (effChangedLayout != 0 || effChangedVisual != 0 || effChangedText != 0 ||
           collapsableChanged);
      const bool hadPreviouslyApplied =
          (staged.applied.appliedLayoutMask != 0 || staged.applied.appliedVisualMask != 0 ||
           staged.applied.appliedTextMask != 0 || prevForcedNonCollapsable);

      const bool restoreBaselineCollapsable = (prevForcedNonCollapsable && !wantNonCollapsable);
#ifdef NUC_RN_FULL
      const bool needFullReapply = isNew || isReapply || cssViewModeChanged;
#else
      const bool needFullReapply = isNew || isReapply;
#endif

      const bool shouldUpdate =
          anyChanged || anyReset || restoreBaselineCollapsable || refreshWidthSetters ||
          (needFullReapply && (anyPresent || hadPreviouslyApplied));

      if (shouldUpdate) {
        uint8_t pristinePropsKind = 0;
        if (isNew && exactPristineNewTags.contains(tag)) {
          if ((stagedMeta.inlineFlags & kInlineFlagPristinePure) != 0) {
            pristinePropsKind = 1;
          } else if ((stagedMeta.inlineFlags & kInlineFlagPristineDefaultText) != 0) {
            const uint32_t sig =
                (stagedMeta.inlineFlags & kInlineFlagPristineTextSigMask) >>
                kInlineFlagPristineTextSigShift;
            pristinePropsKind = static_cast<uint8_t>(2u + sig);
          }
        }

        // Try Stage 4 direct C++ fast-path (ViewProps / ParagraphProps / TextProps) first.
        FastPathRequest fpReq{
            .node = *node,
            .currentProps = node->getProps(),
            .baselineProps = staged.baselineProps,
            .patch = patch,
            .componentKind = kind,
            .effPresentLayout = effPresentLayout,
            .effChangedLayout = effChangedLayout,
            .effResetLayout = effResetLayout | restoredToInlineLayout,
            .inlineLayout = effInlineMasks.layoutMask,
            .effPresentVisual = effPresentVisual,
            .inlineVisual = effInlineMasks.visualMask,
            .effChangedVisual = effChangedVisual,
            .effResetVisual = effResetVisual | restoredToInlineVisual,
            .effPresentText = effPresentText,
            .effChangedText = effChangedText,
            .effResetText = effResetText | restoredToInlineText,
            .isNewNode = isNew,
            .isFullReapply = needFullReapply,
#ifdef __ANDROID__
            .freshReactProps = freshReactProps,
#ifndef NUC_RN_FULL
            .androidBorders = androidBorders,
#endif
#endif
            .isCustomTarget = (rule != nullptr && rule->isCustom),
            .wantNonCollapsable = wantNonCollapsable,
            .prevForcedNonCollapsable = prevForcedNonCollapsable,
            .baselineCollapsable = staged.baselineCollapsable,
            .pristinePropsKind = pristinePropsKind,
            .outCanonicalBaseline = &staged.baselineProps,
        };

        uint64_t writtenLayout = 0;
        uint64_t writtenVisual = 0;
        uint64_t writtenText = 0;
        bool usedFastPath = false;
        bool cloneFromBaseline = false;

        newProps = tryFastPathCloneProps(
            fpReq, stats.fastPathCache, writtenLayout, writtenVisual, writtenText);
        if constexpr (kDistinctViewProps) {
          if (stats.fastPathCache.rejectedView) return finishClone();
        }
        if (newProps) {
          usedFastPath = true;
          stats.propsCloned++;
          stats.fastPathCloned++;
        } else {
          // When restoring properties from `!important` back to React inline style, clone from
          // `staged.baselineProps` with all currently active `effPresent*` re-applied so inline
          // baseline values are cleanly restored without losing non-overridden CSS styles.
          cloneFromBaseline = anyRestoredToInline && staged.baselineProps != nullptr;
          const bool dynFullReapply = needFullReapply || cloneFromBaseline;
          const uint64_t writeLayout = dynFullReapply ? effPresentLayout : effChangedLayout;
          const uint64_t writeVisual = dynFullReapply ? effPresentVisual : effChangedVisual;
          const uint64_t writeText = dynFullReapply ? effPresentText : effChangedText;

          folly::dynamic dynPatch = buildDynamicPatch(
              patch,
              kind,
              rule,
              effPresentLayout,
              effPresentVisual,
              effPresentText,
              writeLayout,
              writeVisual,
              writeText,
              cloneFromBaseline ? 0 : effResetLayout,
              cloneFromBaseline ? 0 : effResetVisual,
              cloneFromBaseline ? 0 : effResetText,
              staged.baselineProps,
              effInlineMasks,
              impVisual,
              impText,
              stagedMeta.inlineStyleKeys,
              dynFullReapply,
              wantNonCollapsable,
              restoreBaselineCollapsable,
              staged.baselineCollapsable,
              writtenLayout,
              writtenVisual,
              writtenText);

          if (cloneFromBaseline) {
#ifdef RN_SERIALIZABLE_STATE
            // On Android (Mode C delta rawProps), ViewManager only updates keys present in
            // `newProps->rawProps` (populated from `dynPatch`). Inject restored inline values
            // and reset-to-baseline keys from `staged.baselineProps` so Android views reflect
            // `!important` -> inline restoration and cleared CSS properties immediately.
            const folly::dynamic* baseRaw =
                staged.baselineProps->rawProps.isObject() ? &staged.baselineProps->rawProps : nullptr;
            const auto* baseView = dynamic_cast<const ViewProps*>(staged.baselineProps.get());
            auto restoreKey = [&](const char* key, const char* shorthandKey = nullptr) {
              if (dynPatch.count(key) != 0) {
                return;
              }
              if (baseRaw != nullptr) {
                auto it = baseRaw->find(key);
                if (it != baseRaw->items().end()) {
                  dynPatch[key] = it->second;
                  return;
                }
                if (shorthandKey != nullptr) {
                  auto sit = baseRaw->find(shorthandKey);
                  if (sit != baseRaw->items().end()) {
                    dynPatch[key] = sit->second;
                    return;
                  }
                }
              }
              dynPatch[key] = nullptr;
            };
            auto restoreColorKey = [&](const char* key,
                                       const SharedColor& col,
                                       const char* shorthandKey) {
              if (dynPatch.count(key) != 0) {
                return;
              }
              if (baseRaw != nullptr) {
                auto it = baseRaw->find(key);
                if (it != baseRaw->items().end()) {
                  dynPatch[key] = it->second;
                  return;
                }
                if (shorthandKey != nullptr) {
                  auto sit = baseRaw->find(shorthandKey);
                  if (sit != baseRaw->items().end()) {
                    dynPatch[key] = sit->second;
                    return;
                  }
                }
              }
              if (isColorMeaningful(col)) {
                const auto comps = colorComponentsFromColor(col);
                auto toByte = [](float c) -> uint32_t {
                  const float clamped = c < 0.0f ? 0.0f : (c > 1.0f ? 1.0f : c);
                  return static_cast<uint32_t>(clamped * 255.0f + 0.5f);
                };
                const uint32_t argb =
                    (toByte(comps.alpha) << 24) |
                    (toByte(comps.red) << 16) |
                    (toByte(comps.green) << 8) |
                    toByte(comps.blue);
                dynPatch[key] = packColorForDynamic(argb);
                return;
              }
              dynPatch[key] = nullptr;
            };

            const uint64_t syncLayout = effResetLayout | restoredToInlineLayout;
            const uint64_t syncVisual = effResetVisual | restoredToInlineVisual;
            const uint64_t syncText = effResetText | restoredToInlineText;
            const uint32_t syncRuleFlags = (rule != nullptr) ? rule->flags : kTargetFlagNone;

            auto restoreYogaFloatKey = [&](const char* key, facebook::yoga::FloatOptional val) {
              if (dynPatch.count(key) != 0) {
                return;
              }
              if (baseRaw != nullptr) {
                auto it = baseRaw->find(key);
                if (it != baseRaw->items().end()) {
                  dynPatch[key] = it->second;
                  return;
                }
              }
              if (val.isDefined()) {
                dynPatch[key] = static_cast<double>(val.unwrap());
                return;
              }
              dynPatch[key] = nullptr;
            };
            auto restoreYogaFlexBasisKey = [&]() {
              if (dynPatch.count("flexBasis") != 0) {
                return;
              }
              if (baseRaw != nullptr) {
                auto it = baseRaw->find("flexBasis");
                if (it != baseRaw->items().end()) {
                  dynPatch["flexBasis"] = it->second;
                  return;
                }
              }
              if (baseView != nullptr) {
                const auto fb = baseView->yogaStyle.flexBasis();
                if (fb.isPoints()) {
                  dynPatch["flexBasis"] = static_cast<double>(fb.value().unwrap());
                  return;
                }
                if (fb.isPercent()) {
                  char buf[48];
                  std::snprintf(
                      buf, sizeof(buf), "%.6g%%", static_cast<double>(fb.value().unwrap()));
                  dynPatch["flexBasis"] = std::string(buf);
                  return;
                }
                if (fb.isAuto()) {
                  dynPatch["flexBasis"] = "auto";
                  return;
                }
              }
              dynPatch["flexBasis"] = nullptr;
            };
            auto restoreYogaAlignSelfKey = [&]() {
              if (dynPatch.count("alignSelf") != 0) {
                return;
              }
              if (baseRaw != nullptr) {
                auto it = baseRaw->find("alignSelf");
                if (it != baseRaw->items().end()) {
                  dynPatch["alignSelf"] = it->second;
                  return;
                }
              }
              if (baseView != nullptr && baseView->yogaStyle.alignSelf() != facebook::yoga::Align::Auto) {
                switch (baseView->yogaStyle.alignSelf()) {
                  case facebook::yoga::Align::FlexStart: dynPatch["alignSelf"] = "flex-start"; return;
                  case facebook::yoga::Align::FlexEnd: dynPatch["alignSelf"] = "flex-end"; return;
                  case facebook::yoga::Align::Center: dynPatch["alignSelf"] = "center"; return;
                  case facebook::yoga::Align::Stretch: dynPatch["alignSelf"] = "stretch"; return;
                  case facebook::yoga::Align::Baseline: dynPatch["alignSelf"] = "baseline"; return;
                  default: break;
                }
              }
              dynPatch["alignSelf"] = nullptr;
            };

            if (syncLayout != 0 && (syncRuleFlags & kTargetFlagSkipLayout) == 0 &&
                kind != NUC_RN_KIND_TEXT_SPAN) {
              if ((syncLayout & NUC_RN_LAYOUT_DISPLAY) != 0) restoreKey("display");
              if ((syncLayout & NUC_RN_LAYOUT_POSITION) != 0) restoreKey("position");
              if ((syncLayout & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0) restoreKey("flexDirection");
              if ((syncLayout & NUC_RN_LAYOUT_FLEX_WRAP) != 0) restoreKey("flexWrap");
              if ((syncLayout & NUC_RN_LAYOUT_JUSTIFY_CONTENT) != 0) restoreKey("justifyContent");
              if ((syncLayout & NUC_RN_LAYOUT_ALIGN_ITEMS) != 0) restoreKey("alignItems");
              if ((syncLayout & NUC_RN_LAYOUT_ALIGN_SELF) != 0) restoreYogaAlignSelfKey();
              if ((syncLayout & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0) restoreKey("alignContent");
              if ((syncLayout & NUC_RN_LAYOUT_FLEX_GROW) != 0) {
                restoreYogaFloatKey(
                    "flexGrow",
                    baseView != nullptr ? baseView->yogaStyle.flexGrow()
                                        : facebook::yoga::FloatOptional{});
              }
              if ((syncLayout & NUC_RN_LAYOUT_FLEX_SHRINK) != 0) {
                restoreYogaFloatKey(
                    "flexShrink",
                    baseView != nullptr ? baseView->yogaStyle.flexShrink()
                                        : facebook::yoga::FloatOptional{});
              }
              if ((syncLayout & NUC_RN_LAYOUT_FLEX_BASIS) != 0) {
                restoreYogaFlexBasisKey();
                restoreYogaFloatKey(
                    "flex",
                    baseView != nullptr ? baseView->yogaStyle.flex()
                                        : facebook::yoga::FloatOptional{});
                if ((effPresentLayout & NUC_RN_LAYOUT_FLEX_GROW) == 0) {
                  restoreYogaFloatKey(
                      "flexGrow",
                      baseView != nullptr ? baseView->yogaStyle.flexGrow()
                                          : facebook::yoga::FloatOptional{});
                }
              }
              if ((syncLayout & NUC_RN_LAYOUT_ROW_GAP) != 0) restoreKey("rowGap");
              if ((syncLayout & NUC_RN_LAYOUT_COLUMN_GAP) != 0) restoreKey("columnGap");
              if ((syncLayout & NUC_RN_LAYOUT_WIDTH) != 0) restoreKey("width");
              if ((syncLayout & NUC_RN_LAYOUT_HEIGHT) != 0) restoreKey("height");
              if ((syncLayout & NUC_RN_LAYOUT_MIN_WIDTH) != 0) restoreKey("minWidth");
              if ((syncLayout & NUC_RN_LAYOUT_MIN_HEIGHT) != 0) restoreKey("minHeight");
              if ((syncLayout & NUC_RN_LAYOUT_MAX_WIDTH) != 0) restoreKey("maxWidth");
              if ((syncLayout & NUC_RN_LAYOUT_MAX_HEIGHT) != 0) restoreKey("maxHeight");
              if ((syncLayout & NUC_RN_LAYOUT_ASPECT_RATIO) != 0) restoreKey("aspectRatio");
              if ((syncLayout & NUC_RN_LAYOUT_PADDING_TOP) != 0) restoreKey("paddingTop");
              if ((syncLayout & NUC_RN_LAYOUT_PADDING_RIGHT) != 0) restoreKey("paddingRight");
              if ((syncLayout & NUC_RN_LAYOUT_PADDING_BOTTOM) != 0) restoreKey("paddingBottom");
              if ((syncLayout & NUC_RN_LAYOUT_PADDING_LEFT) != 0) restoreKey("paddingLeft");
              if ((syncLayout & NUC_RN_LAYOUT_MARGIN_TOP) != 0) restoreKey("marginTop");
              if ((syncLayout & NUC_RN_LAYOUT_MARGIN_RIGHT) != 0) restoreKey("marginRight");
              if ((syncLayout & NUC_RN_LAYOUT_MARGIN_BOTTOM) != 0) restoreKey("marginBottom");
              if ((syncLayout & NUC_RN_LAYOUT_MARGIN_LEFT) != 0) restoreKey("marginLeft");
              if ((syncLayout & NUC_RN_LAYOUT_TOP) != 0) restoreKey("top");
              if ((syncLayout & NUC_RN_LAYOUT_RIGHT) != 0) restoreKey("right");
              if ((syncLayout & NUC_RN_LAYOUT_BOTTOM) != 0) restoreKey("bottom");
              if ((syncLayout & NUC_RN_LAYOUT_LEFT) != 0) restoreKey("left");
              if ((syncLayout & NUC_RN_LAYOUT_OVERFLOW) != 0) restoreKey("overflow");
              if ((syncLayout & NUC_RN_LAYOUT_DIRECTION) != 0) restoreKey("direction");
              if ((syncLayout & NUC_RN_LAYOUT_Z_INDEX) != 0) restoreKey("zIndex");
              if ((syncLayout & NUC_RN_LAYOUT_BOX_SIZING) != 0) restoreKey("boxSizing");
              if ((syncLayout & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0) restoreKey("borderTopWidth");
              if ((syncLayout & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0) restoreKey("borderRightWidth");
              if ((syncLayout & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0) restoreKey("borderBottomWidth");
              if ((syncLayout & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0) restoreKey("borderLeftWidth");
              if ((syncLayout & kBorderWidthSidesMask) != 0) restoreKey("borderWidth");
            }
            if (syncVisual != 0 && kind != NUC_RN_KIND_TEXT_SPAN) {
              if ((syncVisual & NUC_RN_VISUAL_POINTER_EVENTS) != 0) restoreKey("pointerEvents");
              if ((syncRuleFlags & kTargetFlagSkipStandardVisuals) == 0) {
                if ((syncRuleFlags & kTargetFlagSkipBackgroundColor) == 0 &&
                    (syncVisual & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0) {
                  restoreColorKey(
                      "backgroundColor",
                      baseView != nullptr ? baseView->backgroundColor : SharedColor{},
                      nullptr);
                }
                auto resolveBorderColor = [&](const std::optional<SharedColor>& side) -> SharedColor {
                  if (side.has_value()) {
                    return *side;
                  }
                  if (baseView != nullptr && baseView->borderColors.all.has_value()) {
                    return *baseView->borderColors.all;
                  }
                  return SharedColor{};
                };
                if ((syncVisual & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) {
                  restoreColorKey(
                      "borderTopColor",
                      baseView != nullptr ? resolveBorderColor(baseView->borderColors.top)
                                          : SharedColor{},
                      "borderColor");
                }
                if ((syncVisual & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) {
                  restoreColorKey(
                      "borderRightColor",
                      baseView != nullptr ? resolveBorderColor(baseView->borderColors.right)
                                          : SharedColor{},
                      "borderColor");
                }
                if ((syncVisual & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) {
                  restoreColorKey(
                      "borderBottomColor",
                      baseView != nullptr ? resolveBorderColor(baseView->borderColors.bottom)
                                          : SharedColor{},
                      "borderColor");
                }
                if ((syncVisual & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) {
                  restoreColorKey(
                      "borderLeftColor",
                      baseView != nullptr ? resolveBorderColor(baseView->borderColors.left)
                                          : SharedColor{},
                      "borderColor");
                }
                if ((syncVisual & kBorderColorSidesMask) != 0) restoreKey("borderColor");
                if ((syncVisual & NUC_RN_VISUAL_BORDER_STYLE) != 0) {
#ifdef NUC_RN_FULL
                  restoreKey("borderStyle");
#else
                  if (dynPatch.count("borderStyle") == 0) {
                    dynPatch["borderStyle"] =
                        baseView ? androidBorderStyleReset(baseView->borderStyles.all) : "solid";
                  }
#endif
                }
                auto restoreRadiusKey = [&](const char* key,
                                            const std::optional<ValueUnit>& corner,
                                            const std::optional<ValueUnit>& allCorner) {
                  if (dynPatch.count(key) != 0) {
                    return;
                  }
                  if (baseRaw != nullptr && baseRaw->isObject()) {
                    auto it = baseRaw->find(key);
                    if (it != baseRaw->items().end()) {
                      dynPatch[key] = it->second;
                      return;
                    }
                    auto sit = baseRaw->find("borderRadius");
                    if (sit != baseRaw->items().end()) {
                      dynPatch[key] = sit->second;
                      return;
                    }
                  }
                  const auto& resolved = corner.has_value() ? corner : allCorner;
                  if (resolved.has_value()) {
                    if (resolved->unit == UnitType::Point) {
                      dynPatch[key] = static_cast<double>(resolved->value);
                      return;
                    }
                    if (resolved->unit == UnitType::Percent) {
                      char buf[48];
                      std::snprintf(buf, sizeof(buf), "%.6g%%", static_cast<double>(resolved->value));
                      dynPatch[key] = std::string(buf);
                      return;
                    }
                  }
                  dynPatch[key] = nullptr;
                };
                if ((syncVisual & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0) {
                  restoreRadiusKey(
                      "borderTopLeftRadius",
                      baseView != nullptr ? baseView->borderRadii.topLeft : std::optional<ValueUnit>{},
                      baseView != nullptr ? baseView->borderRadii.all : std::optional<ValueUnit>{});
                }
                if ((syncVisual & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0) {
                  restoreRadiusKey(
                      "borderTopRightRadius",
                      baseView != nullptr ? baseView->borderRadii.topRight : std::optional<ValueUnit>{},
                      baseView != nullptr ? baseView->borderRadii.all : std::optional<ValueUnit>{});
                }
                if ((syncVisual & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0) {
                  restoreRadiusKey(
                      "borderBottomRightRadius",
                      baseView != nullptr ? baseView->borderRadii.bottomRight : std::optional<ValueUnit>{},
                      baseView != nullptr ? baseView->borderRadii.all : std::optional<ValueUnit>{});
                }
                if ((syncVisual & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0) {
                  restoreRadiusKey(
                      "borderBottomLeftRadius",
                      baseView != nullptr ? baseView->borderRadii.bottomLeft : std::optional<ValueUnit>{},
                      baseView != nullptr ? baseView->borderRadii.all : std::optional<ValueUnit>{});
                }
                if ((syncRuleFlags & kTargetFlagSkipOpacity) == 0 &&
                    (syncVisual & (NUC_RN_VISUAL_OPACITY | NUC_RN_VISUAL_VISIBILITY)) != 0) {
                  if (dynPatch.count("opacity") == 0) {
                    dynPatch["opacity"] = baseView != nullptr ? static_cast<double>(baseView->opacity) : 1.0;
                  }
                }
                if ((syncVisual & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0) restoreKey("backfaceVisibility");
                if ((syncVisual & NUC_RN_VISUAL_OUTLINE_COLOR) != 0) restoreKey("outlineColor");
                if ((syncVisual & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0) restoreKey("outlineWidth");
                if ((syncVisual & NUC_RN_VISUAL_OUTLINE_STYLE) != 0) restoreKey("outlineStyle");
                if ((syncVisual & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0) restoreKey("outlineOffset");
                if ((syncVisual & NUC_RN_VISUAL_TRANSFORM) != 0) restoreKey("transform");
                if ((syncVisual & NUC_RN_VISUAL_TRANSFORM_ORIGIN) != 0) restoreKey("transformOrigin");
                if ((syncVisual & NUC_RN_VISUAL_BOX_SHADOW) != 0) restoreKey("boxShadow");
                if ((syncVisual & NUC_RN_VISUAL_FILTER) != 0) restoreKey("filter");
                if ((syncVisual & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0 && dynPatch.count("mixBlendMode") == 0) {
                  dynPatch["mixBlendMode"] =
                      baseView ? androidBlendModeReset(baseView->mixBlendMode) : "normal";
                }
              }
            }
            if (syncText != 0 &&
                (kind == NUC_RN_KIND_TEXT || kind == NUC_RN_KIND_TEXT_INPUT ||
                 kind == NUC_RN_KIND_TEXT_SPAN)) {
              if ((syncText & NUC_RN_TEXT_COLOR) != 0) restoreKey("color");
              if ((syncText & NUC_RN_TEXT_FONT_FAMILY) != 0) restoreKey("fontFamily");
              if ((syncText & NUC_RN_TEXT_FONT_SIZE) != 0) restoreKey("fontSize");
              if ((syncText & NUC_RN_TEXT_FONT_WEIGHT) != 0) restoreKey("fontWeight");
              if ((syncText & NUC_RN_TEXT_FONT_STYLE) != 0) restoreKey("fontStyle");
              if ((syncText & NUC_RN_TEXT_LINE_HEIGHT) != 0) restoreKey("lineHeight");
              if ((syncText & NUC_RN_TEXT_LETTER_SPACING) != 0) restoreKey("letterSpacing");
              if ((syncText & NUC_RN_TEXT_TEXT_ALIGN) != 0) restoreKey("textAlign");
              if ((syncText & NUC_RN_TEXT_TEXT_TRANSFORM) != 0) restoreKey("textTransform");
              if ((syncText & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0) restoreKey("textDecorationLine");
              if ((syncText & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0) restoreKey("textDecorationColor");
              if ((syncText & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0) restoreKey("textDecorationStyle");
              if ((syncText & NUC_RN_TEXT_PLACEHOLDER_COLOR) != 0 &&
                  kind == NUC_RN_KIND_TEXT_INPUT) {
                restoreKey("placeholderTextColor");
              }
            }
            if (rule != nullptr) {
              for (const auto& m : rule->mappings) {
                uint64_t vBit = 0;
                uint64_t tBit = 0;
                channelMasks(m.channel, vBit, tBit);
                if (m.fallbackChannel != CssChannel::None) {
                  uint64_t fbV = 0;
                  uint64_t fbT = 0;
                  channelMasks(m.fallbackChannel, fbV, fbT);
                  vBit |= fbV;
                  tBit |= fbT;
                }
                if ((syncVisual & vBit) != 0 || (syncText & tBit) != 0) {
                  restoreKey(m.propName.c_str());
                }
              }
            }
#endif
          }

#if defined(__ANDROID__) && defined(RN_SERIALIZABLE_STATE)
          const bool svgReset = restoreSvgColor(
              rule, surface.svgReactColors, pending.stagedSvgColors, tag,
              staged.applied.appliedTextMask, effPresentText, dynPatch);
          mountSvgReset = svgReset;
#endif
#ifdef __ANDROID__
          if (routeInputPadding) {
            // Yoga applies the inline aliases after the descriptor adds theme
            // defaults. Leave React's own Start/End intact on class removal.
            // Refresh both edges together when direction or ownership changes.
            const auto* base = dynamic_cast<const ViewProps*>(staged.baselineProps.get());
            for (const auto side : {AndroidInputPadding::left, AndroidInputPadding::right}) {
              const char* physical = side == AndroidInputPadding::left ? "paddingLeft" : "paddingRight";
              const char* logical = inputPadding.key(side);
              if (base && inlineKeysContains(stagedMeta.inlineStyleKeys, physical)) {
                // A physical React value can be remapped over the logical
                // edge. Suppress it under !important and restore from Yoga,
                // since a React delta can omit the unchanged inline value.
                dynPatch[physical] = nullptr;
                if (!(effPresentLayout & side)) {
                  const auto edge = side == AndroidInputPadding::left
                      ? facebook::yoga::Edge::Left : facebook::yoga::Edge::Right;
                  writeDim(dynPatch, physical, yogaStyleLenToNucDim(base->yogaStyle.padding(edge)));
                  const auto* def = side == AndroidInputPadding::left ? "paddingStart" : "paddingEnd";
                  if (!inlineKeysContains(stagedMeta.inlineStyleKeys, def)) dynPatch[def] = nullptr;
                }
              } else {
                dynPatch.erase(physical);
              }
              if (effPresentLayout & side) {
                writeDim(dynPatch, logical,
                         side == AndroidInputPadding::left ? patch.padding_left : patch.padding_right);
              } else {
                dynPatch[logical] = nullptr;
                if (base && inlineKeysContains(stagedMeta.inlineStyleKeys, logical)) {
                  const auto& value = (side == AndroidInputPadding::left) != inputPadding.rtl
                      ? base->paddingInlineStart : base->paddingInlineEnd;
                  writeDim(dynPatch, logical, yogaStyleLenToNucDim(value));
                }
              }
            }
          }
#endif
          if (!dynPatch.empty() || cloneFromBaseline || refreshWidthSetters) {
#if defined(__ANDROID__) && defined(RN_SERIALIZABLE_STATE)
            // In delta mode cloneProps serializes only its RawProps argument.
            // Preserve untouched React fields without overriding CSS or resets.
            const auto& raw = node->getProps()->rawProps;
            if (freshReactProps && !fpReq.isCustomTarget && raw.isObject() && !raw.empty() &&
                !ReactNativeFeatureFlags::enableAccumulatedUpdatesInRawPropsAndroid() &&
                (svgReset || usesStockViewProps(staged.componentName))) {
              dynPatch.update_missing(raw);
            }
#endif
            const Props::Shared& sourceProps =
                cloneFromBaseline ? staged.baselineProps : node->getProps();
            if (kDistinctViewProps && node->getComponentName() &&
                std::strcmp(node->getComponentName(), "View") == 0) {
              newProps = parseStockViewProps(*node, sourceProps, RawProps(std::move(dynPatch)));
              if (!newProps) return finishClone();
#if defined(__ANDROID__) && !defined(NUC_RN_FULL)
              // parseStockViewProps guarantees a fresh mutable leaf, even
              // though the descriptor exposes it as shared_ptr<const Props>.
              if (fpReq.androidBorders.mirrored || fpReq.androidBorders.restore) {
                auto* view = const_cast<ViewProps*>(dynamic_cast<const ViewProps*>(newProps.get()));
                if (!view) {
                  newProps.reset();
                  return finishClone();
                }
                fpReq.projectAndroidBorders(view->rawProps, view);
              }
#endif
            } else {
              PropsParserContext context{surfaceId, *node->getContextContainer()};
              newProps = node->getComponentDescriptor().cloneProps(
                  context, sourceProps, RawProps(std::move(dynPatch)));
#if defined(__ANDROID__) && !defined(NUC_RN_FULL)
              // A generic descriptor provides no such guarantee. Edit a
              // private copy of the stock alias only.
              if (fpReq.androidBorders.mirrored || fpReq.androidBorders.restore) {
                const auto* view = dynamic_cast<const ViewProps*>(newProps.get());
                if (!view || std::strcmp(typeid(*view).name(), typeid(ViewProps).name()) != 0) {
                  newProps.reset();
                  return finishClone();
                }
                auto copy = clonePropsObject(*view, surfaceId, /*preserveBaselineRaw=*/true);
                fpReq.projectAndroidBorders(copy->rawProps, copy.get());
                newProps = std::move(copy);
              }
#endif
            }
            stats.propsCloned++;
          }
        }

        // Track only masks actually applied to this component kind (m3).
        // Fast-path incremental `!important` -> inline restore keeps unaffected CSS bits intact,
        // so only full re-applies (or dynamic cloneFromBaseline) replace the full applied masks.
        const bool fullAppliedUpdate =
            usedFastPath ? needFullReapply : (needFullReapply || cloneFromBaseline);
        const uint64_t nextAppliedLayout = fullAppliedUpdate
            ? writtenLayout
            : ((staged.applied.appliedLayoutMask & ~effResetLayout & ~restoredToInlineLayout &
                effPresentLayout) |
               writtenLayout);
        const uint64_t nextAppliedVisual = fullAppliedUpdate
            ? writtenVisual
            : ((staged.applied.appliedVisualMask & ~effResetVisual & ~restoredToInlineVisual &
                effPresentVisual) |
               writtenVisual);
        const uint64_t nextAppliedText = fullAppliedUpdate
            ? writtenText
            : ((staged.applied.appliedTextMask & ~effResetText & ~restoredToInlineText &
                effPresentText) |
               writtenText);

        if (newProps) {
          const uint64_t firstCommit =
              (staged.applied.firstStyledCommit > 0) ? staged.applied.firstStyledCommit : commitIndex;
#ifdef __ANDROID__
#ifndef NUC_RN_FULL
          staged.mirroredBorderPairs = fpReq.androidBorders.mirrored;
          if (staged.mirroredBorderPairs & AndroidBorderRoute::widths) {
            staged.projectedWidthSetters = true;
          }
#endif
          if (!isNew && kind == NUC_RN_KIND_TEXT_INPUT && staged.componentName == "AndroidTextInput" &&
              newProps->rawProps.isObject() && AndroidInputPadding::writesDrawable(
                  writtenLayout | effResetLayout | restoredToInlineLayout,
                  writtenVisual | effResetVisual | restoredToInlineVisual, newProps->rawProps)) {
            if (!surface.mountPairs) surface.mountPairs = std::make_shared<AndroidMountPairs>(surfaceId);
            surface.mountPairs->inputPadding.watch(*node, newProps);
          }
          prepareMount = staged.mountPair && surface.mountPairs && surface.mountPairs->index.tracks(*node);
          const auto* previous = (stats.needsPreallocPatch && !staged.mountPair && !isNew)
              ? preallocReplacement(surface.waitingPrealloc, tag, staged.firstSeenCommit,
                                    staged.lastAppliedProps, newProps)
              : nullptr;
#endif
          staged.lastAppliedProps = newProps;
          staged.applied.styleHash = patch.style_hash;
          staged.applied.setMasks(nextAppliedLayout, nextAppliedVisual, nextAppliedText);
          staged.applied.forcedNonCollapsable = wantNonCollapsable;
          if (nextAppliedLayout != 0 || nextAppliedVisual != 0 || nextAppliedText != 0 ||
              wantNonCollapsable) {
            staged.applied.firstStyledCommit = firstCommit;
          }

          const bool wantsSvgInvalidation =
              (rule != nullptr && (rule->flags & kTargetFlagInvalidateSvgOnColor) != 0) ||
              (rule == nullptr && kind == NUC_RN_KIND_SVG);
          if (wantsSvgInvalidation && (nextAppliedText & NUC_RN_TEXT_COLOR) != 0) {
            pending.stagedSvgInvalidations.push_back(tag);
          }

#ifdef __ANDROID__
          // Insert omits props for a preallocated FormsView. Coalesced commits
          // must replace its pending CSS with the full current style.
          // For Paragraph (NUC_RN_KIND_TEXT), rendered glyph attributes (color, fontSize,
          // fontWeight, lineHeight, fontFamily, letterSpacing) are serialized via ParagraphState
          // MapBuffer spans (matching `needTextRaw` in NucRnPropsFastPath.cpp); only ViewManager
          // layout/wrap props (`numberOfLines`, `ellipsizeMode`, `textAlign`, `selectable`) need
          // prealloc rawProps sync, avoiding redundant folly::dynamic + JNI calls on plain <Text>.
          if (stats.needsPreallocPatch && (prepareMount || staged.canStartPrealloc || previous)) {
            const uint64_t preallocLayout = androidPreallocLayout(nextAppliedLayout, prepareMount);
            constexpr uint64_t kAndroidPreallocParagraphTextMask =
                NUC_RN_TEXT_LINE_CLAMP | NUC_RN_TEXT_TEXT_WRAP_MODE |
                NUC_RN_TEXT_TEXT_OVERFLOW | NUC_RN_TEXT_TEXT_ALIGN | NUC_RN_TEXT_USER_SELECT;
            const uint64_t preallocText = (kind == NUC_RN_KIND_TEXT)
                ? (nextAppliedText & kAndroidPreallocParagraphTextMask)
                : nextAppliedText;
            SharedDynamic sharedDelta;
            if (nextAppliedVisual != 0 || preallocText != 0 || preallocLayout != 0) {
              const bool canDedupPrealloc =
                  patch.style_hash != 0 &&
                  stagedMeta.inlineStyleKeys.empty() &&
                  effInlineMasks.layoutMask == 0 &&
                  effInlineMasks.visualMask == 0 &&
                  effInlineMasks.textMask == 0 &&
                  impVisual == 0 &&
                  impText == 0;
              if (canDedupPrealloc) {
                PreallocDedupKey pKey{
                    .componentKind = kind,
                    .styleHash = patch.style_hash,
                    .preallocLayout = preallocLayout,
                    .preallocVisual = nextAppliedVisual,
                    .preallocText = preallocText,
                    .rulePtr = rule,
                    .baselinePtr = ((nextAppliedVisual & NUC_RN_VISUAL_VISIBILITY) != 0 ||
                                    (prepareMount && ((preallocLayout & kBorderWidthSidesMask) != 0 ||
                                                      (nextAppliedVisual & kBorderColorSidesMask) != 0)))
                        ? staged.baselineProps.get()
                        : nullptr,
                };
                auto pIt = stats.preallocPropsCache.find(pKey);
                if (pIt != stats.preallocPropsCache.end()) {
                  sharedDelta = pIt->second;
                } else {
                  folly::dynamic visualDelta = buildAndroidPreallocVisualDelta(
                      patch,
                      kind,
                      rule,
                      preallocLayout,
                      nextAppliedVisual,
                      preallocText,
                      staged.baselineProps,
                      effInlineMasks,
                      impVisual,
                      impText,
                      stagedMeta.inlineStyleKeys);
#ifndef NUC_RN_FULL
                  fpReq.projectAndroidBorders(visualDelta, nullptr);
#endif
                  if (!visualDelta.empty()) {
                    sharedDelta = std::make_shared<const folly::dynamic>(std::move(visualDelta));
                  }
                  stats.preallocPropsCache.emplace(pKey, sharedDelta);
                }
              } else {
                folly::dynamic visualDelta = buildAndroidPreallocVisualDelta(
                    patch,
                    kind,
                    rule,
                    preallocLayout,
                    nextAppliedVisual,
                    preallocText,
                    staged.baselineProps,
                    effInlineMasks,
                    impVisual,
                    impText,
                    stagedMeta.inlineStyleKeys);
#ifndef NUC_RN_FULL
                fpReq.projectAndroidBorders(visualDelta, nullptr);
#endif
                if (!visualDelta.empty()) {
                  sharedDelta = std::make_shared<const folly::dynamic>(std::move(visualDelta));
                }
              }
            }
            if (prepareMount) {
              mountCss = std::move(sharedDelta);
              mountResetVisual = fpReq.effResetVisual & ~nextAppliedVisual;
            } else if (sharedDelta || previous) {
              staged.canStartPrealloc = false;
              PendingPreallocPatch item{
                  .surfaceId = surfaceId,
                  .tag = tag,
                  .commitIndex = commitIndex,
                  .props = std::move(sharedDelta),
                  .generation = surface.preallocTarget.generation,
                  .firstSeenCommit = staged.firstSeenCommit,
                  .replaces = previous ? previous->commitIndex : 0,
                  .emitter = node->getEventEmitter(),
              };
              if (previous) {
                restoreAndroidPreallocKeys(
                    *previous, item, newProps, freshReactProps ? node->getProps() : nullptr,
                    staged.baselineProps);
              }
              if (isNew || previous) {
                pending.stagedPreallocPatches.push_back(std::move(item));
              } else {
                stats.firstStyles.push_back({&node->getFamily(), std::move(item)});
              }
            }
          }
#endif
        } else {
          // Even when no props were cloned (e.g. LiquidGlassView with only skipped backgroundColor),
          // keep applied masks accurate.
          staged.applied.setMasks(nextAppliedLayout, nextAppliedVisual, nextAppliedText);
          staged.applied.forcedNonCollapsable = wantNonCollapsable;
        }
      }
    }
#ifdef __ANDROID__
    // React may change inline props after all CSS was reset. In that case
    // there is no CSS clone, but the old reset must not overwrite the update.
    if (stats.needsPreallocPatch && !isNew && freshReactProps && !newProps &&
        (surface.mountPairs || !surface.waitingPrealloc.empty())) {
      const auto* current = findNodeState(surface, pending, tag);
      if (current && current->mountPair) {
        prepareMount = surface.mountPairs && surface.mountPairs->index.tracks(*node);
      } else if (current) {
        if (const auto* previous = preallocReplacement(
                surface.waitingPrealloc, tag, current->firstSeenCommit,
                current->lastAppliedProps, node->getProps())) {
          PendingPreallocPatch item{
              .surfaceId = surfaceId,
              .tag = tag,
              .commitIndex = commitIndex,
              .props = nullptr,
              .generation = surface.preallocTarget.generation,
              .firstSeenCommit = current->firstSeenCommit,
              .replaces = previous->commitIndex,
              .emitter = node->getEventEmitter(),
          };
          restoreAndroidPreallocKeys(
              *previous, item, nullptr, node->getProps(), current->baselineProps);
          pending.stagedPreallocPatches.push_back(std::move(item));
          // Only the winning commit may acknowledge the unmodified React props.
          ensureStagedNode(surface, pending, tag).lastAppliedProps = node->getProps();
        }
      }
    }
#endif
#ifdef NUC_RN_FULL
    // On a `yogaPassthrough` / `nativePaint` / `isIslandRoot` transition, always pass non-null
    // `props` into `node->clone(...)` so `YogaLayoutableShadowNode` resets
    // `yogaTreeHasBeenConfigured_` and reconfigures newly adopted Yoga children cleanly.
    if (cssViewModeChanged && !newProps) {
      newProps = node->getProps();
    }
#endif
  }
#ifdef NUC_RN_FULL
  else if (!isRootView && isDirtyIslandRoot && isFullEngineEnabled()) {
    if (const auto* cssNode = dynamic_cast<const CssViewShadowNode*>(node.get())) {
      const CssViewState& curSt = cssNode->stateDataOrDefault();
      NucRnCssViewMeta meta{};
      const bool gotMeta =
          getCssViewMetaCached(reg.engineLocked(), surfaceId, tag, cssViewMetaCache, meta);
      const bool wantIslandRoot = gotMeta ? (meta.is_taffy_island_root != 0u) : curSt.isIslandRoot;
      if (wantIslandRoot) {
        CssViewState nextSt = curSt;
        nextSt.initialized = true;
        nextSt.isIslandRoot = true;
        nextSt.yogaPassthrough = false;
        if (gotMeta) {
          nextSt.nativePaint = ((meta.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT) != 0u);
          nextSt.needsView = (meta.needs_view != 0u);
          nextSt.hasZIndex = ((meta.flags & NUC_RN_CSS_VIEW_FLAG_HAS_Z_INDEX) != 0u);
          nextSt.zIndex = meta.z_index;
        }
        nextSt.layoutVersion = curSt.layoutVersion + 1;
        if (!nextSt.measureCache) {
          nextSt.measureCache = std::make_shared<CssViewMeasureCache>();
        }
        if (curSt.yogaPassthrough && !newProps) {
          newProps = node->getProps();
        }
        newState = cssNode->makeNextState(std::move(nextSt));
      }
    }
  }
#endif

  auto result = finishClone();
#ifdef __ANDROID__
  if (prepareMount) {
    stats.mountOutputs.push_back({node, result, std::move(mountCss), mountResetVisual, mountSvgReset});
  }
#endif
  return result;
}

// The in-flight commit that this thread's `shadowTreeWillCommit` recorded last. React Native calls
// `shadowTreeDidCommit` on the same thread, from the same `ShadowTree::tryCommit`, with the root the commit hooks
// returned. A hook that runs after nucss's (Reanimated's applies animated props) may return a clone of nucss's
// root, so the root alone does not always identify the commit.
struct ThreadInFlightCommit {
  SurfaceId surfaceId{-1};
  uint64_t commitIndex{0};
};
thread_local ThreadInFlightCommit tlLastInFlightCommit;

// Releases the `awaitingDidCommit` protection on any prior in-flight commit owned by this thread
// (e.g. when a speculative `tryCommit` aborted before `shadowTreeDidCommit`). Must be called under
// `reg.mutex()`.
void clearPreviousThreadInFlightLocked(NucRnRegistry& reg) noexcept {
  if (tlLastInFlightCommit.surfaceId < 0) {
    return;
  }
  auto sIt = reg.surfaces_.find(tlLastInFlightCommit.surfaceId);
  if (sIt != reg.surfaces_.end()) {
    for (auto& entry : sIt->second.inFlightCommits) {
      if (entry && entry->commitIndex == tlLastInFlightCommit.commitIndex) {
        entry->awaitingDidCommit = false;
        break;
      }
    }
  }
  tlLastInFlightCommit = ThreadInFlightCommit{};
}

// Attaches the layout counters this thread accumulated since its last commit boundary to the commit
// they belong to. Must be called under `reg.mutex()`; the log line is emitted by the caller after
// unlocking.
void attachThreadLayoutCountersLocked(NucRnRegistry& reg, std::string& outLog) {
  uint64_t layoutCommitIndex = 0;
  const LayoutPhaseCounters counters = NucRnPhaseMetrics::takeLocal(layoutCommitIndex);
  if (layoutCommitIndex == 0 || !counters.any()) {
    return;
  }
  reg.attachLayoutCountersLocked(layoutCommitIndex, counters);
  outLog = NucRnPhaseMetrics::formatLayoutLine(layoutCommitIndex, counters);
}

void fillCommitCountSample(
    CommitMetricsSample& sample,
    SurfaceState& surface,
    const PendingCommitState& pending,
    size_t newNodes) noexcept {
  sample.newNodes = static_cast<uint32_t>(newNodes);
  sample.removedNodes = static_cast<uint32_t>(pending.removedTags.size());
  sample.upsertedNodes = static_cast<uint32_t>(pending.upsertedTags.size());
  sample.undoOps = static_cast<uint32_t>(pending.undoOps.size());
  sample.pendingMetaSweepIterations = surface.pendingMetaSweepIterations;
  surface.pendingMetaSweepIterations = 0;
}

} // namespace

#ifdef NUC_RN_FULL
PendingCommitState* NucRnRegistry::activateLayoutCommitLocked(SurfaceId surfaceId) {
  auto it = surfaces_.find(surfaceId);
  if (it == surfaces_.end()) return nullptr;
  auto& surface = it->second;
  return activateLayoutCommit(
      surface.inFlightCommits,
      tlLastInFlightCommit.surfaceId == surfaceId ? tlLastInFlightCommit.commitIndex : 0,
      [&](PendingCommitState& active) { rollbackCommitEngineOpsLocked(surfaceId, surface, active); },
      [&](PendingCommitState& pending) {
        // The original transaction was consumed by rollback. The replay is
        // speculative too, so another layout or the winner can undo it again.
        pending.motionTxnId = nuc_rn_motion_begin_commit(engineLocked(), surfaceId);
        replayCommitEngineOpsLocked(surfaceId, surface, pending);
      });
}
#endif

void NucRnCommitHook::commitHookWasRegistered(const UIManager& /*uiManager*/) noexcept {
  NucRnRuntime::logLine("[nucss-rn] commit hook registered");
}

void NucRnCommitHook::commitHookWasUnregistered(const UIManager& /*uiManager*/) noexcept {
  NucRnRuntime::logLine("[nucss-rn] commit hook unregistered");
}

RootShadowNode::Unshared NucRnCommitHook::shadowTreeWillCommit(
    const ShadowTree& shadowTree,
    const RootShadowNode::Shared& oldRootShadowNode,
    const RootShadowNode::Unshared& newRootShadowNode,
    const ShadowTreeCommitOptions& /*commitOptions*/) noexcept {
  if (!newRootShadowNode) {
    if (tlLastInFlightCommit.surfaceId >= 0) {
      auto& reg = NucRnRegistry::instance();
      std::lock_guard<std::mutex> lock(reg.mutex());
      clearPreviousThreadInFlightLocked(reg);
    }
    return newRootShadowNode;
  }

  const SurfaceId surfaceId = shadowTree.getSurfaceId();
#ifdef __ANDROID__
  const auto mountingCoordinator = shadowTree.getMountingCoordinator();
  std::shared_ptr<AndroidMountPairs> pairs;
  std::vector<MountOutput> mountOutputs;
  std::vector<FirstPreallocStyle> firstStyles;
  std::vector<const ShadowNodeFamily*> firstStyleBranches;
#endif
  const double motionNowMs = NucRnMotion::nowMs();
  std::string deferredLog;
  std::string deferredLayoutLog;
  std::vector<Tag> deferredSvgInvalidations;
  std::vector<Tag> deferredRemovedMotionTags;
  [[maybe_unused]] bool followUp = false;
  NucRnMotionSchedule motionSchedule{};
  motionSchedule.struct_size = sizeof(NucRnMotionSchedule);
  uint64_t motionScheduleSeq = 0;
  bool hasMotionSchedule = false;
  RootShadowNode::Unshared resultRoot = newRootShadowNode;

  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());

    clearPreviousThreadInFlightLocked(reg);
    const bool phaseMetricsOn = NucRnPhaseMetrics::instance().isEnabled();
    if (phaseMetricsOn) {
      attachThreadLayoutCountersLocked(reg, deferredLayoutLog);
    }

    const double t0 = nowUs();
    auto& surface = surfaceId >= 0 ? reg.surfaces_[surfaceId] : reg.surfaces_[0];

#ifdef __ANDROID__
    reg.bindPreallocTargetLocked(surfaceId, surface, mountingCoordinator);
    pairs = surface.mountPairs;
#endif

    // B2: Prune any expired speculative commits first.
    reg.pruneExpiredInFlightLocked(surfaceId, surface);

    // B2: If an in-flight commit ALREADY won in Fabric (`resultRoot == oldRootShadowNode`) before
    // its shadowTreeDidCommit ran, finalize it now instead of rolling it back!
    if (oldRootShadowNode) {
      for (size_t i = 0; i < surface.inFlightCommits.size(); ++i) {
        auto& entry = surface.inFlightCommits[i];
        if (entry && samePreallocOwner(entry->resultRoot, oldRootShadowNode)) {
          followUp = reg.finalizePendingCommitLocked(
              surfaceId, surface, i, deferredSvgInvalidations, &deferredRemovedMotionTags);
          break;
        }
      }
    }

    // Roll back any competing speculative commit that currently owns NucRnEngine's live state,
    // while keeping live competing entries in inFlightCommits in case one wins uniqueRevisionLock.
    for (auto& entry : surface.inFlightCommits) {
      if (entry && entry->activeInEngine) {
        reg.rollbackCommitEngineOpsLocked(surfaceId, surface, *entry);
      }
    }

    const uint64_t commitIndex = ++reg.commitCounter_;
    NucRnPhaseMetrics::localCommitIndex() = commitIndex;
    auto pending = std::make_unique<PendingCommitState>();
    pending->commitIndex = commitIndex;
    pending->engineEpoch = surface.engineEpoch;
    pending->oldRoot = oldRootShadowNode;
    // Start transactional motion snapshot before any engine mutations (O(1) returns 0 when idle).
    pending->motionTxnId = nuc_rn_motion_begin_commit(reg.engineLocked(), surfaceId);

    // Snapshot declarative target registry once per commit (lock-free during diffWalk & applyClones).
    const auto targetTable = NucRnTargetRegistry::instance().snapshot();

    // Phase 1: Incremental diff walk with oldNode == newNode O(1) subtree skip.
    DiffContext diffCtx;
    diffCtx.surfaceId = surfaceId;
    diffCtx.commitIndex = commitIndex;
    diffCtx.disableSkip = reg.isDisableSkip();
    diffCtx.targetTable = targetTable.get();
    diffCtx.pending = pending.get();
#if defined(__ANDROID__) && !defined(NUC_RN_FULL)
    // Only delta rawProps are a separate delivery channel. Props 1.5
    // may replay the accumulated map into typed fields and exclusive
    // Props 2.0 reads typed fields directly. With an RTL root RN also
    // rewrites Yoga edges to start/end.
    const auto& rootProps = newRootShadowNode->getConcreteProps();
    diffCtx.rtlRoot = rootProps.layoutConstraints.layoutDirection == LayoutDirection::RightToLeft;
    diffCtx.swapRtlBorders = rootProps.layoutContext.swapLeftAndRightInRTL &&
        !ReactNativeFeatureFlags::enableAccumulatedUpdatesInRawPropsAndroid();
#endif
    const size_t pendingMetaCount = surface.pendingMeta.nodeCount();
    if (oldRootShadowNode == nullptr) {
      const size_t initialHint = std::max<size_t>(64, pendingMetaCount * 2);
      pending->stagedNodes.reserve(initialHint);
      diffCtx.seenTags.reserve(initialHint);
      diffCtx.newNodeTags.reserve(initialHint);
      pending->undoOps.reserve(initialHint);
    } else if (pendingMetaCount >= 32) {
      pending->stagedNodes.reserve(pendingMetaCount);
      diffCtx.seenTags.reserve(pendingMetaCount);
      diffCtx.newNodeTags.reserve(pendingMetaCount);
      pending->undoOps.reserve(pendingMetaCount);
    }
    diffWalk(reg, surface, oldRootShadowNode, newRootShadowNode, 0, diffCtx);

    for (const auto& removed : diffCtx.removedRoots) {
      removeSubtreeStaged(
          reg,
          surface,
          surfaceId,
          removed,
          diffCtx.seenTags,
          *pending,
          diffCtx.treeOrMetaChanged);
    }
    const double t1 = nowUs();

    // Phase 2: Incremental Rust cascade for this surfaceId ONLY when needed.
    FlatTagMap<OwnedStylePatch> changedPatches;
    const size_t patchHint = std::max(diffCtx.newNodeTags.size(), pendingMetaCount);
    if (patchHint >= 64) {
      changedPatches.reserve(patchHint);
    }
    if (diffCtx.treeOrMetaChanged || surface.needsEngineCommit) {
      auto* eng = reg.engineLocked();
      nuc_rn_set_now_ms(eng, motionNowMs);
      PatchCollector collector{changedPatches, diffCtx};
      nuc_rn_commit(eng, surfaceId, collectPatchCallback, &collector);
      nuc_rn_motion_get_schedule(eng, motionNowMs, &motionSchedule);
      motionScheduleSeq = NucRnMotion::instance().nextScheduleSeq();
      hasMotionSchedule = true;
      surface.needsEngineCommit = false;
    }

#ifdef __ANDROID__
    if (!diffCtx.directionRoots.empty()) revisitInheritedInputs(surface, diffCtx);
#endif

    // Replacing a font can leave the Rust stylesheet and every CSS family string unchanged.
    // Keep this pending until the winning Fabric commit sees the new aliases.
    if (surface.fontAliasesDirty) {
      for (const auto& [tag, node] : surface.committedNodes) {
        if (!(node.applied.appliedTextMask & NUC_RN_TEXT_FONT_FAMILY) ||
            pending->removedTags.contains(tag)) {
          continue;
        }
        diffCtx.reapplyTags.insert(tag);
#ifdef NUC_RN_FULL
        const auto* parent = findNodeState(surface, *pending, node.parent);
        if (parent && parent->componentKind == NUC_RN_KIND_CSS_VIEW) {
          diffCtx.dirtyForeignLeafCandidates.emplace_back(tag, node.parent);
        }
#endif
      }
    }

    // Track `pointer-events: auto` overrides and promote `pointer-events: none` ancestors to
    // RN `pointerEvents="box-none"` (zero overhead when no `pointer-events: auto` override exists).
    // Staged strictly in `PendingCommitState` so speculative commit rollbacks never corrupt surface.
    bool anyAutoPatch = false;
    for (const auto& [ptag, owned] : changedPatches) {
      if ((owned.patch.present_visual_mask & NUC_RN_VISUAL_POINTER_EVENTS) != 0 &&
          owned.patch.pointer_events == NUC_RN_POINTER_EVENTS_AUTO) {
        anyAutoPatch = true;
        break;
      }
    }
    if (anyAutoPatch || !surface.pointerAutoOverrideTags.empty() ||
        !surface.pointerBoxNonePromotedTags.empty()) {
      std::unordered_set<Tag> nextAutoOverrides = surface.pointerAutoOverrideTags;
      for (Tag removedTag : pending->removedTags) {
        nextAutoOverrides.erase(removedTag);
      }
      for (const auto& [ptag, owned] : changedPatches) {
        if ((owned.patch.present_visual_mask & NUC_RN_VISUAL_POINTER_EVENTS) != 0 &&
            owned.patch.pointer_events == NUC_RN_POINTER_EVENTS_AUTO) {
          nextAutoOverrides.insert(ptag);
        } else {
          nextAutoOverrides.erase(ptag);
        }
      }
      std::unordered_set<Tag> nextPromoted;
      for (Tag autoTag : nextAutoOverrides) {
        const auto* childState = findNodeState(surface, *pending, autoTag);
        if (childState == nullptr) {
          continue;
        }
        Tag cur = childState->parent;
        int guard = 0;
        while (cur > 0 && guard < 256) {
          bool isNone = false;
          auto chIt = changedPatches.find(cur);
          if (chIt != changedPatches.end()) {
            isNone = ((chIt->second.patch.present_visual_mask & NUC_RN_VISUAL_POINTER_EVENTS) != 0 &&
                      chIt->second.patch.pointer_events == NUC_RN_POINTER_EVENTS_NONE);
          } else {
            NucRnStylePatch ancPatch{};
            if (nuc_rn_get_resolved(reg.engineLocked(), surfaceId, cur, &ancPatch) != 0) {
              isNone = ((ancPatch.present_visual_mask & NUC_RN_VISUAL_POINTER_EVENTS) != 0 &&
                        ancPatch.pointer_events == NUC_RN_POINTER_EVENTS_NONE);
            }
          }
          if (isNone) {
            nextPromoted.insert(cur);
          }
          const auto* st = findNodeState(surface, *pending, cur);
          if (st == nullptr) {
            break;
          }
          cur = st->parent;
          guard++;
        }
      }
      for (Tag t : nextPromoted) {
        if (surface.pointerBoxNonePromotedTags.find(t) == surface.pointerBoxNonePromotedTags.end()) {
          diffCtx.reapplyTags.insert(t);
        }
      }
      for (Tag t : surface.pointerBoxNonePromotedTags) {
        if (nextPromoted.find(t) == nextPromoted.end() &&
            !pending->removedTags.contains(t)) {
          diffCtx.reapplyTags.insert(t);
        }
      }
      pending->stagedPointerAutoOverrideTags = std::move(nextAutoOverrides);
      pending->stagedPointerBoxNonePromotedTags = std::move(nextPromoted);
      pending->pointerPromotionUpdated = true;
    }

    // Re-evaluate surviving tags from any rolled-back speculative commit (including tags whose
    // CSS properties were completely cleared where nuc_rn_get_resolved returns 0).
    for (Tag abortedTag : surface.pendingReapplyTags) {
      if (pending->removedTags.contains(abortedTag)) {
        continue;
      }
      if (changedPatches.find(abortedTag) == changedPatches.end()) {
        diffCtx.reapplyTags.insert(abortedTag);
      }
    }

#ifdef NUC_RN_FULL
    FlatTagMap<CachedCssViewMeta> cssViewMetaCache;
    if (isFullEngineEnabled()) {
      NucRnEngine* eng = reg.engineLocked();
      if (diffCtx.dirtyCssViewCandidates.size() >= 64) {
        cssViewMetaCache.reserve(diffCtx.dirtyCssViewCandidates.size());
      }
      for (Tag ctag : diffCtx.dirtyCssViewCandidates) {
        if (pending->removedTags.contains(ctag)) {
          continue;
        }
        NucRnCssViewMeta meta{};
        if (getCssViewMetaCached(eng, surfaceId, ctag, cssViewMetaCache, meta) &&
            (meta.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH) != 0u) {
          continue;
        }
        // Unstyled `<CssView>` nodes start in `YogaPassthrough` with `state_ == nullptr` and may
        // not appear in `changedPatches`. Ensure any non-passthrough candidate runs through
        // `applyClones` so its `CssViewState` transitions cleanly into Taffy mode.
        if (changedPatches.find(ctag) == changedPatches.end()) {
          diffCtx.reapplyTags.insert(ctag);
        }
        const Tag rootTag =
            findEnclosingIslandRootTag(eng, surfaceId, surface, *pending, cssViewMetaCache, ctag);
        if (rootTag > 0) {
          diffCtx.dirtyIslandRootTags.insert(rootTag);
        }
      }
      for (const auto& [leafTag, parentTag] : diffCtx.dirtyForeignLeafCandidates) {
        if (pending->removedTags.contains(leafTag) || pending->removedTags.contains(parentTag)) {
          continue;
        }
        const Tag rootTag = findEnclosingIslandRootTag(
            eng, surfaceId, surface, *pending, cssViewMetaCache, parentTag);
        if (rootTag > 0) {
          markForeignLeafDirty(eng, surfaceId, leafTag, pending.get());
          diffCtx.dirtyIslandRootTags.insert(rootTag);
        }
      }
      for (const auto& [ptag, owned] : changedPatches) {
        if (pending->removedTags.contains(ptag)) {
          continue;
        }
        const auto* st = findNodeState(surface, *pending, ptag);
        if (st == nullptr) {
          continue;
        }
        const uint64_t layoutDelta =
            owned.patch.changed_layout_mask | owned.patch.reset_layout_mask;
        if (st->componentKind == NUC_RN_KIND_CSS_VIEW) {
          NucRnCssViewMeta meta{};
          const bool gotMeta = getCssViewMetaCached(eng, surfaceId, ptag, cssViewMetaCache, meta);
          if (gotMeta && (meta.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH) != 0u) {
            continue;
          }
          bool cssLayoutDirty = (layoutDelta != 0u) || (gotMeta && meta.layout_dirty != 0u);
          if (cssLayoutDirty) {
            const Tag rootTag = findEnclosingIslandRootTag(
                eng, surfaceId, surface, *pending, cssViewMetaCache, ptag);
            if (rootTag > 0) {
              diffCtx.dirtyIslandRootTags.insert(rootTag);
            }
          }
        } else if (st->parent > 0) {
          const uint64_t textDelta =
              (owned.patch.changed_text_mask | owned.patch.reset_text_mask) &
              kGeometryAffectingTextMask;
          if ((layoutDelta | textDelta) != 0u) {
            const auto* parentSt = findNodeState(surface, *pending, st->parent);
            if (parentSt != nullptr && parentSt->componentKind == NUC_RN_KIND_CSS_VIEW) {
              const Tag rootTag = findEnclosingIslandRootTag(
                  eng, surfaceId, surface, *pending, cssViewMetaCache, st->parent);
              if (rootTag > 0) {
                markForeignLeafDirty(eng, surfaceId, ptag, pending.get());
                diffCtx.dirtyIslandRootTags.insert(rootTag);
              }
            }
          }
        }
      }
      for (const auto& [ltag, gen] : surface.pendingLayoutDirtyTags.tags) {
        if (pending->removedTags.contains(ltag)) {
          continue;
        }
        pending->emittedLayoutDirtyTags.emplace_back(ltag, gen);
        const Tag rootTag =
            findEnclosingIslandRootTag(eng, surfaceId, surface, *pending, cssViewMetaCache, ltag);
        if (rootTag > 0 && !pending->removedTags.contains(rootTag)) {
          diffCtx.dirtyIslandRootTags.insert(rootTag);
        }
      }
      for (Tag rtag : diffCtx.reapplyTags) {
        if (pending->removedTags.contains(rtag)) {
          continue;
        }
        const auto* st = findNodeState(surface, *pending, rtag);
        if (st != nullptr && st->componentKind == NUC_RN_KIND_CSS_VIEW) {
          NucRnCssViewMeta meta{};
          if (getCssViewMetaCached(eng, surfaceId, rtag, cssViewMetaCache, meta) &&
              (meta.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH) == 0u &&
              meta.layout_dirty != 0u) {
            const Tag rootTag = findEnclosingIslandRootTag(
                eng, surfaceId, surface, *pending, cssViewMetaCache, rtag);
            if (rootTag > 0 && !pending->removedTags.contains(rootTag)) {
              diffCtx.dirtyIslandRootTags.insert(rootTag);
            }
          }
        }
      }

      // Ensure direct children of `YogaBlock` parents (including unstyled `<ScrollView>` carrying
      // RN's default `flexGrow: 1, flexShrink: 1`) enter `reapplyTags` BEFORE `dirtyPathTags` is
      // constructed so `applyClones` always suppresses on mount/transition and restores on exit.
      for (const auto& [childTag, parentTag] : diffCtx.flexItemChildCandidates) {
        if (pending->removedTags.contains(childTag) || pending->removedTags.contains(parentTag)) {
          continue;
        }
        if (changedPatches.find(childTag) != changedPatches.end()) {
          continue;
        }
        NucRnCssViewMeta pMeta{};
        if (getCssViewMetaCached(eng, surfaceId, parentTag, cssViewMetaCache, pMeta) &&
            isMetaYogaBlock(pMeta)) {
          diffCtx.reapplyTags.insert(childTag);
        }
      }
      auto queueYogaBlockChildrenForParent = [&](Tag ptag) {
        if (pending->removedTags.contains(ptag)) {
          return;
        }
        const auto* pst = findNodeState(surface, *pending, ptag);
        if (pst == nullptr || pst->componentKind != NUC_RN_KIND_CSS_VIEW || !pst->children ||
            pst->children->empty()) {
          return;
        }
        NucRnCssViewMeta pMeta{};
        const bool gotMeta = getCssViewMetaCached(eng, surfaceId, ptag, cssViewMetaCache, pMeta);
        const bool nowBlock = gotMeta && isMetaYogaBlock(pMeta);
        for (Tag ctag : *pst->children) {
          if (pending->removedTags.contains(ctag) ||
              changedPatches.find(ctag) != changedPatches.end()) {
            continue;
          }
          const auto* cst = findNodeState(surface, *pending, ctag);
          if (cst == nullptr || cst->componentKind == NUC_RN_KIND_TEXT_SPAN) {
            continue;
          }
          if (nowBlock) {
            // New children with inline flex-item props were already captured in
            // `flexItemChildCandidates` during `diffWalk`; here handle existing children when a
            // parent transitions `flex/Taffy -> YogaBlock`.
            if (!diffCtx.newNodeTags.contains(ctag) &&
                (cst->applied.appliedLayoutMask & kYogaBlockChildFlexItemMask) !=
                    kYogaBlockChildFlexItemMask &&
                (!cst->baselineProps || hasNonDefaultFlexItemYogaStyle(cst->baselineProps))) {
              diffCtx.reapplyTags.insert(ctag);
            }
          } else if ((cst->applied.appliedLayoutMask & kYogaBlockChildFlexItemMask) != 0) {
            diffCtx.reapplyTags.insert(ctag);
          }
        }
      };
      for (Tag ctag : diffCtx.dirtyCssViewCandidates) {
        queueYogaBlockChildrenForParent(ctag);
      }
      for (const auto& [ptag, _] : changedPatches) {
        queueYogaBlockChildrenForParent(ptag);
      }
    }
#endif
    const double t2 = nowUs();

#ifdef __ANDROID__
    for (auto& node : diffCtx.pendingMountInputs) {
      const auto tag = node->getTag();
      if (!diffCtx.reapplyTags.contains(tag) && changedPatches.find(tag) == changedPatches.end() &&
          !diffCtx.rejectedViewBaselines.contains(tag)) {
        mountOutputs.push_back({node, node, {}});
      }
    }
#endif
    pending->newNodeTags = std::move(diffCtx.newNodeTags);

    // Phase 3: Early exit when nothing changed and nothing needs re-apply.
    if (changedPatches.empty() && diffCtx.reapplyTags.empty()
#ifdef NUC_RN_FULL
        && diffCtx.dirtyIslandRootTags.empty()
#endif
    ) {
      const double t3 = nowUs();
      const uint32_t totalNodes =
          static_cast<uint32_t>(surface.committedNodes.size() + pending->newNodeTags.size());

      CommitMetricsSample sample{};
      sample.commitIndex = commitIndex;
      sample.surfaceId = surfaceId;
      sample.totalNodes = totalNodes;
      sample.visitedNodes = diffCtx.visitedNodes;
      sample.skippedSubtrees = diffCtx.skippedSubtrees;
      sample.changedNodes = 0;
      sample.propsCloned = 0;
      sample.fastPathCloned = 0;
      sample.diffWalkUs = t1 - t0;
      sample.engineUs = t2 - t1;
      sample.cloneUs = 0.0;
      sample.totalUs = t3 - t0;
      sample.wasSkippedFastPath = (oldRootShadowNode != nullptr && diffCtx.skippedSubtrees > 0);
      fillCommitCountSample(sample, surface, *pending, pending->newNodeTags.size());
      reg.recordMetricsLocked(sample);

      pending->resultRoot = resultRoot;
      pending->activeInEngine = true;
      pending->awaitingDidCommit =
          HasShadowTreeDidCommit<facebook::react::UIManagerCommitHook>::value;
      pending->willCommitTime = std::chrono::steady_clock::now();
      tlLastInFlightCommit = ThreadInFlightCommit{.surfaceId = surfaceId, .commitIndex = commitIndex};
      surface.inFlightCommits.push_back(std::move(pending));

      if (commitIndex <= 5 || phaseMetricsOn) {
        char buf[256];
        std::snprintf(
            buf,
            sizeof(buf),
            "[nucss-rn] commit #%llu surface=%d nodes=%u visited=%u skipped=%u changed=0 cloned=0 total=%.1fus (skip-fast-path)",
            static_cast<unsigned long long>(commitIndex),
            surfaceId,
            sample.totalNodes,
            sample.visitedNodes,
            sample.skippedSubtrees,
            sample.totalUs);
        deferredLog = buf;
      }
    } else {
      // Build dirtyPathTags: only nodes on ancestor chains from changed/reapply tags to root.
      const size_t approxChanged = changedPatches.size() + diffCtx.reapplyTags.size();
      FlatTagSet dirtyPathTags;
      if (approxChanged >= 64) {
        dirtyPathTags.reserve(approxChanged + 64);
        pending->stagedNodes.reserve(
            std::max(pending->stagedNodes.size(), approxChanged));
      }
      auto markAncestors = [&](Tag startTag) {
        Tag cur = startTag;
        int guard = 0;
        while (cur > 0 && guard < 256) {
          if (!dirtyPathTags.insert(cur).second) {
            break;
          }
          const auto* st = findNodeState(surface, *pending, cur);
          if (st == nullptr) {
            break;
          }
          cur = st->parent;
          guard++;
        }
      };
      for (const auto& [tag, _] : changedPatches) {
        markAncestors(tag);
      }
      for (Tag tag : diffCtx.reapplyTags) {
        markAncestors(tag);
      }
#ifdef NUC_RN_FULL
      for (Tag rootTag : diffCtx.dirtyIslandRootTags) {
        markAncestors(rootTag);
      }
#endif
      dirtyPathTags.insert(newRootShadowNode->getTag());

      CloneStats cloneStats(diffCtx.rejectedViewBaselines);
#ifdef __ANDROID__
      cloneStats.rtlRoot = newRootShadowNode->getConcreteProps().layoutConstraints.layoutDirection ==
          LayoutDirection::RightToLeft;
#ifndef NUC_RN_FULL
      cloneStats.swapRtlBorders = diffCtx.swapRtlBorders;
#endif
      cloneStats.mountOutputs = std::move(mountOutputs);
      cloneStats.needsPreallocPatch = needsPreallocDelta(
          ReactNativeFeatureFlags::disableViewPreallocationAndroid(),
          ReactNativeFeatureFlags::enableAccumulatedUpdatesInRawPropsAndroid());
#endif

      auto clonedRoot = applyClones(
          reg,
          surface,
          *pending,
          *targetTable,
          pending->stagedPointerBoxNonePromotedTags,
          newRootShadowNode,
          surfaceId,
          commitIndex,
          dirtyPathTags,
          changedPatches,
          diffCtx.reapplyTags,
#ifdef __ANDROID__
          diffCtx.freshReactTags,
#endif
          pending->newNodeTags,
          diffCtx.exactPristineNewTags,
#ifdef NUC_RN_FULL
          diffCtx.dirtyIslandRootTags,
          cssViewMetaCache,
#endif
          cloneStats);

      const double t3 = nowUs();
      const uint32_t totalNodes =
          static_cast<uint32_t>(surface.committedNodes.size() + pending->newNodeTags.size());

      CommitMetricsSample sample{};
      sample.commitIndex = commitIndex;
      sample.surfaceId = surfaceId;
      sample.totalNodes = totalNodes;
      sample.visitedNodes = diffCtx.visitedNodes;
      sample.skippedSubtrees = diffCtx.skippedSubtrees;
      sample.changedNodes = static_cast<uint32_t>(changedPatches.size());
      sample.propsCloned = cloneStats.propsCloned;
      sample.fastPathCloned = cloneStats.fastPathCloned;
      sample.diffWalkUs = t1 - t0;
      sample.engineUs = t2 - t1;
      sample.cloneUs = t3 - t2;
      sample.totalUs = t3 - t0;
      sample.wasSkippedFastPath = false;
      fillCommitCountSample(sample, surface, *pending, pending->newNodeTags.size());
      reg.recordMetricsLocked(sample);

      for (const auto& [tag, _] : changedPatches) {
        pending->emittedPatchTags.insert(tag);
      }
      for (Tag tag : diffCtx.reapplyTags) {
        pending->emittedPatchTags.insert(tag);
      }

      resultRoot = std::static_pointer_cast<RootShadowNode>(
          std::const_pointer_cast<ShadowNode>(clonedRoot));

#ifdef __ANDROID__
      pairs = surface.mountPairs;
      mountOutputs = std::move(cloneStats.mountOutputs);
      firstStyles = std::move(cloneStats.firstStyles);
      firstStyleBranches = std::move(cloneStats.firstStyleBranches);
      if constexpr (NucRnRegistry::needsPulledPrealloc) {
        if (!pending->stagedPreallocPatches.empty()) reg.notePreallocLocked(surfaceId, surface);
      }
#endif
      pending->resultRoot = resultRoot;
      pending->activeInEngine = true;
      pending->awaitingDidCommit =
          HasShadowTreeDidCommit<facebook::react::UIManagerCommitHook>::value;
      pending->willCommitTime = std::chrono::steady_clock::now();
      tlLastInFlightCommit = ThreadInFlightCommit{.surfaceId = surfaceId, .commitIndex = commitIndex};
      surface.inFlightCommits.push_back(std::move(pending));

#ifndef NDEBUG
      const bool emittedCommitLog =
          (commitIndex <= 10 || cloneStats.propsCloned > 0 || phaseMetricsOn);
#else
      const bool emittedCommitLog = (commitIndex <= 10 || phaseMetricsOn);
#endif
      if (emittedCommitLog) {
        char buf[320];
        std::snprintf(
            buf,
            sizeof(buf),
            "[nucss-rn] commit #%llu surface=%d nodes=%u visited=%u skipped=%u changed=%u cloned=%u fast=%u | walk=%.1fus engine=%.1fus clone=%.1fus total=%.1fus",
            static_cast<unsigned long long>(commitIndex),
            surfaceId,
            sample.totalNodes,
            sample.visitedNodes,
            sample.skippedSubtrees,
            sample.changedNodes,
            sample.propsCloned,
            sample.fastPathCloned,
            sample.diffWalkUs,
            sample.engineUs,
            sample.cloneUs,
            sample.totalUs);
        deferredLog = buf;
      }
      if (NucRnMotionStats::instance().isEnabled()) {
        NucRnMotionStats::instance().recordCommitHook(
            sample.totalUs,
            sample.diffWalkUs,
            sample.engineUs,
            sample.cloneUs,
            sample.propsCloned,
            emittedCommitLog);
      }
    }
  }

#ifdef __ANDROID__
  // Install and prepare before returning the root. Even a synchronous pull
  // can precede didCommit. No registry lock across MountingCoordinator calls.
  if (pairs && mountingCoordinator) {
    pairs->attach(mountingCoordinator, pairs);
    for (const auto& output : mountOutputs) pairs->prepare(output);
  }
  // Check only the first style on an existing FormsView. If the family is
  // already in the pulled tree, Fabric will issue UpdateProps for this
  // change, even if Insert is pending. Keep Fabric locks outside ours.
  if (!firstStyles.empty() && mountingCoordinator) {
    const auto base = mountingCoordinator->getBaseRevision().rootShadowNode;
    filterFirstPreallocStyles(base, firstStyleBranches, firstStyles);
    if (!firstStyles.empty()) {
      auto& reg = NucRnRegistry::instance();
      std::lock_guard<std::mutex> lock(reg.mutex());
      auto it = reg.surfaces_.find(surfaceId);
      const auto& first = firstStyles.front().patch;
      if (it != reg.surfaces_.end() && it->second.preallocTarget.generation == first.generation) {
        auto& surface = it->second;
        for (auto& entry : surface.inFlightCommits) {
          if (!entry || entry->commitIndex != first.commitIndex ||
              !samePreallocOwner(entry->resultRoot, resultRoot)) continue;
          for (auto& candidate : firstStyles) {
            entry->stagedPreallocPatches.push_back(std::move(candidate.patch));
          }
          if constexpr (NucRnRegistry::needsPulledPrealloc) reg.notePreallocLocked(surfaceId, surface);
          break;
        }
      }
    }
  }
#endif

#ifdef NUC_RN_FULL
  if (followUp) scheduleCssViewFollowUpCommit(surfaceId);
#endif
  // Req #4: SVG invalidation enqueue, motion schedule update & logging run strictly OUTSIDE registryMutex_.
  if (hasMotionSchedule) {
    NucRnMotion::instance().updateSchedule(motionSchedule, motionScheduleSeq);
  }
  for (Tag removedTag : deferredRemovedMotionTags) {
    NucRnMotion::instance().enqueueCleanupEvent(surfaceId, removedTag);
  }
  if (!deferredSvgInvalidations.empty()) {
    NucRnRegistry::instance().enqueueSvgInvalidations(surfaceId, deferredSvgInvalidations);
  }
  if (!deferredLayoutLog.empty()) {
    NucRnRuntime::logLine(deferredLayoutLog);
  }
  if (!deferredLog.empty()) {
    NucRnRuntime::logLine(deferredLog);
  }
  return resultRoot;
}

namespace detail {

void finalizeCommittedRoot(
    SurfaceId surfaceId,
    const RootShadowNode::Shared& rootShadowNode,
    bool fromDidCommit) noexcept {
  if (!rootShadowNode) {
    if (fromDidCommit && tlLastInFlightCommit.surfaceId >= 0) {
      auto& reg = NucRnRegistry::instance();
      std::lock_guard<std::mutex> lock(reg.mutex());
      clearPreviousThreadInFlightLocked(reg);
    }
    return;
  }
  std::vector<Tag> svgInvalidations;
  std::vector<Tag> removedMotionTags;
  [[maybe_unused]] bool followUp = false;
  std::string layoutLog;

  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());

    // `shadowTreeDidCommit` runs after this thread laid out the commit: attach its layout counters.
    if (fromDidCommit && NucRnPhaseMetrics::instance().isEnabled()) {
      attachThreadLayoutCountersLocked(reg, layoutLog);
    }

    auto sIt = reg.surfaces_.find(surfaceId);
    if (sIt == reg.surfaces_.end()) {
      if (fromDidCommit) {
        clearPreviousThreadInFlightLocked(reg);
      }
      return;
    }
    auto& surface = sIt->second;

    // Match rootShadowNode against tracked in-flight commits. If already finalized in a
    // subsequent willCommit or unmatched, do NOT finalize an unrelated speculative commit.
    bool matched = false;
    for (size_t i = 0; i < surface.inFlightCommits.size(); ++i) {
      auto& entry = surface.inFlightCommits[i];
      if (entry && samePreallocOwner(entry->resultRoot, rootShadowNode)) {
        followUp = reg.finalizePendingCommitLocked(
            surfaceId, surface, i, svgInvalidations, &removedMotionTags);
        matched = true;
        break;
      }
    }
    // A later commit hook replaced nucss's root: the commit is the one this thread's
    // `shadowTreeWillCommit` recorded (`shadowTreeDidCommit` runs in the same `tryCommit`).
    if (!matched && fromDidCommit && tlLastInFlightCommit.surfaceId == surfaceId) {
      for (size_t i = 0; i < surface.inFlightCommits.size(); ++i) {
        auto& entry = surface.inFlightCommits[i];
        if (entry && entry->commitIndex == tlLastInFlightCommit.commitIndex) {
          entry->resultRoot = rootShadowNode;
          followUp = reg.finalizePendingCommitLocked(
              surfaceId, surface, i, svgInvalidations, &removedMotionTags);
          break;
        }
      }
    }
    if (fromDidCommit) {
      clearPreviousThreadInFlightLocked(reg);
    }

    reg.pruneExpiredInFlightLocked(surfaceId, surface);
  }

#ifdef NUC_RN_FULL
  if (followUp) scheduleCssViewFollowUpCommit(surfaceId);
#endif
  if (!layoutLog.empty()) {
    NucRnRuntime::logLine(layoutLog);
  }
  for (Tag removedTag : removedMotionTags) {
    NucRnMotion::instance().enqueueCleanupEvent(surfaceId, removedTag);
  }
  if (!svgInvalidations.empty()) {
    NucRnRegistry::instance().enqueueSvgInvalidations(surfaceId, svgInvalidations);
  }
}

} // namespace detail

void NucRnMountHook::shadowTreeDidMount(
    const RootShadowNode::Shared& rootShadowNode,
    HighResTimeStamp /*mountTime*/) noexcept {
  // RN 0.86.3 and 0.87.0 lack shadowTreeDidCommit. Finalize the winner
  // before draining SVG invalidations. On 0.88.2 it can already be finalized.
  if (rootShadowNode) {
    detail::finalizeCommittedRoot(rootShadowNode->getSurfaceId(), rootShadowNode, /*fromDidCommit=*/false);
  }
  auto items = NucRnRegistry::instance().drainSvgInvalidations();
  if (items.empty()) {
    return;
  }
  for (const auto& [surfaceId, tag] : items) {
    NucRnRuntime::invokePlatformSvgInvalidator(surfaceId, tag);
  }
}

void NucRnMountHook::shadowTreeDidUnmount(
    SurfaceId surfaceId,
    HighResTimeStamp /*unmountTime*/) noexcept {
  NucRnRegistry::instance().onSurfaceUnmounted(surfaceId);
  NucRnRuntime::logLine("[nucss-rn] surface unmounted id=" + std::to_string(surfaceId));
}

} // namespace nucss::rnlite
