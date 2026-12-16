#include "CssViewShadowNode.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <limits>
#include <mutex>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

#include <react/debug/react_native_assert.h>
#include <react/renderer/components/view/HostPlatformViewTraitsInitializer.h>
#include <react/renderer/core/LayoutableShadowNode.h>
#include <react/renderer/core/ShadowNodeFragment.h>
#include <react/renderer/graphics/Color.h>
#include <yoga/Yoga.h>

#include "NucRnCssViewLogic.h"
#include "NucRnMotion.h"
#include "NucRnMotionStats.h"
#include "NucRnPhaseMetrics.h"
#include "NucRnRegistry.h"
#include "NucRnRuntime.h"
#include "nucss_rn.h"

namespace facebook::react {

const char NucCssViewComponentName[] = "NucCssView";

namespace {

using nucss::rnlite::CssViewFingerprintMemo;
using nucss::rnlite::NucRnPhaseMetrics;
using nucss::rnlite::NucRnRegistry;
using nucss::rnlite::NucRnRuntime;

// Re-entrancy guard preventing self-deadlock and Rust `&mut NucRnEngine` UB if a direct foreign
// child (e.g. `<LiquidGlassView>` or `<ScrollView>`) wraps a nested `<CssView>` island and
// `measureForeignLeafFn` calls `child->measure()` (which may invoke nested `measureContent()` or
// `layout()`).
// Per-leaf flag pointer (`tlLeafReentrantFlag`) ensures only the specific re-entrant foreign leaf
// skips measurement caching while non-reentrant sibling leaves still populate the cache.
thread_local bool tlInLayoutIsland = false;
thread_local bool* tlLeafReentrantFlag = nullptr;
thread_local uint32_t tlStatsLayoutDepth = 0;

struct StatsLayoutDepthScope {
  StatsLayoutDepthScope() noexcept { ++tlStatsLayoutDepth; }
  ~StatsLayoutDepthScope() noexcept { --tlStatsLayoutDepth; }
};

struct LayoutIslandScope {
  bool prevInIsland;
  bool* prevLeafFlag;
  LayoutIslandScope() noexcept
      : prevInIsland(tlInLayoutIsland), prevLeafFlag(tlLeafReentrantFlag) {
    tlInLayoutIsland = true;
    tlLeafReentrantFlag = nullptr;
  }
  ~LayoutIslandScope() noexcept {
    tlInLayoutIsland = prevInIsland;
    tlLeafReentrantFlag = prevLeafFlag;
  }
};

// Deduplicated async follow-up commit scheduler for `@container` (`needs_commit != 0`) and
// re-entrant nested-island convergence. Always runs strictly outside `registryMutex_` and outside
// `ShadowTree::tryCommit`.
std::mutex gFollowUpMutex;
std::unordered_set<SurfaceId> gFollowUpSurfaces;
std::atomic<bool> gFollowUpScheduled{false};

void drainFollowUpCommitsOnMain() {
  std::vector<SurfaceId> surfaces;
  {
    std::lock_guard<std::mutex> lock(gFollowUpMutex);
    surfaces.reserve(gFollowUpSurfaces.size());
    for (SurfaceId sid : gFollowUpSurfaces) {
      surfaces.push_back(sid);
    }
    gFollowUpSurfaces.clear();
    gFollowUpScheduled.store(false, std::memory_order_release);
  }
  for (SurfaceId sid : surfaces) {
    NucRnRuntime::commitSurface(sid);
  }
}

void scheduleFollowUpCommit(SurfaceId surfaceId) {
  if (NucRnPhaseMetrics::instance().isEnabled()) {
    NucRnPhaseMetrics::local().followUpCommitsScheduled++;
  }
  {
    std::lock_guard<std::mutex> lock(gFollowUpMutex);
    gFollowUpSurfaces.insert(surfaceId);
  }
  if (!gFollowUpScheduled.exchange(true, std::memory_order_acq_rel)) {
    NucRnRuntime::dispatchMain(&drainFollowUpCommitsOnMain);
  }
}

inline bool isFullEngineReady() noexcept {
  return (nuc_rn_capabilities() & NUC_RN_CAP_FULL) != 0u;
}

inline float sanitizeNonNeg(float v) noexcept {
  return (std::isfinite(v) && v > 0.0f) ? v : 0.0f;
}

inline float clampAxis(float v, float minV, float maxV) noexcept {
  float out = sanitizeNonNeg(v);
  if (std::isfinite(minV) && minV > 0.0f && out < minV) {
    out = minV;
  }
  if (std::isfinite(maxV) && maxV >= 0.0f && out > maxV) {
    out = maxV;
  }
  return out;
}

inline uint64_t mixHash(uint64_t h, uint64_t v) noexcept {
  return h ^ (v + 0x9e3779b97f4a7c15ULL + (h << 6) + (h >> 2));
}

// Computes a clone-invariant content fingerprint for a foreign leaf subtree (e.g. `<Paragraph>` +
// `<RawText>` children) using `(familyPtr, propsPtr, stateRevision)` so `CssViewMeasureCache`
// survives `layout()` ShadowNode clones across commits while still invalidating immediately when
// any descendant prop (such as `RawText` text content) or state revision changes.
// m3: Returns `std::nullopt` when subtree depth reaches 8 so deep subtrees bypass the measure
// cache rather than risking stale cache hits from unvisited descendants.
std::optional<uint64_t> computeSubtreeContentFingerprint(
    const ShadowNode& node,
    int depth = 0) noexcept {
  if (depth >= 8) {
    return std::nullopt;
  }
  uint64_t h = 0x517cc1b727220a95ULL;
  const auto& children = node.getChildren();
  h = mixHash(h, static_cast<uint64_t>(children.size()));
  for (const auto& child : children) {
    if (!child) {
      h = mixHash(h, 0u);
      continue;
    }
    h = mixHash(h, reinterpret_cast<uintptr_t>(&child->getFamily()));
    h = mixHash(h, reinterpret_cast<uintptr_t>(child->getProps().get()));
    const auto& st = child->getState();
    h = mixHash(h, st ? static_cast<uint64_t>(st->getRevision()) : 0ULL);
    if (!child->getChildren().empty()) {
      const auto childFp = computeSubtreeContentFingerprint(*child, depth + 1);
      if (!childFp.has_value()) {
        return std::nullopt;
      }
      h = mixHash(h, *childFp);
    }
  }
  return h;
}

// Reads explicit point padding/border from a CssView's Yoga style (only non-zero if the author
// passed inline React `style={{ padding, borderWidth }}`; CSS padding/border are never written to
// CssView's Yoga style).
void readInlineYogaInsets(
    const yoga::Style& yogaStyle,
    float& outHoriz,
    float& outVert) noexcept {
  auto edgePoints = [](const yoga::StyleLength& len) -> float {
    if (len.isPoints()) {
      const float v = len.value().unwrap();
      return (std::isfinite(v) && v > 0.0f) ? v : 0.0f;
    }
    return 0.0f;
  };
  auto resolveEdge = [&](auto getter, yoga::Edge side, yoga::Edge axis, yoga::Edge fallback) -> float {
    const auto s = getter(side);
    if (s.isDefined()) {
      return edgePoints(s);
    }
    const auto a = getter(axis);
    if (a.isDefined()) {
      return edgePoints(a);
    }
    const auto f = getter(fallback);
    if (f.isDefined()) {
      return edgePoints(f);
    }
    return edgePoints(getter(yoga::Edge::All));
  };

  auto pad = [&](yoga::Edge e) { return yogaStyle.padding(e); };
  auto bdr = [&](yoga::Edge e) { return yogaStyle.border(e); };

  const float padLeft = resolveEdge(pad, yoga::Edge::Left, yoga::Edge::Horizontal, yoga::Edge::Start);
  const float padRight = resolveEdge(pad, yoga::Edge::Right, yoga::Edge::Horizontal, yoga::Edge::End);
  const float padTop = resolveEdge(pad, yoga::Edge::Top, yoga::Edge::Vertical, yoga::Edge::Top);
  const float padBottom = resolveEdge(pad, yoga::Edge::Bottom, yoga::Edge::Vertical, yoga::Edge::Bottom);

  const float bdrLeft = resolveEdge(bdr, yoga::Edge::Left, yoga::Edge::Horizontal, yoga::Edge::Start);
  const float bdrRight = resolveEdge(bdr, yoga::Edge::Right, yoga::Edge::Horizontal, yoga::Edge::End);
  const float bdrTop = resolveEdge(bdr, yoga::Edge::Top, yoga::Edge::Vertical, yoga::Edge::Top);
  const float bdrBottom = resolveEdge(bdr, yoga::Edge::Bottom, yoga::Edge::Vertical, yoga::Edge::Bottom);

  outHoriz = padLeft + padRight + bdrLeft + bdrRight;
  outVert = padTop + padBottom + bdrTop + bdrBottom;
}

void collectIslandForeignLeaves(
    const ShadowNode& node,
    bool isRoot,
    std::vector<std::pair<Tag, std::shared_ptr<const ShadowNode>>>& outForeignLeaves) {
  if (const auto* css = dynamic_cast<const CssViewShadowNode*>(&node)) {
    for (const auto& child : css->getChildren()) {
      if (!child) {
        continue;
      }
      const char* name = child->getComponentName();
      if (name != nullptr && std::strcmp(name, "RawText") == 0) {
        continue;
      }
      if (dynamic_cast<const CssViewShadowNode*>(child.get()) != nullptr) {
        collectIslandForeignLeaves(*child, /*isRoot=*/false, outForeignLeaves);
      } else {
        outForeignLeaves.emplace_back(child->getTag(), child);
      }
    }
  } else if (!isRoot) {
    // Foreign subtree boundary: do not descend past direct foreign leaves.
  }
}

void collectIslandCssNodes(
    const ShadowNode& node,
    std::vector<std::pair<Tag, const CssViewShadowNode*>>& outCssNodes) {
  if (const auto* css = dynamic_cast<const CssViewShadowNode*>(&node)) {
    outCssNodes.emplace_back(css->getTag(), css);
    for (const auto& child : css->getChildren()) {
      if (!child) {
        continue;
      }
      const char* name = child->getComponentName();
      if (name != nullptr && std::strcmp(name, "RawText") == 0) {
        continue;
      }
      if (dynamic_cast<const CssViewShadowNode*>(child.get()) != nullptr) {
        collectIslandCssNodes(*child, outCssNodes);
      }
    }
  }
}

const NucRnLayoutFrame* findLayoutFrameByTag(
    const std::vector<NucRnLayoutFrame>& sortedFrames,
    Tag tag) noexcept {
  const auto it = std::lower_bound(
      sortedFrames.begin(),
      sortedFrames.end(),
      static_cast<int32_t>(tag),
      [](const NucRnLayoutFrame& f, int32_t target) noexcept { return f.tag < target; });
  if (it != sortedFrames.end() && it->tag == static_cast<int32_t>(tag)) {
    return &(*it);
  }
  return nullptr;
}

const CssViewShadowNode* findCssNodeByTag(
    const std::vector<std::pair<Tag, const CssViewShadowNode*>>& sortedCssNodes,
    Tag tag) noexcept {
  const auto it = std::lower_bound(
      sortedCssNodes.begin(),
      sortedCssNodes.end(),
      tag,
      [](const std::pair<Tag, const CssViewShadowNode*>& e, Tag target) noexcept {
        return e.first < target;
      });
  if (it != sortedCssNodes.end() && it->first == tag) {
    return it->second;
  }
  return nullptr;
}

struct MeasureRunContext {
  const LayoutContext* layoutContext{nullptr};
  LayoutDirection layoutDirection{LayoutDirection::LeftToRight};
  const ShadowNode* islandRoot{nullptr};
  std::vector<std::pair<Tag, std::shared_ptr<const ShadowNode>>> foreignLeaves;
  // Parallel to `foreignLeaves`.
  std::vector<CssViewFingerprintMemo> fingerprints;
  bool foreignLeavesCollected{false};
  CssViewMeasureCache* cache{nullptr};
  std::vector<Tag>* reentrantForeignTags{nullptr};

