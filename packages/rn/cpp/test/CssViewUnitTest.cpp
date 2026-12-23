// Standalone C++20 unit tests exercising the REAL production logic in:
//   - `NucRnCssViewLogic.h` (ABI static_assert, `snapCssViewFrame`, `adjustCssViewRootContentBox`,
//     `applyYogaFlexShorthand`, `shouldInvalidateCssViewMeasurement`, `CssViewReentrantTracker`)
//   - `CssViewState.h` (`CssViewMeasureCache`, `CssViewMeasureCacheKey`, `CssViewState`)
//
// Zero duplicated production logic. Run via: `bash scripts/rn-cpp-tests.sh`.

#include <algorithm>
#include <cassert>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <deque>
#include <limits>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <random>
#include <string>
#include <string_view>
#include <thread>
#include <type_traits>
#include <unordered_map>
#include <unordered_set>
#include <variant>
#include <vector>

#include "CssViewState.h"
#include "NucRnBlendMode.h"
#include "NucRnCssViewLogic.h"
#include "NucRnMotionStats.h"
#include "NucRnEngineUndo.h"
#include "NucRnFlatTagMap.h"
#include "NucRnFlatTagSet.h"
#include "NucRnPendingMeta.h"
#include "NucRnMountPair.h"
#include "NucRnPrealloc.h"
#include "NucRnPhaseMetrics.h"
#include "NucRnPureMetaIntern.h"
#include "NucRnTargetRegistry.h"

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

void testModalViewportConstraints() {
  using nucss::rnlite::foreignLeafConstraints;
  struct Size { float width, height; };
  constexpr float inf = std::numeric_limits<float>::infinity();
  struct Constraints {
    Size minimumSize{};
    Size maximumSize{inf, inf};
    int layoutDirection{};
  };
  for (int direction : {1, 2}) {
    for (float padding : {62.f, 120.f, 0.f, 62.f}) {
      for (bool finalLayout : {false, true}) {
        const Size content{600.f, 1024.f - padding};
        const Constraints parent{finalLayout ? content : Size{}, content, direction};
        const auto modal = foreignLeafConstraints(parent, true, "ModalHostView");
        assert(modal.minimumSize.width == 0 && modal.minimumSize.height == 0);
        assert(modal.maximumSize.width == inf && modal.maximumSize.height == inf);
        assert(modal.layoutDirection == direction);
        auto unchanged = [&](bool root, const char* name) {
          const auto child = foreignLeafConstraints(parent, root, name);
          assert(child.minimumSize.width == parent.minimumSize.width);
          assert(child.minimumSize.height == parent.minimumSize.height);
          assert(child.maximumSize.width == content.width && child.maximumSize.height == content.height);
          assert(child.layoutDirection == direction);
        };
        unchanged(false, "View");
        unchanged(false, "ModalHostView");
        unchanged(true, "InputAccessoryView");
        unchanged(true, "CustomRoot");
      }
    }
  }
}

void testAndroidInputPadding() {
  using P = nucss::rnlite::AndroidInputPadding;
  using Keys = std::unordered_set<std::string>;
  for (const auto& [bit, key] : std::initializer_list<std::pair<uint64_t, const char*>>{
           {NUC_RN_VISUAL_BACKGROUND_COLOR, "backgroundColor"},
           {NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS, "borderTopLeftRadius"},
           {NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS, "borderTopRightRadius"},
           {NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS, "borderBottomLeftRadius"},
           {NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS, "borderBottomRightRadius"},
           {NUC_RN_VISUAL_BOX_SHADOW, "boxShadow"},
           {NUC_RN_VISUAL_OUTLINE_STYLE, "outlineStyle"},
           {NUC_RN_VISUAL_OUTLINE_WIDTH, "outlineWidth"},
           {NUC_RN_VISUAL_OUTLINE_OFFSET, "outlineOffset"},
           {NUC_RN_VISUAL_OUTLINE_COLOR, "outlineColor"},
           {NUC_RN_VISUAL_BORDER_STYLE, "borderStyle"},
           {NUC_RN_VISUAL_BORDER_TOP_COLOR, "borderTopColor"}}) {
    assert(P::writesDrawable(0, bit, Keys{key}));
    assert(!P::writesDrawable(0, bit, Keys{"opacity"}));
    assert(!P::writesDrawable(0, NUC_RN_VISUAL_OPACITY, Keys{"opacity", key}));
  }
  assert(P::writesDrawable(NUC_RN_LAYOUT_BORDER_LEFT_WIDTH, 0, Keys{"borderLeftWidth"}));
  assert(!P::writesDrawable(NUC_RN_LAYOUT_BORDER_LEFT_WIDTH, 0, Keys{"borderRightWidth"}));
  assert(!P::writesDrawable(P::sides, 0, Keys{"backgroundColor"}));
  using nucss::rnlite::resolveIslandDirection;
  enum class YogaDir { Inherit, LTR, RTL };
  enum class Dir { Undefined, LeftToRight, RightToLeft };
  constexpr auto dir = NUC_RN_LAYOUT_DIRECTION;
  NucRnStylePatch parent{};
  parent.present_layout_mask = dir;
  parent.direction = NUC_RN_DIRECTION_RTL;
  // A leaf's inline inherit hides its own CSS but still follows the nearest
  // resolved CSS parent. Yoga has no explicit direction on either baseline.
  assert(!P::specifiedRtl(YogaDir::Inherit, &parent, dir, 0).has_value());
  assert(P::specifiedRtl(YogaDir::Inherit, &parent, 0, 0) == true);
  assert(P::specifiedRtl(YogaDir::LTR, &parent, dir, 0) == false);
  assert(P::specifiedRtl(YogaDir::LTR, &parent, dir, dir) == true);
  assert(P::specifiedRtl(YogaDir::Inherit, &parent, dir, dir) == true);
  assert(P::specifiedRtl(YogaDir::RTL, nullptr, dir, 0) == true);
  assert(!P::specifiedRtl(YogaDir::Inherit, nullptr, 0, 0).has_value());
  parent.direction = NUC_RN_DIRECTION_LTR;
  assert(P::specifiedRtl(YogaDir::Inherit, &parent, 0, 0) == false);
  parent.present_layout_mask = 0;
  assert(!P::specifiedRtl(YogaDir::Inherit, &parent, 0, 0).has_value());
  assert(P::remappedSides(P::left | dir, dir, 0) == P::left);
  assert(P::remappedSides(P::sides, 0, dir) == P::sides);
  assert(P::remappedSides(0, dir, 0) == 0);
  assert(P::remappedSides(P::right, NUC_RN_LAYOUT_WIDTH, 0) == 0);
  // An unchanged child with CSS direction:ltr and inline direction:inherit
  // has no CSS delta when its parent reverses. The first reversal must
  // expose padding-left even though inline start hid it at mount.
  NucRnStylePatch child{};
  child.direction = NUC_RN_DIRECTION_LTR;
  child.present_layout_mask = dir | P::left;
  uint64_t writtenSides = 0;
  for (bool rtl : {false, true, false}) {
    constexpr uint64_t inlineLayout = dir | P::sides;
    assert(P::needsDirectionUpdate(writtenSides, inlineLayout));
    assert(!P::specifiedRtl(YogaDir::Inherit, &child, inlineLayout, 0).has_value());
    parent.present_layout_mask = dir;
    parent.direction = rtl ? NUC_RN_DIRECTION_RTL : NUC_RN_DIRECTION_LTR;
    const P route{P::specifiedRtl(YogaDir::Inherit, &parent, 0, 0).value()};
    writtenSides = child.present_layout_mask & ~route.inlineMask(inlineLayout, "direction,paddingStart");
    assert(writtenSides == (rtl ? P::left : 0));
    if (writtenSides) assert(std::string_view(route.key(P::left)) == "paddingInlineEnd");
  }
  const auto rtlParent = resolveIslandDirection(Dir::LeftToRight, YogaDir::RTL);
  assert(rtlParent == Dir::RightToLeft);
  assert(resolveIslandDirection(rtlParent, YogaDir::Inherit) == Dir::RightToLeft);
  assert(resolveIslandDirection(rtlParent, YogaDir::LTR) == Dir::LeftToRight);
  assert(resolveIslandDirection(Dir::Undefined, YogaDir::Inherit) == Dir::Undefined);
  assert(!P::needsDirectionUpdate(0, 0));
  assert(P::needsDirectionUpdate(P::left, 0));
  assert(P::needsDirectionUpdate(P::right, 0));
  // A physical paddingLeft update leaves the logical alias in the CSS
  // clone. Only an actual write to the alias can replace the baseline.
  assert(P::keepAlias(16, 24, 24, false));
  assert(!P::keepAlias(16, 24, 24, true));
  assert(!P::keepAlias(16, 24, 20, false));
  assert(!P::keepAlias(16, 24, 16, false));
  for (bool rtl : {false, true}) {
    const P input{rtl};
    const auto start = rtl ? P::right : P::left;
    const auto end = rtl ? P::left : P::right;
    assert(std::string_view(input.key(start)) == "paddingInlineStart");
    assert(std::string_view(input.key(end)) == "paddingInlineEnd");
    assert(input.inlineMask(P::sides, "paddingStart") == start);
    assert(input.inlineMask(P::sides, "paddingEnd") == end);
    assert(input.inlineMask(P::sides, "paddingInlineEnd") == end);
    assert(input.inlineMask(P::sides, "paddingInlineStart") == start);
    assert(input.inlineMask(P::sides, "paddingInline,paddingEnd") == P::sides);
    assert(input.inlineMask(P::sides, "paddingLeft,paddingStart") == (P::left | start));
    assert(input.inlineMask(P::sides, "paddingHorizontal,paddingStart") == P::sides);
    assert(input.inlineMask(P::left, "paddingLeft") == P::left);
    assert(input.inlineMask(0, "") == 0);
    // The inline start initially hides the entire CSS rule, so CSS has
    // no written side to remember. Reversing direction must expose it.
    for (const auto* key : {"paddingStart", "paddingInlineStart", "paddingEnd", "paddingInlineEnd"}) {
      const auto side = input.inlineMask(P::sides, key);
      const auto written = side & ~input.inlineMask(P::sides, key);
      assert(!written && P::needsDirectionUpdate(written, P::sides));
      assert(side & ~P{!rtl}.inlineMask(P::sides, key));
    }
  }
}

void testAndroidBorderDelivery() {
  using namespace nucss::rnlite;
  using Map = std::map<std::string, double>;
  constexpr auto left = NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;
  constexpr auto right = NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH;
  constexpr auto red = static_cast<int32_t>(0xffff0000);
  constexpr auto blue = static_cast<int32_t>(0xff0000ff);
  constexpr auto leftColor = NUC_RN_VISUAL_BORDER_LEFT_COLOR;
  constexpr auto rightColor = NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
  const Map baseline{{"borderLeftWidth", 6}, {"borderRightWidth", 2},
                     {"borderLeftColor", 11}, {"borderRightColor", 22}};
  struct Style {
    struct Length {
      static float points(float value) { return value; }
    };
    float values[2]{6, 2};
    float border(int i) const { return values[i]; }
    void setBorder(int i, float value) { values[i] = value; }
  };
  for (auto [rtlRoot, swap] : {std::pair{false, false}, {false, true}, {true, false}, {true, true}}) {
    auto react = baseline;
    Style yoga, base;
    Map view = baseline;
    uint8_t previous = 0;
    auto deliver = [&](bool rtl, uint64_t widths, uint64_t colors, bool directionOnly,
                       int changedRight = 0) {
      NucRnStylePatch patch{};
      patch.border_left_width = 3;
      patch.border_right_width = 7;
      patch.border_left_color = static_cast<uint32_t>(red);
      patch.border_right_color = static_cast<uint32_t>(blue);
      Map delta{{"opacity", 1}, {"borderTopWidth", 4}};
      if (!directionOnly) {
        delta["borderLeftWidth"] = (widths & left) ? 3 : 6;
        delta["borderRightWidth"] = (widths & right) ? 7 : 2;
        delta["borderLeftColor"] = (colors & leftColor) ? red : 11;
        delta["borderRightColor"] = (colors & rightColor) ? blue : 22;
      }
      if (changedRight) {
        react["borderRightWidth"] = delta["borderRightWidth"] = changedRight;
        react["borderRightColor"] = delta["borderRightColor"] = 11 * changedRight;
        base.setBorder(1, changedRight);
        yoga.setBorder(1, changedRight);
      }
      const auto original = delta;
      const auto route = androidBorderRoute(swap, rtlRoot, rtl, previous, widths, colors);
      if (!directionOnly) {
        yoga.setBorder(0, (widths & left) ? 3 : 6);
        yoga.setBorder(1, (widths & right) ? 7 : base.border(1));
      }
      route.writeYogaWidths(yoga, base, 0, 1, patch, widths);
      const bool reverseYoga = rtlRoot && rtl && swap && widths;
      assert(yoga.border(reverseYoga ? 1 : 0) == ((widths & left) ? 3 : 6));
      assert(yoga.border(reverseYoga ? 0 : 1) == ((widths & right) ? 7 : base.border(1)));
      route.write(delta, patch, widths, colors, [&](const char* key, const char* source) {
        delta[key] = react.at(source);
      });
      previous = route.mirrored;
      if (!swap || (!widths && !colors && !route.restore)) assert(delta == original);
      for (const auto& [k, v] : delta) view[k] = v;
      assert(view.at("opacity") == 1 && view.at("borderTopWidth") == 4);
      const bool reverse = rtl && swap;
      auto edge = [&](bool physicalLeft, const char* suffix) {
        return view.at(std::string(physicalLeft != reverse ? "borderLeft" : "borderRight") + suffix);
      };
      if (widths) {
        assert(edge(true, "Width") == ((widths & left) ? 3 : 6));
        assert(edge(false, "Width") == ((widths & right) ? 7 : react.at("borderRightWidth")));
      } else {
        assert(view.at("borderLeftWidth") == 6 && view.at("borderRightWidth") == 2);
      }
      if (colors) {
        assert(edge(true, "Color") == ((colors & leftColor) ? red : 11));
        assert(edge(false, "Color") == ((colors & rightColor) ? blue : react.at("borderRightColor")));
      } else {
        assert(view.at("borderLeftColor") == 11 && view.at("borderRightColor") == 22);
      }
    };
    deliver(true, 0, 0, true); // Inline only, keep RN's own swap behavior.
    deliver(false, left, leftColor, false);
    deliver(true, left, leftColor, true);
    deliver(true, left, leftColor, true); // Reapply on a projected clone.
    deliver(true, left, leftColor, true, 5); // React changes only the unstyled side.
    deliver(true, left, leftColor, true); // Its raw keys are absent again.
    deliver(false, left, leftColor, true);
    deliver(true, left, leftColor, true, 2);
    deliver(true, right, rightColor, false);
    deliver(true, left | right, leftColor | rightColor, false);
    deliver(true, left, rightColor, false);
    deliver(true, 0, 0, false);
    deliver(true, left, 0, false);
    deliver(true, 0, rightColor, false);
    deliver(false, 0, 0, false);
  }

  // After inline direction:inherit masks the only changed bit, a physical
  // edge still needs delivery when its parent switches LTR -> RTL -> LTR.
  for (bool root : {false, true}) {
    uint8_t last = 0;
    for (bool rtl : {false, true, true, false, false}) {
      uint64_t layoutDelta = 0, visualDelta = 0;
      const auto route = androidBorderRoute(true, root, rtl, last, left, rightColor);
      route.includeRouteChanges(last, left, rightColor, layoutDelta, visualDelta);
      const bool transition = rtl != (last != 0);
      assert(layoutDelta == (transition ? left : 0));
      assert(visualDelta == (transition ? rightColor : 0));
      last = route.mirrored;
    }
    uint64_t layoutDelta = NUC_RN_LAYOUT_HEIGHT, visualDelta = 0;
    const auto off = androidBorderRoute(false, root, true, 0, right, leftColor);
    off.includeRouteChanges(0, right, leftColor, layoutDelta, visualDelta);
    assert(layoutDelta == NUC_RN_LAYOUT_HEIGHT && visualDelta == 0);
    const auto partial = androidBorderRoute(true, root, true, AndroidBorderRoute::colors,
                                            right, leftColor);
    partial.includeRouteChanges(AndroidBorderRoute::colors, right, leftColor,
                                layoutDelta, visualDelta);
    assert(layoutDelta == (NUC_RN_LAYOUT_HEIGHT | right) && visualDelta == 0);
  }

  // A direction-only delta omits both sides. Null is a setter reset, while
  // omitting the key would leave the old paint on the native View.
  using Delta = std::map<std::string, std::optional<double>>;
  NucRnStylePatch patch{};
  patch.border_left_width = 3;
  patch.border_right_color = static_cast<uint32_t>(blue);
  uint8_t previous = 0;
  auto update = [&](Delta delta, uint64_t widths, uint64_t colors) {
    const auto route = androidBorderRoute(true, false, true, previous, widths, colors);
    route.write(delta, patch, widths, colors, [&](const char* key, const char*) {
      delta[key] = std::nullopt;
    });
    previous = route.mirrored;
    return delta;
  };
  const auto flipped = update({}, left, rightColor);
  assert(!flipped.at("borderLeftWidth") && flipped.at("borderRightWidth") == 3);
  assert(flipped.at("borderLeftColor") == blue && !flipped.at("borderRightColor"));
  const auto dropWidth = update({{"borderLeftWidth", std::nullopt}}, 0, rightColor);
  assert(!dropWidth.at("borderLeftWidth") && !dropWidth.at("borderRightWidth"));
  assert(dropWidth.at("borderLeftColor") == blue);
  const auto dropColor = update({{"borderRightColor", std::nullopt}}, 0, 0);
  assert(!dropColor.at("borderLeftColor") && !dropColor.at("borderRightColor"));
  assert(!dropColor.contains("borderLeftWidth") && !dropColor.contains("borderRightWidth"));
  assert(update({}, 0, 0).empty());
}

void testAndroidBorderStyleReset() {
  using nucss::rnlite::androidBorderStyleReset;
  enum class Style { Solid, Dotted, Dashed };
  // Dropping the class must clear a cached dash even when React sent no style.
  assert(std::string_view(androidBorderStyleReset(std::optional<Style>{})) == "solid");
  for (auto [style, name] : {std::pair{Style::Solid, "solid"}, {Style::Dotted, "dotted"},
                             {Style::Dashed, "dashed"}}) {
    assert(std::string_view(androidBorderStyleReset(std::optional{style})) == name);
  }
}

