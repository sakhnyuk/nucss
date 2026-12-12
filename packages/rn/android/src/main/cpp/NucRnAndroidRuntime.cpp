#include "NucRnAndroidRuntime.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <unordered_map>
#include <utility>
#include <variant>
#include <vector>

#include <fbjni/ByteBuffer.h>
#include <jsi/jsi.h>
#if __has_include(<react/fabric/CoreComponentsRegistry.h>)
#include <react/fabric/CoreComponentsRegistry.h>
#else
#include <React/fabric/CoreComponentsRegistry.h>
#endif
#if __has_include(<react/fabric/FabricUIManagerBinding.h>)
#include <react/fabric/FabricUIManagerBinding.h>
#else
#include <React/fabric/FabricUIManagerBinding.h>
#endif
#if __has_include(<react/fabric/StateWrapperImpl.h>)
#include <react/fabric/StateWrapperImpl.h>
#else
#include <React/fabric/StateWrapperImpl.h>
#endif
#include <react/jni/ReadableNativeMap.h>
#include <react/renderer/componentregistry/ComponentDescriptorProvider.h>
#include <react/renderer/components/view/ViewProps.h>
#include <react/renderer/graphics/BoxShadow.h>
#include <react/renderer/graphics/Color.h>
#include <react/renderer/graphics/Filter.h>
#include <react/renderer/scheduler/Scheduler.h>
#include <yoga/Yoga.h>

#include "CssViewComponentDescriptor.h"
#include "CssViewShadowNode.h"
#include "CssViewState.h"
#include "NucRnMotion.h"
#include "NucRnPropsFastPath.h"
#include "NucRnRegistry.h"
#include "NucRnRuntime.h"

