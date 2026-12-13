#import "CssViewComponentView.h"

#import <QuartzCore/QuartzCore.h>
#import <UIKit/UIKit.h>

#import <React/RCTConversions.h>
#import <React/RCTFabricComponentsPlugins.h>
#ifdef RCT_DYNAMIC_FRAMEWORKS
#import <React/RCTComponentViewFactory.h>
#endif

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <memory>
#include <variant>
#include <vector>

#include <react/renderer/graphics/BoxShadow.h>
#include <react/renderer/graphics/Color.h>
#include <react/renderer/graphics/Filter.h>
#include <yoga/Yoga.h>

#include "CssViewComponentDescriptor.h"
#include "CssViewShadowNode.h"
#include "CssViewState.h"
#include "NucRnMotionStats.h"

#if __has_include(<NucssRn/NucssRn-Swift.h>)
#import <NucssRn/NucssRn-Swift.h>
#elif __has_include("NucssRn-Swift.h")
#import "NucssRn-Swift.h"
#else
// Forward declaration for standalone ObjC++ syntax checks when CocoaPods Swift header generation
// has not run. Exact signature matches `packages/rn/ios/NucRnCssPaintBridge.swift`.
@interface NucRnCssPaintBridge : NSObject
+ (void)configureHost;
+ (uint8_t)applyPaint:(UIView *)view bytes:(const uint8_t *)bytes length:(NSInteger)length;
+ (void)setInlineBytes:(UIView *)view bytes:(const uint8_t *)bytes length:(NSInteger)length;
+ (void)applyMotion:(UIView *)view bytes:(const uint8_t *)bytes length:(NSInteger)length;
+ (void)resized:(UIView *)view;
+ (void)reconcileHostLayer:(UIView *)view;
+ (void)orderDecorations:(UIView *)view;
+ (void)traitsChanged:(UIView *)view;
+ (void)reset:(UIView *)view;
@end
#endif

using namespace facebook::react;

@interface RCTViewComponentView (NucCssInvalidateLayer)
- (void)invalidateLayer;
@end