void testFabricBlendModes() {
  // Deliberately use different ordinals from the wire codes.
  enum class Mode {
    Normal = 40, Multiply, Screen, Overlay, Darken, Lighten, ColorDodge, ColorBurn, HardLight,
    SoftLight, Difference, Exclusion, Hue, Saturation, Color, Luminosity, PlusLighter, Unknown,
  };
  constexpr std::string_view names[] = {
      "normal", "multiply", "screen", "overlay", "darken", "lighten", "color-dodge", "color-burn",
      "hard-light", "soft-light", "difference", "exclusion", "hue", "saturation", "color",
      "luminosity", "plus-lighter"};
  static_assert(NUC_RN_BLEND_MODE_PLUS_LIGHTER == 16);
  for (uint8_t code = 0; code < std::size(names); ++code) {
    const auto entry = nucss::rnlite::blendMode<Mode>(code);
    assert(entry.name == names[code]);
    assert(entry.mode == static_cast<Mode>(static_cast<int>(Mode::Normal) + code));
    assert(nucss::rnlite::blendModeCode(entry.mode) == code);
    assert(nucss::rnlite::androidBlendModeReset(entry.mode) == names[code]);
  }
  const auto fallback = nucss::rnlite::blendMode<Mode>(255);
  assert(fallback.mode == Mode::Normal && fallback.name == names[0]);
  assert(nucss::rnlite::blendModeCode(Mode::Unknown) == NUC_RN_BLEND_MODE_NORMAL);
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

void testPixelSnappingBitExactSizeAndChildRelUnder3xTranslation() {
  // Exact Wallet card geometry at 3x: width 370pt, aspect-ratio 1.586 -> height 233.29129pt (~700px).
  // Previously, `(bottomPx / 3.0f) - (topPx / 3.0f)` flipped IEEE-754 float bits depending on
  // `topPx % 3`, causing exact-equality checks (`LayoutMetrics::operator==`, `CGSizeEqualToSize`)
  // to fire spurious view resizes and gradient redraws on every frame of a margin-top transition.
  const float scale = 3.0f;
  const float cardW = 370.0f;
  const float cardH = 370.0f / 1.586f; // 233.29129pt (699.874px -> 700px @ 3x)
  const float childLocalX = 20.0f;
  const float childLocalY = 64.5f;
  const float childW = 44.0f;
  const float childH = 32.333333f;

  const auto firstCard = nucss::rnlite::snapCssViewFrameDouble(
      0.0, 0.0, 0.0, 0.0, 16.0f, 478.0f, cardW, cardH, scale);
  const auto firstChild = nucss::rnlite::snapCssViewFrameDouble(
      firstCard.absXD, firstCard.absYD, firstCard.snappedLeftPx, firstCard.snappedTopPx,
      childLocalX, childLocalY, childW, childH, scale);

  for (int stepPx = 1; stepPx <= 600; ++stepPx) {
    const float y = static_cast<float>(478.0 + static_cast<double>(stepPx) / 3.0);
    const auto card = nucss::rnlite::snapCssViewFrameDouble(
        0.0, 0.0, 0.0, 0.0, 16.0f, y, cardW, cardH, scale);
    const auto child = nucss::rnlite::snapCssViewFrameDouble(
        card.absXD, card.absYD, card.snappedLeftPx, card.snappedTopPx,
        childLocalX, childLocalY, childW, childH, scale);

    // Exact bit-for-bit float equality (what `LayoutMetrics::operator==` and `CGSizeEqualToSize` check).
    assert(card.snappedW == firstCard.snappedW);
    assert(card.snappedH == firstCard.snappedH);
    assert(child.relX == firstChild.relX);
    assert(child.relY == firstChild.relY);
    assert(child.snappedW == firstChild.snappedW);
    assert(child.snappedH == firstChild.snappedH);
  }
  std::printf("[PASS] testPixelSnappingBitExactSizeAndChildRelUnder3xTranslation\n");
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

void testReentrantLayoutUsesReactInputs() {
  struct Node { std::shared_ptr<int> baselineProps; };
  struct Surface { std::map<int, Node> committedNodes; } surface;
  struct Pending { std::map<int, Node> stagedNodes; } pending;
  surface.committedNodes[1].baselineProps = std::make_shared<int>(1);
  pending.stagedNodes[2].baselineProps = std::make_shared<int>(2);
  auto signature = [&](const int* clone) {
    using nucss::rnlite::cssViewInputProps;
    std::pair<uintptr_t, uintptr_t> child{2, cssViewInputProps(surface, &pending, 2, clone)};
    return computeCssViewSemanticInputSig(
        cssViewInputProps(surface, &pending, 1, clone), &child, 1);
  };

  CssViewReentrantTracker tracker;
  int clones[3]{};
  const auto original = signature(&clones[0]);
  assert(tracker.onReentrantPass(1, original, 320, 44));
  surface.committedNodes.merge(pending.stagedNodes);
  assert(!tracker.onReentrantPass(1, signature(&clones[1]), 320, 44));
  pending.stagedNodes[2].baselineProps = std::make_shared<int>(3);
  assert(signature(&clones[2]) != original);
  std::printf("[PASS] testReentrantLayoutUsesReactInputs\n");
}

void testConcurrentLayoutCommitOwnership() {
  struct Pending { uint64_t commitIndex; bool activeInEngine; };
  std::vector<std::unique_ptr<Pending>> commits;
  commits.push_back(std::make_unique<Pending>(1, false));
  commits.push_back(std::make_unique<Pending>(2, true));
  std::vector<int> operations;
  auto select = [&](uint64_t index) {
    return nucss::rnlite::activateLayoutCommit(
        commits, index,
        [&](Pending& active) {
          assert(active.activeInEngine);
          operations.push_back(-static_cast<int>(active.commitIndex));
          active.activeInEngine = false;
        },
        [&](Pending& requested) {
          assert(!requested.activeInEngine);
          operations.push_back(static_cast<int>(requested.commitIndex));
        });
  };
  // The second willCommit displaced the first before measure. Both trees
  // may still run layout, in either order, until Fabric picks a winner.
  assert(select(1) == commits[0].get());
  assert(select(1) == commits[0].get());
  assert(select(2) == commits[1].get());
  assert(select(1) == commits[0].get());
  assert((operations == std::vector<int>{-2, 1, -1, 2, -2, 1}));
  assert(commits[0]->activeInEngine && !commits[1]->activeInEngine);
  operations.clear();
  commits.clear();
  assert(select(2) == nullptr);
  assert(operations.empty());
  std::printf("[PASS] testConcurrentLayoutCommitOwnership\n");
}

void testLayoutFollowUpOnlyForWinner() {
  using nucss::rnlite::PendingLayoutFollowUp;
  struct {
    CssViewReentrantTracker reentrantTracker;
    std::vector<int> inFlightCommits;
    std::unordered_set<int32_t> pendingReapplyTags;
    uint64_t engineEpoch{0};
    bool needsEngineCommit{false};
  } surface;
  std::vector<int32_t> dirty;
  auto markDirty = [&](int32_t tag) {
    assert(surface.pendingReapplyTags.empty() && !surface.needsEngineCommit);
    dirty.push_back(tag);
  };

  // Two revisions lay out the same island. Losing the first revision must
  // not count as convergence for the second or dirty its foreign leaves.
  PendingLayoutFollowUp loser, winner;
  loser.passes[10] = {123, 320, 44, {12}};
  winner.passes[10] = {123, 320, 44, {14, 16}};
  winner.passes[20] = {456, 200, 20, {22}};
  winner.recordCleanPass(surface.reentrantTracker, 20);
  assert(winner.passes.size() == 1);
  assert(!surface.needsEngineCommit && surface.reentrantTracker.size() == 0);
  assert(winner.finalize(surface, markDirty));
  assert(surface.needsEngineCommit && surface.pendingReapplyTags.contains(10));
  assert(surface.engineEpoch == 1 && (dirty == std::vector<int32_t>{14, 16}));

  // A speculative clean pass cannot reset the winner's convergence tracker.
  loser.recordCleanPass(surface.reentrantTracker, 10);
  surface.needsEngineCommit = false;
  PendingLayoutFollowUp next;
  next.passes[10] = {123, 320, 44, {14, 16}};
  assert(!next.finalize(surface, markDirty));
  assert(!surface.needsEngineCommit && surface.engineEpoch == 1 && dirty.size() == 2);

  PendingLayoutFollowUp container;
  container.containerChanged = true;
  assert(container.finalize(surface, markDirty));
  assert(surface.needsEngineCommit && dirty.size() == 2);
  surface.pendingReapplyTags.clear();
  assert(PendingLayoutFollowUp::stillNeeded(surface));
  surface.inFlightCommits.push_back(1);
  surface.needsEngineCommit = false;
  assert(PendingLayoutFollowUp::stillNeeded(surface));
  surface.inFlightCommits.clear();
  assert(!PendingLayoutFollowUp::stillNeeded(surface));
  surface.pendingReapplyTags.insert(10);
  assert(PendingLayoutFollowUp::stillNeeded(surface));
  std::printf("[PASS] testLayoutFollowUpOnlyForWinner\n");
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

void testMotionStatsOptInAndRunSummary() {
  auto& stats = nucss::rnlite::NucRnMotionStats::instance();
  stats.setEnabled(false);
  stats.resetForTest();

  // Disabled path: completely inert and returns no summary.
  assert(!stats.isEnabled());
  stats.beginRun(10, 20);
  stats.beginFrame(1000.0);
  stats.recordTickUs(100.0);
  stats.endFrame(500.0);
  assert(!stats.inRun());
  assert(!stats.inFrame());
  assert(stats.finishRun(15, 25).empty());

  // Enabled path: records run lifecycle, frame intervals, percentiles, and counters.
  stats.setEnabled(true);
  stats.resetForTest();
  stats.beginRun(10, 20);
  assert(stats.inRun());
  assert(!stats.inFrame());

  // Frame 0: t = 1000.0 ms (no dt yet)
  stats.beginFrame(1000.0);
  assert(stats.inFrame());
  stats.recordTickUs(120.0);
  stats.recordCommitHook(300.0, 100.0, 150.0, 50.0, 1, true);
  stats.recordMeasure(400.0, 350.0);
  stats.recordForeignLeafMeasure();
  stats.recordLayout(700.0, 600.0, 90.0);
  stats.recordForeignLeafReLayout();
  stats.recordStateUpdate(true);
  stats.recordLayoutMetricUpdate();
  stats.recordReconcileHostLayer();
  stats.recordCommitSurfaceUs(1800.0);
  stats.endFrame(2000.0);
  assert(!stats.inFrame());

  // Frame 1: t = 1008.3 ms (dt = 8.3 ms -> on-budget for 120 Hz)
  stats.beginFrame(1008.3);
  stats.recordTickUs(100.0);
  stats.recordCommitHook(200.0, 80.0, 90.0, 30.0, 0, false);
  stats.recordMeasure(300.0, 250.0);
  stats.recordLayout(500.0, 420.0, 70.0);
  stats.recordStateUpdate(false);
  stats.recordCommitSurfaceUs(1200.0);
  stats.endFrame(1400.0);

  // Frame 2: t = 1028.3 ms (dt = 20.0 ms -> dropped120 AND dropped60)
  stats.beginFrame(1028.3);
  stats.recordTickUs(250.0);
  stats.recordCommitHook(500.0, 200.0, 220.0, 80.0, 2, true);
  stats.recordLayout(900.0, 800.0, 80.0);
  stats.recordCommitSurfaceUs(1000.0); // less than commitHook+layout -> mountUs clamps to 0
  stats.endFrame(2500.0);

  nucss::rnlite::MotionRunSummary summary{};
  assert(stats.finishRunSummary(13, 27, summary));
  assert(!stats.inRun());
  assert(summary.runIndex == 1);
  assert(summary.frames == 3);
  assert(approxEq(static_cast<float>(summary.durationMs), 28.3f));
  assert(summary.dropped120 == 1);
  assert(summary.dropped60 == 1);
  assert(approxEq(static_cast<float>(summary.dtMs.p50), 8.3f));
  assert(approxEq(static_cast<float>(summary.dtMs.max), 20.0f));
  assert(approxEq(static_cast<float>(summary.onFrameUs.p50), 2000.0f));
  assert(approxEq(static_cast<float>(summary.onFrameUs.max), 2500.0f));
  // Frame 0 mountUs = 1800 - (300 + 400 + 700) = 400
  // Frame 1 mountUs = 1200 - (200 + 300 + 500) = 200
  // Frame 2 mountUs = max(0, 1000 - (500 + 0 + 900)) = 0
  assert(approxEq(static_cast<float>(summary.mountUs.p50), 200.0f));
  assert(approxEq(static_cast<float>(summary.mountUs.max), 400.0f));
  assert(summary.propsCloned == 3);
  assert(summary.commitOsLogs == 2);
  assert(summary.measureCalls == 2);
  assert(summary.layoutCalls == 3);
  assert(summary.foreignLeafMeasures == 1);
  assert(summary.foreignLeafReLayouts == 1);
  assert(summary.stateUpdates == 2);
  assert(summary.paintApplies == 1);
  assert(summary.layoutMetricUpdates == 1);
  assert(summary.reconcileHostLayerCalls == 1);
  assert(summary.paintResizedViews == 3);
  assert(summary.paintRedrawnLayers == 7);

  const std::string line = nucss::rnlite::NucRnMotionStats::formatSummary(summary);
  assert(line.find("[nucss-rn-stats] run=#1 frames=3") != std::string::npos);
  assert(line.find("cloned=3 oslog=2") != std::string::npos);
  assert(line.find("resized=3 redrawn=7") != std::string::npos);

  stats.setEnabled(false);
  stats.resetForTest();
  std::printf("[PASS] testMotionStatsOptInAndRunSummary\n");
}

void testPixelSnappingFractionalScalesNegativeAndZeroGap() {
  using nucss::rnlite::cssViewFloatBits;
  using nucss::rnlite::snapCssViewFrameDouble;

  const float scales[] = {2.0f, 2.625f, 2.8125f, 3.0f, 3.5f};
  for (float scale : scales) {
    const double dScale = static_cast<double>(scale);
    // Adjacent fractional siblings (including negative start offsets like negative margin-top
    // card stacks) must share exact snapped edges (zero 1px gaps or overlaps) despite kHalfPixelBias.
    const double startY = -120.43;
    const float heights[] = {33.333333f, 77.7f, 233.2913f, 19.8f, 41.25f};
    double curY = startY;
    double prevBottomPx = 0.0;
    float prevBottom = 0.0f;
    bool havePrev = false;
    for (float h : heights) {
      const auto f = snapCssViewFrameDouble(
          0.0, 0.0, 0.0, 0.0, -14.2f, static_cast<float>(curY), 111.111f, h, scale);
      assert(f.snappedW >= 0.0f && f.snappedH >= 0.0f);
      if (havePrev) {
        assert(f.snappedTopPx == prevBottomPx);
        assert(cssViewFloatBits(f.snappedTop) == cssViewFloatBits(prevBottom));
      }
      prevBottomPx = f.snappedTopPx + std::round(static_cast<double>(f.snappedH) * dScale);
      prevBottom = f.snappedBottom;
      havePrev = true;
      curY += static_cast<double>(h);
    }

    // Integer-pixel translation across negative and positive coordinates must keep snapped
    // dimensions and child relative offsets bit-exact.
    const float cardW = 370.0f;
    const float cardH = 233.2913f;
    const float childLocalY = 18.0f;
    const float childH = 19.6f;
    uint32_t expectedCardHBits = 0;
    uint32_t expectedChildRelYBits = 0;
    uint32_t expectedChildHBits = 0;
    bool seeded = false;
    for (int px = -600; px <= 900; px += 7) {
      const double cardAbsY = static_cast<double>(px) / dScale;
      const auto card = snapCssViewFrameDouble(
          0.0, 0.0, 0.0, 0.0, 16.0f, static_cast<float>(cardAbsY), cardW, cardH, scale);
      const auto child = snapCssViewFrameDouble(
          card.absXD,
          card.absYD,
          card.snappedLeftPx,
          card.snappedTopPx,
          20.0f,
          childLocalY,
          120.0f,
          childH,
          scale);
      const uint32_t cardHBits = cssViewFloatBits(card.snappedH);
      const uint32_t childRelYBits = cssViewFloatBits(child.relY);
      const uint32_t childHBits = cssViewFloatBits(child.snappedH);
      if (!seeded) {
        expectedCardHBits = cardHBits;
        expectedChildRelYBits = childRelYBits;
        expectedChildHBits = childHBits;
        seeded = true;
      } else {
        assert(cardHBits == expectedCardHBits);
        assert(childRelYBits == expectedChildRelYBits);
        assert(childHBits == expectedChildHBits);
      }
    }
  }
  std::printf("[PASS] testPixelSnappingFractionalScalesNegativeAndZeroGap\n");
}

void testForeignContentsFrame() {
  using namespace nucss::rnlite;
  enum class Display { Flex, Contents };
  struct Metrics {
    struct {
      struct { float x, y; } origin;
      struct { float width, height; } size;
    } frame;
    Display displayType;
    struct { float right, bottom; } overflowInset;
  };
  // Yoga lays out descendants at the exact Taffy size. Only the flattened
  // wrapper loses its box when Fabric receives the result.
  Metrics card{{{}, {170, 80}}, Display::Flex, {-3, -4}};
  Metrics wrapper{{{}, {170, 80}}, Display::Contents, {-3, -4}};
  positionForeignLeaf(card, 12, 30);
  positionForeignLeaf(wrapper, 12, 30);
  assert(card.frame.size.width == 170 && card.frame.size.height == 80);
  assert(wrapper.frame.origin.x == 12 && wrapper.frame.origin.y == 30);
  assert(wrapper.frame.size.width == 0 && wrapper.frame.size.height == 0);
  assert(card.overflowInset.right == -3 && card.overflowInset.bottom == -4);
  assert(wrapper.overflowInset.right == -173 && wrapper.overflowInset.bottom == -84);

  // A zero wrapper frame says nothing about the last descendant constraints.
  ForeignLeafLayoutSnapshot previous{
      .isLayoutClean = true, .isDisplayContents = true, .originX = 12, .originY = 30};
  for (float x : {12.f, 35.f}) {
    assert(decideForeignLeafUpdate(previous, false, x, 30, 0, 0, 1, 1, 0) ==
           ForeignLeafUpdateAction::FullRelayout);
  }
  std::printf("[PASS] testForeignContentsFrame\n");
}

void testForeignLeafUpdateDecision() {
  using nucss::rnlite::decideForeignLeafUpdate;
  using nucss::rnlite::ForeignLeafLayoutSnapshot;
  using nucss::rnlite::ForeignLeafUpdateAction;

  ForeignLeafLayoutSnapshot base{
      .isLayoutClean = true,
      .isDisplayNone = false,
      .originX = 20.0f,
      .originY = 18.0f,
      .width = 140.0f,
      .height = 24.0f,
      .pointScaleFactor = 3.0f,
      .fontSizeMultiplier = 1.0f,
      .layoutDirection = 1,
  };

  // Exact match -> ReuseUnchanged
  assert(
      decideForeignLeafUpdate(base, false, 20.0f, 18.0f, 140.0f, 24.0f, 3.0f, 1.0f, 1) ==
      ForeignLeafUpdateAction::ReuseUnchanged);

  // Move-only (Y or X changed, size & env unchanged, clean) -> MoveOriginOnly
  assert(
      decideForeignLeafUpdate(base, false, 20.0f, 118.3333f, 140.0f, 24.0f, 3.0f, 1.0f, 1) ==
      ForeignLeafUpdateAction::MoveOriginOnly);
  assert(
      decideForeignLeafUpdate(base, false, 44.0f, 18.0f, 140.0f, 24.0f, 3.0f, 1.0f, 1) ==
      ForeignLeafUpdateAction::MoveOriginOnly);

  // Size changed -> FullRelayout
  assert(
      decideForeignLeafUpdate(base, false, 20.0f, 18.0f, 140.3333f, 24.0f, 3.0f, 1.0f, 1) ==
      ForeignLeafUpdateAction::FullRelayout);
  assert(
      decideForeignLeafUpdate(base, false, 20.0f, 18.0f, 140.0f, 24.3333f, 3.0f, 1.0f, 1) ==
      ForeignLeafUpdateAction::FullRelayout);

  // Dirty leaf -> FullRelayout even if size/origin match
  auto dirty = base;
  dirty.isLayoutClean = false;
  assert(
      decideForeignLeafUpdate(dirty, false, 20.0f, 18.0f, 140.0f, 24.0f, 3.0f, 1.0f, 1) ==
      ForeignLeafUpdateAction::FullRelayout);

  // Scale / font scale / direction mismatch -> FullRelayout
  assert(
      decideForeignLeafUpdate(base, false, 20.0f, 18.0f, 140.0f, 24.0f, 2.625f, 1.0f, 1) ==
      ForeignLeafUpdateAction::FullRelayout);
  assert(
      decideForeignLeafUpdate(base, false, 20.0f, 18.0f, 140.0f, 24.0f, 3.0f, 1.25f, 1) ==
      ForeignLeafUpdateAction::FullRelayout);
  assert(
      decideForeignLeafUpdate(base, false, 20.0f, 18.0f, 140.0f, 24.0f, 3.0f, 1.0f, 2) ==
      ForeignLeafUpdateAction::FullRelayout);

  // Hidden transitions & reuse
  assert(
      decideForeignLeafUpdate(base, true, 20.0f, 18.0f, 0.0f, 0.0f, 3.0f, 1.0f, 1) ==
      ForeignLeafUpdateAction::FullRelayout);
  ForeignLeafLayoutSnapshot hiddenSnap = base;
  hiddenSnap.isDisplayNone = true;
  hiddenSnap.width = 0.0f;
  hiddenSnap.height = 0.0f;
  assert(
      decideForeignLeafUpdate(hiddenSnap, true, 20.0f, 18.0f, 0.0f, 0.0f, 3.0f, 1.0f, 1) ==
      ForeignLeafUpdateAction::ReuseUnchanged);
  assert(
      decideForeignLeafUpdate(hiddenSnap, true, 20.0f, 50.0f, 0.0f, 0.0f, 3.0f, 1.0f, 1) ==
      ForeignLeafUpdateAction::FullRelayout);
  assert(
      decideForeignLeafUpdate(hiddenSnap, false, 20.0f, 18.0f, 140.0f, 24.0f, 3.0f, 1.0f, 1) ==
      ForeignLeafUpdateAction::FullRelayout);

  std::printf("[PASS] testForeignLeafUpdateDecision\n");
}

void testPendingLayoutDirtyQueueConcurrentGenerationSafety() {
  nucss::rnlite::PendingLayoutDirtyQueue q;
  const uint64_t g10a = q.mark(10);
  const uint64_t g20 = q.mark(20);
  assert(g10a == 1 && g20 == 2);

  // Commit A snapshots both tags at generations 1 and 2.
  const std::vector<std::pair<int32_t, uint64_t>> commitA = {{10, g10a}, {20, g20}};

  // A newer motion tick arrives for tag 10 while commit A is still in flight.
  const uint64_t g10b = q.mark(10);
  assert(g10b == 3);

  // Commit A finalizes: tag 20 clears (gen matches), tag 10 MUST remain at gen 3!
  q.clearIfGenMatches(commitA);
  assert(q.tags.find(20) == q.tags.end());
  auto it10 = q.tags.find(10);
  assert(it10 != q.tags.end() && it10->second == g10b);

  // Commit B snapshots and finalizes tag 10 at gen 3 -> clears cleanly.
  q.clearIfGenMatches({{10, g10b}});
  assert(q.tags.empty());

  // Unmount cleanup via eraseTag drops pending tag unconditionally.
  q.mark(30);
  assert(q.tags.size() == 1);
  q.eraseTag(30);
  assert(q.tags.empty());

  std::printf("[PASS] testPendingLayoutDirtyQueueConcurrentGenerationSafety\n");
}

void testHybridFastPathInvariants() {
  using nucss::rnlite::kGeometryAffectingTextMask;

  // 1. Visual-only text bits MUST NOT dirty enclosing Taffy island layout (prevents spurious 100%
  //    TextLayoutManager::measure on theme flip).
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_COLOR) == 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_TEXT_DECORATION_LINE) == 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_TEXT_DECORATION_STYLE) == 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_TEXT_DECORATION_COLOR) == 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_TEXT_SHADOW) == 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_USER_SELECT) == 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_PLACEHOLDER_COLOR) == 0u);

  // 2. Geometry-affecting text bits MUST dirty enclosing Taffy island layout.
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_FONT_SIZE) != 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_FONT_FAMILY) != 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_FONT_WEIGHT) != 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_LINE_HEIGHT) != 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_LETTER_SPACING) != 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_TEXT_TRANSFORM) != 0u);
  assert((kGeometryAffectingTextMask & NUC_RN_TEXT_LINE_CLAMP) != 0u);

  // 3. `yogaPassthrough` transition MUST invalidate measurement even if layoutVersion is unchanged.
  assert(shouldInvalidateCssViewMeasurement(
      false, false, true, 5, 5, false, false, false, false, false, false, false, true));
  assert(shouldInvalidateCssViewMeasurement(
      false, false, true, 5, 5, false, false, false, false, false, false, true, false));
  // Steady-state `yogaPassthrough == true` with unchanged version -> NOT invalidated.
  assert(!shouldInvalidateCssViewMeasurement(
      false, false, true, 5, 5, false, false, false, false, false, false, true, true));

  // 4. Hybrid mode flags in `NucRnCssViewMeta` are distinct non-overlapping bits.
  static_assert(NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT == (1u << 0));
  static_assert(NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH == (1u << 1));
  static_assert(NUC_RN_CSS_VIEW_FLAG_HAS_Z_INDEX == (1u << 2));
  static_assert((NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH) == 0u);
  static_assert((NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT & NUC_RN_CSS_VIEW_FLAG_HAS_Z_INDEX) == 0u);
  static_assert((NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH & NUC_RN_CSS_VIEW_FLAG_HAS_Z_INDEX) == 0u);

  std::printf("[PASS] testHybridFastPathInvariants\n");
}

void testPhaseMetricsOptInThreadLocalAndRingAttach() {
  using nucss::rnlite::LayoutPhaseCounters;
  using nucss::rnlite::NucRnPhaseMetrics;
  auto& pm = NucRnPhaseMetrics::instance();
  nucss::rnlite::NucRnMotionStats::instance().setEnabled(false);

  pm.setEnabled(false);
  assert(!pm.isEnabled());
  pm.setEnabled(true);
  assert(pm.isEnabled());
  pm.setEnabled(false);
  // `NucRnMotionStats` also turns phase metrics on.
  nucss::rnlite::NucRnMotionStats::instance().setEnabled(true);
  assert(pm.isEnabled());
  nucss::rnlite::NucRnMotionStats::instance().setEnabled(false);
  assert(!pm.isEnabled());

  // Thread-local accumulation is taken and cleared together with the commit it belongs to.
  NucRnPhaseMetrics::local() = LayoutPhaseCounters{};
  NucRnPhaseMetrics::localCommitIndex() = 41;
  NucRnPhaseMetrics::local().measureCalls += 2;
  NucRnPhaseMetrics::local().foreignLeafProbes += 3;
  NucRnPhaseMetrics::local().layoutUs += 12.5;
  uint64_t idx = 0;
  const LayoutPhaseCounters taken = NucRnPhaseMetrics::takeLocal(idx);
  assert(idx == 41);
  assert(taken.measureCalls == 2 && taken.foreignLeafProbes == 3 && taken.any());
  assert(approxEq(static_cast<float>(taken.layoutUs), 12.5f));
  assert(!NucRnPhaseMetrics::local().any());

  // Another thread never sees this thread's counters.
  NucRnPhaseMetrics::local().layoutCalls = 7;
  uint32_t otherThreadLayoutCalls = 99;
  uint64_t otherThreadCommit = 99;
  std::thread([&] {
    otherThreadLayoutCalls = NucRnPhaseMetrics::local().layoutCalls;
    otherThreadCommit = NucRnPhaseMetrics::localCommitIndex();
  }).join();
  assert(otherThreadLayoutCalls == 0);
  assert(otherThreadCommit == 0);
  NucRnPhaseMetrics::local() = LayoutPhaseCounters{};

  // Ring attach: exact commit, ascending order, evicted commits and commit 0 are ignored.
  struct Sample {
    uint64_t commitIndex{0};
    bool hasLayout{false};
    LayoutPhaseCounters layout{};
  };
  std::deque<Sample> ring;
  for (uint64_t c : {10u, 11u, 13u}) {
    ring.push_back(Sample{.commitIndex = c});
  }
  LayoutPhaseCounters add{};
  add.layoutCalls = 1;
  add.cssChildClones = 5;
  assert(nucss::rnlite::attachLayoutCountersToRing(ring, 11, add));
  assert(nucss::rnlite::attachLayoutCountersToRing(ring, 11, add));
  assert(ring[1].hasLayout && ring[1].layout.layoutCalls == 2 && ring[1].layout.cssChildClones == 10);
  assert(!ring[0].hasLayout && !ring[2].hasLayout);
  assert(!nucss::rnlite::attachLayoutCountersToRing(ring, 12, add));
  assert(!nucss::rnlite::attachLayoutCountersToRing(ring, 9, add));
  assert(!nucss::rnlite::attachLayoutCountersToRing(ring, 0, add));
  assert(!ring[0].hasLayout && !ring[2].hasLayout);

  const std::string line = NucRnPhaseMetrics::formatLayoutLine(11, ring[1].layout);
  assert(line.find("[nucss-rn] layout #11 ") != std::string::npos);
  assert(line.find("css clones=10") != std::string::npos);
  std::printf("[PASS] testPhaseMetricsOptInThreadLocalAndRingAttach\n");
}