  // Returns the index of the foreign leaf `tag` in `foreignLeaves`, or `foreignLeaves.size()`.
  size_t findForeignLeaf(Tag tag) {
    if (!foreignLeavesCollected) {
      foreignLeavesCollected = true;
      if (islandRoot != nullptr) {
        collectIslandForeignLeaves(*islandRoot, /*isRoot=*/true, foreignLeaves);
        std::sort(
            foreignLeaves.begin(),
            foreignLeaves.end(),
            [](const auto& a, const auto& b) noexcept { return a.first < b.first; });
      }
      fingerprints.resize(foreignLeaves.size());
    }
    const auto it = std::lower_bound(
        foreignLeaves.begin(),
        foreignLeaves.end(),
        tag,
        [](const std::pair<Tag, std::shared_ptr<const ShadowNode>>& e, Tag target) noexcept {
          return e.first < target;
        });
    if (it != foreignLeaves.end() && it->first == tag && it->second) {
      return static_cast<size_t>(it - foreignLeaves.begin());
    }
    return foreignLeaves.size();
  }
};

// `LayoutableShadowNode::measure` without handing React the throwaway clone. `measure` lays out a
// `clone({})` of the leaf, and on the JS thread a clone made with the default fragment takes over
// the reference React holds to its node (`ShadowNode::transferRuntimeShadowNodeReference`). React's
// next commit would then start from that clone, with any state its layout wrote (a ScrollView
// records its content bounds), and nucss would see the leaf's content change and probe it again.
// It does not call the virtual `measure`: a leaf class that overrode it would be measured by this
// base behavior. No React Native component (0.82 to 0.88) overrides it; they customize
// `measureContent`, which `layoutTree` still calls.
Size measureLeafClone(
    const ShadowNode& leaf,
    const LayoutContext& layoutContext,
    const LayoutConstraints& constraints) {
  auto clone = leaf.clone({.runtimeShadowNodeReference = false});
  auto& layoutable = static_cast<LayoutableShadowNode&>(*clone);
  auto localContext = layoutContext;
  localContext.affectedNodes = nullptr;
  layoutable.layoutTree(localContext, nucss::rnlite::foreignLeafConstraints(
      constraints, leaf.getTraits().check(ShadowNodeTraits::Trait::RootNodeKind),
      leaf.getComponentName()));
  return layoutable.getLayoutMetrics().frame.size;
}

// Strictly non-reentrant host callback invoked by Rust Taffy for direct foreign leaves.
// All dimensions passed in and returned are border-box logical points (`nucss_rn.h:836-854`).
NucRnSize measureForeignLeafFn(
    int32_t tag,
    float knownW,
    float knownH,
    float availW,
    float availH,
    uint8_t availWMode,
    uint8_t availHMode,
    void* ctx) {
  if (ctx == nullptr) {
    return NucRnSize{0.0f, 0.0f};
  }
  auto* run = static_cast<MeasureRunContext*>(ctx);
  if (run->layoutContext == nullptr) {
    return NucRnSize{0.0f, 0.0f};
  }
  const size_t leafIndex = run->findForeignLeaf(static_cast<Tag>(tag));
  if (leafIndex >= run->foreignLeaves.size()) {
    return NucRnSize{0.0f, 0.0f};
  }
  const auto& child = run->foreignLeaves[leafIndex].second;
  const auto* layoutable = dynamic_cast<const LayoutableShadowNode*>(child.get());
  if (layoutable == nullptr) {
    return NucRnSize{0.0f, 0.0f};
  }

  const float scale = run->layoutContext->pointScaleFactor;
  const float fontScale = run->layoutContext->fontSizeMultiplier;
  const uint8_t dirByte = static_cast<uint8_t>(run->layoutDirection);

  const auto familyShared = child->getFamilyShared();
  const auto propsShared = child->getProps();
  const auto& stateShared = child->getState();
  const uint64_t stateRev = stateShared ? static_cast<uint64_t>(stateShared->getRevision()) : 0ULL;
  const bool phaseOn = NucRnPhaseMetrics::instance().isEnabled();
  // The fingerprint only keys the measure cache: without a cache (first mount) it is not computed.
  std::optional<uint64_t> contentFp;
  if (run->cache != nullptr && familyShared && propsShared) {
    contentFp = run->fingerprints[leafIndex].get([&] {
      if (phaseOn) {
        NucRnPhaseMetrics::local().fingerprintWalks++;
      }
      return computeSubtreeContentFingerprint(*child);
    });
  }

  const bool cacheable =
      contentFp.has_value() && run->cache != nullptr && familyShared && propsShared;
  CssViewMeasureCacheKey cacheKey{};
  if (cacheable) {
    cacheKey = CssViewMeasureCacheKey::make(
        familyShared.get(),
        propsShared.get(),
        stateRev,
        *contentFp,
        knownW,
        knownH,
        availW,
        availH,
        availWMode,
        availHMode,
        scale,
        fontScale,
        dirByte);
    NucRnSize cached{};
    if (run->cache->lookup(cacheKey, familyShared.get(), propsShared.get(), cached)) {
      if (phaseOn) {
        NucRnPhaseMetrics::local().foreignLeafCacheHits++;
      }
      return cached;
    }
  }

  constexpr float kInf = std::numeric_limits<float>::infinity();
  LayoutConstraints constraints{};
  constraints.minimumSize = Size{0.0f, 0.0f};
  constraints.maximumSize = Size{kInf, kInf};
  constraints.layoutDirection = run->layoutDirection;

  if (std::isfinite(knownW)) {
    const float w = sanitizeNonNeg(knownW);
    constraints.minimumSize.width = w;
    constraints.maximumSize.width = w;
  } else if (availWMode == NUC_RN_SPACE_MIN_CONTENT) {
    constraints.maximumSize.width = 0.0f;
  } else if (availWMode == NUC_RN_SPACE_DEFINITE && std::isfinite(availW)) {
    constraints.maximumSize.width = sanitizeNonNeg(availW);
  } else {
    constraints.maximumSize.width = kInf;
  }

  if (std::isfinite(knownH)) {
    const float h = sanitizeNonNeg(knownH);
    constraints.minimumSize.height = h;
    constraints.maximumSize.height = h;
  } else if (availHMode == NUC_RN_SPACE_MIN_CONTENT) {
    constraints.maximumSize.height = 0.0f;
  } else if (availHMode == NUC_RN_SPACE_DEFINITE && std::isfinite(availH)) {
    constraints.maximumSize.height = sanitizeNonNeg(availH);
  } else {
    constraints.maximumSize.height = kInf;
  }

  bool leafReentrant = false;
  bool* prevLeafFlag = tlLeafReentrantFlag;
  tlLeafReentrantFlag = &leafReentrant;
  if (nucss::rnlite::NucRnMotionStats::instance().isEnabled()) {
    nucss::rnlite::NucRnMotionStats::instance().recordForeignLeafMeasure();
  }
  const Size measured = measureLeafClone(*child, *run->layoutContext, constraints);
  tlLeafReentrantFlag = prevLeafFlag;
  if (phaseOn) {
    auto& counters = NucRnPhaseMetrics::local();
    counters.foreignLeafProbes++;
    if (leafReentrant) {
      counters.foreignLeafProbeReentrant++;
    }
  }

  const NucRnSize result{
      .width = sanitizeNonNeg(measured.width),
      .height = sanitizeNonNeg(measured.height),
  };

  if (leafReentrant) {
    if (run->reentrantForeignTags != nullptr) {
      run->reentrantForeignTags->push_back(static_cast<Tag>(tag));
    }
  } else if (cacheable) {
    run->cache->store(cacheKey, familyShared, propsShared, result);
  }
  return result;
}

void collectLayoutFrameCb(const NucRnLayoutFrame* frame, void* ctx) {
  if (frame == nullptr || ctx == nullptr) {
    return;
  }
  auto* out = static_cast<std::vector<NucRnLayoutFrame>*>(ctx);
  out->push_back(*frame);
}

struct PostLayoutStateUpdate {
  bool paintChanged{false};
  uint64_t paintRev{0};
  SharedByteBuffer paintBytes;
  bool motionChanged{false};
  uint64_t motionRev{0};
  SharedByteBuffer motionBytes;
  bool needsView{false};
  bool hidden{false};
  bool isContents{false};
  int32_t zIndex{0};
};

// Recursively applies Taffy layout frames and post-layout CssViewState updates across the island.
// Runs strictly OUTSIDE `NucRnRegistry::mutex()` so foreign `layoutTree()` calls can safely lay
// out any nested `<CssView>` islands without re-entrancy or deadlock.
struct IslandApplyContext {
  const LayoutContext* layoutContext{nullptr};
  LayoutDirection layoutDirection{LayoutDirection::LeftToRight};
  float scale{1.0f};
  const std::vector<NucRnLayoutFrame>* sortedFrames{nullptr};
  const std::unordered_map<Tag, PostLayoutStateUpdate>* stateUpdatesByTag{nullptr};
};

template <typename MetricsT>
constexpr void setLayoutMetricsFontSizeMultiplier(MetricsT& m, Float v) noexcept {
  if constexpr (requires { m.fontSizeMultiplier; }) {
    m.fontSizeMultiplier = v;
  }
}

template <typename MetricsT>
constexpr float getLayoutMetricsFontSizeMultiplier(const MetricsT& m, Float fallback) noexcept {
  if constexpr (requires { m.fontSizeMultiplier; }) {
    return static_cast<float>(m.fontSizeMultiplier);
  } else {
    return static_cast<float>(fallback);
  }
}

void populateCssViewLayoutMetrics(
    LayoutMetrics& metrics,
    const NucRnLayoutFrame& f,
    float relX,
    float relY,
    float snappedW,
    float snappedH,
    const IslandApplyContext& ctx) {
  metrics.frame.origin = Point{.x = relX, .y = relY};
  metrics.frame.size = Size{.width = snappedW, .height = snappedH};
  metrics.borderWidth = EdgeInsets{
      .left = sanitizeNonNeg(f.border_left),
      .top = sanitizeNonNeg(f.border_top),
      .right = sanitizeNonNeg(f.border_right),
      .bottom = sanitizeNonNeg(f.border_bottom),
  };
  metrics.contentInsets = EdgeInsets{
      .left = sanitizeNonNeg(f.border_left) + sanitizeNonNeg(f.padding_left),
      .top = sanitizeNonNeg(f.border_top) + sanitizeNonNeg(f.padding_top),
      .right = sanitizeNonNeg(f.border_right) + sanitizeNonNeg(f.padding_right),
      .bottom = sanitizeNonNeg(f.border_bottom) + sanitizeNonNeg(f.padding_bottom),
  };
  metrics.displayType = ((f.flags & NUC_RN_FRAME_FLAG_HIDDEN) != 0u)
      ? DisplayType::None
      : DisplayType::Flex;
  metrics.layoutDirection = ctx.layoutDirection;
  metrics.pointScaleFactor = ctx.scale;
  setLayoutMetricsFontSizeMultiplier(metrics, ctx.layoutContext->fontSizeMultiplier);
}

bool computeUpdatedCssViewState(
    const CssViewState& cur,
    const NucRnLayoutFrame& f,
    const PostLayoutStateUpdate* upd,
    bool isIslandRoot,
    CssViewState& outState) {
  const bool wantNeedsView = (f.flags & NUC_RN_FRAME_FLAG_FORMS_VIEW) != 0u;
  const bool wantHidden = (f.flags & NUC_RN_FRAME_FLAG_HIDDEN) != 0u;
  const bool wantContents =
      !isIslandRoot && ((f.flags & NUC_RN_FRAME_FLAG_CONTENTS) != 0u);
  const int32_t wantZIndex = f.z_index;

  const bool paintChanged = (upd != nullptr && upd->paintChanged);
  const bool motionChanged = (upd != nullptr && upd->motionChanged);
  const bool metaChanged =
      !cur.initialized ||
      cur.yogaPassthrough ||
      (cur.needsView != wantNeedsView) ||
      (cur.isIslandRoot != isIslandRoot) ||
      (cur.hidden != wantHidden) ||
      (cur.isContents != wantContents) ||
      (cur.zIndex != wantZIndex);

  if (!paintChanged && !motionChanged && !metaChanged) {
    return false;
  }

  outState = cur;
  outState.initialized = true;
  outState.yogaPassthrough = false;
  if (paintChanged) {
    outState.paintRev = upd->paintRev;
    outState.paintBytes = upd->paintBytes;
  }
  if (motionChanged) {
    outState.motionRev = upd->motionRev;
    outState.motionBytes = upd->motionBytes;
  }
  outState.needsView = wantNeedsView;
  outState.isIslandRoot = isIslandRoot;
  outState.hidden = wantHidden;
  outState.isContents = wantContents;
  outState.zIndex = wantZIndex;
  return true;
}

nucss::rnlite::ForeignLeafUpdateAction classifyForeignLeafUpdate(
    const LayoutableShadowNode* existing,
    bool isHidden,
    float relX,
    float relY,
    float snappedW,
    float snappedH,
    const IslandApplyContext& ctx) noexcept {
  if (existing == nullptr) {
    return nucss::rnlite::ForeignLeafUpdateAction::FullRelayout;
  }
  const LayoutMetrics m = existing->getLayoutMetrics();
  const nucss::rnlite::ForeignLeafLayoutSnapshot snap{
      .isLayoutClean = existing->getIsLayoutClean(),
      .isDisplayNone = (m.displayType == DisplayType::None),
      .originX = static_cast<float>(m.frame.origin.x),
      .originY = static_cast<float>(m.frame.origin.y),
      .width = static_cast<float>(m.frame.size.width),
      .height = static_cast<float>(m.frame.size.height),
      .pointScaleFactor = static_cast<float>(m.pointScaleFactor),
      .fontSizeMultiplier =
          getLayoutMetricsFontSizeMultiplier(m, ctx.layoutContext->fontSizeMultiplier),
      .layoutDirection = static_cast<uint8_t>(m.layoutDirection),
  };
  return nucss::rnlite::decideForeignLeafUpdate(
      snap,
      isHidden,
      relX,
      relY,
      snappedW,
      snappedH,
      ctx.scale,
      static_cast<float>(ctx.layoutContext->fontSizeMultiplier),
      static_cast<uint8_t>(ctx.layoutDirection));
}

std::shared_ptr<const std::vector<std::shared_ptr<const ShadowNode>>> applyChildrenFrames(
    const std::vector<std::shared_ptr<const ShadowNode>>& children,
    double parentAbsX,
    double parentAbsY,
    double parentSnappedLeftPx,
    double parentSnappedTopPx,
    const IslandApplyContext& ctx,
    EdgeInsets& outOverflowBounds,
    bool& outAnyChanged) {
  outAnyChanged = false;
  std::shared_ptr<std::vector<std::shared_ptr<const ShadowNode>>> newChildren;

  auto pushUpdated = [&](size_t idx, std::shared_ptr<const ShadowNode> updated) {
    if (!newChildren) {
      newChildren = std::make_shared<std::vector<std::shared_ptr<const ShadowNode>>>();
      newChildren->reserve(children.size());
      for (size_t j = 0; j < idx; ++j) {
        newChildren->push_back(children[j]);
      }
    }
    newChildren->push_back(std::move(updated));
    outAnyChanged = true;
  };

  auto pushUnchanged = [&](const std::shared_ptr<const ShadowNode>& child) {
    if (newChildren) {
      newChildren->push_back(child);
    }
  };

  float minChildX = 0.0f;
  float minChildY = 0.0f;
  float maxChildX = 0.0f;
  float maxChildY = 0.0f;
  bool anyVisibleChild = false;

  auto accumulateBounds = [&](float relX, float relY, float w, float h, const EdgeInsets& childOI) {
    // RN `overflowInset` edges are <= 0 (negative values mean overflowing outside the child box).
    const float childLeft = relX + std::min(static_cast<float>(childOI.left), 0.0f);
    const float childTop = relY + std::min(static_cast<float>(childOI.top), 0.0f);
    const float childRight = relX + w - std::min(static_cast<float>(childOI.right), 0.0f);
    const float childBottom = relY + h - std::min(static_cast<float>(childOI.bottom), 0.0f);
    if (!anyVisibleChild) {
      minChildX = childLeft;
      minChildY = childTop;
      maxChildX = childRight;
      maxChildY = childBottom;
      anyVisibleChild = true;
    } else {
      minChildX = std::min(minChildX, childLeft);
      minChildY = std::min(minChildY, childTop);
      maxChildX = std::max(maxChildX, childRight);
      maxChildY = std::max(maxChildY, childBottom);
    }
  };

  for (size_t idx = 0; idx < children.size(); ++idx) {
    const auto& child = children[idx];
    if (!child) {
      pushUnchanged(child);
      continue;
    }
    const char* compName = child->getComponentName();
    if (compName != nullptr && std::strcmp(compName, "RawText") == 0) {
      pushUnchanged(child);
      continue;
    }

    const NucRnLayoutFrame* fPtr = findLayoutFrameByTag(*ctx.sortedFrames, child->getTag());
    if (fPtr == nullptr) {
      pushUnchanged(child);
      continue;
    }
    const NucRnLayoutFrame& f = *fPtr;

    const auto snapped = nucss::rnlite::snapCssViewFrameDouble(
        parentAbsX,
        parentAbsY,
        parentSnappedLeftPx,
        parentSnappedTopPx,
        f.x,
        f.y,
        f.width,
        f.height,
        ctx.scale);
    const double absX = snapped.absXD;
    const double absY = snapped.absYD;
    const double snappedLeftPx = snapped.snappedLeftPx;
    const double snappedTopPx = snapped.snappedTopPx;
    const float relX = snapped.relX;
    const float relY = snapped.relY;
    const float snappedW = snapped.snappedW;
    const float snappedH = snapped.snappedH;
    const bool isHidden = (f.flags & NUC_RN_FRAME_FLAG_HIDDEN) != 0u;

    if ((f.flags & NUC_RN_FRAME_FLAG_CSS_VIEW) != 0u) {
      const auto* cssChild = dynamic_cast<const CssViewShadowNode*>(child.get());
      if (cssChild == nullptr) {
        pushUnchanged(child);
        continue;
      }

      const PostLayoutStateUpdate* upd = nullptr;
      if (!ctx.stateUpdatesByTag->empty()) {
        auto uIt = ctx.stateUpdatesByTag->find(child->getTag());
        if (uIt != ctx.stateUpdatesByTag->end()) {
          upd = &uIt->second;
        }
      }

      CssViewState nextState{};
      const bool stateChanged = computeUpdatedCssViewState(
          cssChild->stateDataOrDefault(), f, upd, /*isIslandRoot=*/false, nextState);

      EdgeInsets childOverflowBounds{};
      bool grandChanged = false;
      const auto& grandChildren = cssChild->getChildren();
      std::shared_ptr<const std::vector<std::shared_ptr<const ShadowNode>>> clonedGrandChildren;
      if (!grandChildren.empty()) {
        clonedGrandChildren = applyChildrenFrames(
            grandChildren,
            absX,
            absY,
            snappedLeftPx,
            snappedTopPx,
            ctx,
            childOverflowBounds,
            grandChanged);
      }

      LayoutMetrics targetMetrics = cssChild->getLayoutMetrics();
      populateCssViewLayoutMetrics(targetMetrics, f, relX, relY, snappedW, snappedH, ctx);
      targetMetrics.overflowInset = EdgeInsets{
          .left = std::min(childOverflowBounds.left, Float{0.0f}),
          .top = std::min(childOverflowBounds.top, Float{0.0f}),
          .right = -std::max(childOverflowBounds.right - snappedW, Float{0.0f}),
          .bottom = -std::max(childOverflowBounds.bottom - snappedH, Float{0.0f}),
      };

      const bool metricsChanged = !(cssChild->getLayoutMetrics() == targetMetrics);
      if (!stateChanged && !grandChanged && !metricsChanged) {
        // Unchanged child CssView: reuse existing ShadowNode without cloning (M4).
        if (!isHidden) {
          accumulateBounds(relX, relY, snappedW, snappedH, targetMetrics.overflowInset);
        }
        pushUnchanged(child);
        continue;
      }

      ShadowNodeFragment frag{
          .props = ShadowNodeFragment::propsPlaceholder(),
          .children = (grandChanged && clonedGrandChildren)
              ? clonedGrandChildren
              : ShadowNodeFragment::childrenPlaceholder(),
          .state = stateChanged ? cssChild->makeNextState(std::move(nextState))
                                : ShadowNodeFragment::statePlaceholder(),
      };

      auto clonedNode = child->clone(frag);
      if (NucRnPhaseMetrics::instance().isEnabled()) {
        NucRnPhaseMetrics::local().cssChildClones++;
      }
      auto& clonedCss = static_cast<CssViewShadowNode&>(*clonedNode);
      clonedCss.setLayoutMetrics(targetMetrics);

      if (ctx.layoutContext->affectedNodes != nullptr) {
        ctx.layoutContext->affectedNodes->push_back(&clonedCss);
      }
      if (!isHidden) {
        accumulateBounds(relX, relY, snappedW, snappedH, targetMetrics.overflowInset);
      }
      pushUpdated(idx, std::move(clonedNode));
    } else {
      // Direct foreign leaf (e.g. <Paragraph>, <Image>, <LiquidGlassView>, <RNSVGSvgView>, <Switch>):
      // 1. If clean and both size + origin match -> reuse ShadowNode directly (zero clone).
      // 2. If clean and size/scale/font/dir match (move-only!) -> clone and update ONLY
      //    `frame.origin`, skipping Yoga `layoutTree()` completely.
      // 3. Otherwise clone, run Yoga `layoutTree` at the exact snapped border-box size, and set
      //    ONLY `frame.origin` (+ `displayType = None` when hidden).
      const auto* existingLayoutable = dynamic_cast<const LayoutableShadowNode*>(child.get());
      const auto leafAction = classifyForeignLeafUpdate(
          existingLayoutable, isHidden, relX, relY, snappedW, snappedH, ctx);
      if (leafAction == nucss::rnlite::ForeignLeafUpdateAction::ReuseUnchanged) {
        if (!isHidden) {
          accumulateBounds(
              relX, relY, snappedW, snappedH, existingLayoutable->getLayoutMetrics().overflowInset);
        }
        pushUnchanged(child);
        continue;
      }

      auto clonedNode = child->clone({});
      EdgeInsets leafOI{};
      if (auto* layoutableChild = dynamic_cast<LayoutableShadowNode*>(clonedNode.get())) {
        if (isHidden) {
          LayoutMetrics childMetrics = layoutableChild->getLayoutMetrics();
          childMetrics.frame = Rect{
              .origin = Point{.x = relX, .y = relY},
              .size = Size{.width = 0.0f, .height = 0.0f},
          };
          childMetrics.displayType = DisplayType::None;
          childMetrics.pointScaleFactor = ctx.scale;
          setLayoutMetricsFontSizeMultiplier(childMetrics, ctx.layoutContext->fontSizeMultiplier);
          childMetrics.layoutDirection = ctx.layoutDirection;
          layoutableChild->setLayoutMetrics(childMetrics);
        } else if (leafAction == nucss::rnlite::ForeignLeafUpdateAction::MoveOriginOnly) {
          LayoutMetrics childMetrics = existingLayoutable->getLayoutMetrics();
          childMetrics.frame.origin = Point{.x = relX, .y = relY};
          layoutableChild->setLayoutMetrics(childMetrics);
          leafOI = childMetrics.overflowInset;
        } else {
          const Size exactSize{.width = snappedW, .height = snappedH};
          if (nucss::rnlite::NucRnMotionStats::instance().isEnabled()) {
            nucss::rnlite::NucRnMotionStats::instance().recordForeignLeafReLayout();
          }
          if (NucRnPhaseMetrics::instance().isEnabled()) {
            NucRnPhaseMetrics::local().foreignLeafReLayouts++;
          }
          layoutableChild->layoutTree(
              *ctx.layoutContext,
              nucss::rnlite::foreignLeafConstraints(
                  LayoutConstraints{
                      .minimumSize = exactSize,
                      .maximumSize = exactSize,
                      .layoutDirection = ctx.layoutDirection,
                  },
                  child->getTraits().check(ShadowNodeTraits::Trait::RootNodeKind),
                  child->getComponentName()));
          LayoutMetrics childMetrics = layoutableChild->getLayoutMetrics();
          childMetrics.frame.origin = Point{.x = relX, .y = relY};
          layoutableChild->setLayoutMetrics(childMetrics);
          leafOI = childMetrics.overflowInset;
        }
        if (ctx.layoutContext->affectedNodes != nullptr) {
          ctx.layoutContext->affectedNodes->push_back(layoutableChild);
        }
      }
      if (!isHidden) {
        accumulateBounds(relX, relY, snappedW, snappedH, leafOI);
      }
      pushUpdated(idx, std::move(clonedNode));
    }
  }

  if (anyVisibleChild) {
    outOverflowBounds.left = minChildX;
    outOverflowBounds.top = minChildY;
    outOverflowBounds.right = maxChildX;
    outOverflowBounds.bottom = maxChildY;
  } else {
    outOverflowBounds = EdgeInsets{};
  }
  return outAnyChanged ? newChildren : nullptr;
}

} // namespace

CssViewShadowNode::CssViewShadowNode(
    const ShadowNodeFragment& fragment,
    const ShadowNodeFamily::Shared& family,
    ShadowNodeTraits traits)
    : ConcreteViewShadowNode(fragment, family, traits), familyWeak_(family) {
  initialize(false);
}

CssViewShadowNode::CssViewShadowNode(
    const ShadowNode& sourceShadowNode,
    const ShadowNodeFragment& fragment)
    : ConcreteViewShadowNode(sourceShadowNode, fragment),
      familyWeak_(static_cast<const CssViewShadowNode&>(sourceShadowNode).familyWeak_) {
  const auto& src = static_cast<const CssViewShadowNode&>(sourceShadowNode);
  lastMeasuredBorderBoxBits_.store(
      src.lastMeasuredBorderBoxBits_.load(std::memory_order_relaxed),
      std::memory_order_relaxed);
  if (!fragment.children && !fragment.props && !fragment.state) {
    lastLayoutCache_ = src.lastLayoutCache_;
  }

  // B1: Compute measurement invalidation here where the TRUE `sourceShadowNode` is available!
  // RN 0.88.1's `YogaLayoutableShadowNode::completeClone` invokes
  // `shouldNewRevisionDirtyMeasurement(*this, fragment)` passing `*this` instead of the source.
  bool yogaStyleChanged = false;
  if (fragment.props) {
    const auto& srcView = static_cast<const ViewProps&>(*src.getProps());
    const auto& dstView = static_cast<const ViewProps&>(*getProps());
    yogaStyleChanged = (srcView.yogaStyle != dstView.yogaStyle);
  }
  const auto& srcSt = src.stateDataOrDefault();
  const auto& dstSt = stateDataOrDefault();
  measurementInvalidated_ = nucss::rnlite::shouldInvalidateCssViewMeasurement(
      static_cast<bool>(fragment.children),
      yogaStyleChanged,
      static_cast<bool>(fragment.state),
      srcSt.layoutVersion,
      dstSt.layoutVersion,
      srcSt.isIslandRoot,
      dstSt.isIslandRoot,
      srcSt.hidden,
      dstSt.hidden,
      srcSt.isContents,
      dstSt.isContents,
      srcSt.yogaPassthrough,
      dstSt.yogaPassthrough);

  if (!fragment.props && !fragment.state) {
    // Props and state are the source's, so `initialize()` would reproduce the source's traits.
    // Only the base constructor overwrote some of them (`Hidden`, `orderIndex_`) from props
    // alone; restore those instead of re-deriving everything. Yoga clones every child this way
    // on each layout pass.
    if (src.getTraits().check(ShadowNodeTraits::Trait::Hidden)) {
      traits_.set(ShadowNodeTraits::Trait::Hidden);
    } else {
      traits_.unset(ShadowNodeTraits::Trait::Hidden);
    }
    orderIndex_ = src.getOrderIndex();
#ifdef REACT_NATIVE_DEBUG
    const auto restoredTraits = traits_.get();
    const int restoredOrderIndex = orderIndex_;
    initialize(false);
    react_native_assert(traits_.get() == restoredTraits && orderIndex_ == restoredOrderIndex);
#endif
    return;
  }
  const bool dynamicPassthroughFlip =
      (src.getState() != nullptr) && srcSt.initialized && !srcSt.yogaPassthrough &&
      dstSt.yogaPassthrough;
  initialize(dynamicPassthroughFlip);
}

CssViewState CssViewShadowNode::initialStateData(
    const Props::Shared& /*props*/,
    const ShadowNodeFamily::Shared& /*family*/,
    const ComponentDescriptor& /*componentDescriptor*/) {
  // Do NOT eagerly allocate `measureCache` on every CssView: allocate lazily only on Taffy island
  // roots so inner CssViews carry zero heap overhead for foreign-leaf measurement caching.
  return CssViewState{};
}

const CssViewState& CssViewShadowNode::stateDataOrDefault() const noexcept {
  if (!state_) {
    return CssViewState::defaultPassthrough();
  }
  return static_cast<const ConcreteState&>(*state_).getData();
}

State::Shared CssViewShadowNode::makeNextState(CssViewState&& nextData) const {
  auto data = std::make_shared<const CssViewState>(std::move(nextData));
  if (state_) {
    return std::make_shared<const ConcreteState>(std::move(data), *state_);
  }
  if (auto mostRecent = getFamily().getMostRecentState()) {
    return std::make_shared<const ConcreteState>(std::move(data), *mostRecent);
  }
  return std::make_shared<const ConcreteState>(std::move(data), familyWeak_);
}

void CssViewShadowNode::assignStateData(CssViewState&& nextData) {
  ensureUnsealed();
  state_ = makeNextState(std::move(nextData));
}

void CssViewShadowNode::storeLastMeasuredBorderBox(Size size) const noexcept {
  const float w = sanitizeNonNeg(size.width);
  const float h = sanitizeNonNeg(size.height);
  uint32_t wBits = 0;
  uint32_t hBits = 0;
  std::memcpy(&wBits, &w, sizeof(wBits));
  std::memcpy(&hBits, &h, sizeof(hBits));
  const uint64_t packed = (static_cast<uint64_t>(wBits) << 32) | static_cast<uint64_t>(hBits);
  lastMeasuredBorderBoxBits_.store(packed, std::memory_order_relaxed);
}

Size CssViewShadowNode::loadLastMeasuredBorderBox(Size fallback) const noexcept {
  const uint64_t packed = lastMeasuredBorderBoxBits_.load(std::memory_order_relaxed);
  if (packed == kNoLastMeasuredBorderBox) {
    return fallback;
  }
  const uint32_t wBits = static_cast<uint32_t>(packed >> 32);
  const uint32_t hBits = static_cast<uint32_t>(packed & 0xFFFFFFFFULL);
  float w = 0.0f;
  float h = 0.0f;
  std::memcpy(&w, &wBits, sizeof(w));
  std::memcpy(&h, &hBits, sizeof(h));
  return Size{.width = w, .height = h};
}

void CssViewShadowNode::initialize(bool cloneChildrenOnPassthroughFlip) noexcept {
  const auto& viewProps = static_cast<const ViewProps&>(*props_);
  const auto& st = stateDataOrDefault();

  auto hasBorder = [&]() {
    for (auto edge : yoga::ordinals<yoga::Edge>()) {
      if (viewProps.yogaStyle.border(edge).isDefined()) {
        return true;
      }
    }
    return false;
  };

  const bool propsFormsStackingContext =
      !viewProps.collapsable ||
      viewProps.pointerEvents == PointerEventsMode::BoxOnly ||
      viewProps.pointerEvents == PointerEventsMode::None ||
      !viewProps.nativeId.empty() ||
      viewProps.accessible ||
      viewProps.opacity != 1.0f ||
      viewProps.transform != Transform{} ||
      (viewProps.zIndex.has_value() &&
       viewProps.yogaStyle.positionType() != yoga::PositionType::Static) ||
      viewProps.yogaStyle.display() == yoga::Display::None ||
      viewProps.getClipsContentToBounds() ||
      viewProps.events.bits.any() ||
      isColorMeaningful(viewProps.shadowColor) ||
      viewProps.accessibilityElementsHidden ||
      viewProps.accessibilityViewIsModal ||
      viewProps.importantForAccessibility != ImportantForAccessibility::Auto ||
      viewProps.removeClippedSubviews ||
      viewProps.cursor != Cursor::Auto ||
      !viewProps.filter.empty() ||
      viewProps.mixBlendMode != BlendMode::Normal ||
      viewProps.isolation == Isolation::Isolate ||
      HostPlatformViewTraitsInitializer::formsStackingContext(viewProps) ||
      !viewProps.accessibilityOrder.empty();

  const bool propsFormsView =
      propsFormsStackingContext ||
      isColorMeaningful(viewProps.backgroundColor) ||
      hasBorder() ||
      !viewProps.testId.empty() ||
      !viewProps.boxShadow.empty() ||
      !viewProps.backgroundImage.empty() ||
      HostPlatformViewTraitsInitializer::formsView(viewProps) ||
      viewProps.outlineWidth > 0.0f;

  const bool formsStackingContext =
      propsFormsStackingContext ||
      (!st.nativePaint && st.needsView) ||
      st.hasZIndex ||
      (st.zIndex != 0);
  const bool formsView = propsFormsView || st.needsView;

  if (formsView) {
    traits_.set(ShadowNodeTraits::Trait::FormsView);
  } else {
    traits_.unset(ShadowNodeTraits::Trait::FormsView);
  }

  if (formsStackingContext) {
    traits_.set(ShadowNodeTraits::Trait::FormsStackingContext);
  } else {
    traits_.unset(ShadowNodeTraits::Trait::FormsStackingContext);
  }

  if (!viewProps.collapsableChildren) {
    traits_.set(ShadowNodeTraits::Trait::ChildrenFormStackingContext);
  } else {
    traits_.unset(ShadowNodeTraits::Trait::ChildrenFormStackingContext);
  }

  if (st.hidden || viewProps.yogaStyle.display() == yoga::Display::None) {
    traits_.set(ShadowNodeTraits::Trait::Hidden);
  } else {
    traits_.unset(ShadowNodeTraits::Trait::Hidden);
  }

  // Never set `ForceFlattenView` (`display: contents`) on a Taffy island root — island roots must
  // participate in Yoga as a measurable leaf box.
  if (!st.isIslandRoot &&
      (st.isContents || viewProps.yogaStyle.display() == yoga::Display::Contents)) {
    traits_.set(ShadowNodeTraits::Trait::ForceFlattenView);
  } else {
    traits_.unset(ShadowNodeTraits::Trait::ForceFlattenView);
  }

  if (st.zIndex != 0) {
    orderIndex_ = st.zIndex;
  }

  // Dynamically toggle between native Yoga container mode (`yogaPassthrough == true`) and Taffy
  // measurable-leaf mode (`yogaPassthrough == false`). Always uphold Yoga's strict invariant that
  // a node never has both a measureFunc and Yoga children simultaneously.
  const bool isCurrentlyLeaf = traits_.check(ShadowNodeTraits::Trait::LeafYogaNode);
  if (st.yogaPassthrough && isCurrentlyLeaf) {
    // On a post-mount dynamic Taffy -> Yoga flip, existing children were committed & sealed in the
    // prior tree with `YGNodeGetOwner == nullptr`. Clone each layoutable child before
    // `updateYogaChildren()` so `adoptYogaChild` never mutates a sealed node shared with the old
    // tree (on initial mount `srcSt.initialized == false`, so children are already fresh/unsealed).
    if (cloneChildrenOnPassthroughFlip && children_ && !children_->empty()) {
      auto clonedChildren =
          std::make_shared<std::vector<std::shared_ptr<const ShadowNode>>>();
      clonedChildren->reserve(children_->size());
      for (const auto& child : *children_) {
        if (child && dynamic_cast<const YogaLayoutableShadowNode*>(child.get()) != nullptr) {
          clonedChildren->push_back(child->clone({}));
        } else {
          clonedChildren->push_back(child);
        }
      }
      children_ = std::move(clonedChildren);
    }
    traits_.unset(ShadowNodeTraits::Trait::LeafYogaNode);
    traits_.unset(ShadowNodeTraits::Trait::MeasurableYogaNode);
    YGNodeSetMeasureFunc(&yogaNode_, nullptr);
    yogaNode_.setDirty(true);
    updateYogaChildren();
  } else if (!st.yogaPassthrough && !isCurrentlyLeaf) {
    // Temporarily swap `children_` to empty so `updateYogaChildren()` clears BOTH `yogaNode_`
    // children and private `yogaLayoutableChildren_` cleanly without touching RN private members
    // or mutating `ShadowNodeFamily::mostRecentState_`.
    auto savedChildren = std::move(children_);
    children_ = ShadowNode::emptySharedShadowNodeSharedList();
    updateYogaChildren();
    children_ = std::move(savedChildren);
    traits_.set(ShadowNodeTraits::Trait::LeafYogaNode);
    traits_.set(ShadowNodeTraits::Trait::MeasurableYogaNode);
    enableMeasurement();
    yogaNode_.setDirty(true);
  }
}

bool CssViewShadowNode::shouldNewRevisionDirtyMeasurement(
    const ShadowNode& /*sourceShadowNode*/,
    const ShadowNodeFragment& fragment) const {
  return measurementInvalidated_ || static_cast<bool>(fragment.children);
}

Size CssViewShadowNode::measureContent(
    const LayoutContext& layoutContext,
    const LayoutConstraints& layoutConstraints) const {
  const auto& st = stateDataOrDefault();
  if (st.yogaPassthrough || !st.isIslandRoot || !isFullEngineReady()) {
    return Size{0.0f, 0.0f};
  }

  if (st.hidden) {
    return Size{0.0f, 0.0f};
  }

  // Re-entrancy guard: if we are already inside an outer `nuc_rn_layout_island()` on this thread
  // (e.g. a foreign `<LiquidGlassView>` inside a `<CssView>` wrapping another `<CssView>`),
  // never re-enter `NucRnEngine` (avoids self-deadlock and Rust `&mut` UB).
  if (tlInLayoutIsland) {
    if (tlLeafReentrantFlag != nullptr) {
      *tlLeafReentrantFlag = true;
    }
    const Size fallback = loadLastMeasuredBorderBox(getLayoutMetrics().frame.size);
    return Size{
        .width = clampAxis(
            fallback.width,
            layoutConstraints.minimumSize.width,
            layoutConstraints.maximumSize.width),
        .height = clampAxis(
            fallback.height,
            layoutConstraints.minimumSize.height,
            layoutConstraints.maximumSize.height),
    };
  }

  const bool statsOn = nucss::rnlite::NucRnMotionStats::instance().isEnabled();
  const bool phaseOn = NucRnPhaseMetrics::instance().isEnabled();
  const bool timed = statsOn || phaseOn;
  const double measureStartUs = timed ? nucss::rnlite::NucRnMotionStats::steadyNowUs() : 0.0;
  double measureRustUs = 0.0;

  float inlineHorizInset = 0.0f;
  float inlineVertInset = 0.0f;
  readInlineYogaInsets(getConcreteProps().yogaStyle, inlineHorizInset, inlineVertInset);

  const auto widthConstraint = nucss::rnlite::resolveCssViewMeasureAxis(
      layoutConstraints.minimumSize.width,
      layoutConstraints.maximumSize.width,
      inlineHorizInset);
  const auto heightConstraint = nucss::rnlite::resolveCssViewMeasureAxis(
      layoutConstraints.minimumSize.height,
      layoutConstraints.maximumSize.height,
      inlineVertInset);
  const float knownW = widthConstraint.known;
  const float availW = widthConstraint.avail;
  const uint8_t availWMode = widthConstraint.availMode;
  const float knownH = heightConstraint.known;
  const float availH = heightConstraint.avail;
  const uint8_t availHMode = heightConstraint.availMode;

  std::vector<Tag> measureReentrantForeignTags;
  MeasureRunContext measureCtx{};
  measureCtx.layoutContext = &layoutContext;
  measureCtx.layoutDirection = layoutConstraints.layoutDirection;
  measureCtx.islandRoot = this;
  measureCtx.cache = st.measureCache.get();
  measureCtx.reentrantForeignTags = &measureReentrantForeignTags;

  const float scale =
      (layoutContext.pointScaleFactor > 0.0f) ? layoutContext.pointScaleFactor : 1.0f;

  NucRnIslandResult result{};
  result.struct_size = sizeof(NucRnIslandResult);
  int32_t rc = -1;
  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());
    NucRnEngine* eng = reg.engineLocked();
    {
      LayoutIslandScope scope;
      const double rustStartUs = timed ? nucss::rnlite::NucRnMotionStats::steadyNowUs() : 0.0;
      rc = nuc_rn_layout_island(
          eng,
          getSurfaceId(),
          getTag(),
          knownW,
          knownH,
          availW,
          availH,
          availWMode,
          availHMode,
          scale,
          NUC_RN_LAYOUT_FLAG_MEASURE_ONLY,
          &measureForeignLeafFn,
          &measureCtx,
          nullptr,
          nullptr,
          &result);
      if (timed) {
        measureRustUs = nucss::rnlite::NucRnMotionStats::steadyNowUs() - rustStartUs;
      }
    }
    // Invalidate Taffy's cache for any foreign leaf that hit re-entrancy during `measureContent`
    // so the subsequent `layout()` pass re-measures it, observes `reentrantForeignTags`, and
    // schedules the bounded follow-up convergence commit instead of hitting a stale Pass-1 entry.
    for (Tag foreignTag : measureReentrantForeignTags) {
      nuc_rn_mark_layout_dirty(eng, getSurfaceId(), foreignTag);
    }
  }

  if (timed) {
    const double measureUs = nucss::rnlite::NucRnMotionStats::steadyNowUs() - measureStartUs;
    if (statsOn) {
      nucss::rnlite::NucRnMotionStats::instance().recordMeasure(
          measureUs, measureRustUs, tlStatsLayoutDepth > 0);
    }
    if (phaseOn) {
      auto& counters = NucRnPhaseMetrics::local();
      counters.measureCalls++;
      counters.measureUs += measureUs;
      counters.rustUs += measureRustUs;
    }
  }

  if (rc != 0) {
    return Size{
        .width = clampAxis(
            0.0f, layoutConstraints.minimumSize.width, layoutConstraints.maximumSize.width),
        .height = clampAxis(
            0.0f, layoutConstraints.minimumSize.height, layoutConstraints.maximumSize.height),
    };
  }

  storeLastMeasuredBorderBox(Size{
      .width = sanitizeNonNeg(result.root_width),
      .height = sanitizeNonNeg(result.root_height),
  });

  const float contentW = std::max(0.0f, sanitizeNonNeg(result.root_width) - inlineHorizInset);
  const float contentH = std::max(0.0f, sanitizeNonNeg(result.root_height) - inlineVertInset);
  return Size{
      .width = clampAxis(
          contentW, layoutConstraints.minimumSize.width, layoutConstraints.maximumSize.width),
      .height = clampAxis(
          contentH, layoutConstraints.minimumSize.height, layoutConstraints.maximumSize.height),
  };
}