namespace {

// Wire codes matching `native/paint/ios/Paint/Codes.swift` and `WireValues.swift`.
constexpr uint16_t kSidOverflowX = 32;
constexpr uint16_t kSidBackgroundColor = 39;
constexpr uint16_t kSidOpacity = 40;
constexpr uint16_t kSidBorderTopWidth = 41;
constexpr uint16_t kSidBorderRightWidth = 42;
constexpr uint16_t kSidBorderBottomWidth = 43;
constexpr uint16_t kSidBorderLeftWidth = 44;
constexpr uint16_t kSidBorderTopColor = 45;
constexpr uint16_t kSidBorderRightColor = 46;
constexpr uint16_t kSidBorderBottomColor = 47;
constexpr uint16_t kSidBorderLeftColor = 48;
constexpr uint16_t kSidBorderTopLeftRadius = 49;
constexpr uint16_t kSidBorderTopRightRadius = 50;
constexpr uint16_t kSidBorderBottomRightRadius = 51;
constexpr uint16_t kSidBorderBottomLeftRadius = 52;
constexpr uint16_t kSidTransform = 59;
constexpr uint16_t kSidBoxShadow = 76;
constexpr uint16_t kSidOverflowY = 82;
constexpr uint16_t kSidBorderTopStyle = 89;
constexpr uint16_t kSidBorderRightStyle = 90;
constexpr uint16_t kSidBorderBottomStyle = 91;
constexpr uint16_t kSidBorderLeftStyle = 92;
constexpr uint16_t kSidOutlineWidth = 93;
constexpr uint16_t kSidOutlineStyle = 94;
constexpr uint16_t kSidOutlineColor = 95;
constexpr uint16_t kSidOutlineOffset = 96;
constexpr uint16_t kSidFilter = 99;
constexpr uint16_t kSidMixBlendMode = 101;

constexpr uint8_t kTagNumber = 1;
constexpr uint8_t kTagKeyword = 3;
constexpr uint8_t kTagRgba = 4;
constexpr uint8_t kTagShadows = 11;
constexpr uint8_t kTagTransform3 = 17;
constexpr uint8_t kTagFilters = 22;

inline void pushU8(std::vector<uint8_t> &b, uint8_t v)
{
  b.push_back(v);
}

inline void pushU16(std::vector<uint8_t> &b, uint16_t v)
{
  b.push_back(static_cast<uint8_t>(v & 0xFFu));
  b.push_back(static_cast<uint8_t>((v >> 8) & 0xFFu));
}

inline void pushF32(std::vector<uint8_t> &b, float v)
{
  uint32_t bits = 0;
  std::memcpy(&bits, &v, sizeof(bits));
  b.push_back(static_cast<uint8_t>(bits & 0xFFu));
  b.push_back(static_cast<uint8_t>((bits >> 8) & 0xFFu));
  b.push_back(static_cast<uint8_t>((bits >> 16) & 0xFFu));
  b.push_back(static_cast<uint8_t>((bits >> 24) & 0xFFu));
}

inline uint8_t clampByte(float c) noexcept
{
  if (!std::isfinite(c) || c <= 0.0f) {
    return 0;
  }
  if (c >= 1.0f) {
    return 255;
  }
  return static_cast<uint8_t>(std::lround(c * 255.0f));
}

inline void pushRgbaValue(std::vector<uint8_t> &b, const SharedColor &col, float alphaMul = 1.0f)
{
  const auto comps = colorComponentsFromColor(col);
  pushU8(b, kTagRgba);
  pushU8(b, clampByte(comps.red));
  pushU8(b, clampByte(comps.green));
  pushU8(b, clampByte(comps.blue));
  pushU8(b, clampByte(comps.alpha * alphaMul));
}

inline void pushNumberRecord(std::vector<uint8_t> &b, uint16_t sid, float v)
{
  pushU16(b, sid);
  pushU8(b, kTagNumber);
  pushF32(b, v);
}

inline void pushKeywordRecord(std::vector<uint8_t> &b, uint16_t sid, uint16_t code)
{
  pushU16(b, sid);
  pushU8(b, kTagKeyword);
  pushU16(b, code);
}

inline void pushRgbaRecord(std::vector<uint8_t> &b, uint16_t sid, const SharedColor &col)
{
  pushU16(b, sid);
  pushRgbaValue(b, col);
}

inline uint16_t mapBorderStyleCode(BorderStyle s) noexcept
{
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

inline uint16_t mapOutlineStyleCode(OutlineStyle s) noexcept
{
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

inline uint16_t mapBlendModeCode(BlendMode m) noexcept
{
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
    case BlendMode::Normal:
    default: return 0;
  }
}

inline NSString *mapBlendModeCompositingFilter(BlendMode m) noexcept
{
  switch (m) {
    case BlendMode::Multiply: return @"multiplyBlendMode";
    case BlendMode::Screen: return @"screenBlendMode";
    case BlendMode::Overlay: return @"overlayBlendMode";
    case BlendMode::Darken: return @"darkenBlendMode";
    case BlendMode::Lighten: return @"lightenBlendMode";
    case BlendMode::ColorDodge: return @"colorDodgeBlendMode";
    case BlendMode::ColorBurn: return @"colorBurnBlendMode";
    case BlendMode::HardLight: return @"hardLightBlendMode";
    case BlendMode::SoftLight: return @"softLightBlendMode";
    case BlendMode::Difference: return @"differenceBlendMode";
    case BlendMode::Exclusion: return @"exclusionBlendMode";
    case BlendMode::Hue: return @"hueBlendMode";
    case BlendMode::Saturation: return @"saturationBlendMode";
    case BlendMode::Color: return @"colorBlendMode";
    case BlendMode::Luminosity: return @"luminosityBlendMode";
    case BlendMode::PlusLighter: return @"linearDodgeBlendMode";
    case BlendMode::Normal:
    default: return nil;
  }
}

// Resolves Yoga border width for a physical side respecting RTL and Yoga precedence:
// logical (`Start`/`End`) > physical (`Left`/`Right`) > axis (`Horizontal`/`Vertical`) > `All`.
inline facebook::yoga::StyleLength resolveYogaBorderEdge(
    const facebook::yoga::Style &ys,
    facebook::yoga::Edge physical,
    facebook::yoga::Edge logical,
    facebook::yoga::Edge axis) noexcept
{
  const auto logVal = ys.border(logical);
  if (logVal.isDefined()) {
    return logVal;
  }
  const auto physVal = ys.border(physical);
  if (physVal.isDefined()) {
    return physVal;
  }
  const auto axisVal = ys.border(axis);
  if (axisVal.isDefined()) {
    return axisVal;
  }
  return ys.border(facebook::yoga::Edge::All);
}

// Encodes all active React Native inline visual properties on `vp` into `css-paint` wire records
// for the single `CssPaint` painter (`ViewPaint.setInline`). Keeps the exact same property set as
// `NucRnCommitHook.cpp::extractInlineLayoutFromViewProps` so Rust filtering and iOS painting never drift.
void encodeInlineVisualsFromViewProps(
    const ViewProps &vp,
    CGSize boundsSize,
    std::vector<uint8_t> &out,
    bool &outHasBoundsDependentInline)
{
  out.clear();
  outHasBoundsDependentInline = false;

  // m2: Check `static_cast<bool>` (not `isColorMeaningful`) so explicit `'transparent'`
  // (`rgba(0,0,0,0)`) overrides CSS `background-color` instead of falling through.
  if (static_cast<bool>(vp.backgroundColor)) {
    pushRgbaRecord(out, kSidBackgroundColor, vp.backgroundColor);
  }
  if (vp.opacity != 1.0f) {
    pushNumberRecord(out, kSidOpacity, vp.opacity);
  }

  // Border widths (per side)
  namespace yg = facebook::yoga;
  const auto &ys = vp.yogaStyle;
  const bool rtl = (ys.direction() == yg::Direction::RTL);
  const auto bwTop = resolveYogaBorderEdge(ys, yg::Edge::Top, yg::Edge::Top, yg::Edge::Vertical);
  const auto bwRight = resolveYogaBorderEdge(
      ys, yg::Edge::Right, rtl ? yg::Edge::Start : yg::Edge::End, yg::Edge::Horizontal);
  const auto bwBottom =
      resolveYogaBorderEdge(ys, yg::Edge::Bottom, yg::Edge::Bottom, yg::Edge::Vertical);
  const auto bwLeft = resolveYogaBorderEdge(
      ys, yg::Edge::Left, rtl ? yg::Edge::End : yg::Edge::Start, yg::Edge::Horizontal);

  bool hasBorderW[4] = {false, false, false, false};
  const yg::StyleLength bwSides[4] = {bwTop, bwRight, bwBottom, bwLeft};
  const uint16_t bwSids[4] = {
      kSidBorderTopWidth, kSidBorderRightWidth, kSidBorderBottomWidth, kSidBorderLeftWidth};
  for (int i = 0; i < 4; ++i) {
    if (bwSides[i].isPoints()) {
      const float v = bwSides[i].value().unwrap();
      if (std::isfinite(v) && v >= 0.0f) {
        pushNumberRecord(out, bwSids[i], v);
        hasBorderW[i] = true;
      }
    }
  }

  // Border colors (per side, honoring `all` fallback)
  const std::optional<SharedColor> bcSides[4] = {
      vp.borderColors.top.has_value() ? vp.borderColors.top : vp.borderColors.all,
      vp.borderColors.right.has_value() ? vp.borderColors.right : vp.borderColors.all,
      vp.borderColors.bottom.has_value() ? vp.borderColors.bottom : vp.borderColors.all,
      vp.borderColors.left.has_value() ? vp.borderColors.left : vp.borderColors.all,
  };
  const uint16_t bcSids[4] = {
      kSidBorderTopColor, kSidBorderRightColor, kSidBorderBottomColor, kSidBorderLeftColor};
  for (int i = 0; i < 4; ++i) {
    // m2: Encode whenever explicitly set (including `'transparent'` -> `rgba(0,0,0,0)`) so
    // `borderColor: 'transparent'` overrides CSS border color instead of falling back to `.label`.
    if (bcSides[i].has_value() && static_cast<bool>(*bcSides[i])) {
      pushRgbaRecord(out, bcSids[i], *bcSides[i]);
    }
  }

  // Border styles (per side; React Native draws solid borders implicitly when borderWidth is set)
  const std::optional<BorderStyle> bsSides[4] = {
      vp.borderStyles.top.has_value() ? vp.borderStyles.top : vp.borderStyles.all,
      vp.borderStyles.right.has_value() ? vp.borderStyles.right : vp.borderStyles.all,
      vp.borderStyles.bottom.has_value() ? vp.borderStyles.bottom : vp.borderStyles.all,
      vp.borderStyles.left.has_value() ? vp.borderStyles.left : vp.borderStyles.all,
  };
  const uint16_t bsSids[4] = {
      kSidBorderTopStyle, kSidBorderRightStyle, kSidBorderBottomStyle, kSidBorderLeftStyle};
  for (int i = 0; i < 4; ++i) {
    if (bsSides[i].has_value()) {
      pushKeywordRecord(out, bsSids[i], mapBorderStyleCode(*bsSides[i]));
    } else if (hasBorderW[i]) {
      pushKeywordRecord(out, bsSids[i], 0 /* solid */);
    }
  }

  // Border radii (per corner; `%` resolved against current view bounds)
  const std::optional<ValueUnit> brCorners[4] = {
      vp.borderRadii.topLeft.has_value() ? vp.borderRadii.topLeft : vp.borderRadii.all,
      vp.borderRadii.topRight.has_value() ? vp.borderRadii.topRight : vp.borderRadii.all,
      vp.borderRadii.bottomRight.has_value() ? vp.borderRadii.bottomRight : vp.borderRadii.all,
      vp.borderRadii.bottomLeft.has_value() ? vp.borderRadii.bottomLeft : vp.borderRadii.all,
  };
  const uint16_t brSids[4] = {
      kSidBorderTopLeftRadius,
      kSidBorderTopRightRadius,
      kSidBorderBottomRightRadius,
      kSidBorderBottomLeftRadius};
  const float minDim = static_cast<float>(std::min(boundsSize.width, boundsSize.height));
  for (int i = 0; i < 4; ++i) {
    if (!brCorners[i].has_value()) {
      continue;
    }
    const ValueUnit &vu = *brCorners[i];
    if (vu.unit == UnitType::Point && std::isfinite(vu.value)) {
      pushNumberRecord(out, brSids[i], std::max(0.0f, static_cast<float>(vu.value)));
    } else if (vu.unit == UnitType::Percent && std::isfinite(vu.value)) {
      outHasBoundsDependentInline = true;
      const float pt = std::max(0.0f, (static_cast<float>(vu.value) / 100.0f) * minDim);
      pushNumberRecord(out, brSids[i], pt);
    }
  }

  // Overflow
  if (ys.overflow() != yg::Overflow::Visible) {
    const uint16_t ovCode = (ys.overflow() == yg::Overflow::Scroll) ? 3u : 1u;
    pushKeywordRecord(out, kSidOverflowX, ovCode);
    pushKeywordRecord(out, kSidOverflowY, ovCode);
  }

  // Box shadows (CSS `boxShadow` takes priority; fallback to legacy RN `shadowColor`+`shadowOpacity`)
  if (!vp.boxShadow.empty()) {
    const size_t count = std::min<size_t>(vp.boxShadow.size(), 255u);
    pushU16(out, kSidBoxShadow);
    pushU8(out, kTagShadows);
    pushU8(out, static_cast<uint8_t>(count));
    for (size_t i = 0; i < count; ++i) {
      const auto &s = vp.boxShadow[i];
      pushF32(out, static_cast<float>(s.offsetX));
      pushF32(out, static_cast<float>(s.offsetY));
      pushF32(out, static_cast<float>(s.blurRadius));
      pushF32(out, static_cast<float>(s.spreadDistance));
      pushU8(out, s.inset ? 1u : 0u);
      if (isColorMeaningful(s.color)) {
        pushRgbaValue(out, s.color);
      } else {
        pushU8(out, kTagRgba);
        pushU8(out, 0);
        pushU8(out, 0);
        pushU8(out, 0);
        pushU8(out, 255);
      }
    }
  } else if (isColorMeaningful(vp.shadowColor) && vp.shadowOpacity > 0.0f) {
    pushU16(out, kSidBoxShadow);
    pushU8(out, kTagShadows);
    pushU8(out, 1u);
    pushF32(out, static_cast<float>(vp.shadowOffset.width));
    pushF32(out, static_cast<float>(vp.shadowOffset.height));
    // RN `shadowRadius` is CALayer gaussian sigma; CSS blur is 2 * sigma.
    pushF32(out, std::max(0.0f, static_cast<float>(vp.shadowRadius) * 2.0f));
    pushF32(out, 0.0f);
    pushU8(out, 0u);
    pushRgbaValue(out, vp.shadowColor, static_cast<float>(vp.shadowOpacity));
  }

  // Outline
  if (vp.outlineWidth > 0.0f) {
    pushNumberRecord(out, kSidOutlineWidth, static_cast<float>(vp.outlineWidth));
    pushKeywordRecord(out, kSidOutlineStyle, mapOutlineStyleCode(vp.outlineStyle));
  }
  if (isColorMeaningful(vp.outlineColor)) {
    pushRgbaRecord(out, kSidOutlineColor, vp.outlineColor);
  }
  if (vp.outlineOffset != 0.0f) {
    pushNumberRecord(out, kSidOutlineOffset, static_cast<float>(vp.outlineOffset));
  }

  // BL-a: Resolve RN 0.88 `vp.transform.operations` + `vp.transformOrigin` against current bounds
  // via `BaseViewProps::resolveTransform` (`vp.transform.matrix` stays identity for operation arrays).
  const bool hasInlineTransform =
      !vp.transform.operations.empty() || (vp.transform != Transform{});
  if (hasInlineTransform) {
    outHasBoundsDependentInline = true;
    const Transform resolved = BaseViewProps::resolveTransform(
        facebook::react::Size{
            static_cast<Float>(boundsSize.width),
            static_cast<Float>(boundsSize.height)},
        vp.transform,
        vp.transformOrigin);
    pushU16(out, kSidTransform);
    pushU8(out, kTagTransform3);
    pushU8(out, 1u);
    pushU8(out, 6u /* CssTransform3Op.matrix3d */);
    for (int i = 0; i < 16; ++i) {
      pushF32(out, static_cast<float>(resolved.matrix[i]));
    }
  }

  // Minor-1: Encode ALL `vp.filter` operations so unsupported operations emit a single `Reported.once`
  // warning via `CssPaint.report` ("Nothing is accepted silently and then ignored") and inline
  // `filter` always suppresses normal CSS `filter` from `className`.
  if (!vp.filter.empty()) {
    const size_t count = std::min<size_t>(vp.filter.size(), 255u);
    pushU16(out, kSidFilter);
    pushU8(out, kTagFilters);
    pushU8(out, static_cast<uint8_t>(count));
    for (size_t i = 0; i < count; ++i) {
      const auto &fn = vp.filter[i];
      if (fn.type == FilterType::DropShadow &&
          std::holds_alternative<DropShadowParams>(fn.parameters)) {
        const auto &ds = std::get<DropShadowParams>(fn.parameters);
        pushU8(out, 3u /* CssFilterOp.dropShadow */);
        pushF32(out, static_cast<float>(ds.offsetX));
        pushF32(out, static_cast<float>(ds.offsetY));
        pushF32(out, std::max(0.0f, static_cast<float>(ds.standardDeviation) * 2.0f));
        if (static_cast<bool>(ds.color)) {
          pushRgbaValue(out, ds.color);
        } else {
          pushU8(out, kTagRgba);
          pushU8(out, 0);
          pushU8(out, 0);
          pushU8(out, 0);
          pushU8(out, 255);
        }
      } else {
        uint8_t op = 0;
        switch (fn.type) {
          case FilterType::Blur: op = 0; break;
          case FilterType::Brightness: op = 1; break;
          case FilterType::Contrast: op = 2; break;
          case FilterType::Grayscale: op = 4; break;
          case FilterType::HueRotate: op = 5; break;
          case FilterType::Invert: op = 6; break;
          case FilterType::Opacity: op = 7; break;
          case FilterType::Saturate: op = 8; break;
          case FilterType::Sepia: op = 9; break;
          default: op = 0; break;
        }
        const float v = std::holds_alternative<Float>(fn.parameters)
            ? static_cast<float>(std::get<Float>(fn.parameters))
            : 0.0f;
        pushU8(out, op);
        pushF32(out, v);
      }
    }
  }

  // Mix blend mode
  if (vp.mixBlendMode != BlendMode::Normal) {
    pushKeywordRecord(out, kSidMixBlendMode, mapBlendModeCode(vp.mixBlendMode));
  }
  // m4: `backfaceVisibility` is applied directly to `self.layer.doubleSided` (not drawn by CssPaint).
}

} // namespace

@implementation CssViewComponentView {
  CssViewShadowNode::ConcreteState::Shared _state;
  UIColor *_cssBackgroundColor;
  id<UITraitChangeRegistration> _traitRegistration API_AVAILABLE(ios(17.0));
  uint64_t _lastPaintRev;
  uint64_t _lastMotionRev;
  BOOL _hasCssPaint;
  BOOL _inSuperUpdate;
  BOOL _hasBoundsDependentInline;
  uint8_t _cssHitMode;
  CGSize _lastLaidOutSize;
}

#ifdef RCT_DYNAMIC_FRAMEWORKS
+ (void)load
{
  [RCTComponentViewFactory.currentComponentViewFactory registerComponentViewClass:self];
}
#endif

+ (ComponentDescriptorProvider)componentDescriptorProvider
{
  return concreteComponentDescriptorProvider<CssViewComponentDescriptor>();
}

- (instancetype)initWithFrame:(CGRect)frame
{
  if (self = [super initWithFrame:frame]) {
    // Required by RCTViewComponentView::updateProps debug RCTAssert: subclasses must initialize
    // `_props` to their concrete Props type rather than base `ViewProps`.
    _props = CssViewShadowNode::defaultSharedProps();
    _cssBackgroundColor = nil;
    _lastPaintRev = 0;
    _lastMotionRev = 0;
    _hasCssPaint = NO;
    _inSuperUpdate = NO;
    _hasBoundsDependentInline = NO;
    _cssHitMode = 0;
    _lastLaidOutSize = CGSizeZero;
  }
  return self;
}

- (void)_nucEnsureTraitRegistration
{
  if (@available(iOS 17.0, *)) {
    if (_traitRegistration == nil) {
      _traitRegistration = [self
          registerForTraitChanges:@[
            UITraitUserInterfaceStyle.class,
            UITraitAccessibilityContrast.class,
          ]
                       withTarget:self
                           action:@selector(_nucRefreshCssBackgroundColor)];
    }
  }
}

// Marker queried by `NucRnCssPaintBridge` (`CssPaint.Host.onHitBlockChanged`) so `-nuc-hit` is
// enforced via `_cssHitMode` in `hitTest:withEvent:` without fighting `RCTViewComponentView` over
// `isUserInteractionEnabled`.
- (BOOL)nucCssHandlesHitMode
{
  return YES;
}

// BL-2 + BL-b: `RCTViewComponentView` overrides `setBackgroundColor:` to only stash
// `_backgroundColor` and defers writing `layer.backgroundColor` to `-[RCTViewComponentView
// invalidateLayer]`. When `_hasCssPaint && !_inSuperUpdate` (`CssPaint` is writing), resolve and
// assign `self.layer.backgroundColor` directly. When `_inSuperUpdate == YES` (`[super updateProps:]`
// is running), delegate to `[super setBackgroundColor:]` so RN's internal `_backgroundColor` stays
// up-to-date without clobbering `self.layer.backgroundColor`.
- (void)setBackgroundColor:(UIColor *)backgroundColor
{
  if (_hasCssPaint && !_inSuperUpdate) {
    _cssBackgroundColor = backgroundColor;
    self.layer.backgroundColor = backgroundColor
        ? [backgroundColor resolvedColorWithTraitCollection:self.traitCollection].CGColor
        : nil;
    return;
  }
  [super setBackgroundColor:backgroundColor];
}

- (UIColor *)backgroundColor
{
  if (_hasCssPaint && !_inSuperUpdate) {
    return _cssBackgroundColor;
  }
  return [super backgroundColor];
}

- (void)_nucRefreshCssBackgroundColor
{
  if (_hasCssPaint && _cssBackgroundColor != nil) {
    self.layer.backgroundColor =
        [_cssBackgroundColor resolvedColorWithTraitCollection:self.traitCollection].CGColor;
  }
}

// M-2: Must run strictly BEFORE setting `_hasCssPaint = YES`. Temporarily resets `_props` and
// `[super setBackgroundColor:nil]` and runs `[super invalidateLayer]` so `RCTViewComponentView`
// cleanly removes and nils all its private sublayers/ivars (`_backgroundColorLayer`,
// `_borderLayer`, `_outlineLayer`, `_boxShadowLayers`, `_filterLayer`, `_backgroundImageLayers`,
// `layer.mask`, `layer.compositingFilter`) before `CssPaint` takes ownership of `CALayer`.
- (void)_nucResetLayerForCssPaintHandoff
{
  auto savedProps = _props;
  UIColor *savedBg = [super backgroundColor];
  _props = CssViewShadowNode::defaultSharedProps();
  [super setBackgroundColor:nil];
  [super invalidateLayer];
  _props = std::move(savedProps);
  [super setBackgroundColor:savedBg];

  _cssBackgroundColor = nil;
  self.layer.backgroundColor = nil;
  self.layer.borderWidth = 0.0;
  self.layer.borderColor = nil;
  self.layer.cornerRadius = 0.0;
  self.layer.shadowOpacity = 0.0f;
  self.layer.shadowColor = nil;
  self.layer.masksToBounds = NO;
  self.layer.mask = nil;
  self.layer.compositingFilter = nil;
  self.alpha = 1.0;
  self.layer.transform = CATransform3DIdentity;
}

- (void)_nucSyncInlineVisualsToCssPaint
{
  if (!_hasCssPaint || !_props) {
    return;
  }
  const auto &viewProps = *std::static_pointer_cast<const ViewProps>(_props);
  std::vector<uint8_t> buf;
  bool hasBoundsDependent = false;
  encodeInlineVisualsFromViewProps(viewProps, self.bounds.size, buf, hasBoundsDependent);
  _hasBoundsDependentInline = hasBoundsDependent ? YES : NO;
  [NucRnCssPaintBridge setInlineBytes:self
                                bytes:buf.empty() ? nullptr : buf.data()
                               length:static_cast<NSInteger>(buf.size())];
}

- (void)_nucSyncBackfaceVisibilityFromProps
{
  if (!_props) {
    return;
  }
  const auto &vp = *std::static_pointer_cast<const ViewProps>(_props);
  self.layer.doubleSided = (vp.backfaceVisibility != BackfaceVisibility::Hidden);
}

- (void)updateProps:(const Props::Shared &)props oldProps:(const Props::Shared &)oldProps
{
  _inSuperUpdate = YES;
  [super updateProps:props oldProps:oldProps];
  _inSuperUpdate = NO;
  if (_hasCssPaint) {
    // Reconcile immediately after `super` so `CssPaint`'s baseline captures (`platformAlpha`,
    // `platformTransform`, `PlatformBox.clips`) never observe dirty values written by `super`,
    // then sync inline visual deltas and re-assert authoritative host-layer properties.
    [NucRnCssPaintBridge reconcileHostLayer:self];
    [self _nucSyncInlineVisualsToCssPaint];
    [NucRnCssPaintBridge reconcileHostLayer:self];
    [self _nucSyncBackfaceVisibilityFromProps];
  }
}

- (void)_nucResetCssPaintToNativeLayer
{
  // M-1: Transition YES -> NO: reset `CssPaint` (including `inline` and `layer.backgroundColor`),
  // hand ownership back to `RCTViewComponentView`, resync all host-layer inline props from
  // `_props`, and trigger `[super invalidateLayer]`.
  [NucRnCssPaintBridge reset:self];
  _cssBackgroundColor = nil;
  _hasCssPaint = NO;
  _hasBoundsDependentInline = NO;
  _cssHitMode = 0;
  if (_props) {
    const auto &vp = *std::static_pointer_cast<const ViewProps>(_props);
    [super setBackgroundColor:RCTUIColorFromSharedColor(vp.backgroundColor)];
    self.layer.opacity = static_cast<float>(vp.opacity);
    self.layer.transform = RCTCATransform3DFromTransformMatrix(BaseViewProps::resolveTransform(
        facebook::react::Size{
            static_cast<Float>(self.bounds.size.width),
            static_cast<Float>(self.bounds.size.height)},
        vp.transform,
        vp.transformOrigin));
    self.clipsToBounds = vp.getClipsContentToBounds();
    self.layer.doubleSided = (vp.backfaceVisibility != BackfaceVisibility::Hidden);
    UIColor *shadowColor = RCTUIColorFromSharedColor(vp.shadowColor);
    self.layer.shadowColor = shadowColor.CGColor;
    self.layer.shadowOffset = RCTCGSizeFromSize(vp.shadowOffset);
    self.layer.shadowOpacity = static_cast<float>(vp.shadowOpacity);
    self.layer.shadowRadius = static_cast<CGFloat>(vp.shadowRadius);
    self.layer.compositingFilter = mapBlendModeCompositingFilter(vp.mixBlendMode);
  }
  [super invalidateLayer];
}

- (void)updateState:(const State::Shared &)state oldState:(const State::Shared &)oldState
{
  [super updateState:state oldState:oldState];

  _state = std::static_pointer_cast<const CssViewShadowNode::ConcreteState>(state);
  if (!_state) {
    if (_hasCssPaint) {
      [self _nucResetCssPaintToNativeLayer];
    }
    _lastPaintRev = 0;
    _lastMotionRev = 0;
    return;
  }

  const CssViewState &data = _state->getData();
  bool appliedPaint = false;

  // Order is critical: deliver `motion` BEFORE `paint` so `CssPaint` captures on-screen
  // presentation values for announced transitions before the paint batch mutates model layers.
  if (data.motionRev > _lastMotionRev) {
    _lastMotionRev = data.motionRev;
    if (data.motionBytes && !data.motionBytes->empty()) {
      [NucRnCssPaintBridge applyMotion:self
                                 bytes:data.motionBytes->data()
                                length:static_cast<NSInteger>(data.motionBytes->size())];
    }
  }

  if (data.paintRev > _lastPaintRev) {
    _lastPaintRev = data.paintRev;
    if (data.paintBytes && !data.paintBytes->empty()) {
      if (!_hasCssPaint) {
        // Transition NO -> YES: tear down RN private sublayers cleanly before `CssPaint` captures
        // its baseline, then populate `ViewPaint.inline` BEFORE applying the CSS batch so
        // `InlineCascade` resolves normal vs `!important` accurately.
        [self _nucResetLayerForCssPaintHandoff];
        _hasCssPaint = YES;
        [self _nucEnsureTraitRegistration];
        [self _nucSyncInlineVisualsToCssPaint];
      }
      _cssHitMode = [NucRnCssPaintBridge applyPaint:self
                                              bytes:data.paintBytes->data()
                                             length:static_cast<NSInteger>(data.paintBytes->size())];
      appliedPaint = true;
      [self _nucSyncBackfaceVisibilityFromProps];
    } else if (_hasCssPaint) {
      [self _nucResetCssPaintToNativeLayer];
    }
  }
  if (nucss::rnlite::NucRnMotionStats::instance().isEnabled()) {
    nucss::rnlite::NucRnMotionStats::instance().recordStateUpdate(appliedPaint);
  }
}

- (void)updateLayoutMetrics:(const LayoutMetrics &)layoutMetrics
           oldLayoutMetrics:(const LayoutMetrics &)oldLayoutMetrics
{
  const bool statsOn = nucss::rnlite::NucRnMotionStats::instance().isEnabled();
  if (statsOn) {
    nucss::rnlite::NucRnMotionStats::instance().recordLayoutMetricUpdate();
  }
  _inSuperUpdate = YES;
  [super updateLayoutMetrics:layoutMetrics oldLayoutMetrics:oldLayoutMetrics];
  _inSuperUpdate = NO;

  if (_hasCssPaint) {
    const CGSize curSize = self.bounds.size;
    const bool sizeChanged =
        (std::fabs(static_cast<double>(curSize.width) - static_cast<double>(_lastLaidOutSize.width)) > 1e-3) ||
        (std::fabs(static_cast<double>(curSize.height) - static_cast<double>(_lastLaidOutSize.height)) > 1e-3);
    const bool directionChanged =
        (layoutMetrics.layoutDirection != oldLayoutMetrics.layoutDirection);
    if (sizeChanged) {
      _lastLaidOutSize = curSize;
      if (_hasBoundsDependentInline) {
        [self _nucSyncInlineVisualsToCssPaint];
      }
      [NucRnCssPaintBridge resized:self];
      if (statsOn) {
        nucss::rnlite::NucRnMotionStats::instance().recordReconcileHostLayer();
      }
      [NucRnCssPaintBridge reconcileHostLayer:self];
      [self _nucSyncBackfaceVisibilityFromProps];
    } else if (directionChanged) {
      if (statsOn) {
        nucss::rnlite::NucRnMotionStats::instance().recordReconcileHostLayer();
      }
      [NucRnCssPaintBridge reconcileHostLayer:self];
    }
  }
}

- (void)didAddSubview:(UIView *)subview
{
  [super didAddSubview:subview];
  if (_hasCssPaint) {
    [NucRnCssPaintBridge orderDecorations:self];
  }
}

- (void)invalidateLayer
{
  if (_hasCssPaint) {
    // BL-1: Single painter (`CssPaint`) owns `CALayer` whenever CSS paint is active (both CSS
    // properties and React inline visual properties via `ViewPaint.setInline`). Never run
    // `[super invalidateLayer]` here so RN never clobbers `CssPaint` layers or active transitions.
    return;
  }
  [super invalidateLayer];
}

- (UIView *)hitTest:(CGPoint)point withEvent:(UIEvent *)event
{
  // CssHit.notSubtree (bit 1 = 2): neither this view nor its subtree takes touches.
  if ((_cssHitMode & 2u) != 0u) {
    return nil;
  }
  // CssHit.notSelf (bit 0 = 1): pass through self, allow subviews (`pointer-events: box-none`).
  if ((_cssHitMode & 1u) != 0u) {
    UIView *hit = [super hitTest:point withEvent:event];
    return (hit == self) ? nil : hit;
  }
  return [super hitTest:point withEvent:event];
}

#if !defined(__IPHONE_17_0) || __IPHONE_OS_VERSION_MIN_REQUIRED < __IPHONE_17_0
- (void)traitCollectionDidChange:(UITraitCollection *)previousTraitCollection
{
  [super traitCollectionDidChange:previousTraitCollection];
  if (@available(iOS 17.0, *)) {
    return;
  }
  if (_hasCssPaint) {
    [self _nucRefreshCssBackgroundColor];
    [NucRnCssPaintBridge traitsChanged:self];
  }
}
#endif

- (void)prepareForRecycle
{
  if (_hasCssPaint || _lastPaintRev > 0 || _lastMotionRev > 0) {
    [NucRnCssPaintBridge reset:self];
  }
  _cssBackgroundColor = nil;
  _lastPaintRev = 0;
  _lastMotionRev = 0;
  _hasCssPaint = NO;
  _inSuperUpdate = NO;
  _hasBoundsDependentInline = NO;
  _cssHitMode = 0;
  _lastLaidOutSize = CGSizeZero;
  _state.reset();
  [super prepareForRecycle];
}

@end

extern "C" Class<RCTComponentViewProtocol> NucCssViewCls(void)
{
  return CssViewComponentView.class;
}