struct FakeProps {
  int id{0};
};
struct FakeNode {
  int tag{0};
  std::shared_ptr<const FakeProps> props;
};
using FakeMeta = std::shared_ptr<const std::string>;
using FakePendingMeta = nucss::rnlite::PendingMetaIndex<FakeNode, FakeProps, FakeMeta>;

FakeMeta fakeMeta(const char* text) {
  return std::make_shared<const std::string>(text);
}

void testPendingMetaMatchConsumeAndSweep() {
  FakePendingMeta index;
  uint64_t sweeps = 0;

  // Exact ShadowNode revision wins; the match records both the node and its props for consumption.
  auto propsA = std::make_shared<const FakeProps>(FakeProps{.id = 1});
  auto nodeA = std::make_shared<const FakeNode>(FakeNode{.tag = 10, .props = propsA});
  index.record(10, nodeA, propsA, 1, fakeMeta("a"), sweeps);
  {
    FakePendingMeta::ConsumeList consumed;
    const FakeMeta* m = index.lookup(10, nodeA.get(), propsA, consumed);
    assert(m != nullptr && **m == "a");
    assert(consumed.nodes.size() == 1 && consumed.props.size() == 1);
  }

  // Fabric re-cloned the revision with the same props (State rebase): the props entry matches and
  // also marks the originally registered node for consumption.
  auto rebasedA = std::make_shared<const FakeNode>(FakeNode{.tag = 10, .props = propsA});
  {
    FakePendingMeta::ConsumeList consumed;
    const FakeMeta* m = index.lookup(10, rebasedA.get(), propsA, consumed);
    assert(m != nullptr && **m == "a");
    assert(consumed.nodes.size() == 1 && consumed.nodes[0] == nodeA.get());
    index.consume(consumed);
    assert(index.nodeCount() == 0 && index.propsCount() == 0);
  }

  // New props (`cloneNodeWithNewProps`) never match a stale props entry.
  index.record(10, nodeA, propsA, 2, fakeMeta("a2"), sweeps);
  auto propsA2 = std::make_shared<const FakeProps>(FakeProps{.id = 2});
  auto clonedA = std::make_shared<const FakeNode>(FakeNode{.tag = 10, .props = propsA2});
  {
    FakePendingMeta::ConsumeList consumed;
    assert(index.lookup(10, clonedA.get(), propsA2, consumed) == nullptr);
    assert(consumed.nodes.empty() && consumed.props.empty());
  }

  // Discarded concurrent render: an expired revision never matches and is swept after a commit.
  index.clear();
  std::vector<std::shared_ptr<const FakeNode>> alive;
  for (int i = 0; i < 100; ++i) {
    auto props = std::make_shared<const FakeProps>(FakeProps{.id = 100 + i});
    auto node = std::make_shared<const FakeNode>(FakeNode{.tag = 100 + i, .props = props});
    index.record(100 + i, node, props, 3, fakeMeta("x"), sweeps);
    if (i % 2 == 0) {
      alive.push_back(node);
    }
  }
  const FakeNode* expiredPtr = nullptr;
  {
    auto props = std::make_shared<const FakeProps>(FakeProps{.id = 999});
    auto node = std::make_shared<const FakeNode>(FakeNode{.tag = 999, .props = props});
    index.record(999, node, props, 3, fakeMeta("gone"), sweeps);
    expiredPtr = node.get();
  }
  {
    FakePendingMeta::ConsumeList consumed;
    assert(index.lookup(999, expiredPtr, nullptr, consumed) == nullptr);
    index.consume(consumed);
  }
  assert(index.nodeCount() == alive.size());
  assert(index.propsCount() == alive.size());
  for (const auto& node : alive) {
    FakePendingMeta::ConsumeList consumed;
    assert(index.lookup(node->tag, node.get(), node->props, consumed) != nullptr);
  }
  std::printf("[PASS] testPendingMetaMatchConsumeAndSweep\n");
}

void testPendingMetaSharedDefaultPropsNeverCollide() {
  // Nodes created without props share Fabric's `defaultSharedProps()`: one `Props*` for many tags.
  FakePendingMeta index;
  uint64_t sweeps = 0;
  auto sharedDefault = std::make_shared<const FakeProps>(FakeProps{.id = 0});
  auto nodeA = std::make_shared<const FakeNode>(FakeNode{.tag = 10, .props = sharedDefault});
  auto nodeB = std::make_shared<const FakeNode>(FakeNode{.tag = 11, .props = sharedDefault});
  index.record(10, nodeA, sharedDefault, 1, fakeMeta("card"), sweeps);
  index.record(11, nodeB, sharedDefault, 1, fakeMeta("title"), sweeps);

  // Both exact revisions resolve to their own metadata.
  {
    FakePendingMeta::ConsumeList consumed;
    assert(**index.lookup(10, nodeA.get(), sharedDefault, consumed) == "card");
    assert(**index.lookup(11, nodeB.get(), sharedDefault, consumed) == "title");
  }

  // A State rebase re-clones node 10 with the same (shared) props: the props fallback must return
  // node 10's metadata, not the last writer's (node 11).
  auto rebasedA = std::make_shared<const FakeNode>(FakeNode{.tag = 10, .props = sharedDefault});
  FakePendingMeta::ConsumeList consumedA;
  const FakeMeta* m = index.lookup(10, rebasedA.get(), sharedDefault, consumedA);
  assert(m != nullptr && **m == "card");

  // Consuming node 10's entries leaves node 11's props entry intact.
  index.consume(consumedA);
  auto rebasedB = std::make_shared<const FakeNode>(FakeNode{.tag = 11, .props = sharedDefault});
  FakePendingMeta::ConsumeList consumedB;
  m = index.lookup(11, rebasedB.get(), sharedDefault, consumedB);
  assert(m != nullptr && **m == "title");

  // A tag that never registered metadata does not pick up a neighbour's entry through shared props.
  auto stranger = std::make_shared<const FakeNode>(FakeNode{.tag = 12, .props = sharedDefault});
  FakePendingMeta::ConsumeList consumedC;
  assert(index.lookup(12, stranger.get(), sharedDefault, consumedC) == nullptr);

  // A discarded render of node 11 (expired) does not hide a live entry of node 10 with the same props.
  index.clear();
  index.record(10, nodeA, sharedDefault, 2, fakeMeta("card2"), sweeps);
  {
    auto discarded = std::make_shared<const FakeNode>(FakeNode{.tag = 11, .props = sharedDefault});
    index.record(11, discarded, sharedDefault, 2, fakeMeta("discarded"), sweeps);
  }
  FakePendingMeta::ConsumeList consumedD;
  m = index.lookup(10, rebasedA.get(), sharedDefault, consumedD);
  assert(m != nullptr && **m == "card2");

  // Discarded renders of nodes holding the shared default props: the props never expire, but the
  // nodes do, and their entries are swept with them.
  index.clear();
  for (int i = 0; i < 100; ++i) {
    auto discarded = std::make_shared<const FakeNode>(FakeNode{.tag = 100 + i, .props = sharedDefault});
    index.record(100 + i, discarded, sharedDefault, 3, fakeMeta("discarded"), sweeps);
  }
  index.record(10, nodeA, sharedDefault, 3, fakeMeta("card3"), sweeps);
  index.consume(FakePendingMeta::ConsumeList{});
  assert(index.nodeCount() == 1);
  assert(index.propsCount() == 1);
  FakePendingMeta::ConsumeList consumedE;
  m = index.lookup(10, rebasedA.get(), sharedDefault, consumedE);
  assert(m != nullptr && **m == "card3");
  std::printf("[PASS] testPendingMetaSharedDefaultPropsNeverCollide\n");
}

void testPendingMetaSweepIsAmortized() {
  // A large first mount registers metadata for thousands of live nodes before any commit consumes
  // them. Sweeping every map on each record past a fixed threshold is quadratic; the sweeps must stay
  // linear in the number of records.
  constexpr size_t kNodes = 2500;
  FakePendingMeta index;
  uint64_t sweeps = 0;
  std::vector<std::shared_ptr<const FakeNode>> nodes;
  std::vector<std::shared_ptr<const FakeProps>> props;
  nodes.reserve(kNodes);
  props.reserve(kNodes);
  for (size_t i = 0; i < kNodes; ++i) {
    props.push_back(std::make_shared<const FakeProps>(FakeProps{.id = static_cast<int>(i)}));
    nodes.push_back(std::make_shared<const FakeNode>(
        FakeNode{.tag = static_cast<int>(i) + 1, .props = props.back()}));
    index.record(static_cast<int>(i) + 1, nodes.back(), props.back(), 1, fakeMeta("m"), sweeps);
  }
  assert(index.nodeCount() == kNodes && index.propsCount() == kNodes);
  assert(sweeps <= 4 * kNodes);

  // Expired entries are still reclaimed while recording continues.
  const uint64_t before = sweeps;
  nodes.clear();
  props.clear();
  std::vector<std::shared_ptr<const FakeNode>> keep;
  std::vector<std::shared_ptr<const FakeProps>> keepProps;
  for (size_t i = 0; i < 2 * kNodes + 600; ++i) {
    keepProps.push_back(std::make_shared<const FakeProps>(FakeProps{.id = static_cast<int>(i)}));
    keep.push_back(std::make_shared<const FakeNode>(
        FakeNode{.tag = static_cast<int>(i) + 1, .props = keepProps.back()}));
    index.record(static_cast<int>(i) + 1, keep.back(), keepProps.back(), 2, fakeMeta("m"), sweeps);
    if (i % 2 == 0) {
      keep.pop_back();
      keepProps.pop_back();
    }
  }
  assert(sweeps > before);
  assert(index.nodeCount() < 2 * kNodes + 600);
  // Each sweep visits at most twice the records made since the previous sweep of that map, so over
  // both maps the total stays within four visits per record.
  assert(sweeps <= 4 * (kNodes + 2 * kNodes + 600));

  // A commit that consumes most entries brings the threshold back down, so a later small burst of
  // discarded renders is still swept.
  FakePendingMeta::ConsumeList all;
  for (const auto& node : keep) {
    const FakeMeta* m = index.lookup(node->tag, node.get(), node->props, all);
    assert(m != nullptr);
  }
  index.consume(all);
  keep.clear();
  keepProps.clear();
  for (int i = 0; i < 300; ++i) {
    auto p = std::make_shared<const FakeProps>(FakeProps{.id = i});
    auto n = std::make_shared<const FakeNode>(FakeNode{.tag = i + 1, .props = p});
    index.record(i + 1, n, p, 3, fakeMeta("x"), sweeps);
  }
  assert(index.nodeCount() <= 258);
  std::printf("[PASS] testPendingMetaSweepIsAmortized\n");
}

void testPureMetaInternLooksUpByView() {
  using nucss::rnlite::PureMetaInternKey;
  using nucss::rnlite::PureMetaInternKeyEqual;
  using nucss::rnlite::PureMetaInternKeyHash;
  using nucss::rnlite::PureMetaInternView;
  std::unordered_map<PureMetaInternKey, int, PureMetaInternKeyHash, PureMetaInternKeyEqual> intern;
  intern.emplace(PureMetaInternKey{.className = "card title", .inlineFlags = 4}, 1);
  intern.emplace(PureMetaInternKey{.className = "card title", .inlineFlags = 0}, 2);
  intern.emplace(PureMetaInternKey{.className = "", .inlineFlags = 4}, 3);

  // A view over a buffer with a longer lifetime but different storage finds the owning key.
  const std::string buffer = "xx card title yy";
  const std::string_view sub = std::string_view(buffer).substr(3, 10);
  assert(PureMetaInternKeyHash{}(PureMetaInternView{sub, 4}) ==
         PureMetaInternKeyHash{}(PureMetaInternKey{.className = "card title", .inlineFlags = 4}));
  auto it = intern.find(PureMetaInternView{sub, 4});
  assert(it != intern.end() && it->second == 1);
  it = intern.find(PureMetaInternView{sub, 0});
  assert(it != intern.end() && it->second == 2);
  it = intern.find(PureMetaInternView{std::string_view(), 4});
  assert(it != intern.end() && it->second == 3);
  assert(intern.find(PureMetaInternView{sub, 8}) == intern.end());
  assert(intern.find(PureMetaInternView{"card", 4}) == intern.end());
  assert(intern.find(PureMetaInternKey{.className = "card title", .inlineFlags = 4}) != intern.end());
  std::printf("[PASS] testPureMetaInternLooksUpByView\n");
}

void testFingerprintMemoComputesOncePerLeaf() {
  using nucss::rnlite::CssViewFingerprintMemo;
  std::vector<CssViewFingerprintMemo> memo(2);
  int walks = 0;
  auto walkA = [&] {
    ++walks;
    return std::optional<uint64_t>(42);
  };
  auto walkDeep = [&] {
    ++walks;
    return std::optional<uint64_t>();
  };
  assert(memo[0].get(walkA) == std::optional<uint64_t>(42));
  assert(memo[0].get(walkA) == std::optional<uint64_t>(42));
  assert(walks == 1);
  // A subtree past the depth limit has no fingerprint; that result is memoized too.
  assert(!memo[1].get(walkDeep).has_value());
  assert(!memo[1].get(walkDeep).has_value());
  assert(walks == 2);
  std::printf("[PASS] testFingerprintMemoComputesOncePerLeaf\n");
}

void testInlineLayoutExtractionSkipNeedsPristineNewNode() {
  using nucss::rnlite::canSkipInlineLayoutExtraction;
  // New node created with only nucss metadata, matched to that payload's metadata.
  assert(canSkipInlineLayoutExtraction(true, true, true, 0, 0, false));
  // `<CssView style={{ padding: 4 }}>` without `__nucInlineKeys`: masks are empty but the create
  // payload carried `style`, so it is not pristine and its Yoga style must be read.
  assert(!canSkipInlineLayoutExtraction(true, true, false, 0, 0, false));
  // Metadata inherited from a JS revision other than this node's (no pending match).
  assert(!canSkipInlineLayoutExtraction(true, false, true, 0, 0, false));
  // An existing node: its props may have changed since create.
  assert(!canSkipInlineLayoutExtraction(false, true, true, 0, 0, false));
  // A node with inline layout to clear (`hasInlineLayout: true -> false`).
  assert(!canSkipInlineLayoutExtraction(true, true, true, 0, 0, true));
  // Inline layout or visual keys present.
  assert(!canSkipInlineLayoutExtraction(true, true, true, 1, 0, false));
  assert(!canSkipInlineLayoutExtraction(true, true, true, 0, 1, false));
  std::printf("[PASS] testInlineLayoutExtractionSkipNeedsPristineNewNode\n");
}

// Engine model for rollback: nodes, child lists, inline layout and state bits. Like the engine, it
// drops children it does not know when setting a child list.
struct UndoModelState {
  int parent{0};
  std::string className;
  int inlineHeight{0};
  std::shared_ptr<const std::vector<int>> children;
  bool operator==(const UndoModelState& o) const {
    return parent == o.parent && className == o.className && inlineHeight == o.inlineHeight;
  }
};
using UndoModelOp =
    nucss::rnlite::EngineUndoOpT<int, UndoModelState, std::shared_ptr<const std::vector<int>>>;

struct UndoModelEngine {
  struct Node {
    int parent{0};
    std::string className;
    int inlineHeight{0};
    std::vector<int> children;
    bool operator==(const Node&) const = default;
  };
  std::map<int, Node> nodes;
  std::map<int, uint32_t> stateBits;
  bool operator==(const UndoModelEngine& o) const {
    return nodes == o.nodes && stateBits == o.stateBits;
  }

  void removeNode(int tag) {
    nodes.erase(tag);
    stateBits.erase(tag);
  }
  void upsertNode(int tag, const UndoModelState& st) {
    auto& n = nodes[tag];
    n.parent = st.parent;
    n.className = st.className;
    n.inlineHeight = st.inlineHeight;
  }
  void restoreRemovedStateBits(int tag, uint32_t bits) { stateBits[tag] = bits; }
  void restoreJsxStateBits(int tag, uint32_t bits) {
    constexpr uint32_t kJsx = 0x7;
    stateBits[tag] = (stateBits[tag] & ~kJsx) | (bits & kJsx);
  }
  void restoreInlineLayout(int tag, const UndoModelState& st) { nodes[tag].inlineHeight = st.inlineHeight; }
  void setChildren(int tag, const std::shared_ptr<const std::vector<int>>& kids) {
    auto& out = nodes[tag].children;
    out.clear();
    if (kids) {
      for (int k : *kids) {
        if (nodes.count(k) != 0) {
          out.push_back(k);
        }
      }
    }
  }
};

void testEngineUndoRollbackRestoresEngineExactly() {
  using nucss::rnlite::rollbackEngineUndoOps;
  auto list = [](std::vector<int> v) { return std::make_shared<const std::vector<int>>(std::move(v)); };
  // Committed state: 1 -> [2, 3], 3 -> [5]; 3 has inline layout; 2 and 3 have state bits.
  std::map<int, UndoModelState> committed{
      {1, {0, "root", 0, list({2, 3})}},
      {2, {1, "a", 0, list({})}},
      {3, {1, "b", 40, list({5})}},
      {5, {3, "leaf", 0, list({})}},
  };
  UndoModelEngine engine;
  for (const auto& [tag, st] : committed) {
    engine.upsertNode(tag, st);
  }
  for (const auto& [tag, st] : committed) {
    engine.setChildren(tag, st.children);
  }
  engine.stateBits = {{2, 0x1u | 0x10u}, {3, 0x2u}, {5, 0x4u}};
  const UndoModelEngine before = engine;

  // A commit in flight: inserts 4 under 1, restyles 2, changes 1's inline layout, toggles 2's
  // JSX state bits, removes 3 with its subtree, and reorders 1's children.
  std::vector<UndoModelOp> undo;
  undo.push_back(UndoModelOp::removeInserted(4));
  engine.upsertNode(4, {1, "new", 0, list({})});
  undo.push_back(UndoModelOp::restoreUpserted(2, committed[2]));
  engine.upsertNode(2, {1, "a2", 0, list({})});
  undo.push_back(UndoModelOp::restoreInlineLayout(1, committed[1]));
  engine.nodes[1].inlineHeight = 12;
  undo.push_back(UndoModelOp::restoreStateBits(2, engine.stateBits[2] & 0x7u));
  engine.stateBits[2] = (engine.stateBits[2] & ~0x7u) | 0x2u;
  for (int tag : {5, 3}) {
    undo.push_back(UndoModelOp::restoreRemoved(
        tag, committed[tag], committed[tag].children, engine.stateBits[tag]));
    engine.removeNode(tag);
  }
  undo.push_back(UndoModelOp::restoreChildren(1, committed[1].children));
  engine.setChildren(1, list({4, 2}));
  // A native interaction (`:active`, not JSX-managed) lands while the commit is in flight.
  engine.stateBits[2] |= 0x20u;

  // Only node-restoring kinds carry a snapshot.
  assert(!undo[0].prevState && undo[1].prevState && undo[2].prevState && !undo[3].prevState);
  assert(!undo.back().prevState && undo.back().prevChildren);

  rollbackEngineUndoOps(undo, engine);
  UndoModelEngine expected = before;
  expected.stateBits[2] |= 0x20u;
  assert(engine == expected);
  assert((engine.nodes[1].children == std::vector<int>{2, 3}));
  assert((engine.nodes[3].children == std::vector<int>{5}));
  std::printf("[PASS] testEngineUndoRollbackRestoresEngineExactly\n");
}

void testFlatTagSetMatchesUnorderedSet() {
  using nucss::rnlite::FlatTagSet;
  FlatTagSet set;
  assert(set.empty() && set.begin() == set.end() && !set.contains(0));
  assert(set.insert(0).second);
  assert(!set.insert(0).second);
  assert(set.insert(-7).second);
  assert(set.insert(INT32_MAX).second && set.insert(INT32_MIN).second);
  assert(set.size() == 4 && set.contains(0) && set.contains(-7) && set.contains(INT32_MIN));
  assert(!set.contains(1));

  // Grows through several rehashes; sequential and strided tags (Fabric allocates both).
  for (int32_t t = 2; t < 4000; t += 2) {
    assert(set.insert(t).second);
  }
  for (int32_t t = 1 << 16; t < (1 << 16) + 1024 * 4096; t += 4096) {
    assert(set.insert(t).second);
  }
  std::unordered_set<int32_t> seen;
  for (int32_t t : set) {
    assert(seen.insert(t).second);
  }
  assert(seen.size() == set.size());

  // `clear` keeps the table and reuses it.
  const size_t cap = set.capacity();
  set.clear();
  assert(set.empty() && set.begin() == set.end() && !set.contains(2) && set.capacity() == cap);
  assert(set.insert(2).second && set.size() == 1 && set.contains(2));

  // Differential: 10 000 random operations against `std::unordered_set`.
  std::mt19937 rng(12345);
  std::uniform_int_distribution<int32_t> dist(-5000, 20000);
  FlatTagSet flat;
  flat.reserve(64);
  std::unordered_set<int32_t> ref;
  for (int i = 0; i < 10000; ++i) {
    const int32_t t = dist(rng);
    assert(flat.insert(t).second == ref.insert(t).second);
    const int32_t probe = dist(rng);
    assert(flat.contains(probe) == (ref.count(probe) != 0));
  }
  assert(flat.size() == ref.size());
  std::unordered_set<int32_t> iterated(flat.begin(), flat.end());
  assert(iterated == ref);

  // A copy is independent.
  FlatTagSet copy = flat;
  copy.insert(999999);
  assert(!flat.contains(999999) && copy.size() == flat.size() + 1);

  // Moving leaves the source empty and usable; the destination holds every tag.
  const size_t copySize = copy.size();
  FlatTagSet moved = std::move(copy);
  assert(moved.size() == copySize && moved.contains(999999));
  assert(copy.size() == 0 && copy.empty() && !copy.contains(999999));  // NOLINT(bugprone-use-after-move)
  assert(copy.begin() == copy.end());                                  // NOLINT(bugprone-use-after-move)
  assert(copy.insert(7).second && copy.contains(7) && copy.size() == 1);
  FlatTagSet assigned;
  assigned.insert(888888);
  assigned = std::move(moved);
  assert(assigned.size() == copySize && assigned.contains(999999) && !assigned.contains(888888));
  assert(moved.size() == 0 && moved.empty() && !moved.contains(999999));  // NOLINT(bugprone-use-after-move)
  std::printf("[PASS] testFlatTagSetMatchesUnorderedSet\n");
}

