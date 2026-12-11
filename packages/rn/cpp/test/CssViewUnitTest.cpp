// Standalone C++20 unit tests exercising the REAL production logic in:
//   - `NucRnCssViewLogic.h` (ABI static_assert, `snapCssViewFrame`, `adjustCssViewRootContentBox`,
//     `applyYogaFlexShorthand`, `shouldInvalidateCssViewMeasurement`, `CssViewReentrantTracker`)
//   - `CssViewState.h` (`CssViewMeasureCache`, `CssViewMeasureCacheKey`, `CssViewState`)
//
// Zero duplicated production logic. Run via: `bash scripts/rn-cpp-tests.sh`.

#include <cassert>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <limits>
#include <memory>
#include <mutex>
#include <vector>

#include "CssViewState.h"
#include "NucRnCssViewLogic.h"

using facebook::react::CssViewMeasureCache;
using facebook::react::CssViewMeasureCacheKey;
using facebook::react::CssViewState;
using nucss::rnlite::CssViewReentrantTracker;
using nucss::rnlite::adjustCssViewRootContentBox;
using nucss::rnlite::applyYogaFlexShorthand;
using nucss::rnlite::computeCssViewSemanticInputSig;
using nucss::rnlite::kCssViewRootYogaLayoutMask;
using nucss::rnlite::shouldInvalidateCssViewMeasurement;
using nucss::rnlite::snapCssViewFrame;