void CssViewShadowNode::layout(LayoutContext layoutContext) {
  ensureUnsealed();

  const auto& st = stateDataOrDefault();
  if (st.yogaPassthrough) {
    YogaLayoutableShadowNode::layout(layoutContext);
    return;
  }

  // B2: Re-entrancy guard BEFORE acquiring `registryMutex_`. If a foreign leaf's `measure()`
  // triggers `layoutTree()` on a nested `<CssView>` island while the outer island holds
  // `registryMutex_`, bail out immediately and mark the per-leaf re-entrancy flag so the outer
  // island schedules a bounded convergence follow-up pass.
  if (tlInLayoutIsland) {
    if (tlLeafReentrantFlag != nullptr) {
      *tlLeafReentrantFlag = true;
    }
    return;
  }

  if (!st.isIslandRoot || !isFullEngineReady()) {
    return;
  }

  const bool statsOn = nucss::rnlite::NucRnMotionStats::instance().isEnabled();
  const bool phaseOn = NucRnPhaseMetrics::instance().isEnabled();
  const bool timed = statsOn || phaseOn;
  const bool statsNested = (tlStatsLayoutDepth > 0);
  StatsLayoutDepthScope statsDepthScope;
  const double layoutStartUs = timed ? nucss::rnlite::NucRnMotionStats::steadyNowUs() : 0.0;
  double layoutRustUs = 0.0;
  double applyFramesUs = 0.0;

  // Lazily ensure island root owns a persistent cross-commit measure cache.
  std::shared_ptr<CssViewMeasureCache> activeCache = st.measureCache;
  if (!activeCache) {
    activeCache = std::make_shared<CssViewMeasureCache>();
    CssViewState initCacheState = st;
    initCacheState.measureCache = activeCache;
    assignStateData(std::move(initCacheState));
  }

  const LayoutMetrics myMetrics = getLayoutMetrics();
  const float scale =
      (layoutContext.pointScaleFactor > 0.0f) ? layoutContext.pointScaleFactor : 1.0f;
  const float rootW = sanitizeNonNeg(myMetrics.frame.size.width);
  const float rootH = sanitizeNonNeg(myMetrics.frame.size.height);

  const bool inputsUnchanged =
      lastLayoutCache_.valid &&
      lastLayoutCache_.childrenPtr == children_.get() &&
      lastLayoutCache_.propsPtr == props_.get() &&
      lastLayoutCache_.layoutVersion == stateDataOrDefault().layoutVersion &&
      std::abs(lastLayoutCache_.frameSize.width - rootW) < 1e-4f &&
      std::abs(lastLayoutCache_.frameSize.height - rootH) < 1e-4f &&
      std::abs(lastLayoutCache_.pointScaleFactor - scale) < 1e-4f &&
      std::abs(lastLayoutCache_.fontSizeMultiplier - layoutContext.fontSizeMultiplier) < 1e-4f &&
      lastLayoutCache_.layoutDirection == myMetrics.layoutDirection;

  std::vector<Tag> reentrantForeignTags;
  MeasureRunContext measureCtx{};
  measureCtx.layoutContext = &layoutContext;
  measureCtx.layoutDirection = myMetrics.layoutDirection;
  measureCtx.islandRoot = this;
  measureCtx.cache = activeCache.get();
  measureCtx.reentrantForeignTags = &reentrantForeignTags;

  std::vector<NucRnLayoutFrame> rawFrames;
  rawFrames.reserve(64);

  std::vector<std::pair<Tag, const CssViewShadowNode*>> sortedCssNodes;
  std::unordered_map<Tag, PostLayoutStateUpdate> stateUpdatesByTag;
  NucRnIslandResult result{};
  result.struct_size = sizeof(NucRnIslandResult);
  int32_t rc = -1;
  bool needReentrantFollowUp = false;
  bool skippedClean = false;
  bool hasMotionSchedule = false;
  NucRnMotionSchedule motionSchedule{};
  motionSchedule.struct_size = sizeof(NucRnMotionSchedule);
  uint64_t motionScheduleSeq = 0;

  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());
    NucRnEngine* eng = reg.engineLocked();

    if (inputsUnchanged) {
      NucRnCssViewMeta meta{};
      meta.struct_size = sizeof(NucRnCssViewMeta);
      if (nuc_rn_get_css_view_meta(eng, getSurfaceId(), getTag(), &meta) == 1 &&
          meta.layout_dirty == 0u) {
        skippedClean = true;
      }
    }

    if (!skippedClean) {
      LayoutIslandScope scope;
      const double rustStartUs = timed ? nucss::rnlite::NucRnMotionStats::steadyNowUs() : 0.0;
      rc = nuc_rn_layout_island(
          eng,
          getSurfaceId(),
          getTag(),
          rootW,
          rootH,
          rootW,
          rootH,
          NUC_RN_SPACE_DEFINITE,
          NUC_RN_SPACE_DEFINITE,
          scale,
          NUC_RN_LAYOUT_FLAG_NONE,
          &measureForeignLeafFn,
          &measureCtx,
          &collectLayoutFrameCb,
          &rawFrames,
          &result);
      if (timed) {
        layoutRustUs = nucss::rnlite::NucRnMotionStats::steadyNowUs() - rustStartUs;
      }

      if (rc == 0) {
        auto sIt = reg.surfaces_.find(getSurfaceId());
        nucss::rnlite::PendingCommitState* activePending = nullptr;
        if (sIt != reg.surfaces_.end()) {
          auto& inFlight = sIt->second.inFlightCommits;
          for (auto it = inFlight.rbegin(); it != inFlight.rend(); ++it) {
            if (*it && ((*it)->activeInEngine || (*it)->awaitingDidCommit)) {
              activePending = it->get();
              break;
            }
          }
        }

        // Pull updated post-layout CssPaint / CssMotion wire buffers (e.g. box-dependent gradients,
        // percentage radii, @container transitions).
        // M1: Stage motion acks on the active `PendingCommitState` so speculative commit rollbacks
        // never drop motion records; fall back to immediate ack only when laying out without an
        // in-flight speculative commit (e.g. native-driven resize).
        bool anyCssPaintOrMotion = false;
        for (const auto& f : rawFrames) {
          if ((f.flags & NUC_RN_FRAME_FLAG_CSS_VIEW) != 0u &&
              (f.paint_rev > 0u || f.motion_rev > 0u)) {
            anyCssPaintOrMotion = true;
            break;
          }
        }
        if (anyCssPaintOrMotion) {
          collectIslandCssNodes(*this, sortedCssNodes);
          std::sort(
              sortedCssNodes.begin(),
              sortedCssNodes.end(),
              [](const auto& a, const auto& b) noexcept { return a.first < b.first; });
        }
        for (const auto& f : rawFrames) {
          if ((f.flags & NUC_RN_FRAME_FLAG_CSS_VIEW) == 0u ||
              (f.paint_rev == 0u && f.motion_rev == 0u)) {
            continue;
          }
          const CssViewShadowNode* cssNode = findCssNodeByTag(sortedCssNodes, static_cast<Tag>(f.tag));
          if (cssNode == nullptr) {
            continue;
          }
          const CssViewState& curSt = cssNode->stateDataOrDefault();
          const bool needPaint = (f.paint_rev > curSt.paintRev);
          const bool needMotion = (f.motion_rev > curSt.motionRev);
          if (!needPaint && !needMotion) {
            continue;
          }

          PostLayoutStateUpdate upd{};
          upd.needsView = (f.flags & NUC_RN_FRAME_FLAG_FORMS_VIEW) != 0u;
          upd.hidden = (f.flags & NUC_RN_FRAME_FLAG_HIDDEN) != 0u;
          upd.isContents = (f.flags & NUC_RN_FRAME_FLAG_CONTENTS) != 0u;
          upd.zIndex = f.z_index;

          if (needPaint) {
            const uint8_t* ptr = nullptr;
            size_t len = 0;
            uint64_t rev = 0;
            if (nuc_rn_get_paint_bytes(eng, getSurfaceId(), f.tag, &ptr, &len, &rev) == 1 &&
                rev > curSt.paintRev) {
              upd.paintChanged = true;
              upd.paintRev = rev;
              if (ptr != nullptr && len > 0) {
                upd.paintBytes =
                    std::make_shared<const std::vector<uint8_t>>(ptr, ptr + len);
              }
            }
          }

          if (needMotion) {
            const uint8_t* ptr = nullptr;
            size_t len = 0;
            uint64_t rev = 0;
            if (nuc_rn_get_motion_bytes(eng, getSurfaceId(), f.tag, &ptr, &len, &rev) == 1 &&
                rev > curSt.motionRev) {
              upd.motionChanged = true;
              upd.motionRev = rev;
              if (ptr != nullptr && len > 0) {
                upd.motionBytes =
                    std::make_shared<const std::vector<uint8_t>>(ptr, ptr + len);
              }
              if (activePending != nullptr) {
                activePending->stagedMotionAcks.emplace_back(static_cast<Tag>(f.tag), rev);
              } else {
                nuc_rn_ack_motion(eng, getSurfaceId(), f.tag, rev);
              }
            }
          }

          if (upd.paintChanged || upd.motionChanged) {
            stateUpdatesByTag.emplace(static_cast<Tag>(f.tag), std::move(upd));
          }
        }

        if (!stateUpdatesByTag.empty()) {
          nuc_rn_motion_get_schedule(
              eng, nucss::rnlite::NucRnMotion::nowMs(), &motionSchedule);
          motionScheduleSeq = nucss::rnlite::NucRnMotion::instance().nextScheduleSeq();
          hasMotionSchedule = true;
        }

        if (sIt != reg.surfaces_.end()) {
          if (result.needs_commit != 0u) {
            sIt->second.needsEngineCommit = true;
          }
          // Maj-1 + M-3 (M2): Bounded convergence when a direct foreign leaf triggered re-entrancy
          // into a nested `<CssView>` island. Build `inputSig` strictly from semantic inputs that
          // follow-up commits do NOT mutate (root `props` + direct children `(family, props)` —
          // never `layoutVersion` or `children_.get()`), so the 3-pass cap and epsilon convergence
          // actually fire across follow-up passes while resetting when real inputs change.
          if (!reentrantForeignTags.empty()) {
            const auto& directKids = getChildren();
            std::vector<std::pair<uintptr_t, uintptr_t>> kidSigs;
            kidSigs.reserve(directKids.size());
            for (const auto& kid : directKids) {
              if (kid) {
                kidSigs.emplace_back(
                    reinterpret_cast<uintptr_t>(&kid->getFamily()),
                    reinterpret_cast<uintptr_t>(kid->getProps().get()));
              } else {
                kidSigs.emplace_back(0u, 0u);
              }
            }
            const uint64_t inputSig = nucss::rnlite::computeCssViewSemanticInputSig(
                reinterpret_cast<uintptr_t>(props_.get()),
                kidSigs.empty() ? nullptr : kidSigs.data(),
                kidSigs.size());
            if (sIt->second.reentrantTracker.onReentrantPass(
                    getTag(), inputSig, sanitizeNonNeg(result.root_width), sanitizeNonNeg(result.root_height))) {
              for (Tag foreignTag : reentrantForeignTags) {
                nuc_rn_mark_layout_dirty(eng, getSurfaceId(), foreignTag);
              }
              sIt->second.pendingReapplyTags.insert(getTag());
              sIt->second.engineEpoch++;
              sIt->second.needsEngineCommit = true;
              needReentrantFollowUp = true;
            }
          } else {
            sIt->second.reentrantTracker.onCleanPass(getTag());
          }
        }
      }
    }
  }

  if (skippedClean || rc != 0 || rawFrames.empty()) {
    if (phaseOn) {
      auto& counters = NucRnPhaseMetrics::local();
      counters.layoutCalls++;
      counters.layoutUs += nucss::rnlite::NucRnMotionStats::steadyNowUs() - layoutStartUs;
      counters.rustUs += layoutRustUs;
    }
    return;
  }

  std::sort(
      rawFrames.begin(),
      rawFrames.end(),
      [](const NucRnLayoutFrame& a, const NucRnLayoutFrame& b) noexcept {
        return a.tag < b.tag;
      });

  IslandApplyContext applyCtx{};
  applyCtx.layoutContext = &layoutContext;
  applyCtx.layoutDirection = myMetrics.layoutDirection;
  applyCtx.scale = scale;
  applyCtx.sortedFrames = &rawFrames;
  applyCtx.stateUpdatesByTag = &stateUpdatesByTag;

  // Apply post-layout state and metrics to the island root itself.
  const NucRnLayoutFrame* rootFramePtr = findLayoutFrameByTag(rawFrames, getTag());
  if (rootFramePtr != nullptr) {
    const NucRnLayoutFrame& rf = *rootFramePtr;
    const PostLayoutStateUpdate* rootUpd = nullptr;
    if (!stateUpdatesByTag.empty()) {
      auto ruIt = stateUpdatesByTag.find(getTag());
      if (ruIt != stateUpdatesByTag.end()) {
        rootUpd = &ruIt->second;
      }
    }

    CssViewState nextRootState{};
    if (computeUpdatedCssViewState(
            stateDataOrDefault(), rf, rootUpd, /*isIslandRoot=*/true, nextRootState)) {
      assignStateData(std::move(nextRootState));
      initialize();
    }

    EdgeInsets rootOverflowBounds{};
    if (!children_.get()->empty()) {
      const double applyStartUs = timed ? nucss::rnlite::NucRnMotionStats::steadyNowUs() : 0.0;
      bool anyChildChanged = false;
      auto nextChildren = applyChildrenFrames(
          *children_,
          /*parentAbsX=*/0.0,
          /*parentAbsY=*/0.0,
          /*parentSnappedLeftPx=*/0.0,
          /*parentSnappedTopPx=*/0.0,
          applyCtx,
          rootOverflowBounds,
          anyChildChanged);
      if (anyChildChanged && nextChildren) {
        children_ = std::move(nextChildren);
      }
      if (timed) {
        applyFramesUs = nucss::rnlite::NucRnMotionStats::steadyNowUs() - applyStartUs;
      }
    }

    LayoutMetrics updatedRootMetrics = myMetrics;
    updatedRootMetrics.borderWidth = EdgeInsets{
        .left = sanitizeNonNeg(rf.border_left),
        .top = sanitizeNonNeg(rf.border_top),
        .right = sanitizeNonNeg(rf.border_right),
        .bottom = sanitizeNonNeg(rf.border_bottom),
    };
    updatedRootMetrics.contentInsets = EdgeInsets{
        .left = sanitizeNonNeg(rf.border_left) + sanitizeNonNeg(rf.padding_left),
        .top = sanitizeNonNeg(rf.border_top) + sanitizeNonNeg(rf.padding_top),
        .right = sanitizeNonNeg(rf.border_right) + sanitizeNonNeg(rf.padding_right),
        .bottom = sanitizeNonNeg(rf.border_bottom) + sanitizeNonNeg(rf.padding_bottom),
    };
    updatedRootMetrics.overflowInset = EdgeInsets{
        .left = std::min(rootOverflowBounds.left, Float{0.0f}),
        .top = std::min(rootOverflowBounds.top, Float{0.0f}),
        .right = -std::max(rootOverflowBounds.right - rootW, Float{0.0f}),
        .bottom = -std::max(rootOverflowBounds.bottom - rootH, Float{0.0f}),
    };
    if ((rf.flags & NUC_RN_FRAME_FLAG_HIDDEN) != 0u) {
      updatedRootMetrics.displayType = DisplayType::None;
    }
    setLayoutMetrics(updatedRootMetrics);
  }

  lastLayoutCache_.childrenPtr = children_.get();
  lastLayoutCache_.propsPtr = props_.get();
  lastLayoutCache_.layoutVersion = stateDataOrDefault().layoutVersion;
  lastLayoutCache_.frameSize = Size{.width = rootW, .height = rootH};
  lastLayoutCache_.pointScaleFactor = scale;
  lastLayoutCache_.fontSizeMultiplier = layoutContext.fontSizeMultiplier;
  lastLayoutCache_.layoutDirection = myMetrics.layoutDirection;
  lastLayoutCache_.valid = true;

  const Size prevMeasured = loadLastMeasuredBorderBox(Size{0.0f, 0.0f});
  float mergedW = 0.0f;
  float mergedH = 0.0f;
  nucss::rnlite::mergeLastMeasuredBorderBox(
      rootW, rootH, prevMeasured.width, prevMeasured.height, mergedW, mergedH);
  storeLastMeasuredBorderBox(Size{.width = mergedW, .height = mergedH});

  if (hasMotionSchedule) {
    nucss::rnlite::NucRnMotion::instance().updateSchedule(motionSchedule, motionScheduleSeq);
  }

  if (timed) {
    const double layoutUs = nucss::rnlite::NucRnMotionStats::steadyNowUs() - layoutStartUs;
    if (statsOn) {
      nucss::rnlite::NucRnMotionStats::instance().recordLayout(
          layoutUs, layoutRustUs, applyFramesUs, statsNested);
    }
    if (phaseOn) {
      auto& counters = NucRnPhaseMetrics::local();
      counters.layoutCalls++;
      counters.layoutUs += layoutUs;
      counters.rustUs += layoutRustUs;
      counters.applyFramesUs += applyFramesUs;
    }
  }

  // Strictly outside `registryMutex_` and outside `ShadowTree::tryCommit`: schedule a follow-up
  // commit if `@container` restyled foreign leaves or a nested island hit re-entrancy.
  if (result.needs_commit != 0u || needReentrantFollowUp) {
    scheduleFollowUpCommit(getSurfaceId());
  }
}

} // namespace facebook::react