void testWritableStylePatchCopiesScalarsOnly() {
  using nucss::rnlite::writableStylePatch;
  static const char kFamily[] = "Inter";
  static const NucRnTransformOp kOps[2]{};
  NucRnStylePatch source{};
  source.font_family = kFamily;
  source.font_family_len = 5;
  source.transforms = kOps;
  source.transform_len = 2;
  source.present_layout_mask = 1;
  NucRnStylePatch owned{};
  NucRnStylePatch scratch{};

  const NucRnStylePatch* current = &source;
  NucRnStylePatch& w = writableStylePatch(current, owned, scratch);
  assert(&w == &scratch && current == &scratch);
  // Pointer fields keep referencing the source's storage; the source is left untouched.
  assert(w.font_family == kFamily && w.font_family_len == 5 && w.transforms == kOps);
  w.present_layout_mask |= 2;
  w.flex_shrink = 1.0f;
  assert(source.present_layout_mask == 1);
  // A second edit continues on the same copy.
  NucRnStylePatch& again = writableStylePatch(current, owned, scratch);
  assert(&again == &scratch && again.present_layout_mask == 3);

  // A patch the caller already owns is edited in place.
  current = &owned;
  assert(&writableStylePatch(current, owned, scratch) == &owned && current == &owned);
  std::printf("[PASS] testWritableStylePatchCopiesScalarsOnly\n");
}

namespace mount_test {
using namespace nucss::rnlite::mount;
using Map = std::map<std::string, int>;
using Ptr = std::shared_ptr<const Map>;
using Owner = std::shared_ptr<int>;
constexpr int reset = -1;
const Map initial{{"color", 101}, {"opacity", 30}, {"label", 10}, {"other", 99}};
const Map css{{"color", 202}, {"opacity", 65}};
const char name[] = "View";

struct Node {
  Owner family = std::make_shared<int>(1);
  Owner emitter = std::make_shared<int>(2);
  Ptr props = std::make_shared<Map>(initial);
  int tag{22};
  const char* component{name};
  int getTag() const { return tag; }
  int getSurfaceId() const { return 1; }
  int getComponentHandle() const { return 71; }
  const char* getComponentName() const { return component; }
  const Owner& getFamilyShared() const { return family; }
  const Owner& getEventEmitter() const { return emitter; }
  const Ptr& getProps() const { return props; }
};
struct View {
  struct Traits { int get() const { return 1; } } traits;
  int surfaceId{}, tag{}, componentHandle{}, state{}, layoutMetrics{};
  const char* componentName{};
  Owner eventEmitter;
  Ptr props;
  View() = default;
  explicit View(const Node& n)
      : surfaceId(1), tag(n.tag), componentHandle(n.getComponentHandle()), state(3),
        layoutMetrics(4), componentName(n.getComponentName()), eventEmitter(n.emitter), props(n.props) {}
};
struct Mutation {
  enum Type { Create, Insert, Update, Delete } type;
  View oldChildShadowView, newChildShadowView;
  int parentTag{-1}, index{-1};
  bool mutatedViewIsVirtual() const {
    return !oldChildShadowView.layoutMetrics && !newChildShadowView.layoutMetrics;
  }
  static Mutation UpdateMutation(View from, View to, int parent) {
    return {Update, std::move(from), std::move(to), parent};
  }
};
using List = std::vector<Mutation>;
using Store = Index<Ptr, Map>;
List pair(const Node& n) {
  return {{Mutation::Create, {}, View(n)}, {Mutation::Insert, {}, View(n), 11, 0}};
}
Ptr copy(const Map& values) { return std::make_shared<Map>(values); }
Node styled(Store& store, const Node& source, const Map& style = css) {
  Node result = source;
  result.props = copy(style);
  store.prepare(source, result, style, style, reset, copy);
  return result;
}

void testInputPaddingUpdates() {
  struct Insets {
    float left;
    bool operator==(const Insets&) const = default;
  };
  struct Input {
    int surfaceId, tag;
    Owner eventEmitter;
    Ptr props;
    struct { Insets contentInsets; } layoutMetrics;
  };
  struct Change {
    enum { Update, Insert, Remove } type;
    Input oldChildShadowView, newChildShadowView;
    bool hidden{};
    bool mutatedViewIsVirtual() const { return hidden; }
  };
  using Updates = std::vector<Change>;
  Node n;
  const auto props = copy({{"backgroundColor", 42}});
  for (float inset : {0.0f, 24.0f}) {
    InputPaddingUpdates pending;
    pending.watch(n, props);
    assert(pending.active());
    const Input from{1, n.tag, n.emitter, n.props, {{inset}}};
    const Input to{1, n.tag, n.emitter, props, {{inset}}};
    Updates list{{Change::Update, from, to}};
    auto stale = list;
    stale[0].newChildShadowView.props = copy(*props);
    pending.pull(1, stale);
    stale[0].newChildShadowView.props = props;
    stale[0].newChildShadowView.eventEmitter = std::make_shared<int>(2);
    pending.pull(1, stale);
    assert(stale[0].oldChildShadowView.layoutMetrics.contentInsets.left == inset);
    Updates removing{{Change::Remove, from, to}};
    pending.pull(1, removing);
    pending.pull(2, list);
    assert(list[0].oldChildShadowView.layoutMetrics.contentInsets.left == inset);
    assert(pending.active());
    pending.pull(1, list);
    assert(!pending.active());
    assert(list[0].oldChildShadowView.layoutMetrics.contentInsets.left != inset);
    assert(list[0].newChildShadowView.layoutMetrics.contentInsets.left == inset);
    assert(list[0].newChildShadowView.props == props);
    for (int mode = 0; mode < 6; ++mode) {
      Updates skip{{Change::Update, from, to}};
      auto& m = skip.front();
      pending.watch(n, props);
      if (mode == 0) m.newChildShadowView.layoutMetrics.contentInsets.left += 1;
      if (mode == 1) m.oldChildShadowView.props = props;
      if (mode == 2) m.type = Change::Insert;
      if (mode == 3) m.hidden = true;
      if (mode == 4) m.oldChildShadowView.eventEmitter = std::make_shared<int>(2);
      if (mode == 5) pending.revoke();
      pending.pull(1, skip);
      assert(!pending.active());
      assert(m.oldChildShadowView.layoutMetrics.contentInsets.left == inset);
    }
  }
  InputPaddingUpdates abandoned;
  abandoned.watch(n, copy(*props));
  Updates empty;
  abandoned.pull(1, empty);
  assert(!abandoned.active());
}

void testProjection() {
  assert(route(true, true, true, false, false).pair);
  assert(!route(true, true, true, false, false).canStartPrealloc);
  assert(route(false, true, true, false, false).canStartPrealloc);
  assert(route(true, false, true, false, false).canStartPrealloc);
  assert(!route(true, false, true, true, false).canStartPrealloc);
  assert(!route(true, false, true, false, true).canStartPrealloc);
  Store store(1);
  Node a;
  store.create(a, copy(initial), initial);
  assert(!store.active());
  auto branch = [&](const Node& from, const Map& normalized, std::vector<std::string> keys) {
    Node result = from;
    result.props = copy(normalized);
    store.clone(result, from, [&](const Map& react) {
      return follow(react, normalized, keys);
    });
    return result;
  };
  const auto hidden = branch(a, {{"display", 0}}, {});
  const auto b = styled(store, hidden);
  const auto label = branch(a, {{"label", 20}, {"color", 202}}, {"label"});
  const auto late = styled(store, label);
  auto changed = branch(b, css, {"color", "opacity"}); // Equal to CSS, but written by React.
  auto cleared = branch(changed, {{"other", reset}}, {"other"});
  auto sparse = branch(cleared, {{"label", 30}}, {"label"});
  store.prepare(sparse, sparse, {}, *sparse.props, reset, copy);
  auto visible = pair(sparse);
  store.pull(2, visible);
  List empty;
  store.pull(1, empty);
  assert(visible.size() == 2 && store.active() && empty.empty());
  store.pull(1, visible);
  const Map expected{{"color", 202}, {"opacity", 65}, {"other", reset}, {"label", 30}};
  assert(visible.size() == 3 && *visible[1].newChildShadowView.props == expected);
  assert(visible[1].parentTag == 0 && visible[1].oldChildShadowView.props == visible[0].newChildShadowView.props);
  assert(visible[2].newChildShadowView.props == sparse.props && !store.active());
  // An older callback cannot reopen this life, even with the same props.
  store.collect();
  assert(store.owns(a.tag));
  store.create(a, copy(initial), initial);
  store.prepare(label, late, css, css, reset, copy);
  auto old = pair(late);
  store.pull(1, old);
  assert(old.size() == 2 && !store.active() && !store.tracks(late));

  Store coalesced(1);
  coalesced.create(a, copy(initial), initial);
  auto red = styled(coalesced, a, {{"color", 101}});
  auto same = pair(red);
  coalesced.pull(1, same);
  assert(same.size() == 2 && *same.front().newChildShadowView.props == initial);
  assert(same.back().newChildShadowView.props == red.props && !coalesced.active());
  assert(!follow(initial, Map{}, std::vector<std::string>{"missing"}));
  assert(difference(initial, Map{}, reset).size() == initial.size());
  assert(difference(Map{}, Map{{"absent", reset}}, reset).empty());

  // Layout-only clones still have a React parent. No override until a
  // setter needs CSS. A competing style-free root can then win the pull.
  Store alternate(1);
  alternate.create(a, copy(initial), initial);
  Node layout = a;
  layout.props = copy({});
  alternate.prepare(a, layout, {}, {}, reset, copy);
  assert(!alternate.active() && !alternate.hasStyle(layout));
  auto blue = styled(alternate, layout);
  assert(alternate.active() && alternate.hasStyle(blue));
  Node plain = a;
  plain.props = copy({{"label", 40}});
  alternate.clone(plain, a, [&](const Map& react) {
    return follow(react, *plain.props, std::vector<std::string>{"label"});
  });
  alternate.prepare(plain, plain, {}, *plain.props, reset, copy);
  auto winner = pair(plain);
  alternate.pull(1, winner);
  assert(winner.size() == 3 && *winner[1].newChildShadowView.props == *plain.props);
  assert(!alternate.active());
}

void testMotionOnlyPropsAncestry() {
  Store store(1);
  Node original;
  store.create(original, copy(initial), initial);
  auto painted = styled(store, original);
  // Stripping only handlers still passed {} to a children-and-props clone.
  // Fabric can return a fresh props owner containing the old CSS values.
  Node motion = painted;
  motion.props = copy(css);
  store.clone(motion, painted, [&](const Map& react) {
    return follow(react, *motion.props, std::vector<std::string>{});
  });
  Node update = motion;
  update.props = copy({{"color", 202}, {"opacity", 0}, {"label", reset}});
  store.clone(update, motion, [&](const Map& react) {
    assert(react == initial);
    // React wrote zero and null. Undefined color did not write the merged 202.
    return follow(react, *update.props, std::vector<std::string>{"opacity", "label"});
  });
  Node restored = update;
  restored.props = copy({{"color", 101}, {"opacity", 0}, {"label", reset}});
  store.prepare(update, restored, {}, *restored.props, reset, copy);
  auto list = pair(restored);
  store.pull(1, list);
  const Map writes{{"opacity", 0}, {"label", reset}};
  assert(list.size() == 3 && *list[1].newChildShadowView.props == writes);
  assert(list[2].newChildShadowView.props == restored.props);
}

void testCoalescedVisualResets() {
  using nucss::rnlite::androidPreallocLayout;
  constexpr auto sides = NUC_RN_LAYOUT_BORDER_TOP_WIDTH | NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;
  constexpr auto extra = NUC_RN_LAYOUT_OVERFLOW | NUC_RN_LAYOUT_Z_INDEX;
  constexpr auto layout = sides | extra | NUC_RN_LAYOUT_WIDTH | NUC_RN_LAYOUT_DIRECTION;
  static_assert(androidPreallocLayout(layout, true) == (sides | extra));
  static_assert(androidPreallocLayout(layout, false) == sides);
  static_assert(androidPreallocLayout(NUC_RN_LAYOUT_OVERFLOW, true) == NUC_RN_LAYOUT_OVERFLOW);
  static_assert(androidPreallocLayout(NUC_RN_LAYOUT_Z_INDEX, true) == NUC_RN_LAYOUT_Z_INDEX);
  const auto verify = [](const Map& react, const Map& raw, uint64_t mask, bool accepted) {
    Store store(1);
    Node source;
    source.props = copy(react);
    store.create(source, copy(react), react);
    auto first = styled(store, source, {{"opacity", 0}, {"borderTopColor", 17},
                                        {"borderTopLeftRadius", 5}});
    Node last = first;
    last.props = copy(raw);
    const Map finalCss{{"backgroundColor", 303}};
    store.prepare(first, last, finalCss, raw, reset, copy, mask);
    auto list = pair(last);
    store.pull(1, list);
    assert(list.size() == (accepted ? 3u : 2u));
    assert(list.back().newChildShadowView.props == last.props);
    if (accepted) {
      assert(*list[0].newChildShadowView.props == react);
      assert(*list[1].newChildShadowView.props == finalCss);
    }
  };
  const Map shorthand{{"borderColor", 12}, {"borderRadius", 9}};
  const Map expanded{{"opacity", 1}, {"borderTopColor", 12}, {"borderTopLeftRadius", 9},
                     {"backgroundColor", 303}};
  constexpr auto bits = NUC_RN_VISUAL_VISIBILITY | NUC_RN_VISUAL_BORDER_TOP_COLOR |
      NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS;
  verify(shorthand, expanded, bits, true);
  verify(shorthand, expanded, bits & ~NUC_RN_VISUAL_VISIBILITY, false);
  verify(shorthand, expanded, bits & ~NUC_RN_VISUAL_BORDER_TOP_COLOR, false);
  verify(shorthand, expanded, bits & ~NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS, false);
  for (auto key : {"opacity", "borderTopColor", "borderTopLeftRadius", "backgroundColor", "extra"}) {
    auto wrong = expanded;
    wrong[key] = 32;
    verify(shorthand, wrong, bits, false);
  }
  auto explicitSide = shorthand;
  explicitSide["borderTopColor"] = 42;
  verify(explicitSide, expanded, bits, false);
  auto explicitOpacity = shorthand;
  explicitOpacity["opacity"] = 0;
  verify(explicitOpacity, expanded, bits, false);
}

void testOrderingAndOwners() {
  for (bool remove : {false, true}) {
    for (bool onePull : {false, true}) {
      Store store(1);
      Node r;
      store.create(r, copy(initial), initial);
      auto a = styled(store, r);
      auto b = styled(store, r, {{"color", 303}});
      auto first = pair(onePull ? b : a);
      if (onePull && remove) first.clear();
      store.pull(1, first);
      if (onePull && remove) {
        assert(first.empty());
        continue;
      }
      List later;
      if (!onePull) {
        later.push_back(remove ? Mutation{Mutation::Delete, View(a), {}}
                               : Mutation::UpdateMutation(View(a), View(b), 11));
        store.pull(1, later);
        assert(later.size() == 1 && later[0].oldChildShadowView.props == a.props);
      }
      assert(first.size() == 3 && *first.front().newChildShadowView.props == initial);
      assert(first[1].newChildShadowView.props->at("color") == (onePull ? 303 : 202));
      assert(first.back().newChildShadowView.props == (onePull ? b.props : a.props));
      assert(!store.active());
    }
  }
  for (int which = 0; which < 11; ++which) {
    Store store(1);
    Node r;
    store.create(r, copy(initial), initial);
    auto a = styled(store, r);
    auto input = pair(a);
    auto& to = input[1].newChildShadowView;
    switch (which) {
      case 0: input.pop_back(); break;
      case 1: input.erase(input.begin()); break;
      case 2: std::swap(input[0], input[1]); break;
      case 3: input.push_back(input.back()); break;
      case 4: ++to.state; break;
      case 5: to.eventEmitter = std::make_shared<int>(2); break;
      case 6: to.props = Ptr(a.props.get(), [](const Map*) {}); break;
      case 7: to.props = Ptr(a.props, &initial); break;
      case 8: ++to.surfaceId; break;
      case 9: input.push_back(Mutation::UpdateMutation(View(a), View(a), 11)); break;
      case 10: to.layoutMetrics = 0; break;
    }
    auto count = input.size();
    auto props = input[0].newChildShadowView.props;
    store.pull(1, input);
    assert(input.size() == count && input.front().newChildShadowView.props == props && !store.active());
    auto retry = pair(a);
    store.pull(1, retry);
    assert(retry.size() == 2);
  }
}

void testScrollOwner() {
  constexpr auto node = "N8facebook5react20ScrollViewShadowNodeE";
  constexpr auto descriptor = "N8facebook5react27ConcreteComponentDescriptorINS0_20ScrollViewShadowNodeEEE";
  constexpr auto props = "N8facebook5react27HostPlatformScrollViewPropsE";
  assert(concreteHost("ScrollView", node, descriptor, props) == Host::Scroll);
  assert(concreteHost("ScrollView", node, "substitute", props) == Host::Other);
  assert(concreteHost("ScrollView", node, descriptor, "ViewProps") == Host::Other);
  assert(concreteHost("ScrollView", "foreign", descriptor, props) == Host::Other);
  for (auto manager : {Manager::Horizontal, Manager::Vertical}) {
    for (bool flip : {false, true}) {
      Store store(1);
      Node r;
      r.component = "ScrollView";
      assert(store.routeFor(r, true, false).canStartPrealloc); // No capture from legacy JS.
      store.create(r, copy(initial), initial, manager);
      assert(store.routeFor(r, true, false).pair && !store.routeFor(r, true, false).canStartPrealloc);
      Node other = r;
      other.family = std::make_shared<int>(2);
      auto conflict = store.routeFor(other, true, false);
      assert(!conflict.pair && !conflict.canStartPrealloc);
      auto opposite = manager == Manager::Horizontal ? Manager::Vertical : Manager::Horizontal;
      auto a = r;
      a.props = copy(css);
      int copies = 0;
      store.prepare(r, a, css, css, reset, [&](const Map& delta) {
        ++copies;
        assert(store.tracks(a)); // The factory runs outside the index lock.
        return copy(delta);
      }, 0, flip ? opposite : manager);
      auto list = pair(a);
      store.pull(1, list);
      assert(list.back().newChildShadowView.props == a.props);
      assert(copies == (flip ? 0 : 1));
      if (flip) {
        assert(list.size() == 2 && list[0].newChildShadowView.props == a.props);
        continue;
      }
      assert(list.size() == 3 && *list.front().newChildShadowView.props == initial);
      for (const auto& item : list) {
        const auto& v = item.newChildShadowView;
        assert(v.state == 3 && v.eventEmitter == r.emitter && v.componentName == r.component);
      }
      auto b = a;
      b.props = copy({{"color", 303}});
      List later{Mutation::UpdateMutation(View(a), View(b), 11)};
      store.pull(1, later);
      assert(*list[1].newChildShadowView.props == css && later[0].newChildShadowView.props == b.props);
      assert(!store.routeFor(r, true, false).canStartPrealloc);
    }
  }
}

void testConcreteCarriers() {
  constexpr auto svg = "N8facebook5react22ConcreteViewShadowNodeIXadsoKcL_ZNS0_32RNSVGSvgViewAndroidComponentNameEEEENS0_24RNSVGSvgViewAndroidPropsENS0_31RNSVGSvgViewAndroidEventEmitterENS0_9StateDataEEE";
  constexpr auto desc = "N8facebook5react27ConcreteComponentDescriptorINS0_22ConcreteViewShadowNodeIXadsoKcL_ZNS0_32RNSVGSvgViewAndroidComponentNameEEEENS0_24RNSVGSvgViewAndroidPropsENS0_31RNSVGSvgViewAndroidEventEmitterENS0_9StateDataEEEEE";
  constexpr auto props = "N8facebook5react24RNSVGSvgViewAndroidPropsE";
  assert(concreteHost("RNSVGSvgViewAndroid", svg, desc, props) == Host::Svg);
  assert(concreteHost("RNSVGSvgViewAndroid", svg, "foreign", props) == Host::Other);
  assert(concreteHost("RNSVGSvgViewAndroid", svg, desc, "ViewProps") == Host::Other);
  assert(concreteHost("Custom", svg, desc, props) == Host::Other);
  assert(concreteHost("RNCSafeAreaView", "N8facebook5react25RNCSafeAreaViewShadowNodeE",
                      "N8facebook5react34RNCSafeAreaViewComponentDescriptorE",
                      "N8facebook5react20RNCSafeAreaViewPropsE") == Host::SafeArea);
  assert(stateTextKey(Host::Paragraph, "fontSize") && stateTextKey(Host::Paragraph, "color"));
  assert(!stateTextKey(Host::Native, "color") && !stateTextKey(Host::Svg, "color"));
  for (auto key : {"selectable", "numberOfLines", "textAlign", "ellipsizeMode", "backgroundColor"}) {
    assert(!stateTextKey(Host::Paragraph, key));
  }

  constexpr int black = -16777216;
  for (bool explicitColor : {false, true}) {
    for (int value : {reset, 0, 355}) {
      Store store(1);
      Node r;
      r.component = "RNSVGSvgViewAndroid";
      Map react{{"label", 10}};
      if (explicitColor) react["color"] = 101;
      r.props = copy(react);
      store.create(r, copy(react), react);
      auto a = styled(store, r, {{"color", 202}});
      auto b = a;
      b.props = copy({{"color", value}});
      store.clone(b, a, [&](const Map& prev) { return follow(prev, *b.props, std::vector<std::string>{"color"}); });
      auto important = styled(store, b, {{"color", 202}});
      auto label = important;
      label.props = copy({{"color", 202}, {"label", 11}});
      store.clone(label, important, [&](const Map& prev) {
        return follow(prev, *label.props, std::vector<std::string>{"label"});
      });
      assert(store.reactFor(label)->at("color") == value);
      auto end = label;
      end.props = copy({{"color", value == reset ? black : value}});
      store.prepare(label, end, {}, *end.props, reset, copy, 0, Manager::Default, &black);
      auto list = pair(end);
      store.pull(1, list);
      assert(list.size() == 3 && *list[0].newChildShadowView.props == react);
      const auto& patch = *list[1].newChildShadowView.props;
      assert(patch.at("label") == 11);
      if (value == reset && !explicitColor) assert(!patch.contains("color"));
      else assert(patch.at("color") == (value == reset ? black : value));
      assert(list[2].newChildShadowView.props == end.props);
    }
  }
}

void testPlainHostCost() {
  Store store(1);
  std::vector<Node> nodes(1000);
  std::vector<std::weak_ptr<const Map>> snapshots;
  int reads = 0, deltas = 0;
  for (auto& r : nodes) {
    r.tag = 22 + 2 * reads;
    auto snapshot = copy(initial);
    snapshots.emplace_back(snapshot);
    store.create(r, snapshot, initial);
    assert(store.routeFor(r, true, false).pair);
    auto children = r;
    assert(store.tracks(children));
    auto next = children;
    next.props = copy({{"label", 12}});
    store.clone(next, children, [&](const Map& prev) {
      ++reads;
      return follow(prev, *next.props, std::vector<std::string>{"label"});
    });
    store.prepare(next, next, {}, *next.props, reset, [&](const Map& values) {
      ++deltas;
      return copy(values);
    });
  }
  assert(reads == 1000 && deltas == 0 && !store.active());
  for (const auto& ref : snapshots) assert(!ref.expired());
  nodes.clear();
  for (size_t i = 0; i <= snapshots.size(); ++i) store.collect();
  for (const auto& ref : snapshots) assert(ref.expired());
  std::printf("[PASS] plain hosts snapshots=%zu reads=%d deltas=%d retained=0\n", snapshots.size(), reads, deltas);
}

void testLifetime() {
  Store store(1);
  Node a;
  store.create(a, Ptr(a.props, &initial), initial);
  assert(!store.tracks(a));
  store.create(a, copy(initial), initial);
  auto unknown = a;
  ++unknown.tag;
  store.clone(a, unknown, [](const Map& values) {
    assert(false && "foreign tag must fail before reading JSI keys");
    return std::optional<Map>(values);
  });
  auto fallback = a;
  fallback.props = copy(css);
  store.prepare(a, fallback, css, css, reset, [&](const Map&) { return fallback.props; });
  store.prepare(a, fallback, css, css, reset, [&](const Map&) { return Ptr(a.props, &css); });
  store.prepare(a, fallback, css, {{"color", 303}}, reset, copy);
  assert(!store.active());
  auto b = styled(store, a);
  Node foreign;
  assert(!store.tracks(foreign));
  store.create(foreign, copy(initial), initial);
  assert(!store.tracks(a) && !store.tracks(foreign) && !store.active());
  auto stale = pair(b);
  store.pull(1, stale);
  assert(stale.size() == 2);
  Node next;
  ++next.tag;
  store.create(next, copy(initial), initial);
  auto collision = styled(store, next);
  store.prepare(next, collision, {{"color", 303}}, {{"color", 303}}, reset, copy);
  assert(!store.active());
  Store replay(1);
  replay.create(a, copy(initial), initial);
  replay.prepare(a, b, css, css, reset, [&](const Map& map) {
    replay.revoke(); // teardown while making the private copy outside the lock
    return copy(map);
  });
  assert(!replay.active() && !replay.tracks(a));
  Store versions(1);
  versions.create(a, copy(initial), initial);
  std::vector<std::weak_ptr<const Map>> deltas;
  for (int i = 0; i < 10000; ++i) {
    Node output = a;
    output.props = copy(css);
    versions.prepare(a, output, css, css, reset, [&](const Map& map) {
      auto value = copy(map);
      deltas.push_back(value);
      return value;
    });
  }
  assert(deltas.size() == 10000);
  assert(std::count_if(deltas.begin(), deltas.end(), [](const auto& v) { return !v.expired(); }) <= 4);
  versions.collect();
  versions.collect();
  assert(!versions.active());
  std::weak_ptr<const Map> initialCopy;
  List delayed;
  {
    Node orphan;
    orphan.tag = 90;
    auto privateProps = copy(initial);
    initialCopy = privateProps;
    versions.create(orphan, privateProps, initial);
    auto mounted = styled(versions, orphan);
    delayed = pair(mounted);
    versions.pull(1, delayed);
  }
  versions.collect();
  assert(versions.owns(90)); // A queued transaction still holds the old emitter.
  assert(!initialCopy.expired());
  delayed.clear();
  versions.collect();
  assert(initialCopy.expired() && !versions.owns(90));
  Node remount;
  remount.tag = 90;
  versions.create(remount, copy(initial), initial);
  assert(versions.tracks(remount));
  std::printf("[PASS] Android mount pair projection, transaction order and ownership\n");
}
} // namespace mount_test

