#pragma once

// Pure C++20 production logic shared by `NucRnCommitHook.cpp`, `NucRnRegistry.h`,
// `CssViewShadowNode.cpp`, and `packages/rn/cpp/test/CssViewUnitTest.cpp`.
// Zero React Native / Fabric header dependencies so standalone host unit tests exercise the exact
// production implementations without duplicating code.

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <initializer_list>
#include <memory>
#include <optional>
#include <typeinfo>
#include <string>
#include <string_view>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

#include "nucss_rn.h"

namespace nucss::rnlite {

// Android BorderDrawable only updates its cached PathEffect for a non-null style.
// A raw prop delta can omit the inline style, so use the typed React baseline.
template <typename Style>
constexpr const char* androidBorderStyleReset(std::optional<Style> baseline) {
  switch (baseline.value_or(Style::Solid)) {
    case Style::Dotted: return "dotted";
    case Style::Dashed: return "dashed";
    default: return "solid";
  }
}

inline constexpr uint64_t kGapAxesMask = NUC_RN_LAYOUT_ROW_GAP | NUC_RN_LAYOUT_COLUMN_GAP;

inline constexpr uint64_t kBorderWidthSidesMask =
    NUC_RN_LAYOUT_BORDER_TOP_WIDTH | NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH |
    NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH | NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;

inline constexpr uint64_t kBorderColorSidesMask =
    NUC_RN_VISUAL_BORDER_TOP_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR |
    NUC_RN_VISUAL_BORDER_BOTTOM_COLOR | NUC_RN_VISUAL_BORDER_LEFT_COLOR;

// Android's BorderInsets and BorderColors optionally interpret left/right as
// start/end on an RTL View. Rust has already resolved CSS to physical sides.
// With an RTL surface RN also converts Yoga's physical widths to start/end.
// On an LTR surface only the ViewManager needs the mirrored pair.
// Remember each pair independently so removing CSS restores the original RN
// setters, including the opposite key used for a one-sided RTL border.
struct AndroidBorderRoute {
  static constexpr uint8_t widths = 1;
  static constexpr uint8_t colors = 2;
  uint8_t mirrored{0};
  uint8_t restore{0};
  bool rtlRoot{false};

  // An inline direction of "inherit" masks the cascade's direction delta.
  // Re-emit only active CSS sides whose delivery changes so both the fast
  // writer and the dynamic parser see a non-empty update. A removed side
  // already has its own reset and must never be written as a CSS value.
  void includeRouteChanges(uint8_t previous, uint64_t layout, uint64_t visual,
                           uint64_t& changedLayout, uint64_t& changedVisual) const {
    const auto changed = previous ^ mirrored;
    if (changed & widths) {
      changedLayout |= layout & (NUC_RN_LAYOUT_BORDER_LEFT_WIDTH | NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH);
    }
    if (changed & colors) {
      changedVisual |= visual & (NUC_RN_VISUAL_BORDER_LEFT_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR);
    }
  }

  // On RN 0.86 a null side reaches BorderInsets as NaN, which shadows
  // the ALL fallback. Materialize the effective width for paint only.
  template <class Length>
  static Length paintWidth(Length side, Length all) {
    return side.isPoints() ? side : all;
  }

  template <class Raw>
  static bool refreshWidthSetters(bool projected, const Raw& delta) {
    return projected && delta.isObject() &&
        (delta.count("borderWidth") || delta.count("borderLeftWidth") ||
         delta.count("borderRightWidth"));
  }

  // An unrelated update can start from an already projected clone. Rebuild
  // both edges from CSS and React's original inputs instead of swapping it.
  template <class Style, class Edge>
  void writeYogaWidths(Style& dst, const Style& base, Edge left, Edge right,
                       const NucRnStylePatch& patch, uint64_t layout) const {
    if (!rtlRoot || !((mirrored | restore) & widths)) return;
    const bool flip = mirrored & widths;
    dst.setBorder(flip ? right : left, layout & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH
        ? Style::Length::points(patch.border_left_width) : base.border(left));
    dst.setBorder(flip ? left : right, layout & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH
        ? Style::Length::points(patch.border_right_width) : base.border(right));
  }

