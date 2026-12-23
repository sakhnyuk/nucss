#pragma once

#include <cstdint>
#include <memory>
#include <type_traits>
#include <unordered_map>

#include <folly/dynamic.h>
#include <react/renderer/components/view/ViewProps.h>
#include <react/renderer/components/view/ViewShadowNode.h>
#include <react/renderer/core/Props.h>
#include <react/renderer/core/PropsParserContext.h>
#include <react/renderer/core/RawProps.h>
#include <react/renderer/core/RawPropsParser.h>
#include <react/renderer/core/ShadowNode.h>
#include <react/renderer/graphics/Color.h>
#include <react/utils/ContextContainer.h>

#include "NucRnCssViewLogic.h"
#include "nucss_rn.h"

namespace nucss::rnlite {

// The `borderWidth` shorthand beside the four `border*Width` keys nucss writes. Android's
// `BorderDrawable` draws a dashed or dotted border with rounded corners from the shorthand
// alone (the dash interval comes from `Spacing.ALL`), so with per-side widths only such a
// border is drawn solid. Whenever a side's width is written or reset (`touchedLayout`), the
// shorthand follows: the one width when CSS gives all four sides the same one
// (`effPresentLayout`), else the inline style's own shorthand or none (`baselineRaw`), so no
// shorthand of an earlier style survives. When inline style owns a side (`inlineLayout`), the
// shorthand is the inline style's. Per-side keys win over the shorthand on both platforms, so
// what iOS draws does not change.
inline void syncBorderWidthShorthand(
    folly::dynamic& raw,
    const folly::dynamic* baselineRaw,
    const NucRnStylePatch& patch,
    uint64_t effPresentLayout,
    uint64_t touchedLayout,
    uint64_t inlineLayout) {
  if ((touchedLayout & kBorderWidthSidesMask) == 0) {
    return;
  }
  const float w = patch.border_top_width;
  if ((inlineLayout & kBorderWidthSidesMask) == 0 &&
      (effPresentLayout & kBorderWidthSidesMask) == kBorderWidthSidesMask &&
      patch.border_right_width == w && patch.border_bottom_width == w &&
      patch.border_left_width == w) {
    raw["borderWidth"] = static_cast<double>(w);
    return;
  }
  if (baselineRaw != nullptr && baselineRaw->isObject()) {
    auto it = baselineRaw->find("borderWidth");
    if (it != baselineRaw->items().end()) {
      raw["borderWidth"] = it->second;
      return;
    }
  }
  raw["borderWidth"] = nullptr;
}

// The one color for the four sides, when nucss gives every side it colors the same one,
// inline style colors none, and inline style does not give a width to an uncolored side. A
// side without a border width has no color in the patch (it draws nothing), so with
// `border-top: 2px dashed red` only the top is colored; React Native takes a missing side's
// color from `borderColor`. Both platforms draw a `dashed` or `dotted` border only when the
// four colors are equal (iOS's `RCTGetDashedOrDottedBorderImage`, Android's `BorderDrawable`,
// which also compares them with `borderColor` for rounded corners), so this color goes in
// `borderColor`. It changes no side that has a border width.
inline bool sharedBorderColor(
    const NucRnStylePatch& patch,
    uint64_t effPresentVisual,
    uint64_t inlineVisual,
    uint64_t inlineLayout,
    uint32_t& out) {
  const uint64_t present = effPresentVisual & kBorderColorSidesMask;
  if (present == 0 || (inlineVisual & kBorderColorSidesMask) != 0) {
    return false;
  }
  const uint64_t bits[4] = {
      NUC_RN_VISUAL_BORDER_TOP_COLOR,
      NUC_RN_VISUAL_BORDER_RIGHT_COLOR,
      NUC_RN_VISUAL_BORDER_BOTTOM_COLOR,
      NUC_RN_VISUAL_BORDER_LEFT_COLOR};
  const uint64_t widthBits[4] = {
      NUC_RN_LAYOUT_BORDER_TOP_WIDTH,
      NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH,
      NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH,
      NUC_RN_LAYOUT_BORDER_LEFT_WIDTH};
  const uint32_t colors[4] = {
      patch.border_top_color,
      patch.border_right_color,
      patch.border_bottom_color,
      patch.border_left_color};
  bool found = false;
  uint32_t c = 0;
  for (int side = 0; side < 4; ++side) {
    if ((present & bits[side]) == 0) {
      if ((inlineLayout & widthBits[side]) != 0) {
        return false;
      }
      continue;
    }
    if (!found) {
      c = colors[side];
      found = true;
    } else if (colors[side] != c) {
      return false;
    }
  }
  out = c;
  return true;
}

// The `borderColor` key beside the four `border*Color` keys, kept as `syncBorderWidthShorthand`
// keeps `borderWidth`: `sharedBorderColor` when there is one, else the inline style's own
// `borderColor` (from `baselineRaw` on Android or `baselineView->borderColors.all` on iOS) or
// none, so no color of an earlier style survives and no inline shorthand is lost on iOS.
inline void syncBorderColorShorthand(
    folly::dynamic& raw,
    const folly::dynamic* baselineRaw,
    const facebook::react::ViewProps* baselineView,
    const NucRnStylePatch& patch,
    uint64_t effPresentVisual,
    uint64_t touchedVisual,
    uint64_t inlineVisual,
    uint64_t inlineLayout) {
  if ((touchedVisual & kBorderColorSidesMask) == 0) {
    return;
  }
  uint32_t c = 0;
  if (sharedBorderColor(patch, effPresentVisual, inlineVisual, inlineLayout, c)) {
    raw["borderColor"] = static_cast<int64_t>(static_cast<int32_t>(c));
    return;
  }
  if (baselineRaw != nullptr && baselineRaw->isObject()) {
    auto it = baselineRaw->find("borderColor");
    if (it != baselineRaw->items().end()) {
      raw["borderColor"] = it->second;
      return;
    }
  }
  if (baselineView != nullptr && baselineView->borderColors.all.has_value() &&
      facebook::react::isColorMeaningful(*baselineView->borderColors.all)) {
    const auto comps = facebook::react::colorComponentsFromColor(*baselineView->borderColors.all);
    auto toByte = [](float ch) -> uint32_t {
      const float clamped = ch < 0.0f ? 0.0f : (ch > 1.0f ? 1.0f : ch);
      return static_cast<uint32_t>(clamped * 255.0f + 0.5f);
    };
    const uint32_t argb =
        (toByte(comps.alpha) << 24) |
        (toByte(comps.red) << 16) |
        (toByte(comps.green) << 8) |
        toByte(comps.blue);
    raw["borderColor"] = static_cast<int64_t>(static_cast<int32_t>(argb));
    return;
  }
  raw["borderColor"] = nullptr;
}

// RN 0.86.3 deletes Props(const Props&). RN 0.87 and 0.88 support copying.
template <typename PropsT>
inline std::shared_ptr<PropsT> clonePropsObject(
    const PropsT& src,
    facebook::react::SurfaceId surfaceId,
    [[maybe_unused]] bool preserveBaselineRaw = false) {
  if constexpr (std::is_copy_constructible_v<PropsT>) {
    return std::make_shared<PropsT>(src);
  } else {
    static const facebook::react::ContextContainer emptyContext;
    static const facebook::react::RawPropsParser emptyParser = [] {
      facebook::react::RawPropsParser parser;
      parser.prepare<PropsT>();
      return parser;
    }();
    facebook::react::RawProps emptyRawProps;
    emptyRawProps.parse(emptyParser);
    const facebook::react::PropsParserContext ctx{surfaceId, emptyContext};
    auto clone = std::make_shared<PropsT>(ctx, src, emptyRawProps);
#ifdef RN_SERIALIZABLE_STATE
    // RN 0.86 builds a fresh raw map from emptyRawProps in delta mode.
    if (preserveBaselineRaw && src.rawProps.isObject() &&
        (!clone->rawProps.isObject() || clone->rawProps.empty())) {
      clone->rawProps = src.rawProps;
    }
#endif
    return clone;
  }
}

// Visual mask supported by direct UI-thread motion updates (includes transform, transformOrigin,
// boxShadow, and filter in addition to standard ViewProps visual fields).
constexpr uint64_t kMotionVisualFastPathMask =
    NUC_RN_VISUAL_BACKGROUND_COLOR |
    NUC_RN_VISUAL_BORDER_TOP_COLOR |
    NUC_RN_VISUAL_BORDER_RIGHT_COLOR |
    NUC_RN_VISUAL_BORDER_BOTTOM_COLOR |
    NUC_RN_VISUAL_BORDER_LEFT_COLOR |
    NUC_RN_VISUAL_BORDER_STYLE |
    NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS |
    NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS |
    NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS |
    NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS |
    NUC_RN_VISUAL_OPACITY |
    NUC_RN_VISUAL_TRANSFORM |
    NUC_RN_VISUAL_TRANSFORM_ORIGIN |
    NUC_RN_VISUAL_BOX_SHADOW |
    NUC_RN_VISUAL_FILTER |
    NUC_RN_VISUAL_POINTER_EVENTS |
    NUC_RN_VISUAL_BACKFACE_VISIBILITY |
    NUC_RN_VISUAL_OUTLINE_COLOR |
    NUC_RN_VISUAL_OUTLINE_WIDTH |
    NUC_RN_VISUAL_OUTLINE_STYLE |
    NUC_RN_VISUAL_OUTLINE_OFFSET |
    NUC_RN_VISUAL_VISIBILITY |
    NUC_RN_VISUAL_MIX_BLEND_MODE;

struct MountPropsDedupKey {
  uint32_t componentKind{0};
  uint8_t pristineKind{0};
  bool wantNonCollapsable{false};
  bool baselineCollapsable{true};
  uint64_t styleHash{0};
  uint64_t effPresentLayout{0};
  uint64_t effPresentVisual{0};
  uint64_t effPresentText{0};