namespace prealloc_test {
using namespace nucss::rnlite;

struct Props {
  int value;
  bool isObject() const { return true; }
  bool empty() const { return false; }
};
using Patch = PreallocPatch<int, int, std::shared_ptr<Props>>;
using Root = std::shared_ptr<int>;

struct ObservedWeak : std::weak_ptr<int> {
  using std::weak_ptr<int>::operator=;
  Root* external{nullptr};
  Root lock() const {
    auto strong = std::weak_ptr<int>::lock();
    if (external) external->reset();
    return strong;
  }
};
struct Commit {
  ObservedWeak resultRoot;
  bool preallocPublished{false};
  std::unordered_set<int> removedTags;
  std::unordered_set<int> stagedNodes;
  std::vector<Patch> stagedPreallocPatches;
};
struct FakeMountingCoordinator {
  struct Revision { Root rootShadowNode; };
  Revision base;
  int reads{0};
  Revision getBaseRevision() { ++reads; return base; }
};
struct Target {
  std::weak_ptr<FakeMountingCoordinator> mountingCoordinator;
  uint64_t generation{1};
};
struct Surface {
  std::vector<std::unique_ptr<Commit>> inFlightCommits;
  Target preallocTarget;
  PreallocHistory<int, Patch> preallocHistory;
  std::unordered_map<int, Patch> waitingPrealloc;

  Commit& stage(const Root& root) {
    auto& commit = *inFlightCommits.emplace_back(std::make_unique<Commit>());
    commit.resultRoot = root;
    return commit;
  }
  void finalize() {
    publishPreallocPatches(*this, *inFlightCommits.back());
    inFlightCommits.clear();
  }
};
void testDelayedMountPublication() {
  struct CapturedSurface : Surface {
    mount_test::Store pairs{1};
    bool ownsMountTag(int tag) const { return pairs.owns(tag); }
  };
  for (bool pulled : {false, true}) {
    CapturedSurface surface;
    auto root = std::make_shared<int>(1);
    auto& commit = surface.stage(root);
    auto blue = std::make_shared<Props>(202);
    commit.stagedPreallocPatches = {{1, 22, 1, blue, 1, 1}, {1, 44, 1, blue, 1, 1}};
    mount_test::Node source;
    surface.pairs.create(source, mount_test::copy(mount_test::initial), mount_test::initial);
    auto a = mount_test::styled(surface.pairs, source);
    auto list = mount_test::pair(a);
    if (pulled) surface.pairs.pull(1, list);
    publishPreallocPatches(surface, commit);
    assert(commit.stagedPreallocPatches.empty() && surface.waitingPrealloc.size() == 1);
    assert(surface.waitingPrealloc.contains(44));
  }
}

void testPreallocBatchGuard() {
  struct Registry {
    Surface surface;
    int calls{0};
    void finishPreallocPatches(const std::vector<Patch>& items) {
      ++calls;
      for (const auto& item : items) finishPreallocPatch(surface, item);
    }
  };
  struct JniFailure {};
  using Guard = PreallocBatchGuard<Registry, std::vector<Patch>>;
  static_assert(!std::is_copy_constructible_v<Guard> && !std::is_copy_assignable_v<Guard>);
  static_assert(!std::is_move_constructible_v<Guard> && std::is_nothrow_destructible_v<Guard>);

  for (bool throws : {false, true}) {
    Registry registry;
    auto& surface = registry.surface;
    auto root = std::make_shared<int>(1);
    auto shared = std::make_shared<Props>(1);
    surface.stage(root).stagedPreallocPatches = {
        {1, 22, 1, shared, 1, 1},
        {1, 24, 1, std::make_shared<Props>(2), 1, 1},
        {1, 26, 1, shared, 1, 1}};
    surface.finalize();
    std::vector<Patch> items;
    takePulledPreallocPatches<false>(surface, root, items);
    std::sort(items.begin(), items.end(), [](const auto& a, const auto& b) { return a.tag < b.tag; });
    assert(items.size() == 3);
    bool caught = false;
    try {
      PreallocBatchGuard batch(registry, items);
      const auto groups = groupPreallocPatches(items);
      assert(groups.size() == 2);
      const int32_t failed[]{-1, 1, 2}; // Only local index 1 (tag 26) is valid.
      batch.resolve(groups[0].itemIndices, failed);
      if (throws) throw JniFailure{}; // Second JNI call or pinning its reply failed.
      batch.resolve(groups[1].itemIndices);
    } catch (const JniFailure&) {
      caught = true;
    }
    assert(caught == throws && registry.calls == 1);
    assert(!surface.waitingPrealloc.contains(22));
    assert(surface.waitingPrealloc.contains(24) == throws);
    assert(surface.waitingPrealloc.contains(26));
    items.clear();
    takePulledPreallocPatches<false>(surface, root, items);
    assert(items.size() == (throws ? 2u : 1u));
    {
      PreallocBatchGuard retry(registry, items);
      for (const auto& group : groupPreallocPatches(items)) retry.resolve(group.itemIndices);
    }
    assert(registry.calls == 2 && surface.waitingPrealloc.empty());
  }
  std::printf("[PASS] testPreallocBatchGuard\n");
}

struct Family {
  int identity;
  std::vector<int> getAncestors(int current) const {
    return current == identity ? std::vector<int>{1} : std::vector<int>{};
  }
};

void testFirstStyleBranches() {
  struct Node;
  struct Identity {
    int tag;
    std::vector<int> getAncestors(const Node&) const {
      // Only the single-candidate path should enter here.
      return tag == 1 ? std::vector<int>{1} : std::vector<int>{};
    }
  };
  struct Node {
    Identity family;
    std::vector<std::shared_ptr<Node>> children;
    mutable int reads{0};
    const auto& getFamily() const { return family; }
    const auto& getChildren() const { ++reads; return children; }
  };
  struct Candidate { const Identity* family; };
  auto root = std::make_shared<Node>();
  auto parent = std::make_shared<Node>();
  auto unrelated = std::make_shared<Node>();
  root->children = {parent, unrelated};
  std::vector<const Identity*> branches{&root->family, &parent->family};
  std::vector<Candidate> candidates;
  for (int tag = 1; tag <= 1000; ++tag) {
    auto child = std::make_shared<Node>();
    child->family.tag = tag;
    candidates.push_back({&child->family});
    parent->children.push_back(std::move(child));
  }
  Identity reused{1000};
  candidates.back().family = &reused;
  candidates.push_back({&parent->family}); // Both a candidate and a branch.
  filterFirstPreallocStyles(root, branches, candidates);
  assert(candidates.size() == 1 && candidates.front().family == &reused);
  assert(root->reads == 1 && parent->reads == 1 && unrelated->reads == 0);
  candidates = {{&parent->children.front()->family}};
  filterFirstPreallocStyles(root, branches, candidates);
  assert(candidates.empty() && root->reads == 1 && parent->reads == 1);
}

void testSparsePreallocProps() {
  using Value = std::variant<std::nullptr_t, int>;
  using Object = std::map<std::string, Value>;
  using Item = PreallocPatch<int, int, std::shared_ptr<const Object>>;
  auto patch = [](Object values) {
    Item result;
    if (!values.empty()) result.props = std::make_shared<const Object>(std::move(values));
    return result;
  };
  auto apply = [&](const Item& previous, Object active, Object update,
                   Object incoming = {}, Object baseline = {}) {
    auto next = patch(std::move(active));
    restorePreallocKeys(previous, next, &update, &incoming, &baseline, Object{},
        [&](auto visit) {
          for (const auto& entry : *previous.props) visit(entry.first);
        });
    return next;
  };
  const auto css = patch({{"color", 101}, {"opacity", 90}});
  const Object label{{"label", 42}};
  auto red = apply(css, {{"opacity", 50}}, {}, {{"color", 202}});
  assert(red.restoredKeys && red.restoredKeys->contains("color"));
  assert(!red.restoredKeys->contains("opacity"));
  auto mixed = apply(red, {{"opacity", 70}}, label);
  assert(mixed.props->size() == 2 && mixed.props->at("color") == Value(202));
  assert(mixed.props->at("opacity") == Value(70));
  auto cleared = apply(mixed, {}, label);
  assert(cleared.props->at("color") == Value(202) && cleared.props->at("opacity") == Value(nullptr));
  auto green = apply(cleared, {}, {{"color", 303}});
  assert(apply(green, {}, label).props->at("color") == Value(303));
  auto reset = apply(green, {}, {{"color", nullptr}}, {}, {{"color", 202}});
  assert(reset.props->at("color") == Value(nullptr) &&
         apply(reset, {}, label).props->at("color") == Value(nullptr));
  auto again = apply(reset, *css.props, label);
  assert(!again.restoredKeys && again.props->at("color") == Value(101));
  assert(apply(again, {}, label).props->at("color") == Value(nullptr));
  assert(apply(again, {}, label, {}, {{"color", 202}}).props->at("color") == Value(202));
}

template <bool WithoutDidCommit>
void testPreallocReceipts() {
  const auto pull = [](Surface& surface, const Root& root) {
    std::vector<Patch> out;
    takePulledPreallocPatches<WithoutDidCommit>(surface, root, out);
    return out;
  };
  const auto a = std::make_shared<int>(1);
  const auto c = std::make_shared<int>(3);
  const auto d = std::make_shared<int>(4);
  const auto first = std::make_shared<Props>(101);
  const auto later = std::make_shared<Props>(202);
  auto start = [&](const Root& emitter) {
    Surface surface;
    auto& item = surface.stage(a).stagedPreallocPatches.emplace_back(
        Patch{1, 22, 1, first, 1, 1});
    item.emitter = emitter;
    surface.finalize();
    return surface;
  };
  for (bool early : {true, false}) {
    auto emitter = std::make_shared<int>(101);
    auto surface = start(emitter);
    auto issued = pull(surface, a).at(0);
    assert(claimPreallocPatch(surface, 22, 1, issued.ticket) == 1);
    issued.unresolved = false;
    if (early) finishPreallocPatch(surface, issued);
    auto b = std::make_shared<int>(2);
    Patch replacement{1, 22, 2, later, 1, 1, 1};
    replacement.emitter = emitter;
    surface.stage(b).stagedPreallocPatches.push_back(replacement);
    surface.finalize();
    surface.stage(c).removedTags.insert(22);
    surface.finalize();
    b.reset();
    if (!early) finishPreallocPatch(surface, issued);
    for (int i = 0; i < 32; ++i) {
      auto root = std::make_shared<int>(10 + i);
      surface.stage(root);
      surface.finalize();
    }
    if (!early) {
      const auto& closed = surface.waitingPrealloc.at(22);
      assert(closed.since == 1 && closed.until == 3 && !closed.props);
    }
    assert(pull(surface, c).empty() && surface.waitingPrealloc.empty());
    assert(surface.preallocHistory.roots.empty());
    Patch next{1, 22, 4, later, 1, 4};
    next.emitter = d;
    surface.stage(d).stagedPreallocPatches.push_back(next);
    surface.finalize();
    assert(pull(surface, d).empty()); // Live A even after the Delete pull.
    emitter.reset();
    surface.stage(d).stagedPreallocPatches.push_back(next);
    surface.finalize();
    auto fresh = pull(surface, d).at(0);
    finishPreallocPatch(surface, issued);
    assert(claimPreallocPatch(surface, 22, 1, fresh.ticket) == 4);
    finishPreallocPatch(surface, fresh);
    assert(surface.waitingPrealloc.empty());
  }
  {
    auto surface = start(a);
    auto miss = pull(surface, a).at(0);
    finishPreallocPatch(surface, miss);
    auto retry = pull(surface, a).at(0);
    assert(miss.ticket != retry.ticket && miss.issued == retry.issued);
    miss.unresolved = false;
    finishPreallocPatch(surface, miss);
    auto stale = retry;
    ++stale.firstSeenCommit;
    finishPreallocPatch(surface, stale);
    assert(!claimPreallocPatch(surface, 22, 1, miss.ticket));
    assert(!claimPreallocPatch(surface, 22, 2, retry.ticket));
    assert(!claimPreallocPatch(surface, 24, 1, retry.ticket));
    assert(claimPreallocPatch(surface, 22, 1, retry.ticket) == 1);
    assert(!claimPreallocPatch(surface, 22, 1, retry.ticket));
    assert(pull(surface, a).empty());
    // A JNI exception leaves unresolved set, but this setter already started.
    finishPreallocPatch(surface, retry);
    assert(surface.waitingPrealloc.empty() && pull(surface, a).empty());
  }
  {
    auto surface = start(a);
    auto issued = pull(surface, a).at(0);
    surface.stage(c).removedTags.insert(22);
    surface.finalize();
    assert(pull(surface, c).empty());
    assert(!claimPreallocPatch(surface, 22, 1, issued.ticket));
    finishPreallocPatch(surface, issued);
    assert(surface.preallocHistory.receipts.empty());
  }
  {
    auto surface = start(a);
    surface.stage(c).removedTags.insert(22);
    surface.finalize();
    assert(pull(surface, c).empty()); // Delete pulled before the first drain.
    Patch next{1, 22, 4, later, 1, 4};
    next.emitter = d;
    surface.stage(d).stagedPreallocPatches.push_back(next);
    surface.finalize();
    assert(pull(surface, d).empty() && surface.waitingPrealloc.empty());
  }
  {
    auto emitter = std::make_shared<int>(5);
    auto surface = start(emitter);
    auto issued = pull(surface, a).at(0);
    emitter.reset();
    assert(!claimPreallocPatch(surface, 22, 1, issued.ticket));
    issued.unresolved = false;
    finishPreallocPatch(surface, issued);
    assert(surface.waitingPrealloc.empty());
  }
}

void testPreallocWeakReceipts() {
  constexpr int count = 10000;
  Surface surface;
  auto& history = surface.preallocHistory;
  const auto root = std::make_shared<int>(1);
  const auto props = std::make_shared<Props>(11);
  std::vector<Root> emitters;
  auto& patches = surface.stage(root).stagedPreallocPatches;
  for (int i = 1; i <= count; ++i) {
    patches.push_back({1, i, 1, props, 1, 1});
    patches.back().emitter = emitters.emplace_back(std::make_shared<int>(i));
  }
  surface.finalize();
  std::vector<Patch> items;
  takePulledPreallocPatches<false>(surface, root, items);
  assert(items.size() == count);
  for (auto& item : items) {
    assert(item.ticket == items.front().ticket);
    assert(claimPreallocPatch(surface, item.tag, 1, item.ticket) == 1);
    item.unresolved = false;
    finishPreallocPatch(surface, item);
  }
  assert(history.roots.empty() && history.receipts.size() == count);
  emitters.resize(1);
  for (int i = 0; i <= count / 2; ++i) {
    auto before = history.receipts.size();
    surface.stage(root);
    surface.finalize();
    assert(before - history.receipts.size() <= 4);
  }
  assert(history.receipts.size() == 1 && history.receipts.contains(1));
  emitters.clear();
  surface.stage(root);
  surface.finalize();
  assert(history.receipts.empty() && history.roots.empty());
}

void testPreallocAfterPeak() {
  constexpr int count = 10000;
  for (bool manyTags : {false, true}) {
    for (bool releaseLate : {false, true}) {
      Surface surface;
      auto& history = surface.preallocHistory;
      auto props = std::make_shared<Props>(101);
      std::vector<Root> keep;
      for (int i = 1; i <= count; ++i) {
        auto& commit = surface.stage(keep.emplace_back(std::make_shared<int>(i)));
        const auto seq = static_cast<uint64_t>(i);
        if (!manyTags && i == 1) {
          commit.stagedPreallocPatches.push_back({1, 44, 1, props, 1, 1});
        }
        commit.stagedPreallocPatches.push_back(
            {1, manyTags ? 100 + i : 22, seq, props, 1, manyTags ? seq : 1, manyTags ? 0 : seq - 1});
        surface.finalize();
      }
      const Root base = keep[manyTags ? count - 1 : count - 2];
      std::vector<Patch> issued;
      takePulledPreallocPatches<false>(surface, base, issued);
      const auto threshold = history.sweepAt;
      for (auto& item : issued) {
        item.unresolved = item.tag == (manyTags ? 100 + count : 44);
        finishPreallocPatch(surface, item);
        assert(history.sweepAt == threshold && history.roots.size() == count);
      }
      issued.clear();
      assert(surface.waitingPrealloc.size() == 1 && history.versions == 0);
      if (releaseLate) {
        // Even a sweep immediately before the last references die must not
        // leave the old high-water mark in effect indefinitely.
        surface.stage(keep.emplace_back(std::make_shared<int>(count + 1)));
        surface.finalize();
      }
      keep.clear();
      Root last;
      for (int i = 1; i <= count; ++i) {
        last = std::make_shared<int>(count + i + 1);
        surface.stage(last);
        surface.finalize();
        if (i >= (releaseLate ? count / 2 : 16)) assert(history.roots.size() <= 18);
      }
      assert(history.sweepAt <= 36);
      takePulledPreallocPatches<false>(surface, last, issued);
      assert(issued.size() == 1);
      issued.front().unresolved = false;
      finishPreallocPatch(surface, issued.front());
      assert(history.roots.empty() && history.past.empty() && history.sweepAt == 16);
    }
  }
}

template <bool WithoutDidCommit>
void testPreallocHistory() {
  auto pull = [](Surface& surface, const Root& root) {
    std::vector<Patch> out;
    takePulledPreallocPatches<WithoutDidCommit>(surface, root, out);
    return out;
  };
  const auto a = std::make_shared<int>(1);
  const auto b = std::make_shared<int>(2);
  const auto c = std::make_shared<int>(3);
  const auto blue = std::make_shared<Props>(101);
  const auto green = std::make_shared<Props>(202);
  auto start = [&] {
    Surface s;
    s.stage(a).stagedPreallocPatches.push_back({1, 22, 1, blue, 1, 1});
    s.finalize();
    return s;
  };
  for (bool otherTag : {false, true}) {
    auto s = start();
    auto& next = s.stage(b);
    if (otherTag) next.stagedPreallocPatches.push_back({1, 44, 2, green, 1, 2});
    s.finalize();
    // A can be the only notification. Empty B dispatches no mount items.
    auto only = pull(s, a);
    assert(only.size() == 1 && only[0].tag == 22 && only[0].props == blue);
    only[0].unresolved = false;
    finishPreallocPatch(s, only[0]);
    if (otherTag) {
      auto later = pull(s, b);
      assert(later.size() == 1 && later[0].tag == 44);
    } else {
      assert(s.waitingPrealloc.empty() && s.preallocHistory.roots.empty());
    }
  }
  for (bool overlap : {false, true}) {
    auto s = start();
    s.stage(b).removedTags.insert(22);
    s.finalize();
    if (overlap) {
      // The same numeric tag has been assigned to a different family while
      // Delete is pending. A pulled C does not prove the old View is gone.
      s.stage(c).stagedPreallocPatches.push_back({1, 22, 3, green, 1, 3});
      s.finalize();
    }
    auto old = pull(s, a);
    assert(old.size() == 1 && old[0].props == blue);
    assert(pull(s, overlap ? c : b).empty());
    assert(pull(s, a).empty()); // A stale snapshot cannot reopen the interval.
    finishPreallocPatch(s, old[0]);
    assert(s.waitingPrealloc.empty());
  }
  {
    auto s = start();
    s.stage(b).removedTags.insert(22);
    s.finalize();
    auto old = pull(s, a);
    assert(old.size() == 1 && old[0].props == blue);
    old[0].unresolved = false;
    finishPreallocPatch(s, old[0]);
    assert(pull(s, a).empty());
    auto& next = s.stage(c);
    next.stagedPreallocPatches.push_back({1, 22, 3, green, 1, 3});
    next.stagedPreallocPatches.push_back({1, 44, 3, green, 1, 3});
    s.finalize();
    auto replacement = pull(s, c);
    assert(replacement.size() == 1 && replacement[0].tag == 44);
    finishPreallocPatch(s, old[0]);
    assert(s.waitingPrealloc.size() == 1 && s.waitingPrealloc.contains(44));
  }
  for (bool replace : {false, true}) {
    auto s = start();
    Root newest;
    auto& history = s.preallocHistory;
    std::vector<std::weak_ptr<Props>> payloads;
    for (uint64_t i = 2; i <= 10001; ++i) {
      newest = std::make_shared<int>(static_cast<int>(i));
      auto& change = s.stage(newest);
      if (replace) {
        auto value = std::make_shared<Props>(static_cast<int>(i));
        payloads.emplace_back(value);
        change.stagedPreallocPatches.push_back({1, 22, i, std::move(value), 1, 1, i - 1});
      }
      s.finalize();
      // With only A and the latest root alive, at most one sweep's worth
      // of expired entries may accumulate. No cap applies to live versions.
      assert(history.roots.size() <= 16 && history.versions <= 16);
      if (!replace) assert(history.past.empty() && history.state == 1);
    }
    assert(std::count_if(payloads.begin(), payloads.end(),
                         [](const auto& ref) { return !ref.expired(); }) <= 16);
    auto old = pull(s, a);
    assert(old.size() == 1 && old[0].props == blue);
    finishPreallocPatch(s, old[0]);
    auto last = pull(s, newest);
    assert(last.size() == 1 && last[0].props->value == (replace ? 10001 : 101));
    assert(history.versions == 0);
    last[0].unresolved = false;
    finishPreallocPatch(s, last[0]);
    last.clear();
    assert(s.waitingPrealloc.empty() && history.roots.empty() && history.past.empty());
    for (const auto& ref : payloads) assert(ref.expired());
  }
  auto s = start();
  std::vector<Root> live{a};
  for (uint64_t i = 2; i <= 100; ++i) {
    live.push_back(std::make_shared<int>(static_cast<int>(i)));
    s.stage(live.back()).stagedPreallocPatches.push_back(
        {1, 22, i, std::make_shared<Props>(static_cast<int>(i)), 1, 1, i - 1});
    s.finalize();
  }
  for (int i = 2; i <= 100; ++i) {
    auto out = pull(s, live[i - 1]);
    assert(out.size() == 1 && out[0].props->value == i);
    finishPreallocPatch(s, out[0]);
  }
}

template <bool WithoutDidCommit>
void exercisePreallocQueue() {
  const auto a = std::make_shared<int>(1);
  const auto b = std::make_shared<int>(2);
  const auto c = std::make_shared<int>(3);
  const auto initial = std::make_shared<Props>(101);
  const auto updated = std::make_shared<Props>(202);
  const Patch first{1, 22, 1, initial, 1, 1};
  const Patch replacement{1, 22, 2, updated, 1, 1, 1};
  auto pull = [](Surface& surface, const Root& base) {
    std::vector<Patch> out;
    takePulledPreallocPatches<WithoutDidCommit>(surface, base, out);
    return out;
  };
  auto start = [&] {
    Surface surface;
    surface.stage(a).stagedPreallocPatches.push_back(first);
    surface.finalize();
    return surface;
  };
  for (bool finalizeFirst : {false, true}) {
    for (bool changeChildren : {false, true}) {
      for (bool changeProps : {false, true}) {
        auto surface = start();
        auto& next = surface.stage(b);
        if (changeChildren || changeProps) next.stagedNodes.insert(22);
        const std::weak_ptr<Props> previous = initial;
        const auto& incoming = changeProps ? updated : initial;
        assert(!preallocReplacement(surface.waitingPrealloc, 22, 99, previous, incoming));
        if (preallocReplacement(surface.waitingPrealloc, 22, 1, previous, incoming)) {
          next.stagedPreallocPatches.push_back(replacement);
        }
        if (finalizeFirst) {
          surface.finalize();
          // A is still visible. A miss must not drop the pending version B.
          for (int i = 0; i < 10; ++i) {
            auto earlier = pull(surface, a);
            assert(earlier.size() == 1 && earlier[0].props == initial);
            finishPreallocPatch(surface, earlier[0]);
          }
        }
        auto out = pull(surface, b);
        if (!finalizeFirst) {
          surface.finalize();
          if constexpr (!WithoutDidCommit) {
            assert(out.empty());
            out = pull(surface, b);
          }
        }
        assert(out.size() == 1 && out[0].props == (changeProps ? updated : initial));
        assert(out[0].commitIndex == (changeProps ? 2u : 1u));
        assert(pull(surface, b).empty()); // Still on the JNI stack.
        for (int i = 0; i < 10; ++i) {
          finishPreallocPatch(surface, out[0]); // Another surface mounted before Insert.
          out = pull(surface, b);
          assert(out.size() == 1 && out[0].props == (changeProps ? updated : initial));
        }
        out[0].unresolved = false;
        finishPreallocPatch(surface, out[0]);
        assert(pull(surface, b).empty() && surface.waitingPrealloc.empty());
      }
    }
  }

  for (bool changeProps : {false, true}) {
    for (bool miss : {false, true}) {
      for (bool answerFirst : {false, true}) {
        auto surface = start();
        auto out = pull(surface, a);
        assert(out.size() == 1);
        auto& next = surface.stage(b);
        next.stagedNodes.insert(22); // A parent can be staged for children alone.
        if (changeProps) next.stagedPreallocPatches.push_back(replacement);
        out[0].unresolved = miss;
        if (answerFirst) finishPreallocPatch(surface, out[0]);
        surface.finalize();
        if (!answerFirst) finishPreallocPatch(surface, out[0]);
        auto after = pull(surface, b);
        assert(after.size() == (miss ? 1u : 0u));
        if (miss) assert(after[0].props == (changeProps ? updated : initial));
      }
    }
  }

  for (bool changeAgain : {false, true}) {
    auto surface = start();
    surface.stage(b).stagedPreallocPatches.push_back(replacement);
    surface.finalize();
    auto& third = surface.stage(c);
    third.stagedNodes.insert(22);
    if (changeAgain) {
      third.stagedPreallocPatches.push_back({1, 22, 3, std::make_shared<Props>(303), 1, 1, 2});
    }
    surface.finalize();
    auto middle = pull(surface, b);
    assert(middle.size() == 1 && middle[0].props == updated);
    finishPreallocPatch(surface, middle[0]);
    auto out = pull(surface, c);
    assert(out.size() == 1 && out[0].props->value == (changeAgain ? 303 : 202));
  }

  for (bool finalizeFirst : {false, true}) {
    auto surface = start();
    auto old = pull(surface, a);
    surface.stage(b).removedTags.insert(22);
    if (finalizeFirst) surface.finalize();
    assert(pull(surface, b).empty());
    if (!finalizeFirst) {
      surface.finalize();
      assert(pull(surface, b).empty());
    }
    finishPreallocPatch(surface, old.at(0));
    assert(surface.waitingPrealloc.empty());
    surface.stage(c).stagedPreallocPatches.push_back({1, 22, 3, updated, 1, 3});
    surface.finalize();
    auto fresh = pull(surface, c);
    old[0].unresolved = false;
    finishPreallocPatch(surface, old[0]);
    assert(fresh.size() == 1 && surface.waitingPrealloc.at(22).issued == 3);
    auto stale = fresh.front();
    stale.generation++;
    stale.unresolved = false;
    finishPreallocPatch(surface, stale);
    assert(surface.waitingPrealloc.at(22).issued == 3);
  }

  // The initial unstyled family has no queued item. A first style is needed
  // for a coalesced Insert, but not if A was pulled and Insert is still pending.
  Surface unstyled;
  unstyled.stage(a);
  unstyled.finalize();
  assert(pull(unstyled, a).empty());
  const Family family{1};
  assert(!needsFirstPreallocDelta(a, family));
  assert(needsFirstPreallocDelta(c, family)); // Same tag, different family.
  auto& next = unstyled.stage(b);
  if (needsFirstPreallocDelta(c, family)) {
    next.stagedPreallocPatches.push_back({1, 22, 2, updated, 1, 1});
  }
  unstyled.finalize();
  assert(pull(unstyled, a).empty());
  assert(pull(unstyled, b).at(0).props == updated);

  auto reset = start();
  reset.stage(b).stagedPreallocPatches.push_back({1, 22, 2, nullptr, 1, 1, 1});
  reset.finalize();
  assert(pull(reset, b).empty());
}

} // namespace prealloc_test