  template <class Raw, class Baseline>
  void write(Raw& raw, const NucRnStylePatch& patch, uint64_t layout, uint64_t visual,
             Baseline baseline) const {
    auto pair = [&](uint8_t channel, const char* left, const char* right,
                    bool hasLeft, bool hasRight, auto leftValue, auto rightValue) {
      if (!((mirrored | restore) & channel)) return;
      const bool flip = mirrored & channel;
      const char* leftKey = flip ? right : left;
      const char* rightKey = flip ? left : right;
      if (hasLeft) raw[leftKey] = leftValue;
      else baseline(leftKey, left);
      if (hasRight) raw[rightKey] = rightValue;
      else baseline(rightKey, right);
    };
    pair(widths, "borderLeftWidth", "borderRightWidth",
         layout & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH, layout & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH,
         static_cast<double>(patch.border_left_width), static_cast<double>(patch.border_right_width));
    pair(colors, "borderLeftColor", "borderRightColor",
         visual & NUC_RN_VISUAL_BORDER_LEFT_COLOR, visual & NUC_RN_VISUAL_BORDER_RIGHT_COLOR,
         static_cast<int64_t>(static_cast<int32_t>(patch.border_left_color)),
         static_cast<int64_t>(static_cast<int32_t>(patch.border_right_color)));
  }
};

inline constexpr AndroidBorderRoute androidBorderRoute(
    bool swap, bool rtlRoot, bool rtl, uint8_t previous, uint64_t layout, uint64_t visual) {
  uint8_t mirrored = 0;
  if (swap && rtl) {
    if (layout & (NUC_RN_LAYOUT_BORDER_LEFT_WIDTH | NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH))
      mirrored |= AndroidBorderRoute::widths;
    if (visual & (NUC_RN_VISUAL_BORDER_LEFT_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR))
      mirrored |= AndroidBorderRoute::colors;
  }
  return {mirrored, static_cast<uint8_t>(previous & ~mirrored), rtlRoot};
}

// Layout values also consumed by Android ViewManager setters. Keep the
// preallocated View's first delta in sync with writeViewLayoutRawProps.
inline constexpr uint64_t kAndroidRawLayoutMask =
    kBorderWidthSidesMask | NUC_RN_LAYOUT_OVERFLOW | NUC_RN_LAYOUT_Z_INDEX;

inline constexpr uint64_t androidPreallocLayout(uint64_t applied, bool mountPair) {
  // The residual JNI route keeps its existing set of layout keys.
  return applied & (mountPair ? kAndroidRawLayoutMask : kBorderWidthSidesMask);
}

// Compare RTTI from two objects made by the same RN descriptor. An app-local
// instantiation of the concrete leaf can have different RTTI across DSOs.
template <typename View, typename Base>
inline bool matchesViewReference(
    const std::shared_ptr<const Base>& props,
    const std::shared_ptr<const Base>& reference) {
  if (!props || !reference || props.use_count() == 0 || reference.use_count() == 0 ||
      !dynamic_cast<const View*>(props.get())) {
    return false;
  }
  const Base& value = *props;
  const Base& expected = *reference;
  return &typeid(value) == &typeid(expected);
}

template <typename Ptr, typename Other>
inline bool samePropsOwner(const Ptr& a, const Other& b) {
  return !a.owner_before(b) && !b.owner_before(a);
}

// Only the trusted stock descriptor's nonempty-base path allocates a mutable
// object. Exclusivity alone would not prove that a const object may be edited.
template <typename View, typename Base, typename Factory>
inline std::shared_ptr<const Base> freshViewProps(
    const std::shared_ptr<const Base>& source,
    const std::shared_ptr<const Base>& reference,
    Factory&& factory) {
  if (!matchesViewReference<View>(source, reference)) return {};
  auto result = factory(source);
  if (!matchesViewReference<View>(result, reference) || result.use_count() != 1 ||
      result.get() == source.get() || result.get() == reference.get() ||
      samePropsOwner(result, source) || samePropsOwner(result, reference)) {
    return {};
  }
#ifdef REACT_NATIVE_DEBUG
  if (result->getSealed()) return {};
#endif
  result->ensureUnsealed();
  return result;
}

inline bool needsParsedViewPatch(bool accumulatedMode, bool iteratorSetter, bool hasRawKeys) {
  return accumulatedMode && iteratorSetter && hasRawKeys;
}

// Compile-time ABI checks matching `crates/nucss-rn/src/patch.rs`.
static_assert(
    sizeof(NucRnInlineLayout) == 240 && alignof(NucRnInlineLayout) == 8,
    "NucRnInlineLayout C ABI layout drifted from crates/nucss-rn/src/patch.rs");
static_assert(
    sizeof(NucRnCssViewMeta) == 32 && alignof(NucRnCssViewMeta) == 8,
    "NucRnCssViewMeta C ABI layout drifted from crates/nucss-rn/src/patch.rs");

// Text style bits that can change text glyph metrics / line wrapping (and therefore invalidate
// enclosing Taffy island layout). Visual-only text bits (`COLOR`, `TEXT_DECORATION_*`,
// `TEXT_SHADOW`, `USER_SELECT`, `PLACEHOLDER_COLOR`) never affect text measurement.
inline constexpr uint64_t kGeometryAffectingTextMask =
    NUC_RN_TEXT_FONT_FAMILY |
    NUC_RN_TEXT_FONT_SIZE |
    NUC_RN_TEXT_FONT_WEIGHT |
    NUC_RN_TEXT_FONT_STYLE |
    NUC_RN_TEXT_LINE_HEIGHT |
    NUC_RN_TEXT_LETTER_SPACING |
    NUC_RN_TEXT_TEXT_ALIGN |
    NUC_RN_TEXT_TEXT_TRANSFORM |
    NUC_RN_TEXT_FONT_VARIANT |
    NUC_RN_TEXT_LINE_CLAMP |
    NUC_RN_TEXT_TEXT_OVERFLOW |
    NUC_RN_TEXT_TEXT_WRAP_MODE;

inline constexpr uint64_t kCssViewRootYogaLayoutMask =
    NUC_RN_LAYOUT_DISPLAY | NUC_RN_LAYOUT_POSITION | NUC_RN_LAYOUT_ALIGN_SELF |
    NUC_RN_LAYOUT_FLEX_GROW | NUC_RN_LAYOUT_FLEX_SHRINK | NUC_RN_LAYOUT_FLEX_BASIS |
    NUC_RN_LAYOUT_WIDTH | NUC_RN_LAYOUT_HEIGHT | NUC_RN_LAYOUT_MIN_WIDTH |
    NUC_RN_LAYOUT_MIN_HEIGHT | NUC_RN_LAYOUT_MAX_WIDTH | NUC_RN_LAYOUT_MAX_HEIGHT |
    NUC_RN_LAYOUT_ASPECT_RATIO | NUC_RN_LAYOUT_MARGIN_TOP | NUC_RN_LAYOUT_MARGIN_RIGHT |
    NUC_RN_LAYOUT_MARGIN_BOTTOM | NUC_RN_LAYOUT_MARGIN_LEFT | NUC_RN_LAYOUT_TOP |
    NUC_RN_LAYOUT_RIGHT | NUC_RN_LAYOUT_BOTTOM | NUC_RN_LAYOUT_LEFT | NUC_RN_LAYOUT_DIRECTION |
    NUC_RN_LAYOUT_Z_INDEX | NUC_RN_LAYOUT_BOX_SIZING;

inline constexpr uint64_t kCssViewPaddingOrBorderMask =
    NUC_RN_LAYOUT_PADDING_TOP | NUC_RN_LAYOUT_PADDING_RIGHT | NUC_RN_LAYOUT_PADDING_BOTTOM |
    NUC_RN_LAYOUT_PADDING_LEFT | NUC_RN_LAYOUT_BORDER_TOP_WIDTH | NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH |
    NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH | NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;

inline uint32_t cssViewFloatBits(float v) noexcept {
  uint32_t bits = 0;
  std::memcpy(&bits, &v, sizeof(bits));
  return bits;
}

inline float cssViewSanitizeNonNeg(float v) noexcept {
  return (std::isfinite(v) && v > 0.0f) ? v : 0.0f;
}

inline double cssViewRoundToPixelIndex(double v, double scale) noexcept {
  // Small positive bias breaks ties consistently at half-pixel boundaries so f32 accumulation
  // noise (e.g. `1434.49999` vs `1434.50001` at 3x) never flips a box height by +-1 physical pixel.
  constexpr double kHalfPixelBias = 1e-4;
  if (!(scale > 0.0) || !std::isfinite(scale)) {
    return std::round(v + kHalfPixelBias);
  }
  return std::round(v * scale + kHalfPixelBias);
}

inline float cssViewRoundToPixel(float v, float scale) noexcept {
  const double dScale = (scale > 0.0f && std::isfinite(scale)) ? static_cast<double>(scale) : 1.0;
  return static_cast<float>(cssViewRoundToPixelIndex(static_cast<double>(v), dScale) / dScale);
}

struct SnappedCssViewFrame {
  double absXD{0.0};
  double absYD{0.0};
  double snappedLeftPx{0.0};
  double snappedTopPx{0.0};
  float absX{0.0f};
  float absY{0.0f};
  float snappedLeft{0.0f};
  float snappedTop{0.0f};
  float snappedRight{0.0f};
  float snappedBottom{0.0f};
  float relX{0.0f};
  float relY{0.0f};
  float snappedW{0.0f};
  float snappedH{0.0f};
};

// Edge-based physical pixel snapping (`1 / pointScaleFactor`) computed in integer physical pixel
// coordinates using double precision before dividing by `scale`.
//
// Computing `(rightPx - leftPx) / scale` and `(leftPx - parentSnappedLeftPx) / scale` instead of
// subtracting pre-divided floats guarantees:
//   1. Zero 1-pixel gaps between adjacent fractional siblings (exact shared pixel edge).
//   2. Bit-for-bit invariant `snappedW`, `snappedH`, `relX`, and `relY` under any integer-pixel
//      translation on non-power-of-two scales like 3x (eliminating IEEE-754 `(b/3.0f) - (a/3.0f)`
//      ULP jitter that previously caused spurious view resizes and gradient redraws).
inline SnappedCssViewFrame snapCssViewFrameDouble(
    double parentAbsX,
    double parentAbsY,
    double parentSnappedLeftPx,
    double parentSnappedTopPx,
    float localX,
    float localY,
    float localW,
    float localH,
    float scale) noexcept {
  SnappedCssViewFrame out{};
  const double dScale = (scale > 0.0f && std::isfinite(scale)) ? static_cast<double>(scale) : 1.0;
  const double w = static_cast<double>(cssViewSanitizeNonNeg(localW));
  const double h = static_cast<double>(cssViewSanitizeNonNeg(localH));
  const double absX = parentAbsX + static_cast<double>(localX);
  const double absY = parentAbsY + static_cast<double>(localY);
  const double leftPx = cssViewRoundToPixelIndex(absX, dScale);
  const double topPx = cssViewRoundToPixelIndex(absY, dScale);
  const double rightPx = cssViewRoundToPixelIndex(absX + w, dScale);
  const double bottomPx = cssViewRoundToPixelIndex(absY + h, dScale);
  const double widthPx = std::max(0.0, rightPx - leftPx);
  const double heightPx = std::max(0.0, bottomPx - topPx);

  out.absXD = absX;
  out.absYD = absY;
  out.snappedLeftPx = leftPx;
  out.snappedTopPx = topPx;
  out.absX = static_cast<float>(absX);
  out.absY = static_cast<float>(absY);
  out.snappedLeft = static_cast<float>(leftPx / dScale);
  out.snappedTop = static_cast<float>(topPx / dScale);
  out.snappedRight = static_cast<float>(rightPx / dScale);
  out.snappedBottom = static_cast<float>(bottomPx / dScale);
  out.relX = static_cast<float>((leftPx - parentSnappedLeftPx) / dScale);
  out.relY = static_cast<float>((topPx - parentSnappedTopPx) / dScale);
  out.snappedW = static_cast<float>(widthPx / dScale);
  out.snappedH = static_cast<float>(heightPx / dScale);
  return out;
}

inline SnappedCssViewFrame snapCssViewFrame(
    float parentAbsX,
    float parentAbsY,
    float parentSnappedAbsX,
    float parentSnappedAbsY,
    float localX,
    float localY,
    float localW,
    float localH,
    float scale) noexcept {
  const double dScale = (scale > 0.0f && std::isfinite(scale)) ? static_cast<double>(scale) : 1.0;
  return snapCssViewFrameDouble(
      static_cast<double>(parentAbsX),
      static_cast<double>(parentAbsY),
      std::round(static_cast<double>(parentSnappedAbsX) * dScale),
      std::round(static_cast<double>(parentSnappedAbsY) * dScale),
      localX,
      localY,
      localW,
      localH,
      scale);
}

// B1: Measurement invalidation predicate evaluated inside `CssViewShadowNode`'s clone constructor
// where the true `sourceShadowNode` is available (RN 0.88.1's `completeClone` passes `*this` into
// `shouldNewRevisionDirtyMeasurement`).
inline bool shouldInvalidateCssViewMeasurement(
    bool hasNewChildren,
    bool yogaStyleChanged,
    bool hasNewState,
    uint64_t srcLayoutVersion,
    uint64_t dstLayoutVersion,
    bool srcIsIslandRoot,
    bool dstIsIslandRoot,
    bool srcHidden,
    bool dstHidden,
    bool srcIsContents,
    bool dstIsContents,
    bool srcYogaPassthrough = false,
    bool dstYogaPassthrough = false) noexcept {
  if (hasNewChildren || yogaStyleChanged) {
    return true;
  }
  if (hasNewState) {
    return (srcLayoutVersion != dstLayoutVersion) ||
        (srcIsIslandRoot != dstIsIslandRoot) ||
        (srcHidden != dstHidden) ||
        (srcIsContents != dstIsContents) ||
        (srcYogaPassthrough != dstYogaPassthrough);
  }
  return false;
}

// Maj-3 + m1: Full React Native / Yoga `flex` shorthand expansion without web defaults
// (matching Yoga `Node::resolveFlexShrink`: `flexShrink = -flex` only when `flex < 0`, else `0`):
// - `flex > 0`: `flexGrow = flex`, `flexShrink = 0` (if not explicit), `flexBasis = 0pt` (if not explicit)
// - `flex == 0`: `flexGrow = 0`, `flexShrink = 0` (if not explicit), `flexBasis = auto` (if not explicit)
// - `flex < 0`: `flexGrow = 0`, `flexShrink = -flex` (if not explicit), `flexBasis = auto` (if not explicit)
inline void applyYogaFlexShorthand(
    float flexVal,
    bool hasExplicitGrow,
    bool hasExplicitShrink,
    bool hasExplicitBasis,
    NucRnInlineLayout& out) noexcept {
  if (!std::isfinite(flexVal)) {
    return;
  }
  if (flexVal > 0.0f) {
    if (!hasExplicitGrow) {
      out.layout_mask |= NUC_RN_LAYOUT_FLEX_GROW;
      out.flex_grow = flexVal;
    }
    if (!hasExplicitShrink) {
      out.layout_mask |= NUC_RN_LAYOUT_FLEX_SHRINK;
      out.flex_shrink = 0.0f;
    }
    if (!hasExplicitBasis) {
      out.layout_mask |= NUC_RN_LAYOUT_FLEX_BASIS;
      out.flex_basis = NucRnDim{.value = 0.0f, .unit = NUC_RN_DIM_PT, ._pad = {0, 0, 0}};
    }
  } else if (flexVal == 0.0f) {
    if (!hasExplicitGrow) {
      out.layout_mask |= NUC_RN_LAYOUT_FLEX_GROW;
      out.flex_grow = 0.0f;
    }
    if (!hasExplicitShrink) {
      out.layout_mask |= NUC_RN_LAYOUT_FLEX_SHRINK;
      out.flex_shrink = 0.0f;
    }
    if (!hasExplicitBasis) {
      out.layout_mask |= NUC_RN_LAYOUT_FLEX_BASIS;
      out.flex_basis = NucRnDim{.value = 0.0f, .unit = NUC_RN_DIM_AUTO, ._pad = {0, 0, 0}};
    }
  } else {
    if (!hasExplicitGrow) {
      out.layout_mask |= NUC_RN_LAYOUT_FLEX_GROW;
      out.flex_grow = 0.0f;
    }
    if (!hasExplicitShrink) {
      out.layout_mask |= NUC_RN_LAYOUT_FLEX_SHRINK;
      out.flex_shrink = -flexVal;
    }
    if (!hasExplicitBasis) {
      out.layout_mask |= NUC_RN_LAYOUT_FLEX_BASIS;
      out.flex_basis = NucRnDim{.value = 0.0f, .unit = NUC_RN_DIM_AUTO, ._pad = {0, 0, 0}};
    }
  }
}

// B3 + Maj-2 + Minor (`flex-basis`): Adjusts an island root `<CssView>`'s Yoga outer-box sizing
// fields when CSS `box-sizing: content-box` applies alongside CSS `padding` / `border`:
// - Pure CSS (no `box-sizing` declared): CSS default is `content-box` -> `PT` CSS sizing fields add
//   CSS `padding + border`; `%` sizing or `%` padding clears the bit from `ioRootMask` so Yoga
//   delegates to `CssViewShadowNode::measureContent()`.
// - Inline sizing (`style={{ width: 120 }}`) with NO CSS `box-sizing`: RN inline sizing defaults to
//   `border-box` -> Yoga keeps `120` (matching Taffy's `append_inline_layout_decls`).
// - Inline sizing WITH explicit CSS `box-sizing: content-box` (not overridden by inline
//   `boxSizing: 'border-box'`, or forced by `box-sizing: content-box !important`): adds CSS
//   `padding + border` to the inline `PT` sizing field and reports it in `ioForceYogaLayoutMask` so
//   Yoga gives the exact same `content-box` border-box size as Taffy (`152`).
// - Asymmetric `horizInsetPt != vertInsetPt` on `flex-basis`: drops `NUC_RN_LAYOUT_FLEX_BASIS` from
//   `ioRootMask` (never guesses parent flex direction) so `measureContent()` resolves exact axis.
inline void adjustCssViewRootContentBox(
    NucRnStylePatch& mutablePatch,
    uint64_t& ioRootMask,
    uint64_t& ioExtraChangedLayout,
    uint64_t& ioForceYogaLayoutMask,
    uint64_t effInlineLayoutMask = 0,
    const NucRnInlineLayout* inlineLayout = nullptr) noexcept {
  const uint64_t pmask = mutablePatch.present_layout_mask;
  if ((pmask & kCssViewPaddingOrBorderMask) == 0u) {
    return;
  }

  const bool inlineOwnsBoxSizing =
      ((effInlineLayoutMask & NUC_RN_LAYOUT_BOX_SIZING) != 0u) && (inlineLayout != nullptr);
  const bool cssExplicitBoxSizing = ((pmask & NUC_RN_LAYOUT_BOX_SIZING) != 0u);
  const bool effectiveIsBorderBox = inlineOwnsBoxSizing
      ? (inlineLayout->box_sizing == NUC_RN_BOX_SIZING_BORDER_BOX)
      : (cssExplicitBoxSizing && mutablePatch.box_sizing == NUC_RN_BOX_SIZING_BORDER_BOX);
  if (effectiveIsBorderBox) {
    return;
  }

  // Explicit `content-box` (from CSS `box-content` or inline `boxSizing: 'content-box'`) applies
  // even to inline `width`/`height`; implicit CSS default `content-box` applies only to CSS sizing
  // (RN inline `style={{ width: 120 }}` without `box-sizing` defaults to `border-box`).
  const bool explicitContentBox =
      (cssExplicitBoxSizing && !inlineOwnsBoxSizing &&
       mutablePatch.box_sizing == NUC_RN_BOX_SIZING_CONTENT_BOX) ||
      (inlineOwnsBoxSizing && inlineLayout->box_sizing == NUC_RN_BOX_SIZING_CONTENT_BOX);

  bool horizInsetPct = false;
  float horizInsetPt = 0.0f;
  if ((pmask & NUC_RN_LAYOUT_PADDING_LEFT) != 0u) {
    if (mutablePatch.padding_left.unit == NUC_RN_DIM_PERCENT) horizInsetPct = true;
    else if (mutablePatch.padding_left.unit == NUC_RN_DIM_PT) horizInsetPt += cssViewSanitizeNonNeg(mutablePatch.padding_left.value);
  }
  if ((pmask & NUC_RN_LAYOUT_PADDING_RIGHT) != 0u) {
    if (mutablePatch.padding_right.unit == NUC_RN_DIM_PERCENT) horizInsetPct = true;
    else if (mutablePatch.padding_right.unit == NUC_RN_DIM_PT) horizInsetPt += cssViewSanitizeNonNeg(mutablePatch.padding_right.value);
  }
  if ((pmask & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0u) {
    horizInsetPt += cssViewSanitizeNonNeg(mutablePatch.border_left_width);
  }
  if ((pmask & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0u) {
    horizInsetPt += cssViewSanitizeNonNeg(mutablePatch.border_right_width);
  }

  bool vertInsetPct = false;
  float vertInsetPt = 0.0f;
  if ((pmask & NUC_RN_LAYOUT_PADDING_TOP) != 0u) {
    if (mutablePatch.padding_top.unit == NUC_RN_DIM_PERCENT) vertInsetPct = true;
    else if (mutablePatch.padding_top.unit == NUC_RN_DIM_PT) vertInsetPt += cssViewSanitizeNonNeg(mutablePatch.padding_top.value);
  }
  if ((pmask & NUC_RN_LAYOUT_PADDING_BOTTOM) != 0u) {
    if (mutablePatch.padding_bottom.unit == NUC_RN_DIM_PERCENT) vertInsetPct = true;
    else if (mutablePatch.padding_bottom.unit == NUC_RN_DIM_PT) vertInsetPt += cssViewSanitizeNonNeg(mutablePatch.padding_bottom.value);
  }
  if ((pmask & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0u) {
    vertInsetPt += cssViewSanitizeNonNeg(mutablePatch.border_top_width);
  }
  if ((pmask & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0u) {
    vertInsetPt += cssViewSanitizeNonNeg(mutablePatch.border_bottom_width);
  }

  const bool insetOrBoxSizingChanged =
      ((mutablePatch.changed_layout_mask | mutablePatch.reset_layout_mask) &
       (kCssViewPaddingOrBorderMask | NUC_RN_LAYOUT_BOX_SIZING)) != 0u;

  auto adjustAxisDim = [&](
      uint64_t bit,
      NucRnDim& patchDim,
      const NucRnDim* inlineDim,
      bool insetPct,
      float insetPt) {
    const bool ownedByInline =
        ((effInlineLayoutMask & bit) != 0u) && (inlineLayout != nullptr) && (inlineDim != nullptr);
    if (ownedByInline) {
      if (!explicitContentBox) {
        return; // RN inline sizing without explicit `content-box` stays border-box.
      }
      if (!insetPct && inlineDim->unit == NUC_RN_DIM_PT && insetPt > 0.0f) {
        patchDim = NucRnDim{
            .value = cssViewSanitizeNonNeg(inlineDim->value) + insetPt,
            .unit = NUC_RN_DIM_PT,
            ._pad = {0, 0, 0},
        };
        ioForceYogaLayoutMask |= bit;
        ioExtraChangedLayout |= bit;
      }
      return;
    }
    if ((pmask & bit) == 0u) {
      return;
    }
    if (insetPct || patchDim.unit == NUC_RN_DIM_PERCENT) {
      ioRootMask &= ~bit;
    } else if (patchDim.unit == NUC_RN_DIM_PT && insetPt > 0.0f) {
      patchDim.value = cssViewSanitizeNonNeg(patchDim.value) + insetPt;
      if (insetOrBoxSizingChanged) {
        ioExtraChangedLayout |= bit;
      }
    }
  };

  if (horizInsetPct || horizInsetPt > 0.0f) {
    adjustAxisDim(
        NUC_RN_LAYOUT_WIDTH,
        mutablePatch.width,
        inlineLayout ? &inlineLayout->width : nullptr,
        horizInsetPct,
        horizInsetPt);
    adjustAxisDim(
        NUC_RN_LAYOUT_MIN_WIDTH,
        mutablePatch.min_width,
        inlineLayout ? &inlineLayout->min_width : nullptr,
        horizInsetPct,
        horizInsetPt);
    adjustAxisDim(
        NUC_RN_LAYOUT_MAX_WIDTH,
        mutablePatch.max_width,
        inlineLayout ? &inlineLayout->max_width : nullptr,
        horizInsetPct,
        horizInsetPt);
  }
  if (vertInsetPct || vertInsetPt > 0.0f) {
    adjustAxisDim(
        NUC_RN_LAYOUT_HEIGHT,
        mutablePatch.height,
        inlineLayout ? &inlineLayout->height : nullptr,
        vertInsetPct,
        vertInsetPt);
    adjustAxisDim(
        NUC_RN_LAYOUT_MIN_HEIGHT,
        mutablePatch.min_height,
        inlineLayout ? &inlineLayout->min_height : nullptr,
        vertInsetPct,
        vertInsetPt);
    adjustAxisDim(
        NUC_RN_LAYOUT_MAX_HEIGHT,
        mutablePatch.max_height,
        inlineLayout ? &inlineLayout->max_height : nullptr,
        vertInsetPct,
        vertInsetPt);
  }
  if ((pmask & NUC_RN_LAYOUT_FLEX_BASIS) != 0u &&
      (effInlineLayoutMask & NUC_RN_LAYOUT_FLEX_BASIS) == 0u &&
      (horizInsetPct || vertInsetPct || horizInsetPt > 0.0f || vertInsetPt > 0.0f)) {
    // Only adjust `flex-basis` when horizontal and vertical insets are symmetric (parent Yoga flex
    // direction is unknown here; RN defaults to column, so asymmetric insets delegate to measure).
    if (horizInsetPct || vertInsetPct || mutablePatch.flex_basis.unit == NUC_RN_DIM_PERCENT ||
        std::abs(horizInsetPt - vertInsetPt) >= 1e-4f) {
      ioRootMask &= ~NUC_RN_LAYOUT_FLEX_BASIS;
    } else if (mutablePatch.flex_basis.unit == NUC_RN_DIM_PT) {
      mutablePatch.flex_basis.value =
          cssViewSanitizeNonNeg(mutablePatch.flex_basis.value) + horizInsetPt;
      if (insetOrBoxSizingChanged) {
        ioExtraChangedLayout |= NUC_RN_LAYOUT_FLEX_BASIS;
      }
    }
  }
  if (mutablePatch.style_hash != 0u) {
    mutablePatch.style_hash ^=
        (static_cast<uint64_t>(cssViewFloatBits(horizInsetPt)) << 32) ^
        static_cast<uint64_t>(cssViewFloatBits(vertInsetPt)) ^
        ((ioRootMask ^ ioForceYogaLayoutMask) * 0x9e3779b97f4a7c15ULL);
  }
}

// Fabric runs layout on the thread that called willCommit. A competing willCommit
// can roll its engine changes back before either measureContent or layout. Switch
// only for a still-pending revision, never resurrect a loser after finalization.
template <typename Pending, typename Rollback, typename Replay>
Pending* activateLayoutCommit(
    const std::vector<std::unique_ptr<Pending>>& commits,
    uint64_t commitIndex,
    Rollback rollback,
    Replay replay) {
  Pending* active = nullptr;
  Pending* requested = nullptr;
  for (const auto& entry : commits) {
    if (!entry) continue;
    if (entry->activeInEngine) active = entry.get();
    if (entry->commitIndex == commitIndex) requested = entry.get();
  }
  if (!requested || requested == active) return active;
  if (active) rollback(*active);
  replay(*requested);
  requested->activeInEngine = true;
  return requested;
}

// Reapplying CSS can clone props even when React supplied no new input.
// Use the React baseline from this revision for both root and direct children.
template <typename Surface, typename Pending>
uintptr_t cssViewInputProps(
    const Surface& surface, const Pending* pending, int32_t tag, const void* fallback) {
  if (pending) {
    auto staged = pending->stagedNodes.find(tag);
    if (staged != pending->stagedNodes.end()) {
      const auto& props = staged->second.baselineProps;
      return reinterpret_cast<uintptr_t>(props ? props.get() : fallback);
    }
  }
  auto committed = surface.committedNodes.find(tag);
  if (committed != surface.committedNodes.end() && committed->second.baselineProps) {
    return reinterpret_cast<uintptr_t>(committed->second.baselineProps.get());
  }
  return reinterpret_cast<uintptr_t>(fallback);
}

inline uint64_t mixCssViewInputHash(uint64_t h, uint64_t v) noexcept {
  return h ^ (v + 0x9e3779b97f4a7c15ULL + (h << 6) + (h >> 2));
}

inline uint64_t computeCssViewSemanticInputSig(
    uintptr_t rootPropsPtr,
    const std::pair<uintptr_t, uintptr_t>* childFamilyProps,
    size_t childCount) noexcept {
  uint64_t h = 0x517cc1b727220a95ULL;
  h = mixCssViewInputHash(h, static_cast<uint64_t>(rootPropsPtr));
  h = mixCssViewInputHash(h, static_cast<uint64_t>(childCount));
  for (size_t i = 0; i < childCount; ++i) {
    h = mixCssViewInputHash(h, static_cast<uint64_t>(childFamilyProps[i].first));
    h = mixCssViewInputHash(h, static_cast<uint64_t>(childFamilyProps[i].second));
  }
  return h;
}

// Maj-1 + M-3: Per-island bounded convergence tracker for re-entrant nested-island measurements.
// - Caps consecutive follow-up passes at `kMaxFollowUpPasses` (3).
// - Resets automatically when semantic island inputs change (`computeCssViewSemanticInputSig`: root
//   `props` + direct children `(family, props)`, never `layoutVersion` / `children_.get()`) OR when
//   the measured island size converges (matches the prior pass within `kEpsilon`), so future updates
//   to the island are never permanently stuck at the cap.
// - Cleans up on node removal (`onNodeRemoved`) to avoid leaking entries across unmounts.
class CssViewReentrantTracker final {
 public:
  static constexpr uint8_t kMaxFollowUpPasses = 3;
  static constexpr float kConvergenceEpsilon = 1e-3f;

  // Returns `true` if a follow-up convergence pass should be scheduled.
  bool onReentrantPass(int32_t rootTag, uint64_t inputSig, float rootW, float rootH) {
    auto& entry = entries_[rootTag];
    if (entry.hasRecorded && entry.lastInputSig != inputSig) {
      // Island inputs changed since the last re-entrant pass -> fresh convergence budget!
      entry.count = 0;
      entry.lastRootW = -1.0f;
      entry.lastRootH = -1.0f;
    }
    entry.lastInputSig = inputSig;
    if (entry.count > 0 &&
        std::abs(entry.lastRootW - rootW) <= kConvergenceEpsilon &&
        std::abs(entry.lastRootH - rootH) <= kConvergenceEpsilon) {
      // Measured size matched the previous pass within epsilon -> converged!
      entries_.erase(rootTag);
      return false;
    }
    entry.hasRecorded = true;
    entry.lastRootW = rootW;
    entry.lastRootH = rootH;
    if (entry.count < kMaxFollowUpPasses) {
      ++entry.count;
      return true;
    }
    return false;
  }

  bool contains(int32_t rootTag) const { return entries_.contains(rootTag); }

  void onCleanPass(int32_t rootTag) { entries_.erase(rootTag); }

  void onNodeRemoved(int32_t tag) { entries_.erase(tag); }

  void clear() { entries_.clear(); }

  size_t size() const noexcept { return entries_.size(); }

 private:
  struct Entry {
    uint8_t count{0};
    bool hasRecorded{false};
    uint64_t lastInputSig{0};
    float lastRootW{-1.0f};
    float lastRootH{-1.0f};
  };

  std::unordered_map<int32_t, Entry> entries_;
};

// A discarded layout must neither start a commit against the old root nor
// consume the winner's convergence budget. Record only the affected islands
// and update the surface once Fabric has selected a revision.
struct PendingLayoutFollowUp {
  // A later winner can consume the request before the main queue drains.
  // A speculative commit can also clear the flag, then lose and roll back.
  template <typename Surface>
  static bool stillNeeded(const Surface& surface) {
    return surface.needsEngineCommit || !surface.inFlightCommits.empty() ||
        !surface.pendingReapplyTags.empty();
  }

  struct Pass {
    uint64_t inputSig;
    float width;
    float height;
    std::vector<int32_t> leaves;
  };
  bool containerChanged{false};
  // Only the final layout of each island contributes to convergence.
  std::unordered_map<int32_t, Pass> passes;

  void recordCleanPass(const CssViewReentrantTracker& tracker, int32_t rootTag) {
    if (tracker.contains(rootTag)) {
      passes[rootTag] = {};
    } else if (!passes.empty()) {
      passes.erase(rootTag);
    }
  }

  template <typename Surface, typename MarkDirty>
  [[nodiscard]] bool finalize(Surface& surface, MarkDirty markDirty) const {
    bool request = containerChanged;
    for (const auto& [rootTag, pass] : passes) {
      if (pass.leaves.empty()) {
        surface.reentrantTracker.onCleanPass(rootTag);
      } else if (surface.reentrantTracker.onReentrantPass(
                     rootTag, pass.inputSig, pass.width, pass.height)) {
        for (int32_t tag : pass.leaves) markDirty(tag);
        surface.pendingReapplyTags.insert(rootTag);
        ++surface.engineEpoch;
        request = true;
      }
    }
    if (request) surface.needsEngineCommit = true;
    return request;
  }
};

// Resolved Taffy axis constraint for `CssViewShadowNode::measureContent`.
// Returns a style patch whose scalar fields the caller may change. When `current` points at neither
// `owned` nor `scratch`, `scratch` becomes a plain copy of it: its pointer fields (font family,
// transforms, shadows, filters) keep referencing the source patch's storage, which must outlive
// `scratch`. Saves a deep copy when only scalars change.
template <typename PatchT>
PatchT& writableStylePatch(const PatchT*& current, PatchT& owned, PatchT& scratch) noexcept {
  if (current == &owned) {
    return owned;
  }
  if (current != &scratch) {
    scratch = *current;
    current = &scratch;
  }
  return scratch;
}

// Whether a commit can skip extracting inline layout from a node's props. Inline layout comes from
// `__nucInlineKeys` masks and from any non-default `yogaStyle` or visual prop, so empty masks alone
// prove nothing. Only a new node matched to the metadata of its own create payload, which carried
// nothing but nucss metadata (`PristinePure`), is known to hold default props, and only while it has
// no inline layout to clear.
inline bool canSkipInlineLayoutExtraction(
    bool isNew,
    bool hasPendingMeta,
    bool pristinePure,
    uint64_t inlineLayoutMask,
    uint64_t inlineVisualMask,
    bool hasInlineLayout) noexcept {
  return isNew && hasPendingMeta && pristinePure && inlineLayoutMask == 0 && inlineVisualMask == 0 &&
      !hasInlineLayout;
}

// Content fingerprint of one foreign leaf's subtree, computed at most once per Taffy run. The leaf
// and its descendants are immutable for the run, so the fingerprint (or its absence past the depth
// limit) cannot change between probes of the same leaf.
struct CssViewFingerprintMemo {
  bool computed{false};
  std::optional<uint64_t> value;

  template <typename Compute>
  const std::optional<uint64_t>& get(Compute&& compute) {
    if (!computed) {
      value = compute();
      computed = true;
    }
    return value;
  }
};

struct CssViewMeasureAxisConstraint {
  float known{std::numeric_limits<float>::quiet_NaN()};
  float avail{std::numeric_limits<float>::quiet_NaN()};
  uint8_t availMode{NUC_RN_SPACE_MAX_CONTENT};
};

// Maps a React Native Yoga `LayoutConstraints` axis (`minSize`, `maxSize`) + inline Yoga inset
// into Taffy `known` / `avail` / `availMode`.
// When Yoga collapses an auto-sized foreign container to `AtMost(0)` / `Exactly(0)` on pass 1
// (while a nested `<CssView>` hit the re-entrancy guard and returned `0x0`), RN supplies
// `minSize == 0 && maxSize == 0`. Leaving `known = NaN` and `availMode = MAX_CONTENT` in that
// zero-collapsed case lets Taffy compute the nested island's true intrinsic content size for
// `lastMeasuredBorderBox`, while `measureContent()` still clamps its returned size to `[min, max]`.
inline CssViewMeasureAxisConstraint resolveCssViewMeasureAxis(
    float minSize,
    float maxSize,
    float inlineInset) noexcept {
  CssViewMeasureAxisConstraint out{};
  if (!std::isfinite(maxSize)) {
    return out;
  }
  const float cleanMax = (std::isfinite(maxSize) && maxSize > 0.0f) ? maxSize : 0.0f;
  const float cleanMin = (std::isfinite(minSize) && minSize > 0.0f) ? minSize : 0.0f;
  const bool zeroCollapsed = (cleanMax <= 1e-4f && cleanMin <= 1e-4f);
  if (zeroCollapsed) {
    return out;
  }
  const float cleanInset = (std::isfinite(inlineInset) && inlineInset > 0.0f) ? inlineInset : 0.0f;
  const float maxBorder = cleanMax + cleanInset;
  const float minBorder = cleanMin + cleanInset;
  out.avail = maxBorder;
  out.availMode = NUC_RN_SPACE_DEFINITE;
  if (std::abs(maxBorder - minBorder) < 1e-4f) {
    out.known = maxBorder;
  }
  return out;
}

// Merges a final `layout()` frame size into `lastMeasuredBorderBox` without letting a pass-1
// zero-collapsed frame (`0`) clobber a positive intrinsic size just recorded by `measureContent()`.
// Legitimate zero-sized islands (`height: 0` / `display: none`) already write `0` in `measureContent()`.
inline void mergeLastMeasuredBorderBox(
    float rootW,
    float rootH,
    float prevMeasuredW,
    float prevMeasuredH,
    float& outW,
    float& outH) noexcept {
  const float cleanW = (std::isfinite(rootW) && rootW > 0.0f) ? rootW : 0.0f;
  const float cleanH = (std::isfinite(rootH) && rootH > 0.0f) ? rootH : 0.0f;
  const float cleanPrevW = (std::isfinite(prevMeasuredW) && prevMeasuredW > 0.0f) ? prevMeasuredW : 0.0f;
  const float cleanPrevH = (std::isfinite(prevMeasuredH) && prevMeasuredH > 0.0f) ? prevMeasuredH : 0.0f;
  outW = (cleanW > 1e-4f) ? cleanW : cleanPrevW;
  outH = (cleanH > 1e-4f) ? cleanH : cleanPrevH;
}

// Determines whether inline `flexBasis` was explicitly supplied, distinguishing React Native's
// `style={{ flex: 1 }}` (whose `__nucInlineKeys` sets `NUC_RN_LAYOUT_FLEX_BASIS` while leaving
// `yogaStyle.flexBasis()` at its default `auto`) from an explicit `style={{ flexBasis: 'auto' }}`
// or `style={{ flex: 1, flexBasis: 50 }}`. Matches Yoga's `resolveFlexBasis`: `flex > 0` with
// default `auto` basis resolves to `0pt`, not `auto`.
inline bool hasExplicitInlineFlexBasis(
    bool yogaFlexBasisDiffersFromDefault,
    uint64_t hintLayoutMask,
    bool yogaFlexShorthandDefined) noexcept {
  return yogaFlexBasisDiffersFromDefault ||
      (((hintLayoutMask & NUC_RN_LAYOUT_FLEX_BASIS) != 0u) && !yogaFlexShorthandDefined);
}

// Collects `rootTag` and all descendant tags from a `tag -> nodeState` map (where each value has a
// `.parent` field) into `outTags`, guarded against cycles. Used by `NucRnMotion::resetMotion` with
// `subtree == true` so descendant `CssView` nodes are queued in `pendingReapplyTags` and deliver
// their native `Cancel` / `Animations([])` motion wire records on the next commit.
template <typename NodeMap, typename OutputSet>
inline void collectSubtreeTags(
    int32_t rootTag,
    const NodeMap& committedNodes,
    OutputSet& outTags) {
  std::unordered_map<int32_t, std::vector<int32_t>> childrenByParent;
  childrenByParent.reserve(committedNodes.size());
  for (const auto& [tag, state] : committedNodes) {
    if (state.parent > 0) {
      childrenByParent[state.parent].push_back(tag);
    }
  }
  std::vector<int32_t> stack;
  std::unordered_set<int32_t> visited;
  stack.push_back(rootTag);
  visited.insert(rootTag);
  while (!stack.empty()) {
    const int32_t cur = stack.back();
    stack.pop_back();
    outTags.insert(cur);
    auto it = childrenByParent.find(cur);
    if (it == childrenByParent.end()) {
      continue;
    }
    for (int32_t childTag : it->second) {
      if (visited.insert(childTag).second) {
        stack.push_back(childTag);
      }
    }
  }
}

// ModalHostViewComponentDescriptor::adopt sets the Yoga size from the window.
// A parent content-box min/max would clamp it again in Yoga's layoutTree.
// RootNodeKind alone also covers InputAccessoryView and third-party roots,
// which can have different sizing contracts.
template <class Constraints>
inline Constraints foreignLeafConstraints(
    Constraints parent, bool isRoot, const char* componentName) {
  if (isRoot && componentName && std::strcmp(componentName, "ModalHostView") == 0) {
    Constraints viewport{};
    viewport.layoutDirection = parent.layoutDirection;
    return viewport;
  }
  return parent;
}

// Yoga treats the foreign leaf as a root during layoutTree, giving a
// display:contents wrapper the full constraints of its descendants. Fabric
// still needs the wrapper's origin but must not mount it with its own box.
template <class Metrics>
inline void positionForeignLeaf(Metrics& metrics, float relX, float relY) noexcept {
  metrics.frame.origin = {.x = relX, .y = relY};
  if (metrics.displayType == decltype(metrics.displayType)::Contents) {
    // Fabric's hit testing traverses children only inside the frame or its
    // overflow. Preserve that region relative to the new zero-sized box.
    metrics.overflowInset.right -= metrics.frame.size.width;
    metrics.overflowInset.bottom -= metrics.frame.size.height;
    metrics.frame.size = {};
  }
}

// Decision for updating a direct foreign leaf (e.g. `<Paragraph>`, `<Image>`, `<RNSVGSvgView>`)
// during `CssViewShadowNode::applyChildrenFrames`.
enum class ForeignLeafUpdateAction : uint8_t {
  ReuseUnchanged = 0,
  MoveOriginOnly = 1,
  FullRelayout = 2,
};

struct ForeignLeafLayoutSnapshot {
  bool isLayoutClean{false};
  bool isDisplayNone{false};
  bool isDisplayContents{false};
  float originX{0.0f};
  float originY{0.0f};
  float width{0.0f};
  float height{0.0f};
  float pointScaleFactor{1.0f};
  float fontSizeMultiplier{1.0f};
  uint8_t layoutDirection{0};
};

inline ForeignLeafUpdateAction decideForeignLeafUpdate(
    const ForeignLeafLayoutSnapshot& existing,
    bool targetHidden,
    float targetRelX,
    float targetRelY,
    float targetSnappedW,
    float targetSnappedH,
    float targetScale,
    float targetFontScale,
    uint8_t targetDirection) noexcept {
  auto nearEq = [](float a, float b) noexcept { return std::abs(a - b) < 1e-4f; };
  const bool envMatches =
      nearEq(existing.pointScaleFactor, targetScale) &&
      nearEq(existing.fontSizeMultiplier, targetFontScale) &&
      (existing.layoutDirection == targetDirection);
  if (!envMatches) {
    return ForeignLeafUpdateAction::FullRelayout;
  }
  const bool originMatches =
      nearEq(existing.originX, targetRelX) && nearEq(existing.originY, targetRelY);
  if (targetHidden) {
    const bool hiddenMatches = existing.isDisplayNone &&
        nearEq(existing.width, 0.0f) && nearEq(existing.height, 0.0f);
    if (hiddenMatches && originMatches) {
      return ForeignLeafUpdateAction::ReuseUnchanged;
    }
    return ForeignLeafUpdateAction::FullRelayout;
  }
  // The zero display:contents frame cannot tell us the constraints last
  // applied to its descendants, even if the new available size is zero.
  const bool sizeMatches = existing.isLayoutClean &&
      !existing.isDisplayNone && !existing.isDisplayContents &&
      nearEq(existing.width, targetSnappedW) &&
      nearEq(existing.height, targetSnappedH);
  if (!sizeMatches) {
    return ForeignLeafUpdateAction::FullRelayout;
  }
  return originMatches
      ? ForeignLeafUpdateAction::ReuseUnchanged
      : ForeignLeafUpdateAction::MoveOriginOnly;
}

// Per-tag monotonic generation queue for `CssView` layout-only motion ticks.
// Prevents a finalized commit from clearing a newer motion tick that arrived while that commit
// was in flight.
struct PendingLayoutDirtyQueue {
  uint64_t nextGen{0};
  std::unordered_map<int32_t, uint64_t> tags;

  uint64_t mark(int32_t tag) {
    const uint64_t gen = ++nextGen;
    tags[tag] = gen;
    return gen;
  }

  void eraseTag(int32_t tag) {
    tags.erase(tag);
  }

  void clearIfGenMatches(const std::vector<std::pair<int32_t, uint64_t>>& emitted) {
    for (const auto& [tag, emittedGen] : emitted) {
      auto it = tags.find(tag);
      if (it != tags.end() && it->second == emittedGen) {
        tags.erase(it);
      }
    }
  }
};

// Pure predicate deciding whether a `<CssView>` requires a materialized
// `ConcreteState<CssViewState>` during `shadowTreeWillCommit`.
//
// Once a node has materialized state (`hasExistingState == true`), it retains state so that
// transitions back to `NativePaint` deliver an incremented `paintRev` with empty bytes (allowing
// iOS/Android to tear down CssPaint layers) without ever regressing `state_` back to `nullptr`.
// Fresh `YogaPassthrough + NativePaint` nodes without Taffy, `CssPaint`, `CssMotion`,
// `display: contents`, or explicit `z-index` stay `state_ == nullptr`.
inline bool needsCssViewState(
    bool hasExistingState,
    bool yogaPassthrough,
    bool nativePaint,
    bool isIslandRoot,
    bool isContents,
    bool hasZIndex,
    int32_t zIndex,
    uint64_t paintRev,
    uint64_t motionRev) noexcept {
  if (hasExistingState) {
    return true;
  }
  return !(yogaPassthrough && nativePaint && !isIslandRoot && !isContents &&
           !hasZIndex && zIndex == 0 && paintRev == 0 && motionRev == 0);
}

// Reconciles a `<CssView>` node's `state_` pointer against its family's `mostRecentState`.
//
// Because `CssViewComponentDescriptor::createInitialState()` returns `nullptr`, Fabric's
// `ShadowTree::progressState()` is a no-op when a React commit reuses a pre-materialization
// `ShadowNode` (`state_ == nullptr`) after a main-thread state update (`:active`/`:hover`/`:focus`)
// already materialized `mostRecentState` on the family. In that case we must either build a new
// updated state chained from `mostRecentState` (`UpdateState`) or re-attach `mostRecentState`
// directly (`ReuseMostRecent`) so the mounted tree never regresses `S1 -> nullptr`.
enum class CssViewStateReconcileAction : uint8_t {
  KeepCurrent = 0,
  ReuseMostRecent = 1,
  UpdateState = 2,
};

inline CssViewStateReconcileAction reconcileCssViewStateAction(
    bool nodeHasState,
    bool familyHasMostRecentState,
    bool wantState,
    bool stateNeedsUpdate) noexcept {
  if (!wantState) {
    return CssViewStateReconcileAction::KeepCurrent;
  }
  if (stateNeedsUpdate) {
    return CssViewStateReconcileAction::UpdateState;
  }
  if (!nodeHasState && familyHasMostRecentState) {
    return CssViewStateReconcileAction::ReuseMostRecent;
  }
  return CssViewStateReconcileAction::KeepCurrent;
}

// Layout masks used by `YogaBlock` (`NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK`) to map strictly-guarded
// CSS `display: block` / `flow-root` containers onto Yoga column layout without mutating
// `baselineProps`.
inline constexpr uint64_t kYogaBlockContainerMask =
    NUC_RN_LAYOUT_FLEX_DIRECTION | NUC_RN_LAYOUT_FLEX_WRAP |
    NUC_RN_LAYOUT_JUSTIFY_CONTENT | NUC_RN_LAYOUT_ALIGN_ITEMS |
    NUC_RN_LAYOUT_ALIGN_CONTENT | NUC_RN_LAYOUT_ROW_GAP |
    NUC_RN_LAYOUT_COLUMN_GAP;

inline constexpr uint64_t kYogaBlockChildFlexItemMask =
    NUC_RN_LAYOUT_FLEX_GROW | NUC_RN_LAYOUT_FLEX_SHRINK |
    NUC_RN_LAYOUT_FLEX_BASIS | NUC_RN_LAYOUT_ALIGN_SELF;

// Result of reconciling Yoga's `flex` shorthand when CSS writes or resets `flex-basis` /
// `flex-grow` / `flex-shrink`.
//
// In Yoga (`useWebDefaults == false`, matching RN 0.88.2 `Node.cpp:361-371, 463-490`):
//   - `processFlexBasis()` ignores `style_.flex()` whenever `flexBasis` is definite (pt/percent),
//     and only falls through to `points(0)` when `flexBasis` is `auto`/undefined AND `flex > 0`.
//   - `resolveFlexGrow()` falls back to `style_.flex()` when `flexGrow` is undefined AND `flex > 0`.
//   - `resolveFlexShrink()` falls back to `-style_.flex()` when `flexShrink` is undefined AND `flex < 0`.
//
// Therefore we only clear `style_.flex()` when CSS writes `flex-basis: auto` over a positive
// baseline `flex` (materializing `flexGrow = flex` if CSS does not own `flex-grow` and baseline
// left `flexGrow` undefined), and otherwise restore `style_.flex()` (and un-materialize `flexGrow`
// when CSS does not own it) from baseline so definite `flex-basis: 50px !important` over inline
// `style={{ flex: 1 }}` preserves `resolveFlexGrow() == 1`.
struct YogaFlexBasisReconcileResult {
  bool clearFlex{false};
  bool restoreFlex{false};
  bool materializeFlexGrow{false};
  float materializedFlexGrow{0.0f};
  bool restoreFlexGrow{false};
};

inline YogaFlexBasisReconcileResult reconcileYogaFlexShorthand(
    uint64_t effPresentLayout,
    uint8_t flexBasisUnit,
    bool baseFlexDefined,
    float baseFlexVal,
    bool baseFlexGrowDefined) noexcept {
  YogaFlexBasisReconcileResult out{};
  if (!baseFlexDefined || !(baseFlexVal > 0.0f)) {
    return out;
  }
  const bool cssSetsAutoBasis =
      ((effPresentLayout & NUC_RN_LAYOUT_FLEX_BASIS) != 0u) &&
      (flexBasisUnit == NUC_RN_DIM_AUTO);
  const bool cssOwnsFlexGrow = ((effPresentLayout & NUC_RN_LAYOUT_FLEX_GROW) != 0u);
  if (cssSetsAutoBasis) {
    out.clearFlex = true;
    if (!cssOwnsFlexGrow && !baseFlexGrowDefined) {
      out.materializeFlexGrow = true;
      out.materializedFlexGrow = baseFlexVal;
    }
  } else {
    out.restoreFlex = true;
    if (!cssOwnsFlexGrow) {
      out.restoreFlexGrow = true;
    }
  }
  return out;
}

// Computes which previously applied layout bits are unconditionally copied from `prevBaseline` vs
// conditionally preserved only when `incoming == lastApplied` (`compareOverlap`) during
// `refreshBaselineProps`.
//
// For nodes without JS-tracked inline masks (`hasTrackedInlineMasks == false`, e.g. unstyled
// `<ScrollView>` or `<View style={{ flex: open ? 2 : 1 }}/>` under `YogaBlock`),
// `newInlineLayoutMask` is always 0 even when React updates inline `flex` / `flexGrow`.
// Moving `kYogaBlockChildFlexItemMask` into `compareOverlap` (when `hasLastApplied` is true) both
// protects baseline flex-item props across unrelated React updates (e.g. `scrollEnabled`) AND
// accepts genuine React inline updates (`incoming != lastApplied`).
struct BaselineRefreshLayoutMasks {
  uint64_t unconditionalPreserve{0};
  uint64_t compareOverlap{0};
};

inline BaselineRefreshLayoutMasks computeBaselineRefreshLayoutMasks(
    uint64_t prevAppliedLayout,
    uint64_t newInlineLayoutMask,
    bool hasTrackedInlineMasks,
    bool hasLastApplied) noexcept {
  BaselineRefreshLayoutMasks out{};
  out.unconditionalPreserve = prevAppliedLayout & ~newInlineLayoutMask;
  out.compareOverlap = prevAppliedLayout & newInlineLayoutMask;
  if (!hasTrackedInlineMasks && hasLastApplied) {
    const uint64_t untrackedFlexItem = out.unconditionalPreserve & kYogaBlockChildFlexItemMask;
    out.unconditionalPreserve &= ~untrackedFlexItem;
    out.compareOverlap |= untrackedFlexItem;
  }
  return out;
}

inline bool inlineKeysContains(const std::string& csv, std::string_view key) {
  if (csv.empty() || key.empty()) {
    return false;
  }
  size_t start = 0;
  const size_t n = csv.size();
  while (start < n) {
    size_t comma = csv.find(',', start);
    if (comma == std::string::npos) {
      comma = n;
    }
    if (comma - start == key.size() &&
        std::memcmp(csv.data() + start, key.data(), key.size()) == 0) {
      return true;
    }
    start = comma + 1;
  }
  return false;
}

// A Taffy island can contain nested views with their own direction.
// Both measurement and final Yoga layout need the nearest such ancestor.
template <class Direction, class YogaDirection>
constexpr Direction resolveIslandDirection(Direction inherited, YogaDirection specified) noexcept {
  if (specified == YogaDirection::RTL) return Direction::RightToLeft;
  if (specified == YogaDirection::LTR) return Direction::LeftToRight;
  return inherited;
}

// AndroidTextInput supplies theme padding on Start and End. Use those
// same edges for CSS so a one-sided physical value replaces just its own
// default, including when React Native swaps physical edges on an RTL root.
struct AndroidInputPadding {
  static constexpr uint64_t left = NUC_RN_LAYOUT_PADDING_LEFT;
  static constexpr uint64_t right = NUC_RN_LAYOUT_PADDING_RIGHT;
  static constexpr uint64_t sides = left | right;
  bool rtl;

  // ReactTextInputManager and BaseViewManager send these setters to
  // BackgroundStyleApplicator, which can replace the EditText drawable.
  // Require both the CSS write and the corresponding Android setter.
  template <class Raw>
  static bool writesDrawable(uint64_t layout, uint64_t visual, const Raw& raw) {
    constexpr auto radii = NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS | NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS |
        NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS | NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS;
    const auto writes = [&](uint64_t bit, const char* key) {
      return (visual & bit) && raw.count(key);
    };
    return writes(NUC_RN_VISUAL_BACKGROUND_COLOR, "backgroundColor") ||
        writes(NUC_RN_VISUAL_BOX_SHADOW, "boxShadow") ||
        writes(NUC_RN_VISUAL_OUTLINE_WIDTH, "outlineWidth") ||
        writes(NUC_RN_VISUAL_OUTLINE_COLOR, "outlineColor") ||
        writes(NUC_RN_VISUAL_OUTLINE_STYLE, "outlineStyle") ||
        writes(NUC_RN_VISUAL_OUTLINE_OFFSET, "outlineOffset") ||
        writes(NUC_RN_VISUAL_BORDER_STYLE, "borderStyle") ||
        writes(NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS, "borderTopLeftRadius") ||
        writes(NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS, "borderTopRightRadius") ||
        writes(NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS, "borderBottomLeftRadius") ||
        writes(NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS, "borderBottomRightRadius") ||
        writes(radii, "borderRadius") ||
        writes(NUC_RN_VISUAL_BORDER_TOP_COLOR, "borderTopColor") ||
        writes(NUC_RN_VISUAL_BORDER_RIGHT_COLOR, "borderRightColor") ||
        writes(NUC_RN_VISUAL_BORDER_BOTTOM_COLOR, "borderBottomColor") ||
        writes(NUC_RN_VISUAL_BORDER_LEFT_COLOR, "borderLeftColor") ||
        writes(kBorderColorSidesMask, "borderColor") ||
        ((layout & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) && raw.count("borderTopWidth")) ||
        ((layout & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) && raw.count("borderRightWidth")) ||
        ((layout & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) && raw.count("borderBottomWidth")) ||
        ((layout & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) && raw.count("borderLeftWidth")) ||
        ((layout & kBorderWidthSidesMask) && raw.count("borderWidth"));
  }

  // Explicit inline "inherit" masks this node's CSS declaration, but
  // still needs the direction that will be applied to the nearest ancestor.
  template <typename YogaDirection>
  static std::optional<bool> specifiedRtl(
      YogaDirection yoga, const NucRnStylePatch* css, uint64_t inlineLayout,
      uint64_t importantLayout) {
    if (css && (css->present_layout_mask & NUC_RN_LAYOUT_DIRECTION) &&
        !(inlineLayout & ~importantLayout & NUC_RN_LAYOUT_DIRECTION)) {
      if (css->direction == NUC_RN_DIRECTION_RTL) return true;
      if (css->direction == NUC_RN_DIRECTION_LTR) return false;
      return std::nullopt;
    }
    if (yoga == YogaDirection::Inherit) return std::nullopt;
    return yoga == YogaDirection::RTL;
  }

  // Inherited direction can change without a padding delta. The direction
  // itself can be masked while previously hidden CSS padding becomes active.
  static uint64_t remappedSides(uint64_t present, uint64_t changed, uint64_t reset) {
    return ((changed | reset) & NUC_RN_LAYOUT_DIRECTION) ? (present & sides) : 0;
  }

  static bool needsDirectionUpdate(uint64_t written, uint64_t inlineLayout) {
    // A logical inline edge reserves both bits, and can hide the only
    // CSS declaration before CSS has ever written either side.
    return (written & sides) || (inlineLayout & sides) == sides;
  }

  template <class Length>
  static bool keepAlias(const Length& baseline, const Length& applied,
                        const Length& incoming, bool wroteAlias) {
    return !wroteAlias && incoming == applied && incoming != baseline;
  }

  const char* key(uint64_t side) const {
    return (side == left) != rtl ? "paddingInlineStart" : "paddingInlineEnd";
  }

  uint64_t inlineMask(uint64_t mask, const std::string& keys) const {
    // The generic mask conservatively reserves both edges for a logical key.
    if (!(mask & sides) || keys.empty() || inlineKeysContains(keys, "padding") ||
        inlineKeysContains(keys, "paddingHorizontal") || inlineKeysContains(keys, "paddingInline")) return mask;
    const bool start = inlineKeysContains(keys, "paddingStart") || inlineKeysContains(keys, "paddingInlineStart");
    const bool end = inlineKeysContains(keys, "paddingEnd") || inlineKeysContains(keys, "paddingInlineEnd");
    if (!start && !end) return mask;
    mask &= ~sides;
    if ((rtl ? end : start) || inlineKeysContains(keys, "paddingLeft")) mask |= left;
    if ((rtl ? start : end) || inlineKeysContains(keys, "paddingRight")) mask |= right;
    return mask;
  }
};

// Without a raw React delta, a newly declared zero can look identical to
// an axis suppressed by block layout. Only exact axis keys establish that
// an axis appeared or disappeared. The gap shorthand writes Gutter::All.
inline uint64_t inlineGapAxes(const std::string& keys) {
  return (inlineKeysContains(keys, "rowGap") ? NUC_RN_LAYOUT_ROW_GAP : 0) |
      (inlineKeysContains(keys, "columnGap") ? NUC_RN_LAYOUT_COLUMN_GAP : 0);
}

// With an RTL surface and swapping enabled RN moves typed left/right colors
// to start/end during Yoga layout. An unchanged longhand can therefore be
// missing from both a React delta and its typed props, even after CSS was
// removed. Keep only physical keys still declared by React. Shorthands and
// logical keys can share mask bits but do not own these longhands.
template <class Written>
inline uint64_t retainedAndroidBorderColors(
    uint64_t commonInline, const std::string& oldKeys, const std::string& newKeys,
    Written written) {
  auto keep = [&](uint64_t bit, const char* key) -> uint64_t {
    return (commonInline & bit) && inlineKeysContains(oldKeys, key) &&
        inlineKeysContains(newKeys, key) && !written(key) ? bit : 0;
  };
  return keep(NUC_RN_VISUAL_BORDER_LEFT_COLOR, "borderLeftColor") |
      keep(NUC_RN_VISUAL_BORDER_RIGHT_COLOR, "borderRightColor");
}

// A shorthand covers all its longhands in the cascade, but React writes a
// separate aggregate field. Its clone can still contain CSS in each longhand.
struct AndroidShorthandBaseline {
  uint64_t retain{0};
  uint64_t reset{0};

  // The same decision governs typed All and the aggregate raw key. A
  // parser-generated null for a metadata-only removal is a write too.
  template <class Raw>
  static bool keepAll(bool delta, const Raw& raw, const char* key) {
    return !delta || !raw.isObject() || !raw.count(key);
  }
};

template <class Written>
inline AndroidShorthandBaseline androidShorthandBaseline(
    uint64_t applied, const char* all,
    std::initializer_list<std::pair<uint64_t, const char*>> longhands,
    const std::string& oldKeys, const std::string& nextKeys, Written written) {
  if (!applied) return {};
  const bool hadAll = inlineKeysContains(oldKeys, all);
  const bool hasAll = inlineKeysContains(nextKeys, all);
  if (!hadAll && !hasAll && !written(all)) return {};

  AndroidShorthandBaseline result;
  // A surviving longhand can hide the disappearance of the shorthand
  // from the mask diff. Ask the RN parser to reset only missing keys.
  if (hadAll && !hasAll) result.reset = applied;
  for (const auto& [bit, key] : longhands) {
    if (!(applied & bit) || written(key)) continue;
    if (inlineKeysContains(oldKeys, key) && !inlineKeysContains(nextKeys, key)) {
      result.reset |= bit;
    } else {
      result.retain |= bit;
    }
  }
  return result;
}

template <class Written>
inline AndroidShorthandBaseline androidGapBaseline(
    uint64_t applied, const std::string& oldKeys, const std::string& nextKeys, Written written) {
  // Yoga stores gap in Gutter::All. Preserve only the axis fields that CSS
  // overwrote, so a new aggregate can take effect after leaving block layout.
  return androidShorthandBaseline(
      applied & kGapAxesMask, "gap",
      {{NUC_RN_LAYOUT_ROW_GAP, "rowGap"}, {NUC_RN_LAYOUT_COLUMN_GAP, "columnGap"}},
      oldKeys, nextKeys, written);
}

template <class Written>
inline AndroidShorthandBaseline androidBorderBaseline(
    uint64_t applied, bool widths, const std::string& oldKeys,
    const std::string& nextKeys, Written written) {
  if (widths) {
    return androidShorthandBaseline(
        applied & kBorderWidthSidesMask, "borderWidth",
        {{NUC_RN_LAYOUT_BORDER_LEFT_WIDTH, "borderLeftWidth"},
         {NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH, "borderRightWidth"},
         {NUC_RN_LAYOUT_BORDER_TOP_WIDTH, "borderTopWidth"},
         {NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH, "borderBottomWidth"}},
        oldKeys, nextKeys, written);
  }
  return androidShorthandBaseline(
      applied & kBorderColorSidesMask, "borderColor",
      {{NUC_RN_VISUAL_BORDER_LEFT_COLOR, "borderLeftColor"},
       {NUC_RN_VISUAL_BORDER_RIGHT_COLOR, "borderRightColor"},
       {NUC_RN_VISUAL_BORDER_TOP_COLOR, "borderTopColor"},
       {NUC_RN_VISUAL_BORDER_BOTTOM_COLOR, "borderBottomColor"}},
      oldKeys, nextKeys, written);
}

// A removed inline declaration revokes the old baseline only for the bits
// that it owned. A fresh value (including null) wins even when its typed
// representation matches the previous CSS clone.
inline uint64_t baselineCarryMask(
    uint64_t applied, uint64_t oldInline, uint64_t newInline,
    bool trackedTransition, uint64_t freshBits) noexcept {
  const auto removed = trackedTransition ? oldInline & ~newInline : 0;
  return applied & ~(removed | freshBits);
}

// Component props set these outside `style`, so inline tracking cannot say who wrote them.
inline constexpr uint64_t kReactPropVisualMask =
    NUC_RN_VISUAL_POINTER_EVENTS | NUC_RN_VISUAL_TINT_COLOR | NUC_RN_VISUAL_OBJECT_FIT;
inline constexpr uint64_t kReactPropTextMask = NUC_RN_TEXT_USER_SELECT | NUC_RN_TEXT_LINE_CLAMP |
    NUC_RN_TEXT_PLACEHOLDER_COLOR | NUC_RN_TEXT_TEXT_OVERFLOW | NUC_RN_TEXT_TEXT_WRAP_MODE;

// React can clone a node while `:active` is on and commit the clone after it is off. The clone still
// holds the CSS values, but the current applied mask no longer names them. These are the bits that
// CSS wrote earlier and that neither CSS nor React's own style owns now.
inline uint64_t staleCloneMask(
    uint64_t everApplied, uint64_t applied, uint64_t oldInline, uint64_t newInline) noexcept {
  return everApplied & ~(applied | oldInline | newInline);
}

// Removing a shorthand must not clear a surviving longhand's own baseline.
inline uint64_t reactDeltaBits(uint64_t bits, uint64_t current, bool sameKey) noexcept {
  return !sameKey && (bits & (bits - 1)) ? bits & ~current : bits;
}

// In Android delta mode key presence is the evidence of a React write.
// A fresh value equal to !important CSS is distinct from a missing key.
template <typename Masks, typename Entries, typename Lookup, typename Contains>
Masks freshInlineMasks(
    const Masks& current, const Entries& entries, Lookup lookup, Contains contains) {
  Masks written{};
  for (const auto& entry : entries) {
    if (!entry.first.isString()) continue;
    const auto& key = entry.first.getString();
    if (key.find(',') != std::string::npos) continue;
    const auto bits = lookup(key);
    if (!(bits.layoutMask || bits.visualMask || bits.textMask)) continue;
    const bool sameKey = contains(key);
    written.layoutMask |= reactDeltaBits(bits.layoutMask, current.layoutMask, sameKey);
    written.visualMask |= reactDeltaBits(bits.visualMask, current.visualMask, sameKey);
    written.textMask |= reactDeltaBits(bits.textMask, current.textMask, sameKey);
  }
  return written;
}

// CSS visibility and React opacity share a single native opacity field.
inline uint64_t opacityBaselineMask(uint64_t mask) noexcept {
  return (mask & NUC_RN_VISUAL_OPACITY) ? mask | NUC_RN_VISUAL_VISIBILITY : mask;
}

template <typename State, typename Masks>
Masks staleCloneMasks(
    const State& css, const Masks& old, const Masks& next, uint32_t kind,
    bool tracked, bool builtIn) noexcept {
  // A descendant selector or inherited text can reach a host that never
  // registered metadata. Only infer style ownership on known RN hosts.
  const bool textHost = kind == NUC_RN_KIND_TEXT || kind == NUC_RN_KIND_TEXT_SPAN ||
      (builtIn && kind == NUC_RN_KIND_TEXT_INPUT);
  const bool standardHost = textHost || kind == NUC_RN_KIND_VIEW || kind == NUC_RN_KIND_CSS_VIEW ||
      kind == NUC_RN_KIND_SCROLL_VIEW || kind == NUC_RN_KIND_IMAGE;
  if (!tracked && !(builtIn && standardHost)) return {};
  // YogaBlock may have suppressed an untracked React flex item.
  const auto untrackedFlex = tracked ? 0 : kYogaBlockChildFlexItemMask;
  return {
      staleCloneMask(css.everLayoutMask, css.appliedLayoutMask, old.layoutMask,
                     next.layoutMask | untrackedFlex),
      staleCloneMask(css.everVisualMask, css.appliedVisualMask, opacityBaselineMask(old.visualMask),
                     opacityBaselineMask(next.visualMask) | kReactPropVisualMask),
      staleCloneMask(css.everTextMask, css.appliedTextMask, old.textMask,
                     next.textMask | (textHost ? kReactPropTextMask : ~0ull))};
}

// A typed comparison cannot rule out an Android raw setter or a separate
// shorthand, flex suppression or RTL projection. Keep those resets pending.
template <typename Masks>
Masks comparableCloneFields(Masks stale, const Masks& raw) noexcept {
  stale.layoutMask &= ~(raw.layoutMask | kCssViewPaddingOrBorderMask | kGapAxesMask |
                        kYogaBlockChildFlexItemMask);
  stale.visualMask &= ~(opacityBaselineMask(raw.visualMask) | kBorderColorSidesMask);
  stale.textMask &= ~raw.textMask;
  return stale;
}

// A matching old tree already owns its delta even when an unstyled node
// has no previous CSS clone. Never infer fresh input from reapply alone.
template <typename Node, typename Props>
bool hasFreshReactProps(bool reactUpdatedProps, const Node& oldNode, const Props& incoming) {
  return reactUpdatedProps && (!oldNode || oldNode->getProps() != incoming);
}

// A full CSS reapply can be triggered by metadata or state alone. Android
// must not replay a previous React delta in that case.
template <typename Object>
void prepareAndroidRawDelta(
    Object& dst, const Object& incoming, bool freshReactProps, bool copiedSource) {
  if (!freshReactProps || !incoming.isObject()) {
    dst = Object::object();
  } else if (!copiedSource) {
    dst = incoming;
  }
}

// Forces block-equivalent Yoga column container properties (`flex-direction: column`,
// `flex-wrap: nowrap`, `justify-content: flex-start`, `align-items: stretch`,
// `align-content: flex-start`, `row-gap: 0`, `column-gap: 0`) on a `YogaBlock` `<CssView>`,
// overriding both CSS and inline flex-container properties (which are no-ops in CSS block layout).
inline void applyYogaBlockContainerOverrides(
    NucRnStylePatch& patch,
    uint64_t& effPresentLayout,
    uint64_t& effChangedLayout,
    uint64_t& effResetLayout,
    uint64_t& restoredToInlineLayout,
    uint64_t prevAppliedLayout,
    uint64_t effInlineLayoutMask,
    bool modeChanged) noexcept {
  patch.flex_direction = NUC_RN_FLEX_DIR_COLUMN;
  patch.flex_wrap = NUC_RN_FLEX_WRAP_NOWRAP;
  patch.justify_content = NUC_RN_JUSTIFY_FLEX_START;
  patch.align_items = NUC_RN_ALIGN_ITEMS_STRETCH;
  patch.align_content = NUC_RN_ALIGN_CONTENT_FLEX_START;
  patch.row_gap = NucRnDim{0.0f, NUC_RN_DIM_PT, {0, 0, 0}};
  patch.column_gap = NucRnDim{0.0f, NUC_RN_DIM_PT, {0, 0, 0}};
  patch.present_layout_mask |= kYogaBlockContainerMask;
  if (patch.style_hash != 0) {
    patch.style_hash ^= 0xd1b54a32d192ed03ULL;
  }

  const uint64_t needWrite = modeChanged
      ? kYogaBlockContainerMask
      : (kYogaBlockContainerMask &
         (~prevAppliedLayout | patch.changed_layout_mask | patch.reset_layout_mask |
          effInlineLayoutMask));
  effPresentLayout |= kYogaBlockContainerMask;
  effChangedLayout |= needWrite;
  effResetLayout =
      ((effResetLayout & ~kYogaBlockContainerMask) |
       (prevAppliedLayout & ~effPresentLayout)) &
      ~effInlineLayoutMask;
  restoredToInlineLayout &= ~kYogaBlockContainerMask;
}

// Suppresses flex-item Yoga properties (`flexGrow=0, flexShrink=0, flexBasis=auto, alignSelf=auto`)
// on any direct child of a `YogaBlock` container so CSS block children (including `<ScrollView>`
// with RN's default `flexGrow: 1, flexShrink: 1` or inline `style={{ flex: 1 }}`) never grow,
// shrink, or self-align under Yoga's column container. Does not mutate `baselineProps`: when the
// parent transitions `block -> flex` or the child is reparented, previously suppressed bits are
// restored from `baselineProps`.
//
// Returns `true` when `patch` was mutated for active suppression.
inline bool applyYogaBlockChildSuppression(
    bool parentIsYogaBlock,
    bool hasBaselineFlexItem,
    NucRnStylePatch& patch,
    uint64_t& effPresentLayout,
    uint64_t& effChangedLayout,
    uint64_t& effResetLayout,
    uint64_t& restoredToInlineLayout,
    uint64_t prevAppliedLayout,
    uint64_t effInlineLayoutMask) noexcept {
  if (parentIsYogaBlock) {
    const bool anyFlexItemPresent =
        hasBaselineFlexItem ||
        ((patch.present_layout_mask & kYogaBlockChildFlexItemMask) != 0) ||
        ((effInlineLayoutMask & kYogaBlockChildFlexItemMask) != 0) ||
        ((prevAppliedLayout & kYogaBlockChildFlexItemMask) != 0);
    if (!anyFlexItemPresent) {
      return false;
    }
    patch.flex_grow = 0.0f;
    patch.flex_shrink = 0.0f;
    patch.flex_basis = NucRnDim{0.0f, NUC_RN_DIM_AUTO, {0, 0, 0}};
    patch.align_self = NUC_RN_ALIGN_SELF_AUTO;
    patch.present_layout_mask |= kYogaBlockChildFlexItemMask;
    if (patch.style_hash != 0) {
      patch.style_hash ^= 0x94d049bb133111ebULL;
    }

    const uint64_t needWrite = kYogaBlockChildFlexItemMask &
        (~prevAppliedLayout | patch.changed_layout_mask | patch.reset_layout_mask |
         effInlineLayoutMask | (hasBaselineFlexItem ? kYogaBlockChildFlexItemMask : 0ULL));
    effPresentLayout |= kYogaBlockChildFlexItemMask;
    effChangedLayout |= needWrite;
    effResetLayout &= ~kYogaBlockChildFlexItemMask;
    restoredToInlineLayout &= ~kYogaBlockChildFlexItemMask;
    return true;
  }

  // Parent is NOT `YogaBlock`: restore any previously suppressed flex-item bits back to baseline.
  const uint64_t droppedSuppressed =
      (prevAppliedLayout & kYogaBlockChildFlexItemMask) & ~effPresentLayout;
  if (droppedSuppressed != 0) {
    if (hasBaselineFlexItem) {
      restoredToInlineLayout |= droppedSuppressed;
      effResetLayout &= ~droppedSuppressed;
    } else {
      effResetLayout |= (droppedSuppressed & ~effInlineLayoutMask);
    }
  }
  return false;
}

} // namespace nucss::rnlite