  bool operator==(const MountPropsDedupKey& o) const noexcept = default;
};

struct MountPropsDedupKeyHash {
  size_t operator()(const MountPropsDedupKey& k) const noexcept {
    uint64_t h = k.styleHash ^ (static_cast<uint64_t>(k.componentKind) * 0x9e3779b97f4a7c15ULL);
    h ^= (static_cast<uint64_t>(k.pristineKind) << 4) ^
         (static_cast<uint64_t>(k.wantNonCollapsable) << 1) ^
         static_cast<uint64_t>(k.baselineCollapsable);
    h ^= k.effPresentLayout * 0xbf58476d1ce4e5b9ULL;
    h ^= k.effPresentVisual * 0x94d049bb133111ebULL;
    h ^= k.effPresentText * 0x2545f4914f6cdd1dULL;
    h ^= (h >> 30);
    return static_cast<size_t>(h);
  }
};

struct UpdatePropsDedupKey {
  uint32_t componentKind{0};
  const void* currentPropsPtr{nullptr};
  const void* baselinePropsPtr{nullptr};
  uint64_t styleHash{0};
  uint64_t effPresentLayout{0};
  uint64_t effPresentVisual{0};
  uint64_t effPresentText{0};
  uint64_t writeLayout{0};
  uint64_t resetLayout{0};
  uint64_t writeVisual{0};
  uint64_t resetVisual{0};
  uint64_t writeText{0};
  uint64_t resetText{0};
  bool wantNonCollapsable{false};
  bool prevForcedNonCollapsable{false};
  bool baselineCollapsable{true};