void testAndroidGapBaseline() {
  using namespace nucss::rnlite;
  constexpr uint64_t row = NUC_RN_LAYOUT_ROW_GAP;
  constexpr uint64_t column = NUC_RN_LAYOUT_COLUMN_GAP;
  std::map<std::string, std::optional<int>> delta;
  auto baseline = [&](uint64_t applied, const char* before, const char* after) {
    return androidGapBaseline(applied, before, after,
                              [&](const char* key) { return delta.count(key); });
  };

  // The typed-only path must distinguish a newly declared zero from an
  // unchanged aggregate, even when the cascade mask covers both axes.
  assert(inlineGapAxes("gap") == 0);
  assert(inlineGapAxes("gap,rowGap") == row);
  assert(inlineGapAxes("columnGap,gap") == column);
  assert(inlineGapAxes("rowGap,columnGap") == (row | column));

  // Leaving block layout writes Gutter::All over two zeroed axis fields.
  delta["gap"] = 9;
  assert(baseline(row | column, "", "gap").retain == (row | column));
  assert(baseline(column, "", "gap").retain == column);
  assert(baseline(NUC_RN_LAYOUT_WIDTH, "", "gap").retain == 0);
  // A deliberate zero and an explicit removal are both React writes.
  delta["rowGap"] = 0;
  assert(baseline(row | column, "", "gap,rowGap").retain == column);
  delta["columnGap"] = std::nullopt;
  assert(baseline(row | column, "columnGap", "gap,rowGap").retain == 0);

  delta.clear();
  const auto dropRow = baseline(row | column, "gap,rowGap", "gap");
  assert(dropRow.reset == row && dropRow.retain == column);
  const auto dropGap = baseline(row | column, "gap,columnGap", "columnGap");
  assert(dropGap.reset == (row | column) && dropGap.retain == (row | column));
  assert(baseline(row | column, "rowGap", "columnGap").retain == 0);
}

void testAndroidBorderShorthandBaseline() {
  using namespace nucss::rnlite;
  struct Raw : std::map<std::string, std::optional<int>> {
    bool isObject() const { return true; }
  };
  constexpr uint64_t left = NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;
  constexpr uint64_t right = NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH;
  constexpr uint64_t lc = NUC_RN_VISUAL_BORDER_LEFT_COLOR;
  constexpr uint64_t rc = NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
  const std::string both = "borderWidth,borderColor";
  const std::string withRight = both + ",borderRightWidth,borderRightColor";
  Raw delta;
  auto baseline = [&](bool widths, const std::string& before, const std::string& after) {
    return androidBorderBaseline(widths ? left | right : lc | rc, widths, before, after,
                                 [&](const char* key) { return delta.count(key); });
  };
  // A CSS width of 4 and red on the left were projected into an RTL pair.
  // Updating only the aggregate must carry both original (absent) sides,
  // and take the new aggregates from React rather than the previous clone.
  delta["borderWidth"] = 10;
  delta["borderColor"] = 0xffcc00;
  assert(baseline(true, both, both).retain == (left | right));
  assert(baseline(false, both, both).retain == (lc | rc));
  assert(!AndroidShorthandBaseline::keepAll(true, delta, "borderWidth"));
  assert(!AndroidShorthandBaseline::keepAll(true, delta, "borderColor"));
  assert(AndroidShorthandBaseline::keepAll(false, delta, "borderWidth"));
  assert(AndroidBorderRoute::refreshWidthSetters(true, delta));
  assert(!AndroidBorderRoute::refreshWidthSetters(false, delta));

  // A fresh longhand (including null) wins over the old baseline.
  delta["borderRightWidth"] = 2;
  delta["borderRightColor"] = std::nullopt;
  assert(baseline(true, both, withRight).retain == left);
  assert(baseline(false, withRight, both).retain == lc);
  delta.clear();
  assert(!AndroidBorderRoute::refreshWidthSetters(true, delta));
  assert(AndroidShorthandBaseline::keepAll(true, delta, "borderColor"));
  assert(baseline(true, withRight, withRight).retain == (left | right));
  assert(baseline(false, withRight, withRight).retain == (lc | rc));
  // Metadata-only removal under a shorthand leaves the cascade mask intact.
  assert(baseline(true, withRight, both).reset == right);
  assert(baseline(true, withRight, both).retain == left);
  assert(baseline(false, withRight, both).reset == rc);
  assert(baseline(false, withRight, both).retain == lc);
  const std::string onlyRight = "borderRightWidth,borderRightColor";
  assert(baseline(true, withRight, onlyRight).reset == (left | right));
  assert(baseline(false, withRight, onlyRight).reset == (lc | rc));
  delta["borderWidth"] = std::nullopt;
  delta["borderColor"] = std::nullopt;
  assert(!AndroidShorthandBaseline::keepAll(true, delta, "borderWidth"));
  assert(!AndroidShorthandBaseline::keepAll(true, delta, "borderColor"));
  assert(baseline(true, both, "").retain == (left | right));
  assert(baseline(false, both, "").retain == (lc | rc));

  struct Style {
    struct Length {
      float value{-1};
      static Length points(float v) { return {v}; }
      bool isPoints() const { return value >= 0; }
    };
    Length edges[3]{};
    Length border(int i) const { return edges[i]; }
    void setBorder(int i, Length value) { edges[i] = value; }
  };
  NucRnStylePatch patch{};
  patch.border_left_width = 4;
  Style base, yoga;
  base.edges[2] = Style::Length::points(10);
  yoga = base;
  yoga.edges[1] = Style::Length::points(4);
  const auto active = androidBorderRoute(true, true, true, AndroidBorderRoute::widths, left, 0);
  active.writeYogaWidths(yoga, base, 0, 1, patch, left);
  assert(!yoga.border(0).isPoints() && yoga.border(1).value == 4);
  assert(AndroidBorderRoute::paintWidth(yoga.border(0), yoga.border(2)).value == 10);
  const auto clear = androidBorderRoute(true, true, true, active.mirrored, 0, 0);
  clear.writeYogaWidths(yoga, base, 0, 1, patch, 0);
  assert(!yoga.border(0).isPoints() && !yoga.border(1).isPoints());
  assert(yoga.border(2).value == 10);
  for (int i : {0, 1}) {
    assert(AndroidBorderRoute::paintWidth(yoga.border(i), yoga.border(2)).value == 10);
    assert(!AndroidBorderRoute::paintWidth(yoga.border(i), Style::Length{}).isPoints());
  }
  assert(AndroidBorderRoute::paintWidth(Style::Length::points(0), yoga.border(2)).value == 0);

  using Paint = std::map<std::string, std::optional<double>>;
  Paint setters;
  auto deliver = [&](const AndroidBorderRoute& route, uint64_t layout) {
    route.write(setters, patch, layout, 0, [&](const char* key, const char* source) {
      const int edge = std::string_view(source) == "borderLeftWidth" ? 0 : 1;
      const auto w = AndroidBorderRoute::paintWidth(base.border(edge), base.border(2));
      if (w.isPoints()) setters[key] = w.value;
      else setters[key] = std::nullopt;
    });
  };
  deliver(active, left);
  assert(setters.at("borderLeftWidth") == 10 && setters.at("borderRightWidth") == 4);
  deliver(clear, 0);
  assert(setters.at("borderLeftWidth") == 10 && setters.at("borderRightWidth") == 10);
  base.edges[2] = {};
  deliver(clear, 0);
  assert(!setters.at("borderLeftWidth") && !setters.at("borderRightWidth"));
}

void testAndroidReactDeltas() {
  using namespace nucss::rnlite;
  constexpr auto color = NUC_RN_VISUAL_BACKGROUND_COLOR;
  constexpr auto alpha = NUC_RN_VISUAL_OPACITY;
  constexpr auto visibility = NUC_RN_VISUAL_VISIBILITY;
  constexpr auto left = NUC_RN_VISUAL_BORDER_LEFT_COLOR;
  constexpr auto right = NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
  constexpr auto active = color | alpha | left | right;
  // Only the baseline refresh is filtered. CSS application retains its
  // complete mask, including !important over a now-removed inline color.
  assert(baselineCarryMask(active, color | alpha, alpha, true, 0) == (active & ~color));
  assert(baselineCarryMask(active, color, 0, false, 0) == active);
  assert(baselineCarryMask(active, color, color, true, 0) == active);
  assert(baselineCarryMask(active, color, color, true, color) == (active & ~color));
  assert(baselineCarryMask(active, 0, 0, false, color) == (active & ~color));
  assert(baselineCarryMask(active, left | right, right, true, 0) == (active & ~left));
  assert(reactDeltaBits(left | right, right, false) == left);
  assert(reactDeltaBits(left | right, right, true) == (left | right));
  assert(reactDeltaBits(color, color, true) == color);
  assert(reactDeltaBits(0, active, false) == 0);
  assert(baselineCarryMask(active, 0, 0, true, left | right) == (color | alpha));
  assert(baselineCarryMask(active, 0, 0, true, NUC_RN_VISUAL_TRANSFORM) == active);
  assert(baselineCarryMask(visibility | color, opacityBaselineMask(alpha), 0, true, 0) == color);

  // React cloned the node while `:active` wrote the color and committed the clone after the press.
  assert(staleCloneMask(color, 0, 0, 0) == color);
  assert(staleCloneMask(color | alpha, alpha, 0, 0) == color);
  assert(staleCloneMask(color, 0, 0, color) == 0);
  assert(staleCloneMask(color, 0, color, 0) == 0);
  assert(staleCloneMask(0, 0, 0, 0) == 0);
  assert(baselineCarryMask(visibility | color, 0, 0, false, opacityBaselineMask(alpha)) == color);
  assert(baselineCarryMask(NUC_RN_LAYOUT_FLEX_GROW | NUC_RN_LAYOUT_FLEX_BASIS,
                           kYogaBlockChildFlexItemMask, NUC_RN_LAYOUT_FLEX_GROW, true, 0) ==
         NUC_RN_LAYOUT_FLEX_GROW);

  struct Masks { uint64_t layoutMask{}, visualMask{}, textMask{}; };
  // A descendant selector or inherited color can style a host with no local metadata.
  struct History {
    uint64_t everLayoutMask{}, everVisualMask{}, everTextMask{};
    uint64_t appliedLayoutMask{}, appliedVisualMask{}, appliedTextMask{};
  };
  History css{NUC_RN_LAYOUT_WIDTH, color | NUC_RN_VISUAL_POINTER_EVENTS,
              NUC_RN_TEXT_COLOR | NUC_RN_TEXT_FONT_WEIGHT | NUC_RN_TEXT_PLACEHOLDER_COLOR};
  auto stale = [&](uint32_t kind, bool tracked, bool builtIn = true, Masks old = {}, Masks next = {}) {
    return staleCloneMasks(css, old, next, kind, tracked, builtIn);
  };
  constexpr auto textStyle = NUC_RN_TEXT_COLOR | NUC_RN_TEXT_FONT_WEIGHT;
  assert(stale(NUC_RN_KIND_TEXT_INPUT, true).textMask == textStyle);
  assert(stale(NUC_RN_KIND_TEXT_INPUT, false).textMask == textStyle);
  assert(stale(NUC_RN_KIND_TEXT, false).textMask == textStyle);
  assert(stale(NUC_RN_KIND_TEXT_SPAN, false).textMask == textStyle);
  assert(stale(NUC_RN_KIND_VIEW, false).visualMask == color);
  assert(stale(NUC_RN_KIND_CSS_VIEW, false).layoutMask == NUC_RN_LAYOUT_WIDTH);
  assert(stale(NUC_RN_KIND_SVG, false).visualMask == 0);
  assert(stale(NUC_RN_KIND_VIEW, false, false).visualMask == 0);
  assert(stale(NUC_RN_KIND_TEXT_INPUT, true, false).textMask == 0);
  assert(stale(NUC_RN_KIND_TEXT_INPUT, true, true, {.textMask = NUC_RN_TEXT_COLOR},
               {.textMask = NUC_RN_TEXT_FONT_WEIGHT}).textMask == 0);
  assert(stale(NUC_RN_KIND_VIEW, true, true, {}, {.visualMask = color}).visualMask == 0);
  css.everLayoutMask |= kYogaBlockChildFlexItemMask;
  assert(stale(NUC_RN_KIND_VIEW, false).layoutMask == NUC_RN_LAYOUT_WIDTH);
  assert(stale(NUC_RN_KIND_VIEW, true).layoutMask == css.everLayoutMask);
  css.everVisualMask |= visibility;
  assert(stale(NUC_RN_KIND_VIEW, true, true, {}, {.visualMask = alpha}).visualMask == color);
  css.appliedTextMask = NUC_RN_TEXT_COLOR;
  assert(stale(NUC_RN_KIND_TEXT, false).textMask == NUC_RN_TEXT_FONT_WEIGHT);

  const Masks candidates{NUC_RN_LAYOUT_WIDTH | NUC_RN_LAYOUT_PADDING_LEFT | kGapAxesMask,
                         color | alpha | visibility | left, textStyle};
  const auto comparable = comparableCloneFields(candidates, {});
  assert(comparable.layoutMask == NUC_RN_LAYOUT_WIDTH);
  assert(comparable.visualMask == (color | alpha | visibility));
  assert(comparable.textMask == textStyle);
  const auto withRaw = comparableCloneFields(candidates, {NUC_RN_LAYOUT_WIDTH, alpha, NUC_RN_TEXT_COLOR});
  assert(withRaw.layoutMask == 0 && withRaw.visualMask == color);
  assert(withRaw.textMask == NUC_RN_TEXT_FONT_WEIGHT);

  struct Key : std::string {
    using std::string::string;
    bool isString() const { return true; }
    const std::string& getString() const { return *this; }
  };
  using Delta = std::map<Key, std::variant<std::nullptr_t, int>>;
  // The previous commit may contain no CSS borders at all. After Yoga
  // moves both typed colors to start/end, the original physical keys
  // must survive a class-only update, removal and reapplication.
  const std::string both = "borderLeftColor,borderRightColor";
  auto retained = [&](const std::string& oldKeys, const std::string& nextKeys,
                      const Delta& delta) {
    return retainedAndroidBorderColors(left | right, oldKeys, nextKeys,
        [&](const char* key) { return delta.count(Key(key)); });
  };
  assert(retained(both, both, {}) == (left | right));
  assert(retained(both, both, {{"borderRightColor", 202}}) == left);
  assert(retained(both, both, {{"borderLeftColor", nullptr}}) == right);
  assert(retained(both, both, {{"borderColor", 303}}) == (left | right));
  assert(retained(both, "borderRightColor,borderStartColor", {}) == right);
  assert(retained("borderColor", both, {}) == 0);
  assert(retained(both, "", {}) == 0);
  assert(retained("", both, {}) == 0);
  assert(retained("borderLeftColor", "borderLeftColor", {{"opacity", 90}}) == left);
  auto carry = [&](const Delta& delta) {
    const Masks current{0, color | alpha, 0};
    auto written = freshInlineMasks(
        current, delta,
        [&](const auto& key) {
          return Masks{0, key == "backgroundColor" ? color : key == "opacity" ? alpha : 0, 0};
        },
        [](const auto&) { return true; });
    return baselineCarryMask(active, color | alpha, color | alpha, true, written.visualMask);
  };
  // React can write the same blue and opacity as the last CSS clone.
  // Only an absent key permits recovering the earlier inline baseline.
  assert(carry({{"backgroundColor", 202}, {"opacity", 65}}) == (left | right));
  assert(carry({{"backgroundColor", nullptr}}) == (active & ~color));
  assert(carry({{"opacity", 65}}) == (active & ~alpha));
  assert(carry({{"accessibilityLabel", 123}}) == active);
  assert(carry({{"backgroundColor,opacity", 0}}) == active);

  struct Raw : std::map<std::string, std::variant<std::nullptr_t, int>> {
    static Raw object() { return {}; }
    bool isObject() const { return true; }
  };
  Raw incoming;
  incoming["backgroundColor"] = nullptr;
  incoming["opacity"] = 70;
  incoming["accessibilityLabel"] = 123;
  for (bool copyable : {false, true}) {
    auto dst = copyable ? incoming : Raw{};
    prepareAndroidRawDelta(dst, incoming, true, copyable);
    assert(dst == incoming);
    dst["backgroundColor"] = 202; // Active CSS overlays the input.
    assert(std::holds_alternative<std::nullptr_t>(incoming.at("backgroundColor")));
    assert(std::get<int>(dst.at("opacity")) == 70 && std::get<int>(dst.at("accessibilityLabel")) == 123);
    auto reused = dst;
    prepareAndroidRawDelta(reused, dst, false, copyable);
    assert(reused.empty()); // State or metadata changed without a fresh React delta.
    Raw sparse;
    sparse["accessibilityLabel"] = 456;
    reused = copyable ? sparse : Raw{};
    prepareAndroidRawDelta(reused, sparse, true, copyable);
    assert(reused == sparse && !reused.contains("backgroundColor"));
  }
  std::printf("[PASS] testAndroidReactDeltas\n");
}