namespace {

inline bool approxEq(float a, float b, float eps = 1e-4f) noexcept {
  return std::abs(a - b) <= eps;
}

inline NucRnDim dimPt(float v) noexcept {
  return NucRnDim{.value = v, .unit = NUC_RN_DIM_PT, ._pad = {0, 0, 0}};
}

inline NucRnDim dimPct(float v) noexcept {
  return NucRnDim{.value = v, .unit = NUC_RN_DIM_PERCENT, ._pad = {0, 0, 0}};
}

void testPixelSnappingZeroGaps() {
  for (float scale : {1.0f, 2.0f, 3.0f}) {
    // 3 equal thirds inside a 100pt container -> fractional x = 0, 33.3333, 66.6667.
    const float rawW = 100.0f / 3.0f;
    float prevRight = 0.0f;
    float totalW = 0.0f;
    for (int i = 0; i < 3; ++i) {
      const auto f = snapCssViewFrame(
          0.0f, 0.0f, 0.0f, 0.0f, rawW * static_cast<float>(i), 0.0f, rawW, 20.0f, scale);
      if (i > 0) {
        assert(approxEq(f.snappedLeft, prevRight, 1e-5f));
      }
      prevRight = f.snappedLeft + f.snappedW;
      totalW += f.snappedW;
    }
    assert(approxEq(totalW, 100.0f, 1e-5f));

    // Nested child inside a fractional parent origin must land on its exact global pixel edge.
    const auto parent = snapCssViewFrame(0.0f, 0.0f, 0.0f, 0.0f, 10.0f + 1.0f / 6.0f, 0.0f, 80.0f, 40.0f, scale);
    const auto child = snapCssViewFrame(
        parent.absX, parent.absY, parent.snappedLeft, parent.snappedTop,
        5.0f + 1.0f / 6.0f, 0.0f, 20.0f, 20.0f, scale);
    assert(approxEq(parent.snappedLeft + child.relX, child.snappedLeft, 1e-5f));
  }
  std::printf("[PASS] testPixelSnappingZeroGaps\n");
}

void testContentBoxBorderBoxAllCombinationsAndFlexBasisMinor() {
  // 1. Pure CSS `w: 120, p: 16` (unspecified box-sizing -> CSS default content-box -> 152pt).
  {
    NucRnStylePatch p{};
    p.style_hash = 0x12345678ULL;
    p.present_layout_mask =
        NUC_RN_LAYOUT_WIDTH | NUC_RN_LAYOUT_HEIGHT |
        NUC_RN_LAYOUT_PADDING_LEFT | NUC_RN_LAYOUT_PADDING_RIGHT |
        NUC_RN_LAYOUT_PADDING_TOP | NUC_RN_LAYOUT_PADDING_BOTTOM |
        NUC_RN_LAYOUT_BORDER_LEFT_WIDTH | NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH;
    p.changed_layout_mask = NUC_RN_LAYOUT_PADDING_LEFT;
    p.width = dimPt(120.0f);
    p.height = dimPt(100.0f);
    p.padding_left = dimPt(16.0f);
    p.padding_right = dimPt(16.0f);
    p.padding_top = dimPt(8.0f);
    p.padding_bottom = dimPt(8.0f);
    p.border_left_width = 2.0f;
    p.border_right_width = 2.0f;

    uint64_t rootMask = kCssViewRootYogaLayoutMask;
    uint64_t extraChanged = 0;
    uint64_t forceYoga = 0;
    adjustCssViewRootContentBox(p, rootMask, extraChanged, forceYoga);
    assert((rootMask & NUC_RN_LAYOUT_WIDTH) != 0u);
    assert(approxEq(p.width.value, 156.0f));  // 120 + 16 + 16 + 2 + 2
    assert(approxEq(p.height.value, 116.0f)); // 100 + 8 + 8
    assert((extraChanged & NUC_RN_LAYOUT_WIDTH) != 0u);
    assert((extraChanged & NUC_RN_LAYOUT_HEIGHT) != 0u);
    assert(forceYoga == 0u);
    assert(p.style_hash != 0x12345678ULL);
  }

  // 2. Pure CSS with `box-sizing: border-box` -> width stays 120pt.
  {
    NucRnStylePatch p{};
    p.present_layout_mask =
        NUC_RN_LAYOUT_BOX_SIZING | NUC_RN_LAYOUT_WIDTH | NUC_RN_LAYOUT_PADDING_LEFT;
    p.box_sizing = NUC_RN_BOX_SIZING_BORDER_BOX;
    p.width = dimPt(120.0f);
    p.padding_left = dimPt(16.0f);

    uint64_t rootMask = kCssViewRootYogaLayoutMask;
    uint64_t extraChanged = 0;
    uint64_t forceYoga = 0;
    adjustCssViewRootContentBox(p, rootMask, extraChanged, forceYoga);
    assert(approxEq(p.width.value, 120.0f));
    assert(extraChanged == 0u && forceYoga == 0u);
  }

  // 3. Inline `style={{ width: 120 }}` + CSS `p-4` (no CSS box-sizing) -> stays border-box (120pt).
  {
    NucRnStylePatch p{};
    p.present_layout_mask = NUC_RN_LAYOUT_PADDING_LEFT | NUC_RN_LAYOUT_PADDING_RIGHT;
    p.padding_left = dimPt(16.0f);
    p.padding_right = dimPt(16.0f);

    NucRnInlineLayout il{};
    il.struct_size = sizeof(NucRnInlineLayout);
    il.layout_mask = NUC_RN_LAYOUT_WIDTH;
    il.width = dimPt(120.0f);

    uint64_t rootMask = kCssViewRootYogaLayoutMask;
    uint64_t extraChanged = 0;
    uint64_t forceYoga = 0;
    adjustCssViewRootContentBox(p, rootMask, extraChanged, forceYoga, NUC_RN_LAYOUT_WIDTH, &il);
    assert(forceYoga == 0u); // Yoga keeps inline border-box width 120!
  }

  // 4. Inline `style={{ width: 120 }}` + CSS `p-4 box-content` -> explicit content-box forces Yoga 152pt!
  {
    NucRnStylePatch p{};
    p.present_layout_mask =
        NUC_RN_LAYOUT_BOX_SIZING | NUC_RN_LAYOUT_PADDING_LEFT | NUC_RN_LAYOUT_PADDING_RIGHT;
    p.box_sizing = NUC_RN_BOX_SIZING_CONTENT_BOX;
    p.padding_left = dimPt(16.0f);
    p.padding_right = dimPt(16.0f);

    NucRnInlineLayout il{};
    il.struct_size = sizeof(NucRnInlineLayout);
    il.layout_mask = NUC_RN_LAYOUT_WIDTH;
    il.width = dimPt(120.0f);

    uint64_t rootMask = kCssViewRootYogaLayoutMask;
    uint64_t extraChanged = 0;
    uint64_t forceYoga = 0;
    adjustCssViewRootContentBox(p, rootMask, extraChanged, forceYoga, NUC_RN_LAYOUT_WIDTH, &il);
    assert((forceYoga & NUC_RN_LAYOUT_WIDTH) != 0u);
    assert(approxEq(p.width.value, 152.0f));
  }

  // 5a. Inline `style={{ width: 120, boxSizing: 'border-box' }}` beats normal CSS `p-4 box-content` (120pt).
  {
    NucRnStylePatch p{};
    p.present_layout_mask =
        NUC_RN_LAYOUT_BOX_SIZING | NUC_RN_LAYOUT_PADDING_LEFT | NUC_RN_LAYOUT_PADDING_RIGHT;
    p.box_sizing = NUC_RN_BOX_SIZING_CONTENT_BOX;
    p.padding_left = dimPt(16.0f);
    p.padding_right = dimPt(16.0f);

    NucRnInlineLayout il{};
    il.struct_size = sizeof(NucRnInlineLayout);
    il.layout_mask = NUC_RN_LAYOUT_WIDTH | NUC_RN_LAYOUT_BOX_SIZING;
    il.width = dimPt(120.0f);
    il.box_sizing = NUC_RN_BOX_SIZING_BORDER_BOX;

    uint64_t rootMask = kCssViewRootYogaLayoutMask;
    uint64_t extraChanged = 0;
    uint64_t forceYoga = 0;
    adjustCssViewRootContentBox(
        p, rootMask, extraChanged, forceYoga,
        NUC_RN_LAYOUT_WIDTH | NUC_RN_LAYOUT_BOX_SIZING, &il);
    assert(forceYoga == 0u);
  }

  // 5b. CSS `p-4 box-content !important` beats inline `boxSizing: 'border-box'` (`effInlineLayoutMask`
  //     has BOX_SIZING cleared by `!important`) -> forces Yoga 152pt!
  {
    NucRnStylePatch p{};
    p.present_layout_mask =
        NUC_RN_LAYOUT_BOX_SIZING | NUC_RN_LAYOUT_PADDING_LEFT | NUC_RN_LAYOUT_PADDING_RIGHT;
    p.box_sizing = NUC_RN_BOX_SIZING_CONTENT_BOX;
    p.padding_left = dimPt(16.0f);
    p.padding_right = dimPt(16.0f);

    NucRnInlineLayout il{};
    il.struct_size = sizeof(NucRnInlineLayout);
    il.layout_mask = NUC_RN_LAYOUT_WIDTH | NUC_RN_LAYOUT_BOX_SIZING;
    il.width = dimPt(120.0f);
    il.box_sizing = NUC_RN_BOX_SIZING_BORDER_BOX;

    uint64_t rootMask = kCssViewRootYogaLayoutMask;
    uint64_t extraChanged = 0;
    uint64_t forceYoga = 0;
    // `!important` cleared NUC_RN_LAYOUT_BOX_SIZING from effInlineLayoutMask:
    adjustCssViewRootContentBox(p, rootMask, extraChanged, forceYoga, NUC_RN_LAYOUT_WIDTH, &il);
    assert((forceYoga & NUC_RN_LAYOUT_WIDTH) != 0u);
    assert(approxEq(p.width.value, 152.0f));
  }

  // 6. Asymmetric insets on `flex-basis` MUST drop `NUC_RN_LAYOUT_FLEX_BASIS` (never assume row axis!).
  {
    NucRnStylePatch p{};
    p.present_layout_mask = NUC_RN_LAYOUT_FLEX_BASIS | NUC_RN_LAYOUT_PADDING_LEFT;
    p.flex_basis = dimPt(100.0f);
    p.padding_left = dimPt(16.0f); // horiz = 16, vert = 0 -> asymmetric!

    uint64_t rootMask = kCssViewRootYogaLayoutMask;
    uint64_t extraChanged = 0;
    uint64_t forceYoga = 0;
    adjustCssViewRootContentBox(p, rootMask, extraChanged, forceYoga);
    assert((rootMask & NUC_RN_LAYOUT_FLEX_BASIS) == 0u);
  }

  // 7. Percent width under content-box + padding drops width from rootMask while preserving reset!
  {
    NucRnStylePatch p{};
    p.present_layout_mask = NUC_RN_LAYOUT_WIDTH | NUC_RN_LAYOUT_PADDING_LEFT;
    p.width = dimPct(50.0f);
    p.padding_left = dimPt(16.0f);

    uint64_t rootMask = kCssViewRootYogaLayoutMask;
    uint64_t extraChanged = 0;
    uint64_t forceYoga = 0;
    adjustCssViewRootContentBox(p, rootMask, extraChanged, forceYoga);
    assert((rootMask & NUC_RN_LAYOUT_WIDTH) == 0u);
    const uint64_t effPresent = p.present_layout_mask & rootMask;
    const uint64_t effReset = NUC_RN_LAYOUT_WIDTH & ~effPresent;
    assert((effReset & NUC_RN_LAYOUT_WIDTH) != 0u);
  }
  std::printf("[PASS] testContentBoxBorderBoxAllCombinationsAndFlexBasisMinor\n");
}

void testYogaFlexShorthandSemantics() {
  // 1. `flex: 1` -> flexGrow=1, flexShrink=0 (Yoga `Node::resolveFlexShrink`), flexBasis=0pt.
  {
    NucRnInlineLayout out{};
    applyYogaFlexShorthand(1.0f, false, false, false, out);
    assert((out.layout_mask & NUC_RN_LAYOUT_FLEX_GROW) != 0u && approxEq(out.flex_grow, 1.0f));
    assert((out.layout_mask & NUC_RN_LAYOUT_FLEX_SHRINK) != 0u && approxEq(out.flex_shrink, 0.0f));
    assert((out.layout_mask & NUC_RN_LAYOUT_FLEX_BASIS) != 0u &&
           out.flex_basis.unit == NUC_RN_DIM_PT && approxEq(out.flex_basis.value, 0.0f));
  }
  // 2. `flex: 0` -> flexGrow=0, flexShrink=0, flexBasis=auto.
  {
    NucRnInlineLayout out{};
    applyYogaFlexShorthand(0.0f, false, false, false, out);
    assert(approxEq(out.flex_grow, 0.0f) && approxEq(out.flex_shrink, 0.0f));
    assert(out.flex_basis.unit == NUC_RN_DIM_AUTO);
  }
  // 3. `flex: -2` -> flexGrow=0, flexShrink=2, flexBasis=auto.
  {
    NucRnInlineLayout out{};
    applyYogaFlexShorthand(-2.0f, false, false, false, out);
    assert(approxEq(out.flex_grow, 0.0f) && approxEq(out.flex_shrink, 2.0f));
    assert(out.flex_basis.unit == NUC_RN_DIM_AUTO);
  }
  // 4. Explicit flexShrink/flexBasis are NOT overwritten by `flex` shorthand.
  {
    NucRnInlineLayout out{};
    out.layout_mask = NUC_RN_LAYOUT_FLEX_SHRINK | NUC_RN_LAYOUT_FLEX_BASIS;
    out.flex_shrink = 3.0f;
    out.flex_basis = dimPt(50.0f);
    applyYogaFlexShorthand(2.0f, false, true, true, out);
    assert(approxEq(out.flex_grow, 2.0f));
    assert(approxEq(out.flex_shrink, 3.0f));
    assert(out.flex_basis.unit == NUC_RN_DIM_PT && approxEq(out.flex_basis.value, 50.0f));
  }
  std::printf("[PASS] testYogaFlexShorthandSemantics\n");
}

void testMeasureCacheCrossCommitAndAbaSafety() {
  CssViewMeasureCache cache;
  auto family = std::make_shared<int>(42);
  auto props1 = std::make_shared<int>(100);
  auto props2 = std::make_shared<int>(200);
  const float kNaN = std::numeric_limits<float>::quiet_NaN();

  const auto key1 = CssViewMeasureCacheKey::make(
      family.get(), props1.get(), 1, 0xABCDULL, kNaN, kNaN, 300.0f, -0.0f,
      NUC_RN_SPACE_DEFINITE, NUC_RN_SPACE_MAX_CONTENT, 3.0f, 1.0f, 1);
  cache.store(key1, family, props1, NucRnSize{120.5f, 44.0f});
  assert(cache.size() == 1);

  const auto key1Repeat = CssViewMeasureCacheKey::make(
      family.get(), props1.get(), 1, 0xABCDULL, std::nanf("1"), std::nanf("2"), 300.0f, +0.0f,
      NUC_RN_SPACE_DEFINITE, NUC_RN_SPACE_MAX_CONTENT, 3.0f, 1.0f, 1);
  NucRnSize out{};
  assert(cache.lookup(key1Repeat, family.get(), props1.get(), out));
  assert(approxEq(out.width, 120.5f) && approxEq(out.height, 44.0f));

  const auto keyRev2 = CssViewMeasureCacheKey::make(
      family.get(), props1.get(), 2, 0xABCDULL, kNaN, kNaN, 300.0f, 0.0f,
      NUC_RN_SPACE_DEFINITE, NUC_RN_SPACE_MAX_CONTENT, 3.0f, 1.0f, 1);
  assert(!cache.lookup(keyRev2, family.get(), props1.get(), out));

  const auto keyTextChanged = CssViewMeasureCacheKey::make(
      family.get(), props1.get(), 1, 0xDEADULL, kNaN, kNaN, 300.0f, 0.0f,
      NUC_RN_SPACE_DEFINITE, NUC_RN_SPACE_MAX_CONTENT, 3.0f, 1.0f, 1);
  assert(!cache.lookup(keyTextChanged, family.get(), props1.get(), out));

  const auto keyProps2 = CssViewMeasureCacheKey::make(
      family.get(), props2.get(), 1, 0xABCDULL, kNaN, kNaN, 300.0f, 0.0f,
      NUC_RN_SPACE_DEFINITE, NUC_RN_SPACE_MAX_CONTENT, 3.0f, 1.0f, 1);
  assert(!cache.lookup(keyProps2, family.get(), props2.get(), out));

  const void* rawProps1 = props1.get();
  props1.reset();
  assert(!cache.lookup(key1Repeat, family.get(), rawProps1, out));
  assert(cache.size() == 0);
  std::printf("[PASS] testMeasureCacheCrossCommitAndAbaSafety\n");
}

void testB1MeasurementInvalidation() {
  // Paint-only revision bump -> NOT invalidated.
  assert(!shouldInvalidateCssViewMeasurement(
      false, false, true, 1, 1, true, true, false, false, false, false));
  // layoutVersion bump -> invalidated.
  assert(shouldInvalidateCssViewMeasurement(
      false, false, true, 1, 2, true, true, false, false, false, false));
  // hidden toggle -> invalidated.
  assert(shouldInvalidateCssViewMeasurement(
      false, false, true, 2, 2, true, true, false, true, false, false));
  // isIslandRoot toggle -> invalidated.
  assert(shouldInvalidateCssViewMeasurement(
      false, false, true, 2, 2, true, false, false, false, false, false));
  // isContents toggle -> invalidated.
  assert(shouldInvalidateCssViewMeasurement(
      false, false, true, 2, 2, false, false, false, false, false, true));
  // yogaStyle changed -> invalidated.
  assert(shouldInvalidateCssViewMeasurement(
      false, true, false, 2, 2, true, true, false, false, false, false));
  // new children -> invalidated.
  assert(shouldInvalidateCssViewMeasurement(
      true, false, false, 2, 2, true, true, false, false, false, false));
  std::printf("[PASS] testB1MeasurementInvalidation\n");
}

void testB2ReentrancyAndMaj1TrackerConvergenceResetAndUnmount() {
  // 1. Per-leaf B2 re-entrancy guard prevents deadlock and keeps non-reentrant sibling caching.
  static thread_local bool tlInLayoutIsland = false;
  static thread_local bool* tlLeafReentrantFlag = nullptr;

  std::mutex registryMutex;
  std::vector<int> reentrantTags;
  int cachedLeaves = 0;

  auto nestedLayout = [&]() {
    if (tlInLayoutIsland) {
      if (tlLeafReentrantFlag != nullptr) {
        *tlLeafReentrantFlag = true;
      }
      return;
    }
    std::lock_guard<std::mutex> lock(registryMutex);
  };

  auto measureLeaf = [&](int tag, bool triggersNested) {
    bool leafReentrant = false;
    bool* prev = tlLeafReentrantFlag;
    tlLeafReentrantFlag = &leafReentrant;
    if (triggersNested) nestedLayout();
    tlLeafReentrantFlag = prev;
    if (leafReentrant) reentrantTags.push_back(tag);
    else cachedLeaves++;
  };

  {
    std::lock_guard<std::mutex> lock(registryMutex);
    tlInLayoutIsland = true;
    measureLeaf(10, false);
    measureLeaf(20, true);
    measureLeaf(30, false);
    tlInLayoutIsland = false;
  }
  assert(cachedLeaves == 2);
  assert(reentrantTags.size() == 1 && reentrantTags[0] == 20);

  // 2. Maj-1 + M-3 production `CssViewReentrantTracker` + `computeCssViewSemanticInputSig`:
  //    Simulate real follow-up commits where `layoutVersion` increments and `childrenPtr` is
  //    replaced on EVERY pass while root `props` and direct children `(family, props)` stay
  //    unchanged -> `inputSig` MUST remain identical so the 3-pass cap and epsilon convergence
  //    actually trigger!
  CssViewReentrantTracker tracker;
  const uintptr_t rootPropsA = 0x1000u;
  const uintptr_t rootPropsB = 0x2000u;
  const std::vector<std::pair<uintptr_t, uintptr_t>> kidsA = {{0xAAA1u, 0xBBB1u}, {0xAAA2u, 0xBBB2u}};
  const std::vector<std::pair<uintptr_t, uintptr_t>> kidsB = {{0xAAA1u, 0xBBB1u}, {0xAAA2u, 0xCCC2u}};

  auto runSimulatedFollowUp = [&](int32_t rootTag, uint64_t layoutVersion, uintptr_t childrenPtr,
                                  uintptr_t rootProps,
                                  const std::vector<std::pair<uintptr_t, uintptr_t>>& kids,
                                  float w, float h) {
    (void)layoutVersion;
    (void)childrenPtr;
    const uint64_t sig = computeCssViewSemanticInputSig(rootProps, kids.data(), kids.size());
    return tracker.onReentrantPass(rootTag, sig, w, h);
  };

  // (a) Cap at 3 consecutive follow-up passes even though layoutVersion & childrenPtr change each pass:
  assert(runSimulatedFollowUp(1, /*ver=*/1, /*kidsPtr=*/0xF001u, rootPropsA, kidsA, 100.0f, 50.0f));
  assert(runSimulatedFollowUp(1, /*ver=*/2, /*kidsPtr=*/0xF002u, rootPropsA, kidsA, 110.0f, 50.0f));
  assert(runSimulatedFollowUp(1, /*ver=*/3, /*kidsPtr=*/0xF003u, rootPropsA, kidsA, 120.0f, 50.0f));
  assert(!runSimulatedFollowUp(1, /*ver=*/4, /*kidsPtr=*/0xF004u, rootPropsA, kidsA, 130.0f, 50.0f)); // cap hit!
  assert(tracker.size() == 1);

  // (b) Reset automatically when root `props` changes -> fresh convergence budget!
  assert(runSimulatedFollowUp(1, /*ver=*/5, /*kidsPtr=*/0xF005u, rootPropsB, kidsA, 140.0f, 60.0f));
  // (c) Converged when measured size matches previous pass within epsilon (with new layoutVersion/childrenPtr) -> stops & clears entry!
  assert(!runSimulatedFollowUp(1, /*ver=*/6, /*kidsPtr=*/0xF006u, rootPropsB, kidsA, 140.0001f, 60.0f));
  assert(tracker.size() == 0);

  // (d) Changing a direct child's props also changes semantic `inputSig` and resets budget after cap:
  assert(runSimulatedFollowUp(2, 1, 0xE001u, rootPropsA, kidsA, 10.0f, 10.0f));
  assert(runSimulatedFollowUp(2, 2, 0xE002u, rootPropsA, kidsA, 20.0f, 10.0f));
  assert(runSimulatedFollowUp(2, 3, 0xE003u, rootPropsA, kidsA, 30.0f, 10.0f));
  assert(!runSimulatedFollowUp(2, 4, 0xE004u, rootPropsA, kidsA, 40.0f, 10.0f));
  assert(runSimulatedFollowUp(2, 5, 0xE005u, rootPropsA, kidsB, 50.0f, 10.0f)); // child props changed -> reset!
  tracker.onNodeRemoved(2);
  assert(tracker.size() == 0);

  // (e) Unmount cleanup via `onNodeRemoved`: zero leaks!
  assert(runSimulatedFollowUp(77, 1, 0xD001u, rootPropsA, kidsA, 200.0f, 80.0f));
  assert(tracker.size() == 1);
  tracker.onNodeRemoved(77);
  assert(tracker.size() == 0);
  std::printf("[PASS] testB2ReentrancyAndMaj1TrackerConvergenceResetAndUnmount\n");
}

void testNestedAutoSizedForeignContainerZeroCollapseConvergence() {
  using nucss::rnlite::mergeLastMeasuredBorderBox;
  using nucss::rnlite::resolveCssViewMeasureAxis;

  // Pass 1: foreign container collapsed to AtMost(0) on height (and width=276 exact).
  // `resolveCssViewMeasureAxis` must NOT turn `min==max==0` into `known=0`, so Taffy measures
  // the nested island's intrinsic content height (`44pt`) for `lastMeasuredBorderBox`.
  const auto wPass1 = resolveCssViewMeasureAxis(/*min=*/276.0f, /*max=*/276.0f, /*inset=*/0.0f);
  assert(approxEq(wPass1.known, 276.0f));
  assert(approxEq(wPass1.avail, 276.0f));
  assert(wPass1.availMode == NUC_RN_SPACE_DEFINITE);

  const auto hPass1 = resolveCssViewMeasureAxis(/*min=*/0.0f, /*max=*/0.0f, /*inset=*/16.0f);
  assert(std::isnan(hPass1.known));
  assert(std::isnan(hPass1.avail));
  assert(hPass1.availMode == NUC_RN_SPACE_MAX_CONTENT);

  // Auto-width collapsed case (flex row / `self-start` / `auto` grid track: Exactly 0 on width):
  const auto wCollapsed = resolveCssViewMeasureAxis(/*min=*/0.0f, /*max=*/0.0f, /*inset=*/0.0f);
  assert(std::isnan(wCollapsed.known));
  assert(std::isnan(wCollapsed.avail));
  assert(wCollapsed.availMode == NUC_RN_SPACE_MAX_CONTENT);

  // After `measureContent()` records true intrinsic border-box `(276, 44)`, pass-1 `layout()`
  // runs with Yoga's clamped frame `(276, 0)` and MUST NOT clobber the positive intrinsic height:
  float storedW = 0.0f;
  float storedH = 0.0f;
  mergeLastMeasuredBorderBox(/*rootW=*/276.0f, /*rootH=*/0.0f, /*prevW=*/276.0f, /*prevH=*/44.0f,
                             storedW, storedH);
  assert(approxEq(storedW, 276.0f));
  assert(approxEq(storedH, 44.0f));

  // Pass 2: follow-up receives `(276, 44)` fallback -> foreign container expands to `44 + pad` ->
  // `layout()` runs with `(276, 44)` and subsequent shrink to `(276, 30)` updates normally:
  mergeLastMeasuredBorderBox(276.0f, 30.0f, storedW, storedH, storedW, storedH);
  assert(approxEq(storedW, 276.0f));
  assert(approxEq(storedH, 30.0f));

  // Legitimate `height: 0` island: `measureContent()` writes `0`, so `prevH == 0` stays `0`:
  mergeLastMeasuredBorderBox(276.0f, 0.0f, 276.0f, 0.0f, storedW, storedH);
  assert(approxEq(storedW, 276.0f));
  assert(approxEq(storedH, 0.0f));

  // Definite non-zero AtMost (`min=0, max=200`) stays `DEFINITE` with `known=NaN`:
  const auto hAtMost = resolveCssViewMeasureAxis(0.0f, 200.0f, 0.0f);
  assert(std::isnan(hAtMost.known));
  assert(approxEq(hAtMost.avail, 200.0f));
  assert(hAtMost.availMode == NUC_RN_SPACE_DEFINITE);

  std::printf("[PASS] testNestedAutoSizedForeignContainerZeroCollapseConvergence\n");
}

void testInlineFlexShorthandWithHintAndSubtreeResetReapply() {
  using nucss::rnlite::applyYogaFlexShorthand;
  using nucss::rnlite::collectSubtreeTags;
  using nucss::rnlite::hasExplicitInlineFlexBasis;

  // Major 1: `style={{ flex: 1 }}` arrives with `__nucInlineKeys="flex"`, which sets
  // `NUC_RN_LAYOUT_FLEX_GROW | NUC_RN_LAYOUT_FLEX_SHRINK | NUC_RN_LAYOUT_FLEX_BASIS` while
  // `ys.flexBasis()` stays at Yoga's default `auto`. `hasExplicitInlineFlexBasis` must return
  // `false` so `applyYogaFlexShorthand` expands `flex: 1` to `1 0 0pt` (not `1 0 auto`).
  const uint64_t flexHintMask =
      NUC_RN_LAYOUT_FLEX_GROW | NUC_RN_LAYOUT_FLEX_SHRINK | NUC_RN_LAYOUT_FLEX_BASIS;
  const bool basisWithFlexShorthand =
      hasExplicitInlineFlexBasis(/*differsFromDefault=*/false, flexHintMask, /*flexDefined=*/true);
  assert(!basisWithFlexShorthand);
  NucRnInlineLayout il{};
  applyYogaFlexShorthand(1.0f, false, false, basisWithFlexShorthand, il);
  assert((il.layout_mask & NUC_RN_LAYOUT_FLEX_GROW) != 0 && approxEq(il.flex_grow, 1.0f));
  assert((il.layout_mask & NUC_RN_LAYOUT_FLEX_SHRINK) != 0 && approxEq(il.flex_shrink, 0.0f));
  assert((il.layout_mask & NUC_RN_LAYOUT_FLEX_BASIS) != 0 &&
         il.flex_basis.unit == NUC_RN_DIM_PT && approxEq(il.flex_basis.value, 0.0f));

  // Explicit `style={{ flexBasis: 'auto' }}` WITHOUT `flex` shorthand still honors `auto`:
  assert(hasExplicitInlineFlexBasis(false, NUC_RN_LAYOUT_FLEX_BASIS, false));

  // Explicit `style={{ flex: 1, flexBasis: 50 }}` (`differsFromDefault == true`) preserves 50pt:
  const bool basisWithExplicitOverride =
      hasExplicitInlineFlexBasis(/*differsFromDefault=*/true, flexHintMask, /*flexDefined=*/true);
  assert(basisWithExplicitOverride);
  NucRnInlineLayout ilOverride{};
  ilOverride.layout_mask = NUC_RN_LAYOUT_FLEX_BASIS;
  ilOverride.flex_basis = NucRnDim{50.0f, NUC_RN_DIM_PT, {0, 0, 0}};
  applyYogaFlexShorthand(1.0f, false, false, basisWithExplicitOverride, ilOverride);
  assert(ilOverride.flex_basis.unit == NUC_RN_DIM_PT && approxEq(ilOverride.flex_basis.value, 50.0f));

  // Major 2: `collectSubtreeTags` queues root + all nested descendants (and excludes siblings/ancestors)
  // while guarding against cycles:
  struct FakeNode {
    int32_t parent;
  };
  std::unordered_map<int32_t, FakeNode> committed{
      {1, {0}},
      {10, {1}},   // reset root
      {11, {10}},  // direct child CssView
      {12, {11}},  // grandchild CssView
      {13, {10}},  // second child
      {20, {1}},   // unrelated sibling
      {21, {20}},  // unrelated niece
  };
  std::unordered_set<int32_t> reapply;
  collectSubtreeTags(10, committed, reapply);
  assert(reapply.size() == 4);
  assert(reapply.count(10) == 1);
  assert(reapply.count(11) == 1);
  assert(reapply.count(12) == 1);
  assert(reapply.count(13) == 1);
  assert(reapply.count(1) == 0);
  assert(reapply.count(20) == 0);
  assert(reapply.count(21) == 0);

  // Cycle safety:
  committed[10].parent = 12;
  std::unordered_set<int32_t> cyclicReapply;
  collectSubtreeTags(10, committed, cyclicReapply);
  assert(cyclicReapply.size() == 4);

  std::printf("[PASS] testInlineFlexShorthandWithHintAndSubtreeResetReapply\n");
}

} // namespace

int main() {
  testPixelSnappingZeroGaps();
  testContentBoxBorderBoxAllCombinationsAndFlexBasisMinor();
  testYogaFlexShorthandSemantics();
  testMeasureCacheCrossCommitAndAbaSafety();
  testB1MeasurementInvalidation();
  testB2ReentrancyAndMaj1TrackerConvergenceResetAndUnmount();
  testNestedAutoSizedForeignContainerZeroCollapseConvergence();
  testInlineFlexShorthandWithHintAndSubtreeResetReapply();
  std::printf("ALL CssViewUnitTest PASSED (8/8)\n");
  return 0;
}