  bool operator==(const UpdatePropsDedupKey& o) const noexcept = default;
};

struct UpdatePropsDedupKeyHash {
  size_t operator()(const UpdatePropsDedupKey& k) const noexcept {
    uint64_t h = k.styleHash ^ reinterpret_cast<uintptr_t>(k.currentPropsPtr);
    h = (h * 0x9e3779b97f4a7c15ULL) ^ reinterpret_cast<uintptr_t>(k.baselinePropsPtr);
    h ^= (k.writeLayout ^ (k.resetLayout << 1) ^ k.effPresentLayout) * 0xbf58476d1ce4e5b9ULL;
    h ^= (k.writeVisual ^ (k.resetVisual << 1) ^ k.effPresentVisual) * 0x94d049bb133111ebULL;
    h ^= (k.writeText ^ (k.resetText << 1) ^ k.effPresentText) * 0x2545f4914f6cdd1dULL;
    h ^= (static_cast<uint64_t>(k.componentKind) << 3) ^
         (static_cast<uint64_t>(k.wantNonCollapsable) << 2) ^
         (static_cast<uint64_t>(k.prevForcedNonCollapsable) << 1) ^
         static_cast<uint64_t>(k.baselineCollapsable);
    h ^= (h >> 30);
    return static_cast<size_t>(h);
  }
};

inline constexpr bool kDistinctViewProps = !std::is_same_v<
    facebook::react::ViewShadowNode::ConcreteProps, facebook::react::ViewProps>;

// Mount dedup intentionally substitutes the first pristine node's baseline.
// Keep its identity independent of the cached value. Alias versions need no witness.
struct CanonicalViewOrigin {
  std::weak_ptr<const facebook::react::Props> owner;
  CanonicalViewOrigin() = default;
  CanonicalViewOrigin(bool stock, const facebook::react::Props::Shared& baseline) {
    if (stock) owner = baseline;
  }
  bool matches(const facebook::react::Props::Shared& value) const {
    return !owner.owner_before(value) && !value.owner_before(owner) && owner.lock() == value;
  }
};

struct NoViewOrigin {
  NoViewOrigin() = default;
  NoViewOrigin(bool, const facebook::react::Props::Shared&) {}
  bool matches(const facebook::react::Props::Shared&) const { return false; }
};

struct CachedFastPathProps {
  facebook::react::Props::Shared clonedProps;
  facebook::react::Props::Shared canonicalBaseline;
  [[no_unique_address]] std::conditional_t<
      kDistinctViewProps, CanonicalViewOrigin, NoViewOrigin> origin{};
  uint64_t appliedLayout{0};
  uint64_t appliedVisual{0};
  uint64_t appliedText{0};
};

struct FastPathCommitCache {
  // Distinguish a failed stock View proof from a mask that needs the parser.
  bool rejectedView{false};
  std::unordered_map<uint32_t, facebook::react::SharedColor> colorCache;
  std::unordered_map<MountPropsDedupKey, CachedFastPathProps, MountPropsDedupKeyHash> mountPropsCache;
  std::unordered_map<UpdatePropsDedupKey, CachedFastPathProps, UpdatePropsDedupKeyHash> updatePropsCache;
};

struct FastPathRequest {
  const facebook::react::ShadowNode& node;
  const facebook::react::Props::Shared& currentProps;
  const facebook::react::Props::Shared& baselineProps;
  const NucRnStylePatch& patch;
  uint32_t componentKind{NUC_RN_KIND_VIEW};
  uint64_t effPresentLayout{0};
  uint64_t effChangedLayout{0};
  uint64_t effResetLayout{0};
  // The layout keys inline style owns (not overridden by `!important`).
  uint64_t inlineLayout{0};
  uint64_t effPresentVisual{0};
  // The visual keys inline style owns (not overridden by `!important`).
  uint64_t inlineVisual{0};
  uint64_t effChangedVisual{0};
  uint64_t effResetVisual{0};
  uint64_t effPresentText{0};
  uint64_t effChangedText{0};
  uint64_t effResetText{0};
  bool isNewNode{false};
  bool isFullReapply{false};
  bool freshReactProps{false};
#if defined(__ANDROID__) && !defined(NUC_RN_FULL)
  AndroidBorderRoute androidBorders{};
  void projectAndroidBorders(folly::dynamic& raw, facebook::react::ViewProps* view) const;
#endif
  bool isCustomTarget{false};
  bool wantNonCollapsable{false};
  bool prevForcedNonCollapsable{false};
  bool baselineCollapsable{true};
  uint8_t pristinePropsKind{0}; // 0=none, 1=pure nucss-only View, 2=RN default Text
  facebook::react::Props::Shared* outCanonicalBaseline{nullptr};
};

// Called only for a distinct stock leaf. The ordinary parser still handles
// inline removals and unsupported masks, with the same source and result checks.
facebook::react::Props::Shared parseStockViewProps(
    const facebook::react::ShadowNode& node,
    const facebook::react::Props::Shared& source,
    facebook::react::RawProps raw);

bool validStockViewNode(const facebook::react::ShadowNode& node);

#ifdef __ANDROID__
facebook::react::Props::Shared copyAndroidMountProps(
    const facebook::react::ShadowNode& node, const folly::dynamic& raw);
#endif

// Direct C++ ViewProps / ParagraphProps / TextProps cloning fast-path (Req #7 + Yoga layout).
// Deduplicates immutable props within a commit. A distinct View leaf needs
// the RN factory even for direct field edits.
// Populates outAppliedLayout / outAppliedVisual / outAppliedText with the bits actually written.
// A null result requests parser fallback only when !cache.rejectedView.
facebook::react::Props::Shared tryFastPathCloneProps(
    const FastPathRequest& req,
    FastPathCommitCache& cache,
    uint64_t& outAppliedLayout,
    uint64_t& outAppliedVisual,
    uint64_t& outAppliedText);

struct InlineStyleMasks;

// A previously styled field already at its React baseline needs no reset on this clone.
void excludeCleanCloneFields(
    InlineStyleMasks& stale,
    const facebook::react::Props& incoming,
    const facebook::react::Props& baseline);

// Refreshes baselineProps when React updates props on an existing node (`reactUpdatedProps`).
// Preserves React's latest inline/default values from `incomingProps`, while retaining
// `prevBaseline` values for fields that were previously overwritten by CSS and are not set
// inline (preventing RuntimeShadowNodeReferenceUpdate from poisoning baselineProps with
// prior CSS overrides).
facebook::react::Props::Shared refreshBaselineProps(
    const facebook::react::ShadowNode& node,
    facebook::react::SurfaceId surfaceId,
    const facebook::react::Props::Shared& prevBaseline,
    const facebook::react::Props::Shared& lastAppliedProps,
    const facebook::react::Props::Shared& incomingProps,
    uint64_t prevAppliedLayout,
    uint64_t prevAppliedVisual,
    uint64_t prevAppliedText,
    uint64_t newInlineLayoutMask,
    uint64_t newInlineVisualMask,
    uint64_t newInlineTextMask,
    bool hasTrackedInlineMasks = true,
    bool hasReactDelta = false);

// Applies visual motion patch directly onto a cloned C++ ViewProps (used by iOS CADisplayLink
// direct UI-thread updater: zero folly::dynamic, zero RawPropsParser, zero Yoga).
void applyVisualPatchToViewProps(
    facebook::react::ViewProps& dst,
    const facebook::react::ViewProps& base,
    const NucRnStylePatch& patch,
    uint64_t effPresentVisual,
    uint64_t inlineVisual,
    uint64_t inlineLayout,
    uint64_t writeVisual,
    uint64_t resetVisual,
    FastPathCommitCache& cache,
    uint64_t& outAppliedVisual);

// Builds a minimal folly::dynamic delta containing ONLY the changed/reset visual keys for
// Android UI-thread MountingManager.updatePropsSynchronously().
folly::dynamic buildMotionVisualDynamic(
    const NucRnStylePatch& patch,
    const facebook::react::Props::Shared& baselineProps,
    uint64_t effPresentVisual,
    uint64_t inlineVisual,
    uint64_t inlineLayout,
    uint64_t writeVisual,
    uint64_t resetVisual);

} // namespace nucss::rnlite