void testPreallocUnclonedReactProps() {
  using namespace nucss::rnlite;
  using namespace prealloc_test;
  struct Node {
    std::shared_ptr<Props> props;
    const auto& getProps() const { return props; }
  };
  auto b = std::make_shared<Props>(101);
  auto c = std::make_shared<Props>(202);
  auto fresh = std::make_shared<Props>(303);
  Node old{b}, childrenOnly{c};
  assert(hasFreshReactProps(true, &old, c));
  assert(!hasFreshReactProps(false, &old, c));
  assert(!hasFreshReactProps(true, &childrenOnly, c));
  assert(hasFreshReactProps(true, &childrenOnly, fresh));
  Surface surface;
  auto base = std::make_shared<int>(1);
  surface.stage(base).stagedPreallocPatches.push_back({1, 22, 1, b, 1, 1});
  surface.finalize();
  std::weak_ptr<Props> committed = b;
  // A speculative C must neither acknowledge B nor block another contender.
  auto staged = committed;
  assert(preallocReplacement(surface.waitingPrealloc, 22, 1, staged, c));
  staged = c;
  assert(preallocReplacement(surface.waitingPrealloc, 22, 1, committed, c));
  assert(preallocReplacement(surface.waitingPrealloc, 22, 1, committed, fresh));
  committed = staged;
  assert(!preallocReplacement(surface.waitingPrealloc, 22, 1, committed, c));
  assert(preallocReplacement(surface.waitingPrealloc, 22, 1, committed, fresh));
  assert(!preallocReplacement(surface.waitingPrealloc, 22, 2, committed, fresh));
  std::printf("[PASS] testPreallocUnclonedReactProps\n");
}

void testPreallocBeforeMountNotification() {
  using namespace nucss::rnlite;
  using namespace prealloc_test;
  assert(needsPreallocDelta(false, false));
  assert(!needsPreallocDelta(true, false) && !needsPreallocDelta(false, true));
  testPreallocBatchGuard();
  testPreallocReceipts<true>();
  testPreallocReceipts<false>();
  testPreallocWeakReceipts();
  testPreallocAfterPeak();
  testFirstStyleBranches();
  testSparsePreallocProps();
  testPreallocHistory<true>();
  testPreallocHistory<false>();
  exercisePreallocQueue<true>();
  exercisePreallocQueue<false>();

  auto base = std::make_shared<int>(1);
  bool locked = false;
  int destroyed = 0;
  Root losing(new int(1), [&](int* p) {
    assert(!locked);
    ++destroyed;
    delete p;
  });
  Surface first, second;
  auto props = std::make_shared<Props>(1);
  auto& loser = first.stage(losing);
  loser.resultRoot.external = &losing;
  loser.stagedPreallocPatches.push_back({1, 22, 1, props, 1, 1});
  second.stage(base).stagedPreallocPatches.push_back({11, 32, 2, props, 1, 2});
  std::vector<Patch> out;
  std::mutex mutex;
  {
    std::lock_guard lock(mutex);
    locked = true;
    assert(!samePreallocOwner(loser.resultRoot, base));
    assert(takePulledPreallocPatches<true>(first, base, out));
    assert(out.empty());
    assert(takePulledPreallocPatches<true>(second, base, out));
    assert(out.size() == 1 && out[0].surfaceId == 11);
    locked = false;
  }
  out.front().unresolved = false;
  finishPreallocPatch(second, out.front());
  second.finalize(); // An early successful pull consumed the staged payload.
  out.clear();
  assert(!takePulledPreallocPatches<true>(second, base, out) && out.empty());
  losing.reset();
  assert(destroyed == 1 && !samePreallocOwner(loser.resultRoot, base));
  assert(!takePulledPreallocPatches<true>(first, base, out));
  assert(loser.stagedPreallocPatches.empty());
  auto mountingCoordinator = std::make_shared<FakeMountingCoordinator>();
  mountingCoordinator->base.rootShadowNode = base;
  std::unordered_map<int, Target> targets;
  assert(snapshotPulledRoots(targets).empty() && mountingCoordinator->reads == 0);
  targets.emplace(11, Target{mountingCoordinator, 1});
  assert(snapshotPulledRoots(targets).at(11) == base && mountingCoordinator->reads == 1);
  mountingCoordinator->base.rootShadowNode.reset();
  assert(snapshotPulledRoots(targets).empty());
  mountingCoordinator.reset();
  assert(snapshotPulledRoots(targets).empty());
  const std::vector<Patch> shared{{1, 22, 1, props}, {11, 32, 3, props}, {1, 24, 1, props}};
  auto groups = groupPreallocPatches(shared);
  assert(groups.size() == 2 && groups.front().surfaceId == 1 && groups.back().surfaceId == 11);
  assert((groups.front().itemIndices == std::vector<size_t>{0, 2}));
  auto split = shared;
  ++split.back().generation;
  assert(groupPreallocPatches(split).size() == 3);
  split = shared;
  ++split.back().ticket;
  assert(groupPreallocPatches(split).size() == 3);
  std::printf("[PASS] testPreallocBeforeMountNotification\n");
}

void testAndroidSvgColorReset() {
  using namespace nucss::rnlite;
  struct Value {
    std::optional<int64_t> color;
    Value() = default;
    Value(std::nullptr_t) {}
    Value(int64_t argb) : color(argb) {}
    bool isNull() const { return !color; }
  };
  using Raw = std::map<std::string, Value>;
  using Colors = std::unordered_map<int, Value>;
  const auto table = NucRnTargetRegistry::instance().snapshot();
  const auto* svg = NucRnTargetRegistry::findRule(*table, "RNSVGSvgViewAndroid");
  assert(isBuiltinAndroidSvg(svg));
  assert(!isBuiltinAndroidSvg(NucRnTargetRegistry::findRule(*table, "RNSVGSvgView")));
  auto custom = *svg;
  custom.isCustom = true;
  constexpr auto color = NUC_RN_TEXT_COLOR;
  constexpr int64_t black = -16777216, blue = -16776961, green = -16744448;
  Colors committed, pending;
  Raw patch;
  // No default on an unstyled root, a custom registration or a later label update.
  assert(!restoreSvgColor(svg, committed, pending, 1, 0, 0, patch));
  assert(!restoreSvgColor(&custom, committed, pending, 1, color, 0, patch));
  assert(patch.empty());
  // A -> B -> reset -> unrelated -> A. An inherited color still owns the key.
  for (auto argb : {blue, green}) {
    patch["color"] = argb;
    assert(!restoreSvgColor(svg, committed, pending, 1, color, color, patch));
    assert(patch.at("color").color == argb);
  }
  patch.clear();
  assert(restoreSvgColor(svg, committed, pending, 1, color, 0, patch));
  assert(patch.at("color").color == black);
  patch.clear();
  assert(!restoreSvgColor(svg, committed, pending, 1, 0, 0, patch) && patch.empty());
  patch["color"] = blue;
  assert(!restoreSvgColor(svg, committed, pending, 1, 0, color, patch));
  assert(patch.at("color").color == blue);

  // React changes color while !important owns it, then writes only a label.
  const Raw initial{{"color", green}}, changed{{"color", blue}}, sparse{{"label", 7}};
  stageSvgColor(pending, 1, &initial, false);
  commitSvgColors(committed, pending);
  pending.clear();
  stageSvgColor(pending, 1, &changed, false);
  assert(!restoreSvgColor(svg, committed, pending, 1, color, color, patch));
  // Losing this commit cannot publish the new baseline.
  assert(committed.at(1).color == green);
  commitSvgColors(committed, pending);
  pending.clear();
  stageSvgColor(pending, 1, &sparse, false);
  patch = {{"color", nullptr}, {"label", 7}};
  assert(restoreSvgColor(svg, committed, pending, 1, color, 0, patch));
  assert(patch.at("color").color == blue && patch.at("label").color == 7);

  // The winning render's value takes priority even before publication. ARGB zero
  // is transparent. Null or removal of the tracked key drops the old baseline.
  const Raw transparent{{"color", int64_t{0}}}, cleared{{"color", nullptr}};
  stageSvgColor(pending, 1, &transparent, false);
  assert(restoreSvgColor(svg, committed, pending, 1, color, 0, patch));
  assert(patch.at("color").color == 0);
  assert(restoreSvgColor(svg, committed, pending, 2, color, 0, patch));
  assert(patch.at("color").color == black);
  stageSvgColor(pending, 1, &cleared, false);
  assert(restoreSvgColor(svg, committed, pending, 1, color, 0, patch));
  assert(patch.at("color").color == black);
  pending.clear();
  stageSvgColor(pending, 1, &initial, true);
  commitSvgColors(committed, pending);
  assert(committed.empty());
  std::printf("[PASS] testAndroidSvgColorReset\n");
}

void testCssViewNativePaintTarget() {
  using namespace nucss::rnlite;
  const auto table = NucRnTargetRegistry::instance().snapshot();
  const auto* cssView = NucRnTargetRegistry::findRule(*table, "NucCssView");
  assert(cssView && cssView->componentKind == NUC_RN_KIND_CSS_VIEW);
  // Android preallocates FormsView nodes before the commit hook has added CSS.
  // The first-mount delta and subsequent dynamic updates must both pass RN visuals.
  assert((cssView->flags & (kTargetFlagSkipStandardVisuals | kTargetFlagSkipBackgroundColor |
                            kTargetFlagSkipOpacity)) == 0);
  const auto* span = NucRnTargetRegistry::findRule(*table, "Text");
  assert(span && (span->flags & kTargetFlagSkipStandardVisuals) != 0);
  std::printf("[PASS] testCssViewNativePaintTarget\n");
}

void testTargetTableLooksUpByView() {
  using nucss::rnlite::TargetRule;
  using nucss::rnlite::TargetTable;
  TargetTable table;
  table.emplace(
      "NucCssView",
      TargetRule{
          .componentName = "NucCssView",
          .componentKind = NUC_RN_KIND_CSS_VIEW,
          .mappings = {},
      });
  table.emplace(
      "Paragraph",
      TargetRule{
          .componentName = "Paragraph",
          .componentKind = NUC_RN_KIND_TEXT,
          .mappings = {},
      });
  table.emplace(
      "AndroidHorizontalScrollContentView",
      TargetRule{
          .componentName = "AndroidHorizontalScrollContentView",
          .componentKind = NUC_RN_KIND_VIEW,
          .mappings = {},
      });
  // Component names arrive as `const char*` from other storage.
  const char names[] = "Paragraph\0NucCssView\0AndroidHorizontalScrollContentView\0RawText";
  const char* paragraph = names;
  const char* cssView = names + 10;
  const char* longName = names + 21;
  const char* rawText = names + 56;
  assert(table.find(std::string_view(paragraph))->second.componentKind == NUC_RN_KIND_TEXT);
  assert(table.find(std::string_view(cssView))->second.componentKind == NUC_RN_KIND_CSS_VIEW);
  assert(table.find(std::string_view(longName)) != table.end());
  assert(table.find(std::string_view(rawText)) == table.end());
  assert(table.find(std::string_view("NucCss")) == table.end());
  // A copy (as a registration snapshot makes) looks up the same way.
  const TargetTable copy = table;
  assert(copy.find(std::string_view(cssView))->second.componentKind == NUC_RN_KIND_CSS_VIEW);
  std::printf("[PASS] testTargetTableLooksUpByView\n");
}

void testFlatTagMapMatchesUnorderedMap() {
  using nucss::rnlite::FlatTagMap;
  FlatTagMap<std::unique_ptr<int>> moveOnly;
  assert(moveOnly.empty());
  assert(moveOnly.find(0) == moveOnly.end());
  moveOnly.reserve(64);
  for (int32_t t : {0, -1, -42, 1, 2, 1024, std::numeric_limits<int32_t>::min(),
                    std::numeric_limits<int32_t>::max()}) {
    auto [it, inserted] = moveOnly.insert_or_assign(t, std::make_unique<int>(t ^ 0x55));
    assert(inserted);
    assert(it->first == t && *it->second == (t ^ 0x55));
  }
  auto [owIt, owInserted] = moveOnly.insert_or_assign(0, std::make_unique<int>(999));
  assert(!owInserted && *owIt->second == 999);
  auto [teIt, teInserted] = moveOnly.try_emplace(0, std::make_unique<int>(1234));
  assert(!teInserted && *teIt->second == 999);
  auto [teIt2, teInserted2] = moveOnly.try_emplace(77, std::make_unique<int>(770));
  assert(teInserted2 && *teIt2->second == 770);
  assert(moveOnly.size() == 9);
  assert(moveOnly.contains(0) && moveOnly.contains(-42) && !moveOnly.contains(555));

  FlatTagMap<std::unique_ptr<int>> moved(std::move(moveOnly));
  assert(moveOnly.empty());
  assert(moveOnly.find(0) == moveOnly.end());
  assert(moved.size() == 9 && *moved.find(0)->second == 999);

  FlatTagMap<int> flat;
  std::unordered_map<int32_t, int> ref;
  std::mt19937 rng(0xC0FFEEu);
  std::uniform_int_distribution<int32_t> dist(-5000, 5000);
  for (int i = 0; i < 6000; ++i) {
    const int32_t tag = dist(rng);
    const int val = i * 3 + 7;
    flat.insert_or_assign(tag, val);
    ref.insert_or_assign(tag, val);
  }
  assert(flat.size() == ref.size());
  size_t iterated = 0;
  for (const auto& [k, v] : flat) {
    auto rIt = ref.find(k);
    assert(rIt != ref.end() && rIt->second == v);
    ++iterated;
  }
  assert(iterated == ref.size());
  for (const auto& [k, v] : ref) {
    auto fIt = flat.find(k);
    assert(fIt != flat.end() && fIt->second == v);
  }
  flat.clear();
  assert(flat.empty() && flat.size() == 0);
  assert(flat.find(0) == flat.end());
  flat.insert_or_assign(42, 84);
  assert(flat.size() == 1 && flat.find(42)->second == 84);
  std::printf("[PASS] testFlatTagMapMatchesUnorderedMap\n");
}

void testLazyCssViewStatePredicateAndDefaults() {
  using nucss::rnlite::needsCssViewState;
  const auto& def = facebook::react::CssViewState::defaultPassthrough();
  assert(!def.initialized);
  assert(!def.needsView);
  assert(!def.isIslandRoot);
  assert(def.yogaPassthrough);
  assert(def.nativePaint);
  assert(!def.hasZIndex);
  assert(!def.hidden);
  assert(!def.isContents);
  assert(def.zIndex == 0);
  assert(def.layoutVersion == 0);

  // Pure YogaPassthrough + NativePaint without z-index/contents/paint/motion stays nullptr.
  assert(!needsCssViewState(
      /*hasExistingState=*/false,
      /*yogaPassthrough=*/true,
      /*nativePaint=*/true,
      /*isIslandRoot=*/false,
      /*isContents=*/false,
      /*hasZIndex=*/false,
      /*zIndex=*/0,
      /*paintRev=*/0,
      /*motionRev=*/0));

  // Any Taffy, CssPaint, CssMotion, contents, or z-index materializes ConcreteState.
  assert(needsCssViewState(false, false, true, false, false, false, 0, 0, 0));
  assert(needsCssViewState(false, false, true, true, false, false, 0, 0, 0));
  assert(needsCssViewState(false, true, false, false, false, false, 0, 0, 0));
  assert(needsCssViewState(false, true, true, true, false, false, 0, 0, 0));
  assert(needsCssViewState(false, true, true, false, true, false, 0, 0, 0));
  assert(needsCssViewState(false, true, true, false, false, true, 0, 0, 0));
  assert(needsCssViewState(false, true, true, false, false, false, 5, 0, 0));
  assert(needsCssViewState(false, true, true, false, false, false, 0, 1, 0));
  assert(needsCssViewState(false, true, true, false, false, false, 0, 0, 1));

  // Once state exists, returning to YogaPassthrough + NativePaint keeps state materialized so
  // incremented paintRev (empty bytes) reaches iOS/Android to clear CssPaint layers.
  assert(needsCssViewState(true, true, true, false, false, false, 0, 0, 0));
  assert(needsCssViewState(true, true, true, false, false, false, 0, 2, 0));

  // Transition from defaultPassthrough -> Taffy invalidates measurement.
  assert(nucss::rnlite::shouldInvalidateCssViewMeasurement(
      /*childrenChanged=*/false,
      /*yogaStyleChanged=*/false,
      /*stateChanged=*/true,
      /*srcLayoutVersion=*/def.layoutVersion,
      /*dstLayoutVersion=*/1,
      /*srcIsIslandRoot=*/def.isIslandRoot,
      /*dstIsIslandRoot=*/true,
      /*srcHidden=*/def.hidden,
      /*dstHidden=*/false,
      /*srcIsContents=*/def.isContents,
      /*dstIsContents=*/false,
      /*srcYogaPassthrough=*/def.yogaPassthrough,
      /*dstYogaPassthrough=*/false));
  std::printf("[PASS] testLazyCssViewStatePredicateAndDefaults\n");
}

void testYogaBlockContainerOverridesAndChildSuppression() {
  using nucss::rnlite::applyYogaBlockChildSuppression;
  using nucss::rnlite::applyYogaBlockContainerOverrides;
  using nucss::rnlite::kYogaBlockChildFlexItemMask;
  using nucss::rnlite::kYogaBlockContainerMask;

  // 1. Container overrides: CSS/inline flex-direction: row + gap are forced to block column defaults.
  NucRnStylePatch p{};
  p.flex_direction = NUC_RN_FLEX_DIR_ROW;
  p.flex_wrap = NUC_RN_FLEX_WRAP_WRAP;
  p.justify_content = NUC_RN_JUSTIFY_CENTER;
  p.align_items = NUC_RN_ALIGN_ITEMS_CENTER;
  p.align_content = NUC_RN_ALIGN_CONTENT_STRETCH;
  p.row_gap = NucRnDim{12.0f, NUC_RN_DIM_PT, {0, 0, 0}};
  p.column_gap = NucRnDim{8.0f, NUC_RN_DIM_PT, {0, 0, 0}};
  p.present_layout_mask = NUC_RN_LAYOUT_FLEX_DIRECTION | NUC_RN_LAYOUT_ROW_GAP;
  p.style_hash = 0x12345678ULL;
  uint64_t effPresent = p.present_layout_mask;
  uint64_t effChanged = p.present_layout_mask;
  uint64_t effReset = 0;
  uint64_t restoredToInline = NUC_RN_LAYOUT_FLEX_DIRECTION;
  const uint64_t inlineMask = NUC_RN_LAYOUT_FLEX_DIRECTION | NUC_RN_LAYOUT_COLUMN_GAP;
  applyYogaBlockContainerOverrides(
      p, effPresent, effChanged, effReset, restoredToInline, /*prevApplied=*/0, inlineMask,
      /*modeChanged=*/true);
  assert(p.flex_direction == NUC_RN_FLEX_DIR_COLUMN);
  assert(p.flex_wrap == NUC_RN_FLEX_WRAP_NOWRAP);
  assert(p.justify_content == NUC_RN_JUSTIFY_FLEX_START);
  assert(p.align_items == NUC_RN_ALIGN_ITEMS_STRETCH);
  assert(p.align_content == NUC_RN_ALIGN_CONTENT_FLEX_START);
  assert(p.row_gap.unit == NUC_RN_DIM_PT && p.row_gap.value == 0.0f);
  assert(p.column_gap.unit == NUC_RN_DIM_PT && p.column_gap.value == 0.0f);
  assert((effPresent & kYogaBlockContainerMask) == kYogaBlockContainerMask);
  assert((effChanged & kYogaBlockContainerMask) == kYogaBlockContainerMask);
  assert((restoredToInline & kYogaBlockContainerMask) == 0);
  assert(p.style_hash != 0x12345678ULL);

  // 2. Direct child suppression for unstyled `<ScrollView style={{ flexGrow: 1, flexShrink: 1 }}>`:
  NucRnStylePatch svPatch{};
  uint64_t svPresent = 0;
  uint64_t svChanged = 0;
  uint64_t svReset = 0;
  uint64_t svRestored = 0;
  assert(applyYogaBlockChildSuppression(
      /*parentIsYogaBlock=*/true,
      /*hasBaselineFlexItem=*/true,
      svPatch,
      svPresent,
      svChanged,
      svReset,
      svRestored,
      /*prevApplied=*/0,
      /*effInlineLayoutMask=*/0));
  assert(svPatch.flex_grow == 0.0f);
  assert(svPatch.flex_shrink == 0.0f);
  assert(svPatch.flex_basis.unit == NUC_RN_DIM_AUTO);
  assert(svPatch.align_self == NUC_RN_ALIGN_SELF_AUTO);
  assert((svPresent & kYogaBlockChildFlexItemMask) == kYogaBlockChildFlexItemMask);
  assert((svChanged & kYogaBlockChildFlexItemMask) == kYogaBlockChildFlexItemMask);
  assert(svReset == 0 && svRestored == 0);

  // 3. Dynamic `block -> flex` transition restores `<ScrollView>` baselineProps via restoredToInline.
  NucRnStylePatch svRestorePatch{};
  svPresent = 0;
  svChanged = 0;
  svReset = 0;
  svRestored = 0;
  assert(!applyYogaBlockChildSuppression(
      /*parentIsYogaBlock=*/false,
      /*hasBaselineFlexItem=*/true,
      svRestorePatch,
      svPresent,
      svChanged,
      svReset,
      svRestored,
      /*prevApplied=*/kYogaBlockChildFlexItemMask,
      /*effInlineLayoutMask=*/0));
  assert((svRestored & kYogaBlockChildFlexItemMask) == kYogaBlockChildFlexItemMask);
  assert((svReset & kYogaBlockChildFlexItemMask) == 0);

  // 4. Child with default flex-item props under `YogaBlock` is a no-op (zero extra props cloned).
  NucRnStylePatch plainPatch{};
  uint64_t plPresent = 0, plChanged = 0, plReset = 0, plRestored = 0;
  assert(!applyYogaBlockChildSuppression(
      /*parentIsYogaBlock=*/true,
      /*hasBaselineFlexItem=*/false,
      plainPatch,
      plPresent,
      plChanged,
      plReset,
      plRestored,
      /*prevApplied=*/0,
      /*effInlineLayoutMask=*/0));
  assert(plPresent == 0 && plChanged == 0);

  // 5. Child with CSS `flex-1` + `self-center` under `YogaBlock` is suppressed, then resets cleanly
  // when parent transitions `block -> flex` and CSS drops flex props (no inline baseline).
  NucRnStylePatch cssChild{};
  cssChild.flex_grow = 1.0f;
  cssChild.flex_shrink = 1.0f;
  cssChild.flex_basis = NucRnDim{0.0f, NUC_RN_DIM_PERCENT, {0, 0, 0}};
  cssChild.align_self = NUC_RN_ALIGN_SELF_CENTER;
  cssChild.present_layout_mask = kYogaBlockChildFlexItemMask;
  uint64_t ccPresent = kYogaBlockChildFlexItemMask;
  uint64_t ccChanged = kYogaBlockChildFlexItemMask;
  uint64_t ccReset = 0, ccRestored = 0;
  assert(applyYogaBlockChildSuppression(
      true, false, cssChild, ccPresent, ccChanged, ccReset, ccRestored, 0, 0));
  assert(cssChild.flex_grow == 0.0f && cssChild.flex_shrink == 0.0f &&
         cssChild.flex_basis.unit == NUC_RN_DIM_AUTO &&
         cssChild.align_self == NUC_RN_ALIGN_SELF_AUTO);

  ccPresent = 0;
  ccChanged = 0;
  ccReset = 0;
  ccRestored = 0;
  assert(!applyYogaBlockChildSuppression(
      false, false, cssChild, ccPresent, ccChanged, ccReset, ccRestored,
      kYogaBlockChildFlexItemMask, 0));
  assert((ccReset & kYogaBlockChildFlexItemMask) == kYogaBlockChildFlexItemMask);
  assert(ccRestored == 0);
  std::printf("[PASS] testYogaBlockContainerOverridesAndChildSuppression\n");
}