namespace nucss::rn::android {

namespace {

using namespace facebook;
using namespace facebook::jni;
using namespace facebook::react;
using nucss::rnlite::InlineStyleMasks;
using nucss::rnlite::NucRnMotion;
using nucss::rnlite::NucRnRegistry;
using nucss::rnlite::NucRnRuntime;
using nucss::rnlite::PendingPreallocPatch;
using nucss::rnlite::SurfaceState;
using nucss::rnlite::VisualFrameUpdate;
using nucss::rnlite::buildMotionVisualDynamic;

std::shared_ptr<UIManager> extractUiManager(
    alias_ref<JFabricUIManager::javaobject> fabricUIManager) {
  if (!fabricUIManager) {
    NucRnRuntime::logLine("[nucss-rn] android: fabricUIManager is null");
    return nullptr;
  }
  auto* binding = fabricUIManager->getBinding();
  if (binding == nullptr) {
    NucRnRuntime::logLine("[nucss-rn] android: FabricUIManagerBinding is null");
    return nullptr;
  }
  auto scheduler = binding->getScheduler();
  if (!scheduler) {
    NucRnRuntime::logLine("[nucss-rn] android: Scheduler is null");
    return nullptr;
  }
  return scheduler->getUIManager();
}

std::atomic<uint64_t> gNextAndroidRuntimeOwnerId{1};

// Binary tags matching `InlineBaselineCodec` in `CssInlineProps.kt`.
constexpr uint8_t kBaselineTagBackgroundColor = 1;
constexpr uint8_t kBaselineTagOpacity = 2;
constexpr uint8_t kBaselineTagBorderWidth = 3;
constexpr uint8_t kBaselineTagBorderColor = 4;
constexpr uint8_t kBaselineTagBorderStyle = 5;
constexpr uint8_t kBaselineTagBorderRadius = 6;
constexpr uint8_t kBaselineTagOverflow = 7;
constexpr uint8_t kBaselineTagBoxShadows = 8;
constexpr uint8_t kBaselineTagOutlineWidth = 9;
constexpr uint8_t kBaselineTagOutlineStyle = 10;
constexpr uint8_t kBaselineTagOutlineColor = 11;
constexpr uint8_t kBaselineTagOutlineOffset = 12;
constexpr uint8_t kBaselineTagFilters = 13;
constexpr uint8_t kBaselineTagMixBlendMode = 14;
constexpr uint8_t kBaselineTagBackfaceVisibility = 15;
constexpr uint8_t kBaselineTagElevation = 16;
constexpr uint8_t kBaselineTagShadowColor = 17;
constexpr uint8_t kBaselineTagHasTransform = 18;

constexpr uint8_t kBaselineFilterKindAmount = 0;
constexpr uint8_t kBaselineFilterKindDropShadow = 1;

inline void pushU8(std::vector<uint8_t>& b, uint8_t v) {
  b.push_back(v);
}

inline void pushI32(std::vector<uint8_t>& b, int32_t v) {
  const auto u = static_cast<uint32_t>(v);
  b.push_back(static_cast<uint8_t>(u & 0xFFu));
  b.push_back(static_cast<uint8_t>((u >> 8) & 0xFFu));
  b.push_back(static_cast<uint8_t>((u >> 16) & 0xFFu));
  b.push_back(static_cast<uint8_t>((u >> 24) & 0xFFu));
}

inline void pushF32(std::vector<uint8_t>& b, float v) {
  uint32_t bits = 0;
  std::memcpy(&bits, &v, sizeof(bits));
  pushI32(b, static_cast<int32_t>(bits));
}

inline int32_t sharedColorToArgb(const SharedColor& col) noexcept {
  const uint32_t a = alphaFromColor(col);
  const uint32_t r = redFromColor(col);
  const uint32_t g = greenFromColor(col);
  const uint32_t b = blueFromColor(col);
  return static_cast<int32_t>((a << 24) | (r << 16) | (g << 8) | b);
}

inline uint8_t mapBorderStyleCode(BorderStyle s) noexcept {
  switch (s) {
    case BorderStyle::Dashed:
      return 1;
    case BorderStyle::Dotted:
      return 2;
    case BorderStyle::Solid:
    default:
      return 0;
  }
}

inline uint8_t mapOutlineStyleCode(OutlineStyle s) noexcept {
  switch (s) {
    case OutlineStyle::Dashed:
      return 1;
    case OutlineStyle::Dotted:
      return 2;
    case OutlineStyle::Solid:
    default:
      return 0;
  }
}

inline uint8_t mapBlendModeCode(BlendMode m) noexcept {
  switch (m) {
    case BlendMode::Multiply: return 1;
    case BlendMode::Screen: return 2;
    case BlendMode::Overlay: return 3;
    case BlendMode::Darken: return 4;
    case BlendMode::Lighten: return 5;
    case BlendMode::ColorDodge: return 6;
    case BlendMode::ColorBurn: return 7;
    case BlendMode::HardLight: return 8;
    case BlendMode::SoftLight: return 9;
    case BlendMode::Difference: return 10;
    case BlendMode::Exclusion: return 11;
    case BlendMode::Hue: return 12;
    case BlendMode::Saturation: return 13;
    case BlendMode::Color: return 14;
    case BlendMode::Luminosity: return 15;
    case BlendMode::PlusLighter: return 16;
    case BlendMode::Normal:
    default: return 0;
  }
}

inline std::optional<uint8_t> mapFilterAmountOpCode(FilterType t) noexcept {
  switch (t) {
    case FilterType::Blur: return 0;
    case FilterType::Brightness: return 1;
    case FilterType::Contrast: return 2;
    case FilterType::Grayscale: return 4;
    case FilterType::HueRotate: return 5;
    case FilterType::Invert: return 6;
    case FilterType::Opacity: return 7;
    case FilterType::Saturate: return 8;
    case FilterType::Sepia: return 9;
    default: return std::nullopt;
  }
}

struct BaselineSnapshot {
  Props::Shared baselineProps;
  InlineStyleMasks inlineMasks{};
};

BaselineSnapshot findBaselineInSurface(const SurfaceState& surf, Tag tag) {
  // On RN 0.82-0.86 (`shadowTreeDidCommit` absent), Fabric mounts views and invokes
  // `createView`/`updateState` BEFORE `shadowTreeDidMount` calls `finalizePendingCommitLocked`,
  // so the freshest `baselineProps` and `inlineMasks` live in the newest `inFlightCommits` entry
  // until finalized. Searching in reverse picks the latest staged entry for `tag` if a concurrent
  // speculative commit is also in flight, and falls back to `committedNodes` once finalized.
  for (auto it = surf.inFlightCommits.rbegin(); it != surf.inFlightCommits.rend(); ++it) {
    const auto& pending = *it;
    if (!pending) {
      continue;
    }
    auto sIt = pending->stagedNodes.find(tag);
    if (sIt != pending->stagedNodes.end()) {
      BaselineSnapshot snap;
      snap.baselineProps = sIt->second.baselineProps;
      if (sIt->second.meta) {
        snap.inlineMasks = sIt->second.meta->inlineMasks;
      }
      return snap;
    }
  }
  auto nIt = surf.committedNodes.find(tag);
  if (nIt != surf.committedNodes.end()) {
    BaselineSnapshot snap;
    snap.baselineProps = nIt->second.baselineProps;
    if (nIt->second.meta) {
      snap.inlineMasks = nIt->second.meta->inlineMasks;
    }
    return snap;
  }
  return {};
}

BaselineSnapshot findCommittedBaseline(SurfaceId surfaceId, Tag tag) {
  if (tag <= 0) {
    return {};
  }
  auto& reg = NucRnRegistry::instance();
  std::lock_guard<std::mutex> lock(reg.mutex());
  if (surfaceId > 0) {
    auto sIt = reg.surfaces_.find(surfaceId);
    if (sIt != reg.surfaces_.end()) {
      return findBaselineInSurface(sIt->second, tag);
    }
    return {};
  }
  for (const auto& [sid, surf] : reg.surfaces_) {
    auto found = findBaselineInSurface(surf, tag);
    if (found.baselineProps) {
      return found;
    }
  }
  return {};
}

inline bool hasNonNullRawProp(const folly::dynamic* raw, const char* key) noexcept {
  if (raw == nullptr) {
    return false;
  }
  auto it = raw->find(key);
  return it != raw->items().end() && !it->second.isNull();
}

void encodeInlineBaselineFromViewProps(
    const ViewProps& vp,
    const InlineStyleMasks& masks,
    std::vector<uint8_t>& out) {
  out.clear();

  const uint64_t vm = masks.visualMask;
  const uint64_t lm = masks.layoutMask;
  const folly::dynamic* raw = nullptr;
#ifdef RN_SERIALIZABLE_STATE
  if (vp.rawProps.isObject()) {
    raw = &vp.rawProps;
  }
#endif

  if ((vm & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0 ||
      static_cast<bool>(vp.backgroundColor) ||
      hasNonNullRawProp(raw, "backgroundColor")) {
    pushU8(out, kBaselineTagBackgroundColor);
    pushI32(out, sharedColorToArgb(vp.backgroundColor));
  }
  if (std::isfinite(vp.opacity) &&
      ((vm & NUC_RN_VISUAL_OPACITY) != 0 || vp.opacity != 1.0f || hasNonNullRawProp(raw, "opacity"))) {
    pushU8(out, kBaselineTagOpacity);
    pushF32(out, static_cast<float>(vp.opacity));
  }

  namespace yg = facebook::yoga;
  const auto& ys = vp.yogaStyle;
  constexpr std::array<std::pair<yg::Edge, uint8_t>, 9> kBorderWidthEdges = {{
      {yg::Edge::All, 0},
      {yg::Edge::Left, 1},
      {yg::Edge::Right, 2},
      {yg::Edge::Top, 3},
      {yg::Edge::Bottom, 4},
      {yg::Edge::Start, 5},
      {yg::Edge::End, 6},
      {yg::Edge::Horizontal, 7},
      {yg::Edge::Vertical, 8},
  }};
  for (const auto& [edge, slot] : kBorderWidthEdges) {
    const auto len = ys.border(edge);
    if (len.isPoints()) {
      const float v = len.value().unwrap();
      if (std::isfinite(v) && v >= 0.0f) {
        pushU8(out, kBaselineTagBorderWidth);
        pushU8(out, slot);
        pushF32(out, v);
      }
    }
  }

  constexpr uint64_t kAllBorderColorBits =
      NUC_RN_VISUAL_BORDER_TOP_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR |
      NUC_RN_VISUAL_BORDER_BOTTOM_COLOR | NUC_RN_VISUAL_BORDER_LEFT_COLOR;
  uint64_t coveredBorderColorBits = 0;
  bool anyBorderColorEmitted = false;
  auto pushBorderColor =
      [&](uint8_t slot, const std::optional<SharedColor>& opt, const char* rawKey, uint64_t covers) {
        if (opt.has_value() || hasNonNullRawProp(raw, rawKey)) {
          pushU8(out, kBaselineTagBorderColor);
          pushU8(out, slot);
          pushI32(out, opt.has_value() ? sharedColorToArgb(*opt) : 0);
          coveredBorderColorBits |= covers;
          anyBorderColorEmitted = true;
        }
      };
  constexpr uint64_t kHorizontalBorderColorBits =
      NUC_RN_VISUAL_BORDER_LEFT_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
  constexpr uint64_t kVerticalBorderColorBits =
      NUC_RN_VISUAL_BORDER_TOP_COLOR | NUC_RN_VISUAL_BORDER_BOTTOM_COLOR;
  pushBorderColor(0, vp.borderColors.all, "borderColor", kAllBorderColorBits);
  pushBorderColor(1, vp.borderColors.left, "borderLeftColor", NUC_RN_VISUAL_BORDER_LEFT_COLOR);
  pushBorderColor(2, vp.borderColors.right, "borderRightColor", NUC_RN_VISUAL_BORDER_RIGHT_COLOR);
  pushBorderColor(3, vp.borderColors.top, "borderTopColor", NUC_RN_VISUAL_BORDER_TOP_COLOR);
  pushBorderColor(4, vp.borderColors.bottom, "borderBottomColor", NUC_RN_VISUAL_BORDER_BOTTOM_COLOR);
  pushBorderColor(5, vp.borderColors.start, "borderStartColor", kHorizontalBorderColorBits);
  pushBorderColor(6, vp.borderColors.end, "borderEndColor", kHorizontalBorderColorBits);
  pushBorderColor(7, vp.borderColors.horizontal, "borderHorizontalColor", kHorizontalBorderColorBits);
  pushBorderColor(8, vp.borderColors.vertical, "borderVerticalColor", kVerticalBorderColorBits);
  pushBorderColor(9, vp.borderColors.block, "borderBlockColor", kVerticalBorderColorBits);
  pushBorderColor(10, vp.borderColors.blockStart, "borderBlockStartColor", kVerticalBorderColorBits);
  pushBorderColor(11, vp.borderColors.blockEnd, "borderBlockEndColor", kVerticalBorderColorBits);

  // If `inlineMasks` records transparent inline border color(s) that were neither present as
  // `std::optional` values nor in the latest `DeltaRawProps`, emit explicit transparent (`0`).
  const uint64_t missingBorderColorBits = (vm & kAllBorderColorBits) & ~coveredBorderColorBits;
  if (missingBorderColorBits != 0) {
    if (!anyBorderColorEmitted && missingBorderColorBits == kAllBorderColorBits) {
      pushU8(out, kBaselineTagBorderColor);
      pushU8(out, 0u);
      pushI32(out, 0);
    } else {
      if ((missingBorderColorBits & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) {
        pushU8(out, kBaselineTagBorderColor);
        pushU8(out, 1u);
        pushI32(out, 0);
      }
      if ((missingBorderColorBits & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) {
        pushU8(out, kBaselineTagBorderColor);
        pushU8(out, 2u);
        pushI32(out, 0);
      }
      if ((missingBorderColorBits & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) {
        pushU8(out, kBaselineTagBorderColor);
        pushU8(out, 3u);
        pushI32(out, 0);
      }
      if ((missingBorderColorBits & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) {
        pushU8(out, kBaselineTagBorderColor);
        pushU8(out, 4u);
        pushI32(out, 0);
      }
    }
  }

  const std::optional<BorderStyle> borderStyle =
      vp.borderStyles.all ? vp.borderStyles.all
      : vp.borderStyles.top ? vp.borderStyles.top
      : vp.borderStyles.right ? vp.borderStyles.right
      : vp.borderStyles.bottom ? vp.borderStyles.bottom
      : vp.borderStyles.left ? vp.borderStyles.left
      : vp.borderStyles.start ? vp.borderStyles.start
      : vp.borderStyles.end ? vp.borderStyles.end
      : vp.borderStyles.horizontal ? vp.borderStyles.horizontal
      : vp.borderStyles.vertical ? vp.borderStyles.vertical
      : vp.borderStyles.block ? vp.borderStyles.block
      : vp.borderStyles.blockStart ? vp.borderStyles.blockStart
      : vp.borderStyles.blockEnd;
  if (borderStyle.has_value()) {
    pushU8(out, kBaselineTagBorderStyle);
    pushU8(out, mapBorderStyleCode(*borderStyle));
  } else if ((vm & NUC_RN_VISUAL_BORDER_STYLE) != 0 || hasNonNullRawProp(raw, "borderStyle")) {
    pushU8(out, kBaselineTagBorderStyle);
    pushU8(out, mapBorderStyleCode(BorderStyle::Solid));
  }

  auto pushBorderRadius = [&](uint8_t slot, const std::optional<ValueUnit>& opt) {
    if (!opt.has_value()) {
      return;
    }
    const ValueUnit& vu = *opt;
    if ((vu.unit == UnitType::Point || vu.unit == UnitType::Percent) &&
        std::isfinite(vu.value) && vu.value >= 0.0f) {
      pushU8(out, kBaselineTagBorderRadius);
      pushU8(out, slot);
      pushU8(out, vu.unit == UnitType::Percent ? 1u : 0u);
      pushF32(out, static_cast<float>(vu.value));
    }
  };
  pushBorderRadius(0, vp.borderRadii.all);
  pushBorderRadius(1, vp.borderRadii.topLeft);
  pushBorderRadius(2, vp.borderRadii.topRight);
  pushBorderRadius(3, vp.borderRadii.bottomRight);
  pushBorderRadius(4, vp.borderRadii.bottomLeft);
  pushBorderRadius(5, vp.borderRadii.topStart);
  pushBorderRadius(6, vp.borderRadii.topEnd);
  pushBorderRadius(7, vp.borderRadii.bottomStart);
  pushBorderRadius(8, vp.borderRadii.bottomEnd);
  pushBorderRadius(9, vp.borderRadii.endEnd);
  pushBorderRadius(10, vp.borderRadii.endStart);
  pushBorderRadius(11, vp.borderRadii.startEnd);
  pushBorderRadius(12, vp.borderRadii.startStart);

  if (ys.overflow() != yg::Overflow::Visible ||
      (lm & NUC_RN_LAYOUT_OVERFLOW) != 0 ||
      hasNonNullRawProp(raw, "overflow")) {
    uint8_t ovCode = 0u; // CssOverflow.VISIBLE
    if (ys.overflow() == yg::Overflow::Scroll) {
      ovCode = 3u;
    } else if (ys.overflow() == yg::Overflow::Hidden) {
      ovCode = 1u;
    }
    pushU8(out, kBaselineTagOverflow);
    pushU8(out, ovCode);
  }

  if (!vp.boxShadow.empty()) {
    const size_t count = std::min<size_t>(vp.boxShadow.size(), 255u);
    pushU8(out, kBaselineTagBoxShadows);
    pushU8(out, static_cast<uint8_t>(count));
    for (size_t i = 0; i < count; ++i) {
      const auto& s = vp.boxShadow[i];
      pushF32(out, static_cast<float>(s.offsetX));
      pushF32(out, static_cast<float>(s.offsetY));
      pushF32(out, static_cast<float>(s.blurRadius));
      pushF32(out, static_cast<float>(s.spreadDistance));
      pushU8(out, s.inset ? 1u : 0u);
      const bool hasCol = static_cast<bool>(s.color);
      pushU8(out, hasCol ? 1u : 0u);
      pushI32(out, hasCol ? sharedColorToArgb(s.color) : 0);
    }
  }

  const bool hasExplicitOutlineWidth =
      (vm & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0 || hasNonNullRawProp(raw, "outlineWidth");
  if (std::isfinite(vp.outlineWidth) &&
      (vp.outlineWidth > 0.0f || (vp.outlineWidth >= 0.0f && hasExplicitOutlineWidth))) {
    pushU8(out, kBaselineTagOutlineWidth);
    pushF32(out, static_cast<float>(vp.outlineWidth));
  }
  if (vp.outlineStyle != OutlineStyle::Solid ||
      (std::isfinite(vp.outlineWidth) && vp.outlineWidth > 0.0f) ||
      (vm & NUC_RN_VISUAL_OUTLINE_STYLE) != 0 ||
      hasNonNullRawProp(raw, "outlineStyle")) {
    pushU8(out, kBaselineTagOutlineStyle);
    pushU8(out, mapOutlineStyleCode(vp.outlineStyle));
  }
  if (static_cast<bool>(vp.outlineColor) ||
      (vm & NUC_RN_VISUAL_OUTLINE_COLOR) != 0 ||
      hasNonNullRawProp(raw, "outlineColor")) {
    pushU8(out, kBaselineTagOutlineColor);
    pushI32(out, sharedColorToArgb(vp.outlineColor));
  }
  if (std::isfinite(vp.outlineOffset) &&
      (vp.outlineOffset != 0.0f ||
       (vm & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0 ||
       hasNonNullRawProp(raw, "outlineOffset"))) {
    pushU8(out, kBaselineTagOutlineOffset);
    pushF32(out, static_cast<float>(vp.outlineOffset));
  }

  if (!vp.filter.empty()) {
    const size_t count = std::min<size_t>(vp.filter.size(), 255u);
    std::vector<uint8_t> filterBuf;
    uint8_t encodedCount = 0;
    for (size_t i = 0; i < count; ++i) {
      const auto& fn = vp.filter[i];
      if (fn.type == FilterType::DropShadow &&
          std::holds_alternative<DropShadowParams>(fn.parameters)) {
        const auto& ds = std::get<DropShadowParams>(fn.parameters);
        pushU8(filterBuf, kBaselineFilterKindDropShadow);
        pushF32(filterBuf, static_cast<float>(ds.offsetX));
        pushF32(filterBuf, static_cast<float>(ds.offsetY));
        pushF32(filterBuf, static_cast<float>(ds.standardDeviation));
        const bool hasCol = static_cast<bool>(ds.color);
        pushU8(filterBuf, hasCol ? 1u : 0u);
        pushI32(filterBuf, hasCol ? sharedColorToArgb(ds.color) : 0);
        encodedCount++;
      } else if (std::holds_alternative<Float>(fn.parameters)) {
        const auto opCode = mapFilterAmountOpCode(fn.type);
        if (opCode.has_value()) {
          pushU8(filterBuf, kBaselineFilterKindAmount);
          pushU8(filterBuf, *opCode);
          pushF32(filterBuf, static_cast<float>(std::get<Float>(fn.parameters)));
          encodedCount++;
        }
      }
    }
    if (encodedCount > 0) {
      pushU8(out, kBaselineTagFilters);
      pushU8(out, encodedCount);
      out.insert(out.end(), filterBuf.begin(), filterBuf.end());
    }
  }

  if (vp.mixBlendMode != BlendMode::Normal ||
      (vm & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0 ||
      hasNonNullRawProp(raw, "mixBlendMode")) {
    pushU8(out, kBaselineTagMixBlendMode);
    pushU8(out, mapBlendModeCode(vp.mixBlendMode));
  }

  if (vp.backfaceVisibility == BackfaceVisibility::Hidden ||
      (vm & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0 ||
      hasNonNullRawProp(raw, "backfaceVisibility")) {
    pushU8(out, kBaselineTagBackfaceVisibility);
    pushU8(out, vp.backfaceVisibility == BackfaceVisibility::Hidden ? 1u : 0u);
  }

  if (std::isfinite(vp.elevation) &&
      (vp.elevation != 0.0f || hasNonNullRawProp(raw, "elevation"))) {
    pushU8(out, kBaselineTagElevation);
    pushF32(out, static_cast<float>(vp.elevation));
  }

  if (static_cast<bool>(vp.shadowColor) || hasNonNullRawProp(raw, "shadowColor")) {
    pushU8(out, kBaselineTagShadowColor);
    pushI32(out, sharedColorToArgb(vp.shadowColor));
  }

  if (!vp.transform.operations.empty() ||
      vp.transform != Transform{} ||
      (vm & NUC_RN_VISUAL_TRANSFORM) != 0 ||
      hasNonNullRawProp(raw, "transform")) {
    pushU8(out, kBaselineTagHasTransform);
  }
}

} // namespace

void ensureCssViewComponentDescriptorRegistered() {
  auto providerRegistry = CoreComponentsRegistry::sharedProviderRegistry();
  if (providerRegistry) {
    providerRegistry->add(concreteComponentDescriptorProvider<CssViewComponentDescriptor>());
  }
}

void ensureAndroidDispatchMainRegistered() {
  static std::once_flag once;
  std::call_once(once, [] {
    // Process-wide async main-Looper dispatch matching iOS `dispatch_async(main_queue, fn)`.
    // Never gated on a specific `NucRnAndroidRuntime` instance so pending follow-up commits
    // (`@container` resize & nested island convergence) always execute and clear `gFollowUpScheduled`
    // even across JS reload / instance teardown.
    NucRnRuntime::setPlatformDispatchMain([](void (*fn)()) {
      if (fn == nullptr) {
        return;
      }
      ThreadScope::WithClassLoader([&]() {
        auto cls = NucRnAndroidRuntime::javaClassStatic();
        static const auto method =
            cls->getStaticMethod<void(jlong)>("dispatchMainFromNative");
        method(cls, static_cast<jlong>(reinterpret_cast<uintptr_t>(fn)));
      });
    });
  });
}

NucRnAndroidRuntime::NucRnAndroidRuntime(alias_ref<jhybridobject> jThis)
    : weakJavaPart_(make_weak(jThis)),
      state_(std::make_shared<AndroidRuntimeState>()),
      ownerId_(gNextAndroidRuntimeOwnerId.fetch_add(1, std::memory_order_relaxed)) {
  ensureCssViewComponentDescriptorRegistered();
  ensureAndroidDispatchMainRegistered();
}

NucRnAndroidRuntime::~NucRnAndroidRuntime() {
  state_->destroyed.store(true, std::memory_order_release);
  NucRnRuntime::clearPlatformHooksIfOwner(ownerId_);
}

local_ref<NucRnAndroidRuntime::jhybriddata> NucRnAndroidRuntime::initHybrid(
    alias_ref<jhybridobject> jThis) {
  return makeCxxInstance(jThis);
}

void NucRnAndroidRuntime::registerNatives() {
  registerHybrid({
      makeNativeMethod("initHybrid", NucRnAndroidRuntime::initHybrid),
      makeNativeMethod(
          "getBindingsInstallerCxx", NucRnAndroidRuntime::getBindingsInstallerCxx),
      makeNativeMethod(
          "nativeInstallWithRuntime", NucRnAndroidRuntime::nativeInstallWithRuntime),
      makeNativeMethod(
          "nativeHasPendingPreallocPatches",
          NucRnAndroidRuntime::nativeHasPendingPreallocPatches),
      makeNativeMethod(
          "nativeDrainPreallocPatches", NucRnAndroidRuntime::nativeDrainPreallocPatches),
      makeNativeMethod("nativeSetActiveTags", NucRnAndroidRuntime::nativeSetActiveTags),
      makeNativeMethod(
          "nativeClearActiveSurface", NucRnAndroidRuntime::nativeClearActiveSurface),
      makeNativeMethod("nativeSetFocusedNode", NucRnAndroidRuntime::nativeSetFocusedNode),
      makeNativeMethod("nativeSetHoverTags", NucRnAndroidRuntime::nativeSetHoverTags),
      makeNativeMethod(
          "nativeClearHoverSurface", NucRnAndroidRuntime::nativeClearHoverSurface),
      makeNativeMethod("nativeUninstall", NucRnAndroidRuntime::nativeUninstall),
      makeNativeMethod("nativeSetCallInvoker", NucRnAndroidRuntime::nativeSetCallInvoker),
      makeNativeMethod("nativeSetColorRoles", NucRnAndroidRuntime::nativeSetColorRoles),
      makeNativeMethod("nativeSetSafeAreaInsets", NucRnAndroidRuntime::nativeSetSafeAreaInsets),
      makeNativeMethod("nativeOnMotionFrame", NucRnAndroidRuntime::nativeOnMotionFrame),
      makeNativeMethod("nativeRunMainCallback", NucRnAndroidRuntime::nativeRunMainCallback),
      makeNativeMethod("nativeSyncCssViewState", NucRnAndroidRuntime::nativeSyncCssViewState),
  });
}

jboolean NucRnAndroidRuntime::nativeSyncCssViewState(
    alias_ref<jclass>,
    alias_ref<jobject> stateWrapperObj,
    alias_ref<jobject> cssViewObj,
    jint surfaceId,
    jint tag,
    jboolean hasCssPaint,
    jlong lastPaintRev,
    jlong lastMotionRev) {
  if (!stateWrapperObj || !cssViewObj) {
    return JNI_FALSE;
  }
  if (!stateWrapperObj->isInstanceOf(StateWrapperImpl::javaClassStatic())) {
    return JNI_FALSE;
  }
  auto wrapperRef = static_ref_cast<StateWrapperImpl::javaobject>(stateWrapperObj);
  auto* cxxWrapper = wrapperRef->cthis();
  if (cxxWrapper == nullptr) {
    return JNI_FALSE;
  }
  auto state = cxxWrapper->getState();
  if (!state) {
    return JNI_FALSE;
  }
  const auto* concrete = dynamic_cast<const CssViewShadowNode::ConcreteState*>(state.get());
  if (concrete == nullptr) {
    return JNI_FALSE;
  }

  const CssViewState& data = concrete->getData();
  const jboolean isInitialized = data.initialized ? JNI_TRUE : JNI_FALSE;
  const uint64_t prevPaint = (lastPaintRev > 0) ? static_cast<uint64_t>(lastPaintRev) : 0ULL;
  const uint64_t prevMotion = (lastMotionRev > 0) ? static_cast<uint64_t>(lastMotionRev) : 0ULL;

  // Zero-allocation fast exit when neither motion nor paint revision advanced.
  if (data.motionRev <= prevMotion && data.paintRev <= prevPaint) {
    return isInitialized;
  }

  static const auto cssViewClass = findClassStatic("com/nucss/rn/CssViewGroup");
  static const auto onMotionMethod =
      cssViewClass->getMethod<void(jlong, alias_ref<JByteBuffer>)>("onNativeMotionState");
  static const auto onPaintMethod =
      cssViewClass->getMethod<void(jlong, alias_ref<JByteBuffer>, alias_ref<JByteBuffer>)>(
          "onNativePaintState");

  auto wrapBuffer = [](const SharedByteBuffer& buf) -> local_ref<JByteBuffer> {
    if (!buf || buf->empty()) {
      return nullptr;
    }
    return JByteBuffer::wrapBytes(const_cast<uint8_t*>(buf->data()), buf->size());
  };

  // Order is critical: deliver `motion` strictly BEFORE `paint` so `ViewMotion` captures
  // on-screen values before the paint batch mutates model drawables/properties.
  // `state` stays pinned on the stack for the entire synchronous JNI call so direct buffers
  // never dangle.
  if (data.motionRev > prevMotion) {
    auto motionBuf = wrapBuffer(data.motionBytes);
    onMotionMethod(cssViewObj, static_cast<jlong>(data.motionRev), motionBuf);
  }
  if (data.paintRev > prevPaint) {
    auto paintBuf = wrapBuffer(data.paintBytes);
    std::vector<uint8_t> baselineBytes;
    local_ref<JByteBuffer> baselineBuf = nullptr;
    // Only on `NO -> YES` CssPaint entry: encode true author inline visuals from C++
    // `baselineProps` so `CssViewManager` never allocates or leaks CSS visuals in `NativePaint`.
    if (hasCssPaint == JNI_FALSE && data.paintBytes && !data.paintBytes->empty()) {
      BaselineSnapshot baseline =
          findCommittedBaseline(static_cast<SurfaceId>(surfaceId), static_cast<Tag>(tag));
      if (baseline.baselineProps) {
        if (const auto* baseView = dynamic_cast<const ViewProps*>(baseline.baselineProps.get())) {
          encodeInlineBaselineFromViewProps(*baseView, baseline.inlineMasks, baselineBytes);
          if (!baselineBytes.empty()) {
            baselineBuf = JByteBuffer::wrapBytes(baselineBytes.data(), baselineBytes.size());
          }
        }
      }
    }
    onPaintMethod(cssViewObj, static_cast<jlong>(data.paintRev), paintBuf, baselineBuf);
  }
  return isInitialized;
}

void NucRnAndroidRuntime::configurePlatformCallbacks() {
  ensureCssViewComponentDescriptorRegistered();
  ensureAndroidDispatchMainRegistered();

  auto localJava = weakJavaPart_.lockLocal();
  if (!localJava) {
    return;
  }

  auto weakState = std::weak_ptr<AndroidRuntimeState>(state_);
  auto weakJava = make_weak(localJava);

  auto weakStateForWatched = std::weak_ptr<AndroidRuntimeState>(state_);
  auto weakJavaForWatched = make_weak(localJava);

  auto weakStateForSched = std::weak_ptr<AndroidRuntimeState>(state_);
  auto weakJavaForSched = make_weak(localJava);

  auto weakStateForVisual = std::weak_ptr<AndroidRuntimeState>(state_);
  auto weakJavaForVisual = make_weak(localJava);

  NucRnRuntime::setPlatformNativeIdInspector(
      [weakJava = std::move(weakJava), weakState = std::move(weakState)](
          SurfaceId surfaceId, Tag tag) -> std::optional<std::string> {
        auto st = weakState.lock();
        if (!st || st->destroyed.load(std::memory_order_acquire)) {
          return std::nullopt;
        }
        std::optional<std::string> out;
        ThreadScope::WithClassLoader([&]() {
          auto javaObj = weakJava.lockLocal();
          if (!javaObj) {
            return;
          }
          static const auto method =
              NucRnAndroidRuntime::javaClassLocal()
                  ->getMethod<local_ref<JString>(jint, jint)>("inspectNativeId");
          auto result = method(javaObj, static_cast<jint>(surfaceId), static_cast<jint>(tag));
          if (result) {
            out = result->toStdString();
          }
        });
        return out;
      },
      ownerId_);

  NucRnRuntime::setPlatformWatchedStatesListener(
      [weakJava = std::move(weakJavaForWatched), weakState = std::move(weakStateForWatched)](
          uint32_t mask) {
        auto st = weakState.lock();
        if (!st || st->destroyed.load(std::memory_order_acquire)) {
          return;
        }
        ThreadScope::WithClassLoader([&]() {
          auto javaObj = weakJava.lockLocal();
          if (!javaObj) {
            return;
          }
          static const auto method =
              NucRnAndroidRuntime::javaClassLocal()
                  ->getMethod<void(jint)>("updateWatchedStatesFromNative");
          method(javaObj, static_cast<jint>(mask));
        });
      },
      ownerId_);

  {
    std::lock_guard<std::mutex> lock(state_->motionScheduleMutex);
    state_->lastMotionMode = NUC_RN_WAKE_OFF;
    state_->lastMotionSeq = 0;
  }

  NucRnRuntime::setPlatformMotionScheduler(
      [weakJava = std::move(weakJavaForSched), weakState = std::move(weakStateForSched)](
          uint8_t mode, double delayMs, uint64_t seq) {
        auto st = weakState.lock();
        if (!st || st->destroyed.load(std::memory_order_acquire)) {
          return;
        }
        {
          // `NucChoreographerDriver.doFrame()` self-reposts while in `MODE_EVERY_FRAME`;
          // skip redundant `EVERY_FRAME -> EVERY_FRAME` JNI hops on every vsync while still
          // forwarding all mode transitions (`OFF`, `ONCE`, or `OFF/ONCE -> EVERY_FRAME`).
          std::lock_guard<std::mutex> lock(st->motionScheduleMutex);
          if (seq < st->lastMotionSeq) {
            return;
          }
          if (mode == NUC_RN_WAKE_EVERY_FRAME &&
              st->lastMotionMode == NUC_RN_WAKE_EVERY_FRAME) {
            st->lastMotionSeq = seq;
            return;
          }
          st->lastMotionMode = mode;
          st->lastMotionSeq = seq;
        }
        ThreadScope::WithClassLoader([&]() {
          auto javaObj = weakJava.lockLocal();
          if (!javaObj) {
            return;
          }
          static const auto method =
              NucRnAndroidRuntime::javaClassLocal()
                  ->getMethod<void(jint, jdouble, jlong)>("scheduleMotionFromNative");
          method(
              javaObj,
              static_cast<jint>(mode),
              static_cast<jdouble>(delayMs),
              static_cast<jlong>(seq));
        });
      },
      ownerId_);

  NucRnRuntime::setPlatformVisualBatchApplier(
      [weakJava = std::move(weakJavaForVisual), weakState = std::move(weakStateForVisual)](
          const std::vector<VisualFrameUpdate>& batch,
          std::vector<std::pair<SurfaceId, Tag>>& outFallbackNodes) -> bool {
        auto st = weakState.lock();
        if (!st || st->destroyed.load(std::memory_order_acquire)) {
          return false;
        }
        bool ok = false;
        ThreadScope::WithClassLoader([&]() {
          auto javaObj = weakJava.lockLocal();
          if (!javaObj) {
            for (const auto& u : batch) {
              outFallbackNodes.emplace_back(u.surfaceId, u.tag);
            }
            return;
          }
          static const auto applyMethod =
              NucRnAndroidRuntime::javaClassLocal()
                  ->getMethod<jboolean(jint, alias_ref<ReadableNativeMap::javaobject>)>(
                      "applyMotionVisualPatchFromNative");
          ok = true;
          for (const auto& upd : batch) {
            folly::dynamic dyn = buildMotionVisualDynamic(
                upd.patch.patch,
                upd.baselineProps,
                upd.effPresentVisual,
                upd.inlineVisual,
                upd.inlineLayout,
                upd.effChangedVisual,
                upd.effResetVisual);
            if (!dyn.isObject() || dyn.empty()) {
              outFallbackNodes.emplace_back(upd.surfaceId, upd.tag);
              continue;
            }
            auto map = ReadableNativeMap::newObjectCxxArgs(std::move(dyn));
            const jboolean applied =
                applyMethod(javaObj, static_cast<jint>(upd.tag), map);
            if (applied == JNI_FALSE) {
              outFallbackNodes.emplace_back(upd.surfaceId, upd.tag);
            }
          }
        });
        return ok;
      },
      ownerId_);
}

local_ref<BindingsInstallerHolder::javaobject> NucRnAndroidRuntime::getBindingsInstallerCxx(
    alias_ref<JFabricUIManager::javaobject> fabricUIManager) {
  configurePlatformCallbacks();
  auto uiManager = extractUiManager(fabricUIManager);
  if (uiManager) {
    state_->uiManager = uiManager;
    NucRnRuntime::installHooks(uiManager, /*installFabricEventListener=*/false);
    NucRnRuntime::logLine(
        "[nucss-rn] android full: commit+mount hooks installed from getBindingsInstaller");
  }

  std::weak_ptr<AndroidRuntimeState> weakState = state_;
  return make_local(BindingsInstallerHolder::newObjectCxxArgs(
      [weakState, uiManager](jsi::Runtime& runtime) {
        auto st = weakState.lock();
        if (!st || st->destroyed.load(std::memory_order_acquire)) {
          return;
        }
        if (uiManager) {
          NucRnRuntime::ensureUiManagerAttached(uiManager, /*installFabricEventListener=*/false);
        }
        NucRnRuntime::installJsi(runtime, /*installFabricEventListener=*/false);
        st->jsiInstalled.store(true, std::memory_order_release);
        NucRnRuntime::logLine(
            "[nucss-rn] android full: JSI installed via TurboModuleWithJSIBindings");
      }));
}

jboolean NucRnAndroidRuntime::nativeInstallWithRuntime(
    alias_ref<JFabricUIManager::javaobject> fabricUIManager,
    jlong jsContextPtr) {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return JNI_FALSE;
  }
  if (state_->jsiInstalled.load(std::memory_order_acquire)) {
    return JNI_TRUE;
  }
  configurePlatformCallbacks();
  auto uiManager = extractUiManager(fabricUIManager);
  if (!uiManager) {
    return JNI_FALSE;
  }
  state_->uiManager = uiManager;
  NucRnRuntime::installHooks(uiManager, /*installFabricEventListener=*/false);
  if (jsContextPtr != 0) {
    auto* runtime = reinterpret_cast<jsi::Runtime*>(jsContextPtr);
    NucRnRuntime::installJsi(*runtime, /*installFabricEventListener=*/false);
    state_->jsiInstalled.store(true, std::memory_order_release);
    NucRnRuntime::logLine("[nucss-rn] android full: hooks+JSI installed via fallback runtime ptr");
    return JNI_TRUE;
  }
  return JNI_FALSE;
}

jboolean NucRnAndroidRuntime::nativeHasPendingPreallocPatches() {
  return NucRnRegistry::instance().hasPendingPreallocPatches() ? JNI_TRUE : JNI_FALSE;
}

void NucRnAndroidRuntime::nativeDrainPreallocPatches() {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  auto items = NucRnRegistry::instance().drainPreallocPatches();
  if (items.empty()) {
    return;
  }
  auto javaObj = weakJavaPart_.lockLocal();
  if (!javaObj) {
    return;
  }
  static const auto applyBatchMethod =
      NucRnAndroidRuntime::javaClassLocal()
          ->getMethod<local_ref<JArrayInt>(
              jint, alias_ref<JArrayInt>, alias_ref<ReadableNativeMap::javaobject>)>(
              "applyPreallocBatchFromNative");

  struct PreallocGroupKey {
    SurfaceId surfaceId{0};
    const folly::dynamic* propsPtr{nullptr};
    bool operator==(const PreallocGroupKey& o) const noexcept {
      return surfaceId == o.surfaceId && propsPtr == o.propsPtr;
    }
  };
  struct PreallocGroupKeyHash {
    size_t operator()(const PreallocGroupKey& k) const noexcept {
      size_t h = std::hash<SurfaceId>{}(k.surfaceId);
      h ^= std::hash<const folly::dynamic*>{}(k.propsPtr) + 0x9e3779b9u + (h << 6) + (h >> 2);
      return h;
    }
  };
  struct PreallocGroup {
    SurfaceId surfaceId{0};
    const folly::dynamic* propsPtr{nullptr};
    std::vector<size_t> itemIndices;
  };
  std::vector<PreallocGroup> groups;
  std::unordered_map<PreallocGroupKey, size_t, PreallocGroupKeyHash> groupByKey;
  groups.reserve(std::min<size_t>(items.size(), 32));

  for (size_t i = 0; i < items.size(); ++i) {
    const auto& props = items[i].props;
    if (!props || !props->isObject() || props->empty()) {
      continue;
    }
    const PreallocGroupKey key{
        .surfaceId = items[i].surfaceId,
        .propsPtr = props.get(),
    };
    auto [it, inserted] = groupByKey.emplace(key, groups.size());
    if (inserted) {
      groups.push_back(PreallocGroup{
          .surfaceId = items[i].surfaceId,
          .propsPtr = props.get(),
          .itemIndices = {i},
      });
    } else {
      groups[it->second].itemIndices.push_back(i);
    }
  }

  std::vector<PendingPreallocPatch> unresolved;
  for (const auto& group : groups) {
    const size_t n = group.itemIndices.size();
    auto jTags = JArrayInt::newArray(n);
    {
      auto pinned = jTags->pin();
      for (size_t i = 0; i < n; ++i) {
        pinned[i] = static_cast<jint>(items[group.itemIndices[i]].tag);
      }
    }
    folly::dynamic propsCopy = *group.propsPtr;
    auto map = ReadableNativeMap::newObjectCxxArgs(std::move(propsCopy));
    auto failedIndices =
        applyBatchMethod(javaObj, static_cast<jint>(group.surfaceId), jTags, map);
    if (failedIndices) {
      auto pinnedFailed = failedIndices->pin();
      for (size_t f = 0; f < pinnedFailed.size(); ++f) {
        const jint localIdx = pinnedFailed[f];
        if (localIdx < 0 || static_cast<size_t>(localIdx) >= n) {
          continue;
        }
        auto& item = items[group.itemIndices[static_cast<size_t>(localIdx)]];
        if (item.retries + 1 < NucRnRegistry::kMaxPreallocRetries) {
          item.retries++;
          unresolved.push_back(std::move(item));
        }
      }
    }
  }
  if (!unresolved.empty()) {
    NucRnRegistry::instance().requeueUnresolvedPreallocPatches(std::move(unresolved));
  }
}

void NucRnAndroidRuntime::nativeSetActiveTags(jint surfaceId, alias_ref<JArrayInt> tags) {
  if (!tags || state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  auto pinned = tags->pin();
  std::vector<Tag> vec;
  vec.reserve(pinned.size());
  for (size_t i = 0; i < pinned.size(); ++i) {
    vec.push_back(static_cast<Tag>(pinned[i]));
  }
  NucRnRuntime::setActiveTags(static_cast<SurfaceId>(surfaceId), vec);
}

void NucRnAndroidRuntime::nativeClearActiveSurface(jint surfaceId) {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  NucRnRuntime::clearActiveSurface(static_cast<SurfaceId>(surfaceId));
}

void NucRnAndroidRuntime::nativeSetFocusedNode(jint surfaceId, jint oldTag, jint newTag) {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  NucRnRuntime::setFocusedNode(
      static_cast<SurfaceId>(surfaceId), static_cast<Tag>(oldTag), static_cast<Tag>(newTag));
}

void NucRnAndroidRuntime::nativeSetHoverTags(jint surfaceId, alias_ref<JArrayInt> tags) {
  if (!tags || state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  auto pinned = tags->pin();
  std::vector<Tag> vec;
  vec.reserve(pinned.size());
  for (size_t i = 0; i < pinned.size(); ++i) {
    vec.push_back(static_cast<Tag>(pinned[i]));
  }
  NucRnRuntime::setHoverTags(static_cast<SurfaceId>(surfaceId), vec);
}

void NucRnAndroidRuntime::nativeClearHoverSurface(jint surfaceId) {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  NucRnRuntime::clearHoverSurface(static_cast<SurfaceId>(surfaceId));
}

void NucRnAndroidRuntime::nativeUninstall() {
  state_->destroyed.store(true, std::memory_order_release);
  state_->jsiInstalled.store(false, std::memory_order_release);
  {
    std::lock_guard<std::mutex> lock(state_->motionScheduleMutex);
    state_->lastMotionMode = NUC_RN_WAKE_OFF;
    state_->lastMotionSeq = 0;
  }
  NucRnRuntime::clearPlatformHooksIfOwner(ownerId_);
  NucRnRuntime::uninstall();
}

void NucRnAndroidRuntime::nativeSetCallInvoker(
    alias_ref<CallInvokerHolder::javaobject> callInvokerHolder) {
  if (state_->destroyed.load(std::memory_order_acquire) || !callInvokerHolder) {
    return;
  }
  auto* cxxHolder = callInvokerHolder->cthis();
  if (cxxHolder == nullptr) {
    return;
  }
  auto invoker = cxxHolder->getCallInvoker();
  if (invoker) {
    NucRnRuntime::setCallInvoker(std::move(invoker));
  }
}

void NucRnAndroidRuntime::nativeSetColorRoles(
    jboolean dark,
    alias_ref<JArrayInt> roles) {
  if (state_->destroyed.load(std::memory_order_acquire) || !roles) {
    return;
  }
  auto pinned = roles->pin();
  if (pinned.size() != NUC_RN_COLOR_ROLE_COUNT) {
    return;
  }
  std::array<uint32_t, NUC_RN_COLOR_ROLE_COUNT> argb{};
  for (size_t i = 0; i < NUC_RN_COLOR_ROLE_COUNT; ++i) {
    argb[i] = static_cast<uint32_t>(pinned[i]);
  }
  NucRnRuntime::setColorRoles(dark == JNI_TRUE, argb.data(), argb.size());
}

void NucRnAndroidRuntime::nativeSetSafeAreaInsets(
    jfloat top,
    jfloat right,
    jfloat bottom,
    jfloat left) {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  NucRnRuntime::setSafeAreaInsets(top, right, bottom, left);
}

void NucRnAndroidRuntime::nativeOnMotionFrame() {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  try {
    NucRnMotion::instance().onFrame(NucRnMotion::nowMs());
  } catch (const std::exception& e) {
    NucRnRuntime::logLine(
        std::string("[nucss-rn] android nativeOnMotionFrame exception: ") + e.what());
  } catch (...) {
    NucRnRuntime::logLine("[nucss-rn] android nativeOnMotionFrame unknown exception");
  }
}

void NucRnAndroidRuntime::nativeRunMainCallback(alias_ref<jclass>, jlong fnPtr) {
  if (fnPtr == 0) {
    return;
  }
  auto fn = reinterpret_cast<void (*)()>(static_cast<uintptr_t>(fnPtr));
  try {
    fn();
  } catch (const std::exception& e) {
    NucRnRuntime::logLine(
        std::string("[nucss-rn] android nativeRunMainCallback exception: ") + e.what());
  } catch (...) {
    NucRnRuntime::logLine("[nucss-rn] android nativeRunMainCallback unknown exception");
  }
}

} // namespace nucss::rn::android