void testReconcileYogaFlexShorthandPreservesGrowAndShrink() {
  using nucss::rnlite::kYogaBlockChildFlexItemMask;
  using nucss::rnlite::reconcileYogaFlexShorthand;
  // 1. Inline `flex: 1` + CSS `flex-basis: 50px !important` (definite basis):
  // `style_.flex()` must NOT be cleared (so Yoga keeps `resolveFlexGrow() == 1`).
  {
    const auto r = reconcileYogaFlexShorthand(
        NUC_RN_LAYOUT_FLEX_BASIS, NUC_RN_DIM_PT, /*baseFlexDefined=*/true, 1.0f,
        /*baseFlexGrowDefined=*/false);
    assert(!r.clearFlex);
    assert(r.restoreFlex);
    assert(!r.materializeFlexGrow);
    assert(r.restoreFlexGrow);
  }

  // 2. Inline `flex: 1` + CSS `flex-basis: auto !important` (auto basis, no CSS flex-grow):
  // Must clear `style_.flex()` AND materialize `flexGrow = 1.0f` so Yoga does not turn
  // `flexBasis: auto` into `points(0)` while preserving `resolveFlexGrow() == 1.0f`.
  {
    const auto r = reconcileYogaFlexShorthand(
        NUC_RN_LAYOUT_FLEX_BASIS, NUC_RN_DIM_AUTO, /*baseFlexDefined=*/true, 1.0f,
        /*baseFlexGrowDefined=*/false);
    assert(r.clearFlex);
    assert(!r.restoreFlex);
    assert(r.materializeFlexGrow);
    assert(r.materializedFlexGrow == 1.0f);
    assert(!r.restoreFlexGrow);
  }

  // 3. Inline `flex: 1` + YogaBlock suppression (CSS owns both `flex-basis: auto` and `flex-grow: 0`):
  // Must clear `style_.flex()` WITHOUT overwriting CSS's `flexGrow = 0`.
  {
    const auto r = reconcileYogaFlexShorthand(
        kYogaBlockChildFlexItemMask, NUC_RN_DIM_AUTO, /*baseFlexDefined=*/true, 1.0f,
        /*baseFlexGrowDefined=*/false);
    assert(r.clearFlex);
    assert(!r.materializeFlexGrow);
    assert(!r.restoreFlex);
    assert(!r.restoreFlexGrow);
  }

  // 4. Inline `flex: 1, flexGrow: 3` + CSS `flex-basis: auto !important`:
  // Explicit baseline `flexGrow` is preserved (not overwritten by `flex`).
  {
    const auto r = reconcileYogaFlexShorthand(
        NUC_RN_LAYOUT_FLEX_BASIS, NUC_RN_DIM_AUTO, /*baseFlexDefined=*/true, 1.0f,
        /*baseFlexGrowDefined=*/true);
    assert(r.clearFlex);
    assert(!r.materializeFlexGrow);
  }

  // 5. Inline `flex: -2` + CSS `flex-basis: auto !important`:
  // Negative `flex` does not affect `Node::processFlexBasis()`, so leave `flex` intact so
  // `resolveFlexShrink() == 2.0f` stays untouched.
  {
    const auto r = reconcileYogaFlexShorthand(
        NUC_RN_LAYOUT_FLEX_BASIS, NUC_RN_DIM_AUTO, /*baseFlexDefined=*/true, -2.0f,
        /*baseFlexGrowDefined=*/false);
    assert(!r.clearFlex && !r.restoreFlex && !r.materializeFlexGrow && !r.restoreFlexGrow);
  }

  // 6. Reset (`effPresentLayout == 0`) after earlier `flex-basis: auto !important` over `flex: 1`:
  // Restores both `flex` and baseline `flexGrow` (`undefined`).
  {
    const auto r = reconcileYogaFlexShorthand(
        0, NUC_RN_DIM_UNDEFINED, /*baseFlexDefined=*/true, 1.0f,
        /*baseFlexGrowDefined=*/false);
    assert(!r.clearFlex);
    assert(r.restoreFlex);
    assert(r.restoreFlexGrow);
  }
  std::printf("[PASS] testReconcileYogaFlexShorthandPreservesGrowAndShrink\n");
}

void testReconcileCssViewStateProgressesNullNodeFromMostRecent() {
  using nucss::rnlite::CssViewStateReconcileAction;
  using nucss::rnlite::needsCssViewState;
  using nucss::rnlite::reconcileCssViewStateAction;

  // 1. Steady-state pure `YogaPassthrough + NativePaint` (both node state and family
  // mostRecentState are null): stays null (`KeepCurrent`), zero allocation.
  {
    const bool want = needsCssViewState(
        /*hasExistingState=*/false, /*yogaPassthrough=*/true, /*nativePaint=*/true,
        /*isIslandRoot=*/false, /*isContents=*/false, /*hasZIndex=*/false, 0, 0, 0);
    assert(!want);
    assert(reconcileCssViewStateAction(false, false, want, false) ==
           CssViewStateReconcileAction::KeepCurrent);
  }

  // 2. M3 scenario: `:active` materialized S1 (`familyHasMostRecentState == true`, `paintRev=1`),
  // then a sibling React commit reuses the pre-materialization node (`nodeHasState == false`).
  // Even though S1 already has up-to-date `paintRev` and meta (`stateNeedsUpdate == false`),
  // reconciliation MUST re-attach `mostRecentState` (`ReuseMostRecent`) so Fabric never mounts
  // `S1 -> nullptr`.
  {
    const bool want = needsCssViewState(
        /*hasExistingState=*/true, /*yogaPassthrough=*/true, /*nativePaint=*/false,
        /*isIslandRoot=*/false, /*isContents=*/false, /*hasZIndex=*/false, 0, 1, 0);
    assert(want);
    assert(reconcileCssViewStateAction(
               /*nodeHasState=*/false, /*familyHasMostRecentState=*/true, want,
               /*stateNeedsUpdate=*/false) == CssViewStateReconcileAction::ReuseMostRecent);
  }

  // 3. Same stale null node, but `paintRev` or meta also changed since `mostRecentState`:
  // must build an updated state chained from `mostRecentState` (`UpdateState`).
  {
    assert(reconcileCssViewStateAction(
               /*nodeHasState=*/false, /*familyHasMostRecentState=*/true, /*wantState=*/true,
               /*stateNeedsUpdate=*/true) == CssViewStateReconcileAction::UpdateState);
  }

  // 4. Node already carries its own state (`nodeHasState == true`) and nothing changed:
  // no clone needed (`KeepCurrent`).
  {
    assert(reconcileCssViewStateAction(
               /*nodeHasState=*/true, /*familyHasMostRecentState=*/true, /*wantState=*/true,
               /*stateNeedsUpdate=*/false) == CssViewStateReconcileAction::KeepCurrent);
  }
  std::printf("[PASS] testReconcileCssViewStateProgressesNullNodeFromMostRecent\n");
}

void testBaselineRefreshMasksForUnstyledYogaBlockChildren() {
  using nucss::rnlite::applyYogaBlockChildSuppression;
  using nucss::rnlite::computeBaselineRefreshLayoutMasks;
  using nucss::rnlite::kYogaBlockChildFlexItemMask;

  // Model of a non-exact ViewProps subclass (`ScrollViewProps`) with `scrollEnabled` + flex-item
  // Yoga fields going through the full M4 + L1 lifecycle under `YogaBlock`.
  struct MockFlexProps {
    bool scrollEnabled{true};
    std::optional<float> flex{};
    std::optional<float> flexGrow{};
    std::optional<float> flexShrink{};
    uint8_t flexBasisUnit{NUC_RN_DIM_AUTO};
    uint8_t alignSelf{NUC_RN_ALIGN_SELF_AUTO};
  };

  auto refreshMock = [](const MockFlexProps& prevBase,
                        const MockFlexProps& lastApplied,
                        const MockFlexProps& incoming,
                        uint64_t prevAppliedLayout,
                        uint64_t newInlineLayoutMask,
                        bool hasTrackedInlineMasks) -> MockFlexProps {
    const auto masks = computeBaselineRefreshLayoutMasks(
        prevAppliedLayout, newInlineLayoutMask, hasTrackedInlineMasks, /*hasLastApplied=*/true);
    uint64_t preserve = masks.unconditionalPreserve;
    if ((masks.compareOverlap & NUC_RN_LAYOUT_FLEX_GROW) != 0 &&
        incoming.flexGrow == lastApplied.flexGrow) {
      preserve |= NUC_RN_LAYOUT_FLEX_GROW;
    }
    if ((masks.compareOverlap & NUC_RN_LAYOUT_FLEX_SHRINK) != 0 &&
        incoming.flexShrink == lastApplied.flexShrink) {
      preserve |= NUC_RN_LAYOUT_FLEX_SHRINK;
    }
    if ((masks.compareOverlap & NUC_RN_LAYOUT_FLEX_BASIS) != 0 &&
        incoming.flexBasisUnit == lastApplied.flexBasisUnit &&
        incoming.flex == lastApplied.flex) {
      preserve |= NUC_RN_LAYOUT_FLEX_BASIS;
    }
    if ((masks.compareOverlap & NUC_RN_LAYOUT_ALIGN_SELF) != 0 &&
        incoming.alignSelf == lastApplied.alignSelf) {
      preserve |= NUC_RN_LAYOUT_ALIGN_SELF;
    }
    MockFlexProps nextBase = incoming; // keeps subclass field `scrollEnabled`
    if ((preserve & NUC_RN_LAYOUT_FLEX_GROW) != 0) nextBase.flexGrow = prevBase.flexGrow;
    if ((preserve & NUC_RN_LAYOUT_FLEX_SHRINK) != 0) nextBase.flexShrink = prevBase.flexShrink;
    if ((preserve & NUC_RN_LAYOUT_FLEX_BASIS) != 0) {
      nextBase.flexBasisUnit = prevBase.flexBasisUnit;
      nextBase.flex = prevBase.flex;
    }
    if ((preserve & NUC_RN_LAYOUT_ALIGN_SELF) != 0) nextBase.alignSelf = prevBase.alignSelf;
    return nextBase;
  };

  // 1. M4: Unstyled `<ScrollView>` (`flexGrow=1, flexShrink=1, scrollEnabled=true`) under YogaBlock.
  //    Commit 1 suppresses to `0/0/auto`; Commit 2 toggles `scrollEnabled=false` (inheriting
  //    suppressed `0/0/auto` from `lastApplied`); Commit 3 switches parent `block -> flex`.
  //    Baseline MUST retain `flexGrow=1, flexShrink=1` AND accept `scrollEnabled=false`.
  {
    MockFlexProps baseline{.scrollEnabled = true, .flexGrow = 1.0f, .flexShrink = 1.0f};
    MockFlexProps lastApplied = baseline;
    lastApplied.flexGrow = 0.0f;
    lastApplied.flexShrink = 0.0f;
    lastApplied.flexBasisUnit = NUC_RN_DIM_AUTO;
    lastApplied.alignSelf = NUC_RN_ALIGN_SELF_AUTO;

    // React toggles `scrollEnabled=false` on top of `lastApplied`:
    MockFlexProps incoming = lastApplied;
    incoming.scrollEnabled = false;

    const MockFlexProps nextBase = refreshMock(
        baseline, lastApplied, incoming, kYogaBlockChildFlexItemMask, /*newInline=*/0,
        /*hasTrackedInlineMasks=*/false);
    assert(!nextBase.scrollEnabled);
    assert(nextBase.flexGrow.has_value() && *nextBase.flexGrow == 1.0f);
    assert(nextBase.flexShrink.has_value() && *nextBase.flexShrink == 1.0f);

    // Parent transitions `block -> flex`: suppression sees baseline still has flex-item props and
    // marks them `restoredToInlineLayout` so `cloneFromBaseline` restores `flexGrow=1, flexShrink=1`.
    NucRnStylePatch restorePatch{};
    uint64_t effP = 0, effC = 0, effR = 0, restored = 0;
    const bool hasBaseFlex = nextBase.flexGrow.has_value() || nextBase.flexShrink.has_value();
    assert(!applyYogaBlockChildSuppression(
        /*parentIsYogaBlock=*/false, hasBaseFlex, restorePatch, effP, effC, effR, restored,
        kYogaBlockChildFlexItemMask, /*effInlineLayoutMask=*/0));
    assert((restored & kYogaBlockChildFlexItemMask) == kYogaBlockChildFlexItemMask);
  }

  // 2. L1: Unstyled child (`hasTrackedInlineMasks=false`) with `style={{ flex: 1 }}` under
  //    `YogaBlock`; React updates `style={{ flex: 2 }}` while parent is still `YogaBlock`.
  //    `refreshBaselineProps` MUST accept the new `flex: 2` (NOT overwrite with stale `flex: 1`)
  //    while keeping `flexGrow/flexShrink` restored to `std::nullopt` (not poisoned `0`).
  {
    MockFlexProps baseline{.flex = 1.0f};
    MockFlexProps lastApplied{};
    lastApplied.flex = std::nullopt;
    lastApplied.flexGrow = 0.0f;
    lastApplied.flexShrink = 0.0f;
    lastApplied.flexBasisUnit = NUC_RN_DIM_AUTO;
    lastApplied.alignSelf = NUC_RN_ALIGN_SELF_AUTO;

    MockFlexProps incoming = lastApplied;
    incoming.flex = 2.0f; // React updated inline `flex: 1 -> 2`

    const MockFlexProps nextBase = refreshMock(
        baseline, lastApplied, incoming, kYogaBlockChildFlexItemMask, /*newInline=*/0,
        /*hasTrackedInlineMasks=*/false);
    assert(nextBase.flex.has_value() && *nextBase.flex == 2.0f);
    assert(!nextBase.flexGrow.has_value());
    assert(!nextBase.flexShrink.has_value());
  }

  // 3. Styled node (`hasTrackedInlineMasks=true`) retains exact existing behavior: non-inline
  //    CSS-applied bits stay in `unconditionalPreserve`, inline-overridden bits in `compareOverlap`.
  {
    const auto m = computeBaselineRefreshLayoutMasks(
        NUC_RN_LAYOUT_PADDING_TOP | NUC_RN_LAYOUT_FLEX_GROW,
        NUC_RN_LAYOUT_FLEX_GROW,
        /*hasTrackedInlineMasks=*/true,
        /*hasLastApplied=*/true);
    assert(m.unconditionalPreserve == NUC_RN_LAYOUT_PADDING_TOP);
    assert(m.compareOverlap == NUC_RN_LAYOUT_FLEX_GROW);
  }

  std::printf("[PASS] testBaselineRefreshMasksForUnstyledYogaBlockChildren\n");
}

void testStockViewFactory() {
  using namespace nucss::rnlite;
  struct Base {
    virtual ~Base() = default;
    bool getSealed() const { return false; }
    void ensureUnsealed() const { ++checks; }
    mutable int checks{0};
  };
  struct View : Base {};
  struct Leaf final : View {};
  struct Foreign final : View {};
  using Ptr = std::shared_ptr<const Base>;
  const Ptr source = std::make_shared<Leaf>();
  const Ptr reference = std::make_shared<const Leaf>();
  const Ptr sliced = std::make_shared<View>();
  const Ptr sibling = std::make_shared<Foreign>();
  int calls = 0;
  auto copy = [&](const Ptr& input, Ptr output) {
    return freshViewProps<View>(input, reference, [&](const Ptr& from) {
      assert(from == input && samePropsOwner(from, input));
      ++calls;
      return std::move(output);
    });
  };
  for (const auto& invalid : {Ptr{}, sliced, sibling}) {
    assert(!copy(invalid, std::make_shared<Leaf>()));
  }
  assert(calls == 0);
  auto fresh = copy(source, std::make_shared<Leaf>());
  assert(fresh && fresh->checks == 1 && fresh.use_count() == 1);
  assert(!copy(source, std::make_shared<View>()));
  assert(!copy(source, std::make_shared<Foreign>()));
  assert(!copy(source, {}));
  assert(!copy(source, source));
  assert(!copy(source, reference));
  assert(!copy(source, fresh));
  assert(!copy(source, Ptr(source.get(), [](const Base*) {})));
  assert(source->checks == 0 && reference->checks == 0 && fresh->checks == 1);

  // On alias releases the same helper accepts View as the descriptor's reference.
  assert(matchesViewReference<View>(sliced, sliced));
  assert(!matchesViewReference<View>(source, sliced));
  assert(!matchesViewReference<View>(sliced, reference));
  assert(needsParsedViewPatch(true, true, true));
  assert(!needsParsedViewPatch(false, true, true));
  assert(!needsParsedViewPatch(true, false, true));
  assert(!needsParsedViewPatch(true, true, false));
}

} // namespace

int main() {
  testModalViewportConstraints();
  std::printf("[PASS] testModalViewportConstraints\n");
  testAndroidInputPadding();
  std::printf("[PASS] testAndroidInputPadding\n");
  testAndroidBorderDelivery();
  std::printf("[PASS] testAndroidBorderDelivery\n");
  testAndroidBorderStyleReset();
  std::printf("[PASS] testAndroidBorderStyleReset\n");
  testFabricBlendModes();
  std::printf("[PASS] testFabricBlendModes\n");
  testStockViewFactory();
  testPixelSnappingZeroGaps();
  testPixelSnappingBitExactSizeAndChildRelUnder3xTranslation();
  testPixelSnappingFractionalScalesNegativeAndZeroGap();
  testContentBoxBorderBoxAllCombinationsAndFlexBasisMinor();
  testYogaFlexShorthandSemantics();
  testMeasureCacheCrossCommitAndAbaSafety();
  testB1MeasurementInvalidation();
  testB2ReentrancyAndMaj1TrackerConvergenceResetAndUnmount();
  testNestedAutoSizedForeignContainerZeroCollapseConvergence();
  testReentrantLayoutUsesReactInputs();
  testConcurrentLayoutCommitOwnership();
  testLayoutFollowUpOnlyForWinner();
  testInlineFlexShorthandWithHintAndSubtreeResetReapply();
  testForeignContentsFrame();
  testForeignLeafUpdateDecision();
  testPendingLayoutDirtyQueueConcurrentGenerationSafety();
  testHybridFastPathInvariants();
  testMotionStatsOptInAndRunSummary();
  testPhaseMetricsOptInThreadLocalAndRingAttach();
  testPendingMetaMatchConsumeAndSweep();
  testPendingMetaSharedDefaultPropsNeverCollide();
  testPendingMetaSweepIsAmortized();
  testPureMetaInternLooksUpByView();
  testFingerprintMemoComputesOncePerLeaf();
  testInlineLayoutExtractionSkipNeedsPristineNewNode();
  testEngineUndoRollbackRestoresEngineExactly();
  testFlatTagSetMatchesUnorderedSet();
  testWritableStylePatchCopiesScalarsOnly();
  testTargetTableLooksUpByView();
  testAndroidGapBaseline();
  std::printf("[PASS] testAndroidGapBaseline\n");
  testAndroidBorderShorthandBaseline();
  std::printf("[PASS] testAndroidBorderShorthandBaseline\n");
  testAndroidReactDeltas();
  mount_test::testInputPaddingUpdates();
  std::printf("[PASS] testInputPaddingUpdates\n");
  mount_test::testProjection();
  mount_test::testMotionOnlyPropsAncestry();
  mount_test::testCoalescedVisualResets();
  mount_test::testOrderingAndOwners();
  mount_test::testScrollOwner();
  mount_test::testConcreteCarriers();
  mount_test::testPlainHostCost();
  prealloc_test::testDelayedMountPublication();
  mount_test::testLifetime();
  testPreallocUnclonedReactProps();
  testPreallocBeforeMountNotification();
  testCssViewNativePaintTarget();
  testAndroidSvgColorReset();
  testFlatTagMapMatchesUnorderedMap();
  testLazyCssViewStatePredicateAndDefaults();
  testYogaBlockContainerOverridesAndChildSuppression();
  testReconcileYogaFlexShorthandPreservesGrowAndShrink();
  testReconcileCssViewStateProgressesNullNodeFromMostRecent();
  testBaselineRefreshMasksForUnstyledYogaBlockChildren();
  std::printf("ALL CssViewUnitTest PASSED\n");
  return 0;
}
