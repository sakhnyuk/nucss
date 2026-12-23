#include "NucRnPropsFastPath.h"
#include "NucRnRegistry.h"
#include "NucRnBlendMode.h"
#include "NucRnCssViewLogic.h"

#include <array>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <limits>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <typeinfo>

#include <folly/dynamic.h>
#include <react/featureflags/ReactNativeFeatureFlags.h>
#include <react/renderer/components/text/ParagraphProps.h>
#include <react/renderer/components/text/TextProps.h>
#include <react/renderer/components/view/ViewProps.h>
#include <react/renderer/core/ComponentDescriptor.h>
#include <react/renderer/core/PropsParserContext.h>
#include <react/renderer/core/RawProps.h>
#include <react/renderer/graphics/BoxShadow.h>
#include <react/renderer/graphics/Color.h>
#include <react/renderer/graphics/Filter.h>
#include <react/renderer/graphics/Transform.h>

#if __has_include(<react/renderer/components/textinput/BaseTextInputProps.h>)
#define NUC_RN_HAS_BASE_TEXT_INPUT_PROPS 1
#include <react/renderer/components/textinput/BaseTextInputProps.h>
#endif

#ifdef NUC_RN_FULL
#include "CssViewProps.h"
#ifdef __ANDROID__
#include "CssViewShadowNode.h"
#endif
#endif

namespace nucss::rnlite {

namespace {

using namespace facebook::react;

constexpr uint64_t kFastPathLayoutMask =
    NUC_RN_LAYOUT_DISPLAY |
    NUC_RN_LAYOUT_POSITION |
    NUC_RN_LAYOUT_FLEX_DIRECTION |
    NUC_RN_LAYOUT_FLEX_WRAP |
    NUC_RN_LAYOUT_JUSTIFY_CONTENT |
    NUC_RN_LAYOUT_ALIGN_ITEMS |
    NUC_RN_LAYOUT_ALIGN_SELF |
    NUC_RN_LAYOUT_ALIGN_CONTENT |
    NUC_RN_LAYOUT_FLEX_GROW |
    NUC_RN_LAYOUT_FLEX_SHRINK |
    NUC_RN_LAYOUT_FLEX_BASIS |
    NUC_RN_LAYOUT_ROW_GAP |
    NUC_RN_LAYOUT_COLUMN_GAP |
    NUC_RN_LAYOUT_WIDTH |
    NUC_RN_LAYOUT_HEIGHT |
    NUC_RN_LAYOUT_MIN_WIDTH |
    NUC_RN_LAYOUT_MIN_HEIGHT |
    NUC_RN_LAYOUT_MAX_WIDTH |
    NUC_RN_LAYOUT_MAX_HEIGHT |
    NUC_RN_LAYOUT_ASPECT_RATIO |
    NUC_RN_LAYOUT_PADDING_TOP |
    NUC_RN_LAYOUT_PADDING_RIGHT |
    NUC_RN_LAYOUT_PADDING_BOTTOM |
    NUC_RN_LAYOUT_PADDING_LEFT |
    NUC_RN_LAYOUT_MARGIN_TOP |
    NUC_RN_LAYOUT_MARGIN_RIGHT |
    NUC_RN_LAYOUT_MARGIN_BOTTOM |
    NUC_RN_LAYOUT_MARGIN_LEFT |
    NUC_RN_LAYOUT_TOP |
    NUC_RN_LAYOUT_RIGHT |
    NUC_RN_LAYOUT_BOTTOM |
    NUC_RN_LAYOUT_LEFT |
    NUC_RN_LAYOUT_OVERFLOW |
    NUC_RN_LAYOUT_DIRECTION |
    NUC_RN_LAYOUT_Z_INDEX |
    NUC_RN_LAYOUT_BOX_SIZING |
    NUC_RN_LAYOUT_BORDER_TOP_WIDTH |
    NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH |
    NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH |
    NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;

constexpr uint64_t kFastPathVisualMask =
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
    NUC_RN_VISUAL_POINTER_EVENTS |
    NUC_RN_VISUAL_BACKFACE_VISIBILITY |
    NUC_RN_VISUAL_OUTLINE_COLOR |
    NUC_RN_VISUAL_OUTLINE_WIDTH |
    NUC_RN_VISUAL_OUTLINE_STYLE |
    NUC_RN_VISUAL_OUTLINE_OFFSET |
    NUC_RN_VISUAL_VISIBILITY |
    NUC_RN_VISUAL_MIX_BLEND_MODE;

constexpr uint64_t kFastPathTextMask =
    NUC_RN_TEXT_COLOR |
    NUC_RN_TEXT_FONT_FAMILY |
    NUC_RN_TEXT_FONT_SIZE |
    NUC_RN_TEXT_FONT_WEIGHT |
    NUC_RN_TEXT_FONT_STYLE |
    NUC_RN_TEXT_LINE_HEIGHT |
    NUC_RN_TEXT_LETTER_SPACING |
    NUC_RN_TEXT_TEXT_ALIGN |
    NUC_RN_TEXT_TEXT_TRANSFORM |
    NUC_RN_TEXT_TEXT_DECORATION_LINE |
    NUC_RN_TEXT_TEXT_DECORATION_COLOR |
    NUC_RN_TEXT_TEXT_DECORATION_STYLE |
    NUC_RN_TEXT_TEXT_SHADOW |
    NUC_RN_TEXT_LINE_CLAMP |
    NUC_RN_TEXT_TEXT_OVERFLOW |
    NUC_RN_TEXT_TEXT_WRAP_MODE;

constexpr uint64_t kFastPathTextSpanMask =
    NUC_RN_TEXT_COLOR |
    NUC_RN_TEXT_FONT_FAMILY |
    NUC_RN_TEXT_FONT_SIZE |
    NUC_RN_TEXT_FONT_WEIGHT |
    NUC_RN_TEXT_FONT_STYLE |
    NUC_RN_TEXT_LINE_HEIGHT |
    NUC_RN_TEXT_LETTER_SPACING |
    NUC_RN_TEXT_TEXT_ALIGN |
    NUC_RN_TEXT_TEXT_TRANSFORM |
    NUC_RN_TEXT_TEXT_DECORATION_LINE |
    NUC_RN_TEXT_TEXT_DECORATION_COLOR |
    NUC_RN_TEXT_TEXT_DECORATION_STYLE |
    NUC_RN_TEXT_TEXT_SHADOW;

inline SharedColor makeSharedColor(uint32_t argb, FastPathCommitCache& cache) {
#ifdef __ANDROID__
  (void)cache;
  // Android Color is int32_t (0xAARRGGBB): single register, zero heap allocations.
  return SharedColor(static_cast<Color>(static_cast<int32_t>(argb)));
#else
  auto it = cache.colorCache.find(argb);
  if (it != cache.colorCache.end()) {
    return it->second;
  }
  const uint8_t a = static_cast<uint8_t>((argb >> 24) & 0xffu);
  const uint8_t r = static_cast<uint8_t>((argb >> 16) & 0xffu);
  const uint8_t g = static_cast<uint8_t>((argb >> 8) & 0xffu);
  const uint8_t b = static_cast<uint8_t>(argb & 0xffu);
  SharedColor color = colorFromRGBA(r, g, b, a);
  cache.colorCache.emplace(argb, color);
  return color;
#endif
}

inline std::optional<ValueUnit> makeRadiusValueUnit(const NucRnDim& dim) {
  switch (dim.unit) {
    case NUC_RN_DIM_PT:
      return ValueUnit(dim.value, UnitType::Point);
    case NUC_RN_DIM_PERCENT:
      return ValueUnit(dim.value, UnitType::Percent);
    default:
      return std::nullopt;
  }
}

inline BorderStyle mapBorderStyle(uint8_t v) {
  switch (v) {
    case NUC_RN_BORDER_STYLE_DOTTED:
      return BorderStyle::Dotted;
    case NUC_RN_BORDER_STYLE_DASHED:
      return BorderStyle::Dashed;
    default:
      return BorderStyle::Solid;
  }
}

inline OutlineStyle mapOutlineStyle(uint8_t v) {
  switch (v) {
    case NUC_RN_BORDER_STYLE_DOTTED:
      return OutlineStyle::Dotted;
    case NUC_RN_BORDER_STYLE_DASHED:
      return OutlineStyle::Dashed;
    default:
      return OutlineStyle::Solid;
  }
}

inline PointerEventsMode mapPointerEvents(uint8_t v) {
  switch (v) {
    case NUC_RN_POINTER_EVENTS_NONE:
      return PointerEventsMode::None;
    case NUC_RN_POINTER_EVENTS_BOX_NONE:
      return PointerEventsMode::BoxNone;
    case NUC_RN_POINTER_EVENTS_BOX_ONLY:
      return PointerEventsMode::BoxOnly;
    default:
      return PointerEventsMode::Auto;
  }
}

inline BackfaceVisibility mapBackfaceVisibility(uint8_t v) {
  return (v == NUC_RN_BACKFACE_HIDDEN) ? BackfaceVisibility::Hidden : BackfaceVisibility::Visible;
}

inline FontWeight mapFontWeight(uint16_t w) {
  if (w <= 150) return FontWeight::Weight100;
  if (w <= 250) return FontWeight::Weight200;
  if (w <= 350) return FontWeight::Weight300;
  if (w <= 450) return FontWeight::Weight400;
  if (w <= 550) return FontWeight::Weight500;
  if (w <= 650) return FontWeight::Weight600;
  if (w <= 750) return FontWeight::Weight700;
  if (w <= 850) return FontWeight::Weight800;
  return FontWeight::Weight900;
}

inline FontStyle mapFontStyle(uint8_t s) {
  switch (s) {
    case NUC_RN_FONT_STYLE_ITALIC:
      return FontStyle::Italic;
    case NUC_RN_FONT_STYLE_OBLIQUE:
      return FontStyle::Oblique;
    default:
      return FontStyle::Normal;
  }
}

inline TextAlignment mapTextAlign(uint8_t a) {
  switch (a) {
    case NUC_RN_TEXT_ALIGN_LEFT: return TextAlignment::Left;
    case NUC_RN_TEXT_ALIGN_RIGHT: return TextAlignment::Right;
    case NUC_RN_TEXT_ALIGN_CENTER: return TextAlignment::Center;
    case NUC_RN_TEXT_ALIGN_JUSTIFY: return TextAlignment::Justified;
    default: return TextAlignment::Natural;
  }
}

inline TextTransform mapTextTransform(uint8_t t) {
  switch (t) {
    case NUC_RN_TEXT_TRANSFORM_UPPERCASE: return TextTransform::Uppercase;
    case NUC_RN_TEXT_TRANSFORM_LOWERCASE: return TextTransform::Lowercase;
    case NUC_RN_TEXT_TRANSFORM_CAPITALIZE: return TextTransform::Capitalize;
    default: return TextTransform::None;
  }
}

inline TextDecorationLineType mapTextDecorationLine(uint8_t v) {
  const bool u = (v & NUC_RN_TEXT_DECORATION_LINE_UNDERLINE) != 0;
  const bool s = (v & NUC_RN_TEXT_DECORATION_LINE_LINE_THROUGH) != 0;
  if (u && s) return TextDecorationLineType::UnderlineStrikethrough;
  if (u) return TextDecorationLineType::Underline;
  if (s) return TextDecorationLineType::Strikethrough;
  return TextDecorationLineType::None;
}

inline TextDecorationStyle mapTextDecorationStyle(uint8_t v) {
  switch (v) {
    case NUC_RN_TEXT_DECORATION_STYLE_DOUBLE: return TextDecorationStyle::Double;
    case NUC_RN_TEXT_DECORATION_STYLE_DOTTED: return TextDecorationStyle::Dotted;
    case NUC_RN_TEXT_DECORATION_STYLE_DASHED: return TextDecorationStyle::Dashed;
    default: return TextDecorationStyle::Solid;
  }
}

#ifdef RN_SERIALIZABLE_STATE
enum class AndroidRawPropsMode : uint8_t {
  Props20Exclusive, // Mode A: getDiffProps reads C++ fields directly -> 0 folly::dynamic allocs!
  AccumulatedProps, // Mode B: keep accumulated rawProps and patch changed/reset keys
  DeltaRawProps,    // Mode C: default RN 0.88.2 OSS Android -> fresh tiny delta object
};

inline AndroidRawPropsMode detectAndroidRawPropsMode() {
#ifdef __ANDROID__
  const bool recon = ReactNativeFeatureFlags::enablePropsUpdateReconciliationAndroid();
  const bool excl = ReactNativeFeatureFlags::enableExclusivePropsUpdateAndroid();
  const bool accum = ReactNativeFeatureFlags::enableAccumulatedUpdatesInRawPropsAndroid();
  if (recon && excl && accum) {
    return AndroidRawPropsMode::Props20Exclusive;
  }
  if (accum) {
    return AndroidRawPropsMode::AccumulatedProps;
  }
  return AndroidRawPropsMode::DeltaRawProps;
#else
  return AndroidRawPropsMode::Props20Exclusive;
#endif
}

inline int64_t packColorInt(uint32_t argb) {
  return static_cast<int64_t>(static_cast<int32_t>(argb));
}

inline void writeRadiusDynamic(folly::dynamic& raw, const char* key, const NucRnDim& dim) {
  if (dim.unit == NUC_RN_DIM_PT) {
    raw[key] = static_cast<double>(dim.value);
  } else if (dim.unit == NUC_RN_DIM_PERCENT) {
    char buf[48];
    std::snprintf(buf, sizeof(buf), "%.6g%%", static_cast<double>(dim.value));
    raw[key] = std::string(buf);
  }
}

inline void resetRawKey(
    folly::dynamic& raw,
    const folly::dynamic* baselineRaw,
    const char* key) {
  if (baselineRaw != nullptr && baselineRaw->isObject()) {
    auto it = baselineRaw->find(key);
    if (it != baselineRaw->items().end()) {
      raw[key] = it->second;
      return;
    }
  }
  raw[key] = nullptr;
}

inline void resetRawColorKey(
    folly::dynamic& raw,
    const folly::dynamic* baselineRaw,
    const char* key,
    const SharedColor& baseCol,
    const char* shorthandKey) {
  if (baselineRaw != nullptr && baselineRaw->isObject()) {
    auto it = baselineRaw->find(key);
    if (it != baselineRaw->items().end()) {
      raw[key] = it->second;
      return;
    }
    if (shorthandKey != nullptr) {
      auto sit = baselineRaw->find(shorthandKey);
      if (sit != baselineRaw->items().end()) {
        raw[key] = sit->second;
        return;
      }
    }
  }
  if (isColorMeaningful(baseCol)) {
    const auto comps = colorComponentsFromColor(baseCol);
    auto toByte = [](float c) -> uint32_t {
      const float clamped = c < 0.0f ? 0.0f : (c > 1.0f ? 1.0f : c);
      return static_cast<uint32_t>(clamped * 255.0f + 0.5f);
    };
    const uint32_t argb =
        (toByte(comps.alpha) << 24) |
        (toByte(comps.red) << 16) |
        (toByte(comps.green) << 8) |
        toByte(comps.blue);
    raw[key] = packColorInt(argb);
    return;
  }
  raw[key] = nullptr;
}

inline void resetRawRadiusKey(
    folly::dynamic& raw,
    const folly::dynamic* baselineRaw,
    const char* key,
    const std::optional<ValueUnit>& corner,
    const std::optional<ValueUnit>& allCorner) {
  if (baselineRaw != nullptr && baselineRaw->isObject()) {
    auto it = baselineRaw->find(key);
    if (it != baselineRaw->items().end()) {
      raw[key] = it->second;
      return;
    }
    auto sit = baselineRaw->find("borderRadius");
    if (sit != baselineRaw->items().end()) {
      raw[key] = sit->second;
      return;
    }
  }
  const auto& resolved = corner.has_value() ? corner : allCorner;
  if (resolved.has_value()) {
    if (resolved->unit == UnitType::Point) {
      raw[key] = static_cast<double>(resolved->value);
      return;
    }
    if (resolved->unit == UnitType::Percent) {
      char buf[48];
      std::snprintf(buf, sizeof(buf), "%.6g%%", static_cast<double>(resolved->value));
      raw[key] = std::string(buf);
      return;
    }
  }
  raw[key] = nullptr;
}

inline void copyOrEraseRawKey(
    folly::dynamic& dstRaw,
    const folly::dynamic* srcRaw,
    const char* key) {
  if (srcRaw != nullptr && srcRaw->isObject()) {
    auto it = srcRaw->find(key);
    if (it != srcRaw->items().end()) {
      dstRaw[key] = it->second;
      return;
    }
  }
  dstRaw.erase(key);
}

inline const char* lineStyleStr(uint8_t v) {
  switch (v) {
    case NUC_RN_BORDER_STYLE_DOTTED: return "dotted";
    case NUC_RN_BORDER_STYLE_DASHED: return "dashed";
    default: return "solid";
  }
}

inline const char* pointerEventsStr(uint8_t v) {
  switch (v) {
    case NUC_RN_POINTER_EVENTS_NONE: return "none";
    case NUC_RN_POINTER_EVENTS_BOX_NONE: return "box-none";
    case NUC_RN_POINTER_EVENTS_BOX_ONLY: return "box-only";
    default: return "auto";
  }
}

inline const char* textAlignStr(uint8_t v) {
  switch (v) {
    case NUC_RN_TEXT_ALIGN_LEFT: return "left";
    case NUC_RN_TEXT_ALIGN_RIGHT: return "right";
    case NUC_RN_TEXT_ALIGN_CENTER: return "center";
    case NUC_RN_TEXT_ALIGN_JUSTIFY: return "justify";
    default: return "auto";
  }
}

void writeViewVisualRawProps(
    folly::dynamic& raw,
    const ViewProps& baseView,
    const NucRnStylePatch& patch,
    uint64_t effPresentVisual,
    uint64_t inlineVisual,
    uint64_t inlineLayout,
    uint64_t writeVisual,
    uint64_t resetVisual,
    bool updateCollapsable,
    bool collapsableVal) {
  const folly::dynamic* baselineRaw =
      baseView.rawProps.isObject() ? &baseView.rawProps : nullptr;
  const float baseOpacity = baseView.opacity;
  if (resetVisual != 0) {
    auto resolveBorderColor = [&](const std::optional<SharedColor>& side) -> SharedColor {
      if (side.has_value()) {
        return *side;
      }
      if (baseView.borderColors.all.has_value()) {
        return *baseView.borderColors.all;
      }
      return SharedColor{};
    };
    if ((resetVisual & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0) {
      resetRawColorKey(raw, baselineRaw, "backgroundColor", baseView.backgroundColor, nullptr);
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) {
      resetRawColorKey(
          raw,
          baselineRaw,
          "borderTopColor",
          resolveBorderColor(baseView.borderColors.top),
          "borderColor");
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) {
      resetRawColorKey(
          raw,
          baselineRaw,
          "borderRightColor",
          resolveBorderColor(baseView.borderColors.right),
          "borderColor");
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) {
      resetRawColorKey(
          raw,
          baselineRaw,
          "borderBottomColor",
          resolveBorderColor(baseView.borderColors.bottom),
          "borderColor");
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) {
      resetRawColorKey(
          raw,
          baselineRaw,
          "borderLeftColor",
          resolveBorderColor(baseView.borderColors.left),
          "borderColor");
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_STYLE) != 0) {
#ifdef NUC_RN_FULL
      // Full treats an explicit solid value as an inline override when CssPaint takes over.
      resetRawKey(raw, baselineRaw, "borderStyle");
#else
      raw["borderStyle"] = androidBorderStyleReset(baseView.borderStyles.all);
#endif
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0) {
      resetRawRadiusKey(
          raw,
          baselineRaw,
          "borderTopLeftRadius",
          baseView.borderRadii.topLeft,
          baseView.borderRadii.all);
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0) {
      resetRawRadiusKey(
          raw,
          baselineRaw,
          "borderTopRightRadius",
          baseView.borderRadii.topRight,
          baseView.borderRadii.all);
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0) {
      resetRawRadiusKey(
          raw,
          baselineRaw,
          "borderBottomRightRadius",
          baseView.borderRadii.bottomRight,
          baseView.borderRadii.all);
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0) {
      resetRawRadiusKey(
          raw,
          baselineRaw,
          "borderBottomLeftRadius",
          baseView.borderRadii.bottomLeft,
          baseView.borderRadii.all);
    }
    if ((resetVisual & NUC_RN_VISUAL_POINTER_EVENTS) != 0) resetRawKey(raw, baselineRaw, "pointerEvents");
    if ((resetVisual & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0) resetRawKey(raw, baselineRaw, "backfaceVisibility");
    if ((resetVisual & NUC_RN_VISUAL_OUTLINE_COLOR) != 0) resetRawKey(raw, baselineRaw, "outlineColor");
    if ((resetVisual & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0) resetRawKey(raw, baselineRaw, "outlineWidth");
    if ((resetVisual & NUC_RN_VISUAL_OUTLINE_STYLE) != 0) resetRawKey(raw, baselineRaw, "outlineStyle");
    if ((resetVisual & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0) resetRawKey(raw, baselineRaw, "outlineOffset");
    if ((resetVisual & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0) {
      raw["mixBlendMode"] = androidBlendModeReset(baseView.mixBlendMode);
    }
  }
  if (writeVisual != 0) {
    if ((writeVisual & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0) {
      raw["backgroundColor"] = packColorInt(patch.background_color);
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) {
      raw["borderTopColor"] = packColorInt(patch.border_top_color);
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) {
      raw["borderRightColor"] = packColorInt(patch.border_right_color);
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) {
      raw["borderBottomColor"] = packColorInt(patch.border_bottom_color);
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) {
      raw["borderLeftColor"] = packColorInt(patch.border_left_color);
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_STYLE) != 0) {
      raw["borderStyle"] = lineStyleStr(patch.border_style);
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0) {
      writeRadiusDynamic(raw, "borderTopLeftRadius", patch.border_top_left_radius);
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0) {
      writeRadiusDynamic(raw, "borderTopRightRadius", patch.border_top_right_radius);
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0) {
      writeRadiusDynamic(raw, "borderBottomRightRadius", patch.border_bottom_right_radius);
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0) {
      writeRadiusDynamic(raw, "borderBottomLeftRadius", patch.border_bottom_left_radius);
    }
    if ((writeVisual & NUC_RN_VISUAL_POINTER_EVENTS) != 0) {
      raw["pointerEvents"] = pointerEventsStr(patch.pointer_events);
    }
    if ((writeVisual & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0) {
      raw["backfaceVisibility"] =
          (patch.backface_visibility == NUC_RN_BACKFACE_HIDDEN) ? "hidden" : "visible";
    }
    if ((writeVisual & NUC_RN_VISUAL_OUTLINE_COLOR) != 0) {
      raw["outlineColor"] = packColorInt(patch.outline_color);
    }
    if ((writeVisual & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0) {
      raw["outlineWidth"] = static_cast<double>(patch.outline_width);
    }
    if ((writeVisual & NUC_RN_VISUAL_OUTLINE_STYLE) != 0) {
      raw["outlineStyle"] = lineStyleStr(patch.outline_style);
    }
    if ((writeVisual & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0) {
      raw["outlineOffset"] = static_cast<double>(patch.outline_offset);
    }
    if ((writeVisual & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0) {
      raw["mixBlendMode"] = blendMode<BlendMode>(patch.mix_blend_mode).name;
    }
  }
  syncBorderColorShorthand(
      raw,
      baselineRaw,
      &baseView,
      patch,
      effPresentVisual,
      writeVisual | resetVisual,
      inlineVisual,
      inlineLayout);

  // Unified visibility + opacity resolution: visibility:hidden always forces opacity=0,
  // and clearing visibility:hidden restores active CSS opacity or baseline/inline opacity.
  if (((writeVisual | resetVisual) & (NUC_RN_VISUAL_OPACITY | NUC_RN_VISUAL_VISIBILITY)) != 0) {
    const bool isHidden =
        ((effPresentVisual & NUC_RN_VISUAL_VISIBILITY) != 0) &&
        (patch.visibility == NUC_RN_VISIBILITY_HIDDEN);
    if (isHidden) {
      raw["opacity"] = 0.0;
    } else if ((effPresentVisual & NUC_RN_VISUAL_OPACITY) != 0) {
      raw["opacity"] = static_cast<double>(patch.opacity);
    } else {
      raw["opacity"] = static_cast<double>(baseOpacity);
    }
  }

  if (updateCollapsable) {
    raw["collapsable"] = collapsableVal;
  }
}

void writeParagraphTextRawProps(
    folly::dynamic& raw,
    const folly::dynamic* baselineRaw,
    const NucRnStylePatch& patch,
    uint64_t effPresentText,
    uint64_t writeText,
    uint64_t resetText) {
  // ReactTextViewManager reads numberOfLines, ellipsizeMode, and textAlign from rawProps
  // when enablePreparedTextLayout() == false.
  if (((writeText | resetText) & (NUC_RN_TEXT_LINE_CLAMP | NUC_RN_TEXT_TEXT_WRAP_MODE)) != 0) {
    if ((effPresentText & NUC_RN_TEXT_LINE_CLAMP) != 0) {
      raw["numberOfLines"] = static_cast<int64_t>(patch.line_clamp);
    } else if (
        (effPresentText & NUC_RN_TEXT_TEXT_WRAP_MODE) != 0 &&
        patch.text_wrap_mode == NUC_RN_TEXT_WRAP_NOWRAP) {
      raw["numberOfLines"] = static_cast<int64_t>(1);
    } else {
      resetRawKey(raw, baselineRaw, "numberOfLines");
    }
  }

  if ((writeText & NUC_RN_TEXT_TEXT_OVERFLOW) != 0) {
    raw["ellipsizeMode"] =
        (patch.text_overflow == NUC_RN_TEXT_OVERFLOW_ELLIPSIS) ? "tail" : "clip";
  } else if ((resetText & NUC_RN_TEXT_TEXT_OVERFLOW) != 0) {
    resetRawKey(raw, baselineRaw, "ellipsizeMode");
  }

  if ((writeText & NUC_RN_TEXT_TEXT_ALIGN) != 0) {
    raw["textAlign"] = textAlignStr(patch.text_align);
  } else if ((resetText & NUC_RN_TEXT_TEXT_ALIGN) != 0) {
    resetRawKey(raw, baselineRaw, "textAlign");
  }
}

void writeViewLayoutRawProps(
    folly::dynamic& raw,
    const folly::dynamic* baselineRaw,
    const NucRnStylePatch& patch,
    uint64_t effPresentLayout,
    uint64_t inlineLayout,
    uint64_t writeLayout,
    uint64_t resetLayout) {
  // ReactViewManager on Android only reads border*Width, overflow, and zIndex from rawProps;
  // all geometry (width/height/padding/margin/flex/gap) flows through Yoga LayoutMetrics.
  if (((writeLayout | resetLayout) & kAndroidRawLayoutMask) == 0) {
    return;
  }
  auto syncBorder = [&](uint64_t bit, const char* key, float widthVal) {
    if ((writeLayout & bit) != 0) {
      raw[key] = static_cast<double>(widthVal);
    } else if ((resetLayout & bit) != 0) {
      resetRawKey(raw, baselineRaw, key);
    }
  };
  syncBorder(NUC_RN_LAYOUT_BORDER_TOP_WIDTH, "borderTopWidth", patch.border_top_width);
  syncBorder(NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH, "borderRightWidth", patch.border_right_width);
  syncBorder(NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH, "borderBottomWidth", patch.border_bottom_width);
  syncBorder(NUC_RN_LAYOUT_BORDER_LEFT_WIDTH, "borderLeftWidth", patch.border_left_width);
  syncBorderWidthShorthand(
      raw, baselineRaw, patch, effPresentLayout, writeLayout | resetLayout, inlineLayout);

  if ((writeLayout & NUC_RN_LAYOUT_OVERFLOW) != 0) {
    const char* ov = "visible";
    if (patch.overflow == NUC_RN_OVERFLOW_HIDDEN) ov = "hidden";
    else if (patch.overflow == NUC_RN_OVERFLOW_SCROLL) ov = "scroll";
    raw["overflow"] = ov;
  } else if ((resetLayout & NUC_RN_LAYOUT_OVERFLOW) != 0) {
    resetRawKey(raw, baselineRaw, "overflow");
  }

  if ((writeLayout & NUC_RN_LAYOUT_Z_INDEX) != 0) {
    raw["zIndex"] = static_cast<int64_t>(patch.z_index);
  } else if ((resetLayout & NUC_RN_LAYOUT_Z_INDEX) != 0) {
    resetRawKey(raw, baselineRaw, "zIndex");
  }
}
#endif

inline facebook::yoga::Style::Length toYogaLength(const NucRnDim& dim) {
  switch (dim.unit) {
    case NUC_RN_DIM_PT:
      return facebook::yoga::Style::Length::points(dim.value);
    case NUC_RN_DIM_PERCENT:
      return facebook::yoga::Style::Length::percent(dim.value);
    case NUC_RN_DIM_AUTO:
      return facebook::yoga::Style::Length::ofAuto();
    default:
      return facebook::yoga::Style::Length::undefined();
  }
}

inline facebook::yoga::Style::SizeLength toYogaSizeLength(const NucRnDim& dim) {
  switch (dim.unit) {
    case NUC_RN_DIM_PT:
      return facebook::yoga::Style::SizeLength::points(dim.value);
    case NUC_RN_DIM_PERCENT:
      return facebook::yoga::Style::SizeLength::percent(dim.value);
    case NUC_RN_DIM_AUTO:
      return facebook::yoga::Style::SizeLength::ofAuto();
    default:
      return facebook::yoga::Style::SizeLength::undefined();
  }
}

void applyViewLayoutFields(
    ViewProps& dst,
    const ViewProps& base,
    const NucRnStylePatch& patch,
    uint64_t effPresentLayout,
    uint64_t writeLayout,
    uint64_t resetLayout,
    uint64_t& outAppliedLayout) {
  outAppliedLayout = 0;
  if (writeLayout == 0 && resetLayout == 0) {
    return;
  }

  namespace yg = facebook::yoga;
  auto& ys = dst.yogaStyle;
  const auto& bys = base.yogaStyle;

  if (resetLayout != 0) {
    if ((resetLayout & NUC_RN_LAYOUT_DISPLAY) != 0) ys.setDisplay(bys.display());
    if ((resetLayout & NUC_RN_LAYOUT_POSITION) != 0) ys.setPositionType(bys.positionType());
    if ((resetLayout & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0) ys.setFlexDirection(bys.flexDirection());
    if ((resetLayout & NUC_RN_LAYOUT_FLEX_WRAP) != 0) ys.setFlexWrap(bys.flexWrap());
    if ((resetLayout & NUC_RN_LAYOUT_JUSTIFY_CONTENT) != 0) ys.setJustifyContent(bys.justifyContent());
    if ((resetLayout & NUC_RN_LAYOUT_ALIGN_ITEMS) != 0) ys.setAlignItems(bys.alignItems());
    if ((resetLayout & NUC_RN_LAYOUT_ALIGN_SELF) != 0) ys.setAlignSelf(bys.alignSelf());
    if ((resetLayout & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0) ys.setAlignContent(bys.alignContent());
    if ((resetLayout & NUC_RN_LAYOUT_FLEX_GROW) != 0) ys.setFlexGrow(bys.flexGrow());
    if ((resetLayout & NUC_RN_LAYOUT_FLEX_SHRINK) != 0) ys.setFlexShrink(bys.flexShrink());
    if ((resetLayout & NUC_RN_LAYOUT_FLEX_BASIS) != 0) {
      ys.setFlexBasis(bys.flexBasis());
      ys.setFlex(bys.flex());
    }
    if ((resetLayout & NUC_RN_LAYOUT_ROW_GAP) != 0) ys.setGap(yg::Gutter::Row, bys.gap(yg::Gutter::Row));
    if ((resetLayout & NUC_RN_LAYOUT_COLUMN_GAP) != 0) ys.setGap(yg::Gutter::Column, bys.gap(yg::Gutter::Column));
    if ((resetLayout & NUC_RN_LAYOUT_WIDTH) != 0) ys.setDimension(yg::Dimension::Width, bys.dimension(yg::Dimension::Width));
    if ((resetLayout & NUC_RN_LAYOUT_HEIGHT) != 0) ys.setDimension(yg::Dimension::Height, bys.dimension(yg::Dimension::Height));
    if ((resetLayout & NUC_RN_LAYOUT_MIN_WIDTH) != 0) ys.setMinDimension(yg::Dimension::Width, bys.minDimension(yg::Dimension::Width));
    if ((resetLayout & NUC_RN_LAYOUT_MIN_HEIGHT) != 0) ys.setMinDimension(yg::Dimension::Height, bys.minDimension(yg::Dimension::Height));
    if ((resetLayout & NUC_RN_LAYOUT_MAX_WIDTH) != 0) ys.setMaxDimension(yg::Dimension::Width, bys.maxDimension(yg::Dimension::Width));
    if ((resetLayout & NUC_RN_LAYOUT_MAX_HEIGHT) != 0) ys.setMaxDimension(yg::Dimension::Height, bys.maxDimension(yg::Dimension::Height));
    if ((resetLayout & NUC_RN_LAYOUT_ASPECT_RATIO) != 0) ys.setAspectRatio(bys.aspectRatio());
    if ((resetLayout & NUC_RN_LAYOUT_PADDING_TOP) != 0) ys.setPadding(yg::Edge::Top, bys.padding(yg::Edge::Top));
    if ((resetLayout & NUC_RN_LAYOUT_PADDING_RIGHT) != 0) ys.setPadding(yg::Edge::Right, bys.padding(yg::Edge::Right));
    if ((resetLayout & NUC_RN_LAYOUT_PADDING_BOTTOM) != 0) ys.setPadding(yg::Edge::Bottom, bys.padding(yg::Edge::Bottom));
    if ((resetLayout & NUC_RN_LAYOUT_PADDING_LEFT) != 0) ys.setPadding(yg::Edge::Left, bys.padding(yg::Edge::Left));
    if ((resetLayout & NUC_RN_LAYOUT_MARGIN_TOP) != 0) ys.setMargin(yg::Edge::Top, bys.margin(yg::Edge::Top));
    if ((resetLayout & NUC_RN_LAYOUT_MARGIN_RIGHT) != 0) ys.setMargin(yg::Edge::Right, bys.margin(yg::Edge::Right));
    if ((resetLayout & NUC_RN_LAYOUT_MARGIN_BOTTOM) != 0) ys.setMargin(yg::Edge::Bottom, bys.margin(yg::Edge::Bottom));
    if ((resetLayout & NUC_RN_LAYOUT_MARGIN_LEFT) != 0) ys.setMargin(yg::Edge::Left, bys.margin(yg::Edge::Left));
    if ((resetLayout & NUC_RN_LAYOUT_TOP) != 0) ys.setPosition(yg::Edge::Top, bys.position(yg::Edge::Top));
    if ((resetLayout & NUC_RN_LAYOUT_RIGHT) != 0) ys.setPosition(yg::Edge::Right, bys.position(yg::Edge::Right));
    if ((resetLayout & NUC_RN_LAYOUT_BOTTOM) != 0) ys.setPosition(yg::Edge::Bottom, bys.position(yg::Edge::Bottom));
    if ((resetLayout & NUC_RN_LAYOUT_LEFT) != 0) ys.setPosition(yg::Edge::Left, bys.position(yg::Edge::Left));
    if ((resetLayout & NUC_RN_LAYOUT_OVERFLOW) != 0) ys.setOverflow(bys.overflow());
    if ((resetLayout & NUC_RN_LAYOUT_DIRECTION) != 0) ys.setDirection(bys.direction());
    if ((resetLayout & NUC_RN_LAYOUT_Z_INDEX) != 0) dst.zIndex = base.zIndex;
    if ((resetLayout & NUC_RN_LAYOUT_BOX_SIZING) != 0) ys.setBoxSizing(bys.boxSizing());
    if ((resetLayout & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0) ys.setBorder(yg::Edge::Top, bys.border(yg::Edge::Top));
    if ((resetLayout & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0) ys.setBorder(yg::Edge::Right, bys.border(yg::Edge::Right));
    if ((resetLayout & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0) ys.setBorder(yg::Edge::Bottom, bys.border(yg::Edge::Bottom));
    if ((resetLayout & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0) ys.setBorder(yg::Edge::Left, bys.border(yg::Edge::Left));
  }
  // Clear any `Edge::All` written earlier by the dynamic path whenever a border width side is
  // written or reset on the fast path, restoring the baseline's `Edge::All`.
  if (((writeLayout | resetLayout) & kBorderWidthSidesMask) != 0) {
    ys.setBorder(yg::Edge::All, bys.border(yg::Edge::All));
  }

  if (writeLayout == 0) {
    return;
  }

  if ((writeLayout & NUC_RN_LAYOUT_DISPLAY) != 0) {
    yg::Display d = yg::Display::Flex;
    if (patch.display == NUC_RN_DISPLAY_NONE) d = yg::Display::None;
    else if (patch.display == NUC_RN_DISPLAY_CONTENTS) d = yg::Display::Contents;
    ys.setDisplay(d);
    outAppliedLayout |= NUC_RN_LAYOUT_DISPLAY;
  }
  if ((writeLayout & NUC_RN_LAYOUT_POSITION) != 0) {
    yg::PositionType p = yg::PositionType::Relative;
    if (patch.position == NUC_RN_POSITION_STATIC) p = yg::PositionType::Static;
    else if (patch.position == NUC_RN_POSITION_ABSOLUTE) p = yg::PositionType::Absolute;
    ys.setPositionType(p);
    outAppliedLayout |= NUC_RN_LAYOUT_POSITION;
  }
  if ((writeLayout & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0) {
    yg::FlexDirection fd = yg::FlexDirection::Column;
    switch (patch.flex_direction) {
      case NUC_RN_FLEX_DIR_ROW: fd = yg::FlexDirection::Row; break;
      case NUC_RN_FLEX_DIR_ROW_REVERSE: fd = yg::FlexDirection::RowReverse; break;
      case NUC_RN_FLEX_DIR_COLUMN_REVERSE: fd = yg::FlexDirection::ColumnReverse; break;
      default: fd = yg::FlexDirection::Column; break;
    }
    ys.setFlexDirection(fd);
    outAppliedLayout |= NUC_RN_LAYOUT_FLEX_DIRECTION;
  }
  if ((writeLayout & NUC_RN_LAYOUT_FLEX_WRAP) != 0) {
    yg::Wrap w = yg::Wrap::NoWrap;
    if (patch.flex_wrap == NUC_RN_FLEX_WRAP_WRAP) w = yg::Wrap::Wrap;
    else if (patch.flex_wrap == NUC_RN_FLEX_WRAP_WRAP_REVERSE) w = yg::Wrap::WrapReverse;
    ys.setFlexWrap(w);
    outAppliedLayout |= NUC_RN_LAYOUT_FLEX_WRAP;
  }
  if ((writeLayout & NUC_RN_LAYOUT_JUSTIFY_CONTENT) != 0) {
    yg::Justify j = yg::Justify::FlexStart;
    switch (patch.justify_content) {
      case NUC_RN_JUSTIFY_FLEX_END: j = yg::Justify::FlexEnd; break;
      case NUC_RN_JUSTIFY_CENTER: j = yg::Justify::Center; break;
      case NUC_RN_JUSTIFY_SPACE_BETWEEN: j = yg::Justify::SpaceBetween; break;
      case NUC_RN_JUSTIFY_SPACE_AROUND: j = yg::Justify::SpaceAround; break;
      case NUC_RN_JUSTIFY_SPACE_EVENLY: j = yg::Justify::SpaceEvenly; break;
      default: j = yg::Justify::FlexStart; break;
    }
    ys.setJustifyContent(j);
    outAppliedLayout |= NUC_RN_LAYOUT_JUSTIFY_CONTENT;
  }
  if ((writeLayout & NUC_RN_LAYOUT_ALIGN_ITEMS) != 0) {
    yg::Align a = yg::Align::Stretch;
    switch (patch.align_items) {
      case NUC_RN_ALIGN_ITEMS_FLEX_START: a = yg::Align::FlexStart; break;
      case NUC_RN_ALIGN_ITEMS_FLEX_END: a = yg::Align::FlexEnd; break;
      case NUC_RN_ALIGN_ITEMS_CENTER: a = yg::Align::Center; break;
      case NUC_RN_ALIGN_ITEMS_BASELINE: a = yg::Align::Baseline; break;
      default: a = yg::Align::Stretch; break;
    }
    ys.setAlignItems(a);
    outAppliedLayout |= NUC_RN_LAYOUT_ALIGN_ITEMS;
  }
  if ((writeLayout & NUC_RN_LAYOUT_ALIGN_SELF) != 0) {
    yg::Align a = yg::Align::Auto;
    switch (patch.align_self) {
      case NUC_RN_ALIGN_SELF_FLEX_START: a = yg::Align::FlexStart; break;
      case NUC_RN_ALIGN_SELF_FLEX_END: a = yg::Align::FlexEnd; break;
      case NUC_RN_ALIGN_SELF_CENTER: a = yg::Align::Center; break;
      case NUC_RN_ALIGN_SELF_STRETCH: a = yg::Align::Stretch; break;
      case NUC_RN_ALIGN_SELF_BASELINE: a = yg::Align::Baseline; break;
      default: a = yg::Align::Auto; break;
    }
    ys.setAlignSelf(a);
    outAppliedLayout |= NUC_RN_LAYOUT_ALIGN_SELF;
  }
  if ((writeLayout & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0) {
    yg::Align a = yg::Align::FlexStart;
    switch (patch.align_content) {
      case NUC_RN_ALIGN_CONTENT_FLEX_END: a = yg::Align::FlexEnd; break;
      case NUC_RN_ALIGN_CONTENT_CENTER: a = yg::Align::Center; break;
      case NUC_RN_ALIGN_CONTENT_STRETCH: a = yg::Align::Stretch; break;
      case NUC_RN_ALIGN_CONTENT_SPACE_BETWEEN: a = yg::Align::SpaceBetween; break;
      case NUC_RN_ALIGN_CONTENT_SPACE_AROUND: a = yg::Align::SpaceAround; break;
      case NUC_RN_ALIGN_CONTENT_SPACE_EVENLY: a = yg::Align::SpaceEvenly; break;
      default: a = yg::Align::FlexStart; break;
    }
    ys.setAlignContent(a);
    outAppliedLayout |= NUC_RN_LAYOUT_ALIGN_CONTENT;
  }
  if ((writeLayout & NUC_RN_LAYOUT_FLEX_GROW) != 0) {
    ys.setFlexGrow(yg::FloatOptional{patch.flex_grow});
    outAppliedLayout |= NUC_RN_LAYOUT_FLEX_GROW;
  }
  if ((writeLayout & NUC_RN_LAYOUT_FLEX_SHRINK) != 0) {
    ys.setFlexShrink(yg::FloatOptional{patch.flex_shrink});
    outAppliedLayout |= NUC_RN_LAYOUT_FLEX_SHRINK;
  }
  if ((writeLayout & NUC_RN_LAYOUT_FLEX_BASIS) != 0 && patch.flex_basis.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setFlexBasis(toYogaSizeLength(patch.flex_basis));
    outAppliedLayout |= NUC_RN_LAYOUT_FLEX_BASIS;
  }
  if (((writeLayout | resetLayout) &
       (NUC_RN_LAYOUT_FLEX_BASIS | NUC_RN_LAYOUT_FLEX_GROW | NUC_RN_LAYOUT_FLEX_SHRINK)) != 0) {
    const auto rec = reconcileYogaFlexShorthand(
        effPresentLayout,
        patch.flex_basis.unit,
        bys.flex().isDefined(),
        bys.flex().isDefined() ? bys.flex().unwrap() : 0.0f,
        bys.flexGrow().isDefined());
    if (rec.clearFlex) {
      ys.setFlex(yg::FloatOptional{});
      if (rec.materializeFlexGrow) {
        ys.setFlexGrow(yg::FloatOptional{rec.materializedFlexGrow});
      }
    } else if (rec.restoreFlex) {
      ys.setFlex(bys.flex());
      if (rec.restoreFlexGrow) {
        ys.setFlexGrow(bys.flexGrow());
      }
    }
  }
  if ((writeLayout & NUC_RN_LAYOUT_ROW_GAP) != 0 && patch.row_gap.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setGap(yg::Gutter::Row, toYogaLength(patch.row_gap));
    outAppliedLayout |= NUC_RN_LAYOUT_ROW_GAP;
  }
  if ((writeLayout & NUC_RN_LAYOUT_COLUMN_GAP) != 0 && patch.column_gap.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setGap(yg::Gutter::Column, toYogaLength(patch.column_gap));
    outAppliedLayout |= NUC_RN_LAYOUT_COLUMN_GAP;
  }
  if ((writeLayout & NUC_RN_LAYOUT_WIDTH) != 0 && patch.width.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setDimension(yg::Dimension::Width, toYogaSizeLength(patch.width));
    outAppliedLayout |= NUC_RN_LAYOUT_WIDTH;
  }
  if ((writeLayout & NUC_RN_LAYOUT_HEIGHT) != 0 && patch.height.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setDimension(yg::Dimension::Height, toYogaSizeLength(patch.height));
    outAppliedLayout |= NUC_RN_LAYOUT_HEIGHT;
  }
  if ((writeLayout & NUC_RN_LAYOUT_MIN_WIDTH) != 0 && patch.min_width.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setMinDimension(yg::Dimension::Width, toYogaSizeLength(patch.min_width));
    outAppliedLayout |= NUC_RN_LAYOUT_MIN_WIDTH;
  }
  if ((writeLayout & NUC_RN_LAYOUT_MIN_HEIGHT) != 0 && patch.min_height.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setMinDimension(yg::Dimension::Height, toYogaSizeLength(patch.min_height));
    outAppliedLayout |= NUC_RN_LAYOUT_MIN_HEIGHT;
  }
  if ((writeLayout & NUC_RN_LAYOUT_MAX_WIDTH) != 0 && patch.max_width.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setMaxDimension(yg::Dimension::Width, toYogaSizeLength(patch.max_width));
    outAppliedLayout |= NUC_RN_LAYOUT_MAX_WIDTH;
  }
  if ((writeLayout & NUC_RN_LAYOUT_MAX_HEIGHT) != 0 && patch.max_height.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setMaxDimension(yg::Dimension::Height, toYogaSizeLength(patch.max_height));
    outAppliedLayout |= NUC_RN_LAYOUT_MAX_HEIGHT;
  }
  if ((writeLayout & NUC_RN_LAYOUT_ASPECT_RATIO) != 0) {
    ys.setAspectRatio(yg::FloatOptional{patch.aspect_ratio});
    outAppliedLayout |= NUC_RN_LAYOUT_ASPECT_RATIO;
  }
  if ((writeLayout & NUC_RN_LAYOUT_PADDING_TOP) != 0 && patch.padding_top.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setPadding(yg::Edge::Top, toYogaLength(patch.padding_top));
    outAppliedLayout |= NUC_RN_LAYOUT_PADDING_TOP;
  }
  if ((writeLayout & NUC_RN_LAYOUT_PADDING_RIGHT) != 0 && patch.padding_right.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setPadding(yg::Edge::Right, toYogaLength(patch.padding_right));
    outAppliedLayout |= NUC_RN_LAYOUT_PADDING_RIGHT;
  }
  if ((writeLayout & NUC_RN_LAYOUT_PADDING_BOTTOM) != 0 && patch.padding_bottom.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setPadding(yg::Edge::Bottom, toYogaLength(patch.padding_bottom));
    outAppliedLayout |= NUC_RN_LAYOUT_PADDING_BOTTOM;
  }
  if ((writeLayout & NUC_RN_LAYOUT_PADDING_LEFT) != 0 && patch.padding_left.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setPadding(yg::Edge::Left, toYogaLength(patch.padding_left));
    outAppliedLayout |= NUC_RN_LAYOUT_PADDING_LEFT;
  }
  if ((writeLayout & NUC_RN_LAYOUT_MARGIN_TOP) != 0 && patch.margin_top.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setMargin(yg::Edge::Top, toYogaLength(patch.margin_top));
    outAppliedLayout |= NUC_RN_LAYOUT_MARGIN_TOP;
  }
  if ((writeLayout & NUC_RN_LAYOUT_MARGIN_RIGHT) != 0 && patch.margin_right.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setMargin(yg::Edge::Right, toYogaLength(patch.margin_right));
    outAppliedLayout |= NUC_RN_LAYOUT_MARGIN_RIGHT;
  }
  if ((writeLayout & NUC_RN_LAYOUT_MARGIN_BOTTOM) != 0 && patch.margin_bottom.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setMargin(yg::Edge::Bottom, toYogaLength(patch.margin_bottom));
    outAppliedLayout |= NUC_RN_LAYOUT_MARGIN_BOTTOM;
  }
  if ((writeLayout & NUC_RN_LAYOUT_MARGIN_LEFT) != 0 && patch.margin_left.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setMargin(yg::Edge::Left, toYogaLength(patch.margin_left));
    outAppliedLayout |= NUC_RN_LAYOUT_MARGIN_LEFT;
  }
  if ((writeLayout & NUC_RN_LAYOUT_TOP) != 0 && patch.top.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setPosition(yg::Edge::Top, toYogaLength(patch.top));
    outAppliedLayout |= NUC_RN_LAYOUT_TOP;
  }
  if ((writeLayout & NUC_RN_LAYOUT_RIGHT) != 0 && patch.right.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setPosition(yg::Edge::Right, toYogaLength(patch.right));
    outAppliedLayout |= NUC_RN_LAYOUT_RIGHT;
  }
  if ((writeLayout & NUC_RN_LAYOUT_BOTTOM) != 0 && patch.bottom.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setPosition(yg::Edge::Bottom, toYogaLength(patch.bottom));
    outAppliedLayout |= NUC_RN_LAYOUT_BOTTOM;
  }
  if ((writeLayout & NUC_RN_LAYOUT_LEFT) != 0 && patch.left.unit != NUC_RN_DIM_UNDEFINED) {
    ys.setPosition(yg::Edge::Left, toYogaLength(patch.left));
    outAppliedLayout |= NUC_RN_LAYOUT_LEFT;
  }
  if ((writeLayout & NUC_RN_LAYOUT_OVERFLOW) != 0) {
    yg::Overflow ov = yg::Overflow::Visible;
    if (patch.overflow == NUC_RN_OVERFLOW_HIDDEN) ov = yg::Overflow::Hidden;
    else if (patch.overflow == NUC_RN_OVERFLOW_SCROLL) ov = yg::Overflow::Scroll;
    ys.setOverflow(ov);
    outAppliedLayout |= NUC_RN_LAYOUT_OVERFLOW;
  }
  if ((writeLayout & NUC_RN_LAYOUT_DIRECTION) != 0) {
    yg::Direction dir = yg::Direction::Inherit;
    if (patch.direction == NUC_RN_DIRECTION_LTR) dir = yg::Direction::LTR;
    else if (patch.direction == NUC_RN_DIRECTION_RTL) dir = yg::Direction::RTL;
    ys.setDirection(dir);
    outAppliedLayout |= NUC_RN_LAYOUT_DIRECTION;
  }
  if ((writeLayout & NUC_RN_LAYOUT_Z_INDEX) != 0) {
    dst.zIndex = static_cast<int>(patch.z_index);
    outAppliedLayout |= NUC_RN_LAYOUT_Z_INDEX;
  }
  if ((writeLayout & NUC_RN_LAYOUT_BOX_SIZING) != 0) {
    ys.setBoxSizing(
        patch.box_sizing == NUC_RN_BOX_SIZING_CONTENT_BOX ? yg::BoxSizing::ContentBox
                                                          : yg::BoxSizing::BorderBox);
    outAppliedLayout |= NUC_RN_LAYOUT_BOX_SIZING;
  }
  if ((writeLayout & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0) {
    ys.setBorder(yg::Edge::Top, yg::Style::Length::points(patch.border_top_width));
    outAppliedLayout |= NUC_RN_LAYOUT_BORDER_TOP_WIDTH;
  }
  if ((writeLayout & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0) {
    ys.setBorder(yg::Edge::Right, yg::Style::Length::points(patch.border_right_width));
    outAppliedLayout |= NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH;
  }
  if ((writeLayout & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0) {
    ys.setBorder(yg::Edge::Bottom, yg::Style::Length::points(patch.border_bottom_width));
    outAppliedLayout |= NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH;
  }
  if ((writeLayout & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0) {
    ys.setBorder(yg::Edge::Left, yg::Style::Length::points(patch.border_left_width));
    outAppliedLayout |= NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;
  }
}

void applyViewVisualFields(
    ViewProps& dst,
    const ViewProps& base,
    const NucRnStylePatch& patch,
    uint64_t effPresentVisual,
    uint64_t inlineVisual,
    uint64_t inlineLayout,
    uint64_t writeVisual,
    uint64_t resetVisual,
    FastPathCommitCache& cache,
    uint64_t& outAppliedVisual) {
  outAppliedVisual = 0;

  // 1. Reset removed CSS fields directly from baseline ViewProps.
  if (resetVisual != 0) {
    if ((resetVisual & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0) {
      dst.backgroundColor = base.backgroundColor;
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) {
      dst.borderColors.top = base.borderColors.top;
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) {
      dst.borderColors.right = base.borderColors.right;
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) {
      dst.borderColors.bottom = base.borderColors.bottom;
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) {
      dst.borderColors.left = base.borderColors.left;
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_STYLE) != 0) {
      dst.borderStyles = base.borderStyles;
#if defined(RN_SERIALIZABLE_STATE) && !defined(NUC_RN_FULL)
      // Props 2.0 diffs the typed field instead of consuming rawProps.
      if (!dst.borderStyles.all) dst.borderStyles.all = BorderStyle::Solid;
#endif
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0) {
      dst.borderRadii.topLeft = base.borderRadii.topLeft;
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0) {
      dst.borderRadii.topRight = base.borderRadii.topRight;
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0) {
      dst.borderRadii.bottomRight = base.borderRadii.bottomRight;
    }
    if ((resetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0) {
      dst.borderRadii.bottomLeft = base.borderRadii.bottomLeft;
    }
    if ((resetVisual & NUC_RN_VISUAL_POINTER_EVENTS) != 0) {
      dst.pointerEvents = base.pointerEvents;
    }
    if ((resetVisual & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0) {
      dst.backfaceVisibility = base.backfaceVisibility;
    }
    if ((resetVisual & NUC_RN_VISUAL_OUTLINE_COLOR) != 0) {
      dst.outlineColor = base.outlineColor;
    }
    if ((resetVisual & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0) {
      dst.outlineWidth = base.outlineWidth;
    }
    if ((resetVisual & NUC_RN_VISUAL_OUTLINE_STYLE) != 0) {
      dst.outlineStyle = base.outlineStyle;
    }
    if ((resetVisual & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0) {
      dst.outlineOffset = base.outlineOffset;
    }
    if ((resetVisual & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0) {
      dst.mixBlendMode = base.mixBlendMode;
    }
  }

  // 2. Write changed/present CSS visual fields directly into ViewProps C++ members.
  if (writeVisual != 0) {
    if ((writeVisual & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0) {
      dst.backgroundColor = makeSharedColor(patch.background_color, cache);
      outAppliedVisual |= NUC_RN_VISUAL_BACKGROUND_COLOR;
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) {
      dst.borderColors.top = makeSharedColor(patch.border_top_color, cache);
      outAppliedVisual |= NUC_RN_VISUAL_BORDER_TOP_COLOR;
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) {
      dst.borderColors.right = makeSharedColor(patch.border_right_color, cache);
      outAppliedVisual |= NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) {
      dst.borderColors.bottom = makeSharedColor(patch.border_bottom_color, cache);
      outAppliedVisual |= NUC_RN_VISUAL_BORDER_BOTTOM_COLOR;
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) {
      dst.borderColors.left = makeSharedColor(patch.border_left_color, cache);
      outAppliedVisual |= NUC_RN_VISUAL_BORDER_LEFT_COLOR;
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_STYLE) != 0) {
      dst.borderStyles.all = mapBorderStyle(patch.border_style);
      outAppliedVisual |= NUC_RN_VISUAL_BORDER_STYLE;
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0) {
      if (auto val = makeRadiusValueUnit(patch.border_top_left_radius)) {
        dst.borderRadii.topLeft = *val;
        outAppliedVisual |= NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS;
      }
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0) {
      if (auto val = makeRadiusValueUnit(patch.border_top_right_radius)) {
        dst.borderRadii.topRight = *val;
        outAppliedVisual |= NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS;
      }
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0) {
      if (auto val = makeRadiusValueUnit(patch.border_bottom_right_radius)) {
        dst.borderRadii.bottomRight = *val;
        outAppliedVisual |= NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS;
      }
    }
    if ((writeVisual & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0) {
      if (auto val = makeRadiusValueUnit(patch.border_bottom_left_radius)) {
        dst.borderRadii.bottomLeft = *val;
        outAppliedVisual |= NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;
      }
    }
    if ((writeVisual & NUC_RN_VISUAL_POINTER_EVENTS) != 0) {
      dst.pointerEvents = mapPointerEvents(patch.pointer_events);
      outAppliedVisual |= NUC_RN_VISUAL_POINTER_EVENTS;
    }
    if ((writeVisual & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0) {
      dst.backfaceVisibility = mapBackfaceVisibility(patch.backface_visibility);
      outAppliedVisual |= NUC_RN_VISUAL_BACKFACE_VISIBILITY;
    }
    if ((writeVisual & NUC_RN_VISUAL_OUTLINE_COLOR) != 0) {
      dst.outlineColor = makeSharedColor(patch.outline_color, cache);
      outAppliedVisual |= NUC_RN_VISUAL_OUTLINE_COLOR;
    }
    if ((writeVisual & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0) {
      dst.outlineWidth = patch.outline_width;
      outAppliedVisual |= NUC_RN_VISUAL_OUTLINE_WIDTH;
    }
    if ((writeVisual & NUC_RN_VISUAL_OUTLINE_STYLE) != 0) {
      dst.outlineStyle = mapOutlineStyle(patch.outline_style);
      outAppliedVisual |= NUC_RN_VISUAL_OUTLINE_STYLE;
    }
    if ((writeVisual & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0) {
      dst.outlineOffset = patch.outline_offset;
      outAppliedVisual |= NUC_RN_VISUAL_OUTLINE_OFFSET;
    }
    if ((writeVisual & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0) {
      dst.mixBlendMode = blendMode<BlendMode>(patch.mix_blend_mode).mode;
      outAppliedVisual |= NUC_RN_VISUAL_MIX_BLEND_MODE;
    }
  }

  // 2b. The color for the four sides (`sharedBorderColor`), else the inline style's own.
  if (((writeVisual | resetVisual) & kBorderColorSidesMask) != 0) {
    uint32_t c = 0;
    if (sharedBorderColor(patch, effPresentVisual, inlineVisual, inlineLayout, c)) {
      dst.borderColors.all = makeSharedColor(c, cache);
    } else {
      dst.borderColors.all = base.borderColors.all;
    }
  }

  // 3. Unified visibility + opacity handling.
  if (((writeVisual | resetVisual) & (NUC_RN_VISUAL_OPACITY | NUC_RN_VISUAL_VISIBILITY)) != 0) {
    const bool isHidden =
        ((effPresentVisual & NUC_RN_VISUAL_VISIBILITY) != 0) &&
        (patch.visibility == NUC_RN_VISIBILITY_HIDDEN);
    if (isHidden) {
      dst.opacity = 0.0f;
      outAppliedVisual |= NUC_RN_VISUAL_VISIBILITY;
      if ((effPresentVisual & NUC_RN_VISUAL_OPACITY) != 0) {
        outAppliedVisual |= NUC_RN_VISUAL_OPACITY;
      }
    } else if ((effPresentVisual & NUC_RN_VISUAL_OPACITY) != 0) {
      dst.opacity = patch.opacity;
      outAppliedVisual |= NUC_RN_VISUAL_OPACITY;
      if ((effPresentVisual & NUC_RN_VISUAL_VISIBILITY) != 0) {
        outAppliedVisual |= NUC_RN_VISUAL_VISIBILITY;
      }
    } else {
      dst.opacity = base.opacity;
      if ((effPresentVisual & NUC_RN_VISUAL_VISIBILITY) != 0) {
        outAppliedVisual |= NUC_RN_VISUAL_VISIBILITY;
      }
    }
  }
}

void applyParagraphTextFields(
    ParagraphProps& dst,
    const ParagraphProps& base,
    const NucRnStylePatch& patch,
    uint64_t effPresentText,
    uint64_t writeText,
    uint64_t resetText,
    FastPathCommitCache& cache,
    uint64_t& outAppliedText) {
  outAppliedText = 0;
  auto& ta = dst.textAttributes;
  const auto& bta = base.textAttributes;

  // Match BaseParagraphProps.cpp:42-48: opacity and backgroundColor are applied to the
  // Paragraph's ViewProps, so BaseParagraphProps explicitly keeps textAttributes.opacity=NaN
  // and textAttributes.backgroundColor={} to avoid double-applying opacity or glyph highlights.
  ta.opacity = std::numeric_limits<Float>::quiet_NaN();
  ta.backgroundColor = {};

  if (resetText != 0) {
    if ((resetText & NUC_RN_TEXT_COLOR) != 0) {
      ta.foregroundColor = bta.foregroundColor;
    }
    if ((resetText & NUC_RN_TEXT_FONT_FAMILY) != 0) {
      ta.fontFamily = bta.fontFamily;
    }
    if ((resetText & NUC_RN_TEXT_FONT_SIZE) != 0) {
      ta.fontSize = bta.fontSize;
    }
    if ((resetText & NUC_RN_TEXT_FONT_WEIGHT) != 0) {
      ta.fontWeight = bta.fontWeight;
    }
    if ((resetText & NUC_RN_TEXT_FONT_STYLE) != 0) {
      ta.fontStyle = bta.fontStyle;
    }
    if ((resetText & NUC_RN_TEXT_LINE_HEIGHT) != 0) {
      ta.lineHeight = bta.lineHeight;
    }
    if ((resetText & NUC_RN_TEXT_LETTER_SPACING) != 0) {
      ta.letterSpacing = bta.letterSpacing;
    }
    if ((resetText & NUC_RN_TEXT_TEXT_ALIGN) != 0) {
      ta.alignment = bta.alignment;
    }
    if ((resetText & NUC_RN_TEXT_TEXT_TRANSFORM) != 0) {
      ta.textTransform = bta.textTransform;
    }
    if ((resetText & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0) {
      ta.textDecorationLineType = bta.textDecorationLineType;
    }
    if ((resetText & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0) {
      ta.textDecorationColor = bta.textDecorationColor;
    }
    if ((resetText & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0) {
      ta.textDecorationStyle = bta.textDecorationStyle;
    }
    if ((resetText & NUC_RN_TEXT_TEXT_SHADOW) != 0) {
      ta.textShadowColor = bta.textShadowColor;
      ta.textShadowOffset = bta.textShadowOffset;
      ta.textShadowRadius = bta.textShadowRadius;
    }
    if ((resetText & NUC_RN_TEXT_TEXT_OVERFLOW) != 0) {
      dst.paragraphAttributes.ellipsizeMode = base.paragraphAttributes.ellipsizeMode;
    }
  }

  if (writeText != 0) {
    if ((writeText & NUC_RN_TEXT_COLOR) != 0) {
      ta.foregroundColor = makeSharedColor(patch.color, cache);
      outAppliedText |= NUC_RN_TEXT_COLOR;
    }
    if ((writeText & NUC_RN_TEXT_FONT_FAMILY) != 0 && patch.font_family != nullptr &&
        patch.font_family_len > 0) {
      ta.fontFamily = NucRnRegistry::instance().fontFamilyLocked(patch);
      outAppliedText |= NUC_RN_TEXT_FONT_FAMILY;
    }
    if ((writeText & NUC_RN_TEXT_FONT_SIZE) != 0) {
      ta.fontSize = patch.font_size;
      outAppliedText |= NUC_RN_TEXT_FONT_SIZE;
    }
    if ((writeText & NUC_RN_TEXT_FONT_WEIGHT) != 0) {
      ta.fontWeight = mapFontWeight(patch.font_weight);
      outAppliedText |= NUC_RN_TEXT_FONT_WEIGHT;
    }
    if ((writeText & NUC_RN_TEXT_FONT_STYLE) != 0) {
      ta.fontStyle = mapFontStyle(patch.font_style);
      outAppliedText |= NUC_RN_TEXT_FONT_STYLE;
    }
    if ((writeText & NUC_RN_TEXT_LINE_HEIGHT) != 0) {
      ta.lineHeight = patch.line_height;
      outAppliedText |= NUC_RN_TEXT_LINE_HEIGHT;
    }
    if ((writeText & NUC_RN_TEXT_LETTER_SPACING) != 0) {
      ta.letterSpacing = patch.letter_spacing;
      outAppliedText |= NUC_RN_TEXT_LETTER_SPACING;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_ALIGN) != 0) {
      ta.alignment = mapTextAlign(patch.text_align);
      outAppliedText |= NUC_RN_TEXT_TEXT_ALIGN;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_TRANSFORM) != 0) {
      ta.textTransform = mapTextTransform(patch.text_transform);
      outAppliedText |= NUC_RN_TEXT_TEXT_TRANSFORM;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0) {
      ta.textDecorationLineType = mapTextDecorationLine(patch.text_decoration_line);
      outAppliedText |= NUC_RN_TEXT_TEXT_DECORATION_LINE;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0) {
      ta.textDecorationColor = makeSharedColor(patch.text_decoration_color, cache);
      outAppliedText |= NUC_RN_TEXT_TEXT_DECORATION_COLOR;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0) {
      ta.textDecorationStyle = mapTextDecorationStyle(patch.text_decoration_style);
      outAppliedText |= NUC_RN_TEXT_TEXT_DECORATION_STYLE;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_SHADOW) != 0) {
      ta.textShadowColor = makeSharedColor(patch.text_shadow.color, cache);
      ta.textShadowOffset =
          facebook::react::Size{patch.text_shadow.offset_x, patch.text_shadow.offset_y};
      ta.textShadowRadius = patch.text_shadow.radius;
      outAppliedText |= NUC_RN_TEXT_TEXT_SHADOW;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_OVERFLOW) != 0) {
      dst.paragraphAttributes.ellipsizeMode =
          (patch.text_overflow == NUC_RN_TEXT_OVERFLOW_ELLIPSIS) ? EllipsizeMode::Tail
                                                                 : EllipsizeMode::Clip;
      outAppliedText |= NUC_RN_TEXT_TEXT_OVERFLOW;
    }
  }

  // Unified line-clamp + text-wrap:nowrap resolution (e.g. Tailwind `.truncate`).
  if (((writeText | resetText) & (NUC_RN_TEXT_LINE_CLAMP | NUC_RN_TEXT_TEXT_WRAP_MODE)) != 0) {
    if ((effPresentText & NUC_RN_TEXT_LINE_CLAMP) != 0) {
      dst.paragraphAttributes.maximumNumberOfLines = static_cast<int>(patch.line_clamp);
      outAppliedText |= NUC_RN_TEXT_LINE_CLAMP;
      if ((effPresentText & NUC_RN_TEXT_TEXT_WRAP_MODE) != 0) {
        outAppliedText |= NUC_RN_TEXT_TEXT_WRAP_MODE;
      }
    } else if (
        (effPresentText & NUC_RN_TEXT_TEXT_WRAP_MODE) != 0 &&
        patch.text_wrap_mode == NUC_RN_TEXT_WRAP_NOWRAP) {
      dst.paragraphAttributes.maximumNumberOfLines = 1;
      outAppliedText |= NUC_RN_TEXT_TEXT_WRAP_MODE;
    } else {
      dst.paragraphAttributes.maximumNumberOfLines =
          base.paragraphAttributes.maximumNumberOfLines;
      if ((effPresentText & NUC_RN_TEXT_TEXT_WRAP_MODE) != 0) {
        outAppliedText |= NUC_RN_TEXT_TEXT_WRAP_MODE;
      }
    }
  }
}

void applyBaseTextAttributes(
    TextAttributes& ta,
    const TextAttributes& bta,
    const NucRnStylePatch& patch,
    uint64_t writeText,
    uint64_t resetText,
    FastPathCommitCache& cache,
    uint64_t& outAppliedText) {
  if (resetText != 0) {
    if ((resetText & NUC_RN_TEXT_COLOR) != 0) ta.foregroundColor = bta.foregroundColor;
    if ((resetText & NUC_RN_TEXT_FONT_FAMILY) != 0) ta.fontFamily = bta.fontFamily;
    if ((resetText & NUC_RN_TEXT_FONT_SIZE) != 0) ta.fontSize = bta.fontSize;
    if ((resetText & NUC_RN_TEXT_FONT_WEIGHT) != 0) ta.fontWeight = bta.fontWeight;
    if ((resetText & NUC_RN_TEXT_FONT_STYLE) != 0) ta.fontStyle = bta.fontStyle;
    if ((resetText & NUC_RN_TEXT_LINE_HEIGHT) != 0) ta.lineHeight = bta.lineHeight;
    if ((resetText & NUC_RN_TEXT_LETTER_SPACING) != 0) ta.letterSpacing = bta.letterSpacing;
    if ((resetText & NUC_RN_TEXT_TEXT_ALIGN) != 0) ta.alignment = bta.alignment;
    if ((resetText & NUC_RN_TEXT_TEXT_TRANSFORM) != 0) ta.textTransform = bta.textTransform;
    if ((resetText & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0) {
      ta.textDecorationLineType = bta.textDecorationLineType;
    }
    if ((resetText & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0) {
      ta.textDecorationColor = bta.textDecorationColor;
    }
    if ((resetText & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0) {
      ta.textDecorationStyle = bta.textDecorationStyle;
    }
    if ((resetText & NUC_RN_TEXT_TEXT_SHADOW) != 0) {
      ta.textShadowColor = bta.textShadowColor;
      ta.textShadowOffset = bta.textShadowOffset;
      ta.textShadowRadius = bta.textShadowRadius;
    }
  }

  if (writeText != 0) {
    if ((writeText & NUC_RN_TEXT_COLOR) != 0) {
      ta.foregroundColor = makeSharedColor(patch.color, cache);
      outAppliedText |= NUC_RN_TEXT_COLOR;
    }
    if ((writeText & NUC_RN_TEXT_FONT_FAMILY) != 0 && patch.font_family != nullptr &&
        patch.font_family_len > 0) {
      ta.fontFamily = NucRnRegistry::instance().fontFamilyLocked(patch);
      outAppliedText |= NUC_RN_TEXT_FONT_FAMILY;
    }
    if ((writeText & NUC_RN_TEXT_FONT_SIZE) != 0) {
      ta.fontSize = patch.font_size;
      outAppliedText |= NUC_RN_TEXT_FONT_SIZE;
    }
    if ((writeText & NUC_RN_TEXT_FONT_WEIGHT) != 0) {
      ta.fontWeight = mapFontWeight(patch.font_weight);
      outAppliedText |= NUC_RN_TEXT_FONT_WEIGHT;
    }
    if ((writeText & NUC_RN_TEXT_FONT_STYLE) != 0) {
      ta.fontStyle = mapFontStyle(patch.font_style);
      outAppliedText |= NUC_RN_TEXT_FONT_STYLE;
    }
    if ((writeText & NUC_RN_TEXT_LINE_HEIGHT) != 0) {
      ta.lineHeight = patch.line_height;
      outAppliedText |= NUC_RN_TEXT_LINE_HEIGHT;
    }
    if ((writeText & NUC_RN_TEXT_LETTER_SPACING) != 0) {
      ta.letterSpacing = patch.letter_spacing;
      outAppliedText |= NUC_RN_TEXT_LETTER_SPACING;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_ALIGN) != 0) {
      ta.alignment = mapTextAlign(patch.text_align);
      outAppliedText |= NUC_RN_TEXT_TEXT_ALIGN;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_TRANSFORM) != 0) {
      ta.textTransform = mapTextTransform(patch.text_transform);
      outAppliedText |= NUC_RN_TEXT_TEXT_TRANSFORM;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0) {
      ta.textDecorationLineType = mapTextDecorationLine(patch.text_decoration_line);
      outAppliedText |= NUC_RN_TEXT_TEXT_DECORATION_LINE;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0) {
      ta.textDecorationColor = makeSharedColor(patch.text_decoration_color, cache);
      outAppliedText |= NUC_RN_TEXT_TEXT_DECORATION_COLOR;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0) {
      ta.textDecorationStyle = mapTextDecorationStyle(patch.text_decoration_style);
      outAppliedText |= NUC_RN_TEXT_TEXT_DECORATION_STYLE;
    }
    if ((writeText & NUC_RN_TEXT_TEXT_SHADOW) != 0) {
      ta.textShadowColor = makeSharedColor(patch.text_shadow.color, cache);
      ta.textShadowOffset =
          facebook::react::Size{patch.text_shadow.offset_x, patch.text_shadow.offset_y};
      ta.textShadowRadius = patch.text_shadow.radius;
      outAppliedText |= NUC_RN_TEXT_TEXT_SHADOW;
    }
  }
}

void copyBaselineTextAttributes(
    TextAttributes& ta,
    const TextAttributes& bta,
    uint64_t preserveText) {
  if (preserveText == 0) {
    return;
  }
  if ((preserveText & NUC_RN_TEXT_COLOR) != 0) ta.foregroundColor = bta.foregroundColor;
  if ((preserveText & NUC_RN_TEXT_FONT_FAMILY) != 0) ta.fontFamily = bta.fontFamily;
  if ((preserveText & NUC_RN_TEXT_FONT_SIZE) != 0) ta.fontSize = bta.fontSize;
  if ((preserveText & NUC_RN_TEXT_FONT_WEIGHT) != 0) ta.fontWeight = bta.fontWeight;
  if ((preserveText & NUC_RN_TEXT_FONT_STYLE) != 0) ta.fontStyle = bta.fontStyle;
  if ((preserveText & NUC_RN_TEXT_LINE_HEIGHT) != 0) ta.lineHeight = bta.lineHeight;
  if ((preserveText & NUC_RN_TEXT_LETTER_SPACING) != 0) ta.letterSpacing = bta.letterSpacing;
  if ((preserveText & NUC_RN_TEXT_TEXT_ALIGN) != 0) ta.alignment = bta.alignment;
  if ((preserveText & NUC_RN_TEXT_TEXT_TRANSFORM) != 0) ta.textTransform = bta.textTransform;
  if ((preserveText & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0) {
    ta.textDecorationLineType = bta.textDecorationLineType;
  }
  if ((preserveText & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0) {
    ta.textDecorationColor = bta.textDecorationColor;
  }
  if ((preserveText & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0) {
    ta.textDecorationStyle = bta.textDecorationStyle;
  }
  if ((preserveText & NUC_RN_TEXT_TEXT_SHADOW) != 0) {
    ta.textShadowColor = bta.textShadowColor;
    ta.textShadowOffset = bta.textShadowOffset;
    ta.textShadowRadius = bta.textShadowRadius;
  }
}

void copyBaselineVisualFields(
    ViewProps& dst, const ViewProps& prevBase, uint64_t preserveMask,
    bool preserveBorderColor = true) {
  if (preserveMask == 0) {
    return;
  }
  if ((preserveMask & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0) {
    dst.backgroundColor = prevBase.backgroundColor;
  }
  if ((preserveMask & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) {
    dst.borderColors.top = prevBase.borderColors.top;
  }
  if ((preserveMask & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) {
    dst.borderColors.right = prevBase.borderColors.right;
  }
  if ((preserveMask & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) {
    dst.borderColors.bottom = prevBase.borderColors.bottom;
  }
  if ((preserveMask & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) {
    dst.borderColors.left = prevBase.borderColors.left;
  }
  if (preserveBorderColor && (preserveMask & kBorderColorSidesMask) != 0) {
    dst.borderColors.all = prevBase.borderColors.all;
  }
  if ((preserveMask & NUC_RN_VISUAL_BORDER_STYLE) != 0) {
    dst.borderStyles = prevBase.borderStyles;
  }
  if ((preserveMask & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0) {
    dst.borderRadii.topLeft = prevBase.borderRadii.topLeft;
  }
  if ((preserveMask & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0) {
    dst.borderRadii.topRight = prevBase.borderRadii.topRight;
  }
  if ((preserveMask & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0) {
    dst.borderRadii.bottomRight = prevBase.borderRadii.bottomRight;
  }
  if ((preserveMask & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0) {
    dst.borderRadii.bottomLeft = prevBase.borderRadii.bottomLeft;
  }
  if ((preserveMask & (NUC_RN_VISUAL_OPACITY | NUC_RN_VISUAL_VISIBILITY)) != 0) {
    dst.opacity = prevBase.opacity;
  }
  if ((preserveMask & NUC_RN_VISUAL_POINTER_EVENTS) != 0) {
    dst.pointerEvents = prevBase.pointerEvents;
  }
  if ((preserveMask & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0) {
    dst.backfaceVisibility = prevBase.backfaceVisibility;
  }
  if ((preserveMask & NUC_RN_VISUAL_OUTLINE_COLOR) != 0) {
    dst.outlineColor = prevBase.outlineColor;
  }
  if ((preserveMask & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0) {
    dst.outlineWidth = prevBase.outlineWidth;
  }
  if ((preserveMask & NUC_RN_VISUAL_OUTLINE_STYLE) != 0) {
    dst.outlineStyle = prevBase.outlineStyle;
  }
  if ((preserveMask & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0) {
    dst.outlineOffset = prevBase.outlineOffset;
  }
  if ((preserveMask & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0) {
    dst.mixBlendMode = prevBase.mixBlendMode;
  }

#ifdef RN_SERIALIZABLE_STATE
  if (dst.rawProps.isObject()) {
    const folly::dynamic* srcRaw = prevBase.rawProps.isObject() ? &prevBase.rawProps : nullptr;
    if ((preserveMask & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "backgroundColor");
    if ((preserveMask & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderTopColor");
    if ((preserveMask & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderRightColor");
    if ((preserveMask & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderBottomColor");
    if ((preserveMask & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderLeftColor");
    if ((preserveMask & NUC_RN_VISUAL_BORDER_STYLE) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderStyle");
    if ((preserveMask & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderTopLeftRadius");
    if ((preserveMask & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderTopRightRadius");
    if ((preserveMask & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderBottomRightRadius");
    if ((preserveMask & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderBottomLeftRadius");
    constexpr uint64_t kAnyBorderRadiusMask =
        NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS | NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS |
        NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS | NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;
    if (preserveBorderColor && (preserveMask & kBorderColorSidesMask) != 0) {
      copyOrEraseRawKey(dst.rawProps, srcRaw, "borderColor");
    }
    if ((preserveMask & kAnyBorderRadiusMask) != 0 && srcRaw != nullptr &&
        dst.rawProps.count("borderRadius") == 0) {
      auto sit = srcRaw->find("borderRadius");
      if (sit != srcRaw->items().end()) {
        dst.rawProps["borderRadius"] = sit->second;
      }
    }
    if ((preserveMask & (NUC_RN_VISUAL_OPACITY | NUC_RN_VISUAL_VISIBILITY)) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "opacity");
    if ((preserveMask & NUC_RN_VISUAL_POINTER_EVENTS) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "pointerEvents");
    if ((preserveMask & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "backfaceVisibility");
    if ((preserveMask & NUC_RN_VISUAL_OUTLINE_COLOR) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "outlineColor");
    if ((preserveMask & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "outlineWidth");
    if ((preserveMask & NUC_RN_VISUAL_OUTLINE_STYLE) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "outlineStyle");
    if ((preserveMask & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "outlineOffset");
    if ((preserveMask & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "mixBlendMode");
  }
#endif
}

void copyBaselineParagraphFields(
    ParagraphProps& dst,
    const ParagraphProps& prevBase,
    uint64_t preserveText) {
  if (preserveText == 0) {
    return;
  }
  auto& ta = dst.textAttributes;
  const auto& bta = prevBase.textAttributes;
  if ((preserveText & NUC_RN_TEXT_COLOR) != 0) ta.foregroundColor = bta.foregroundColor;
  if ((preserveText & NUC_RN_TEXT_FONT_FAMILY) != 0) ta.fontFamily = bta.fontFamily;
  if ((preserveText & NUC_RN_TEXT_FONT_SIZE) != 0) ta.fontSize = bta.fontSize;
  if ((preserveText & NUC_RN_TEXT_FONT_WEIGHT) != 0) ta.fontWeight = bta.fontWeight;
  if ((preserveText & NUC_RN_TEXT_FONT_STYLE) != 0) ta.fontStyle = bta.fontStyle;
  if ((preserveText & NUC_RN_TEXT_LINE_HEIGHT) != 0) ta.lineHeight = bta.lineHeight;
  if ((preserveText & NUC_RN_TEXT_LETTER_SPACING) != 0) ta.letterSpacing = bta.letterSpacing;
  if ((preserveText & NUC_RN_TEXT_TEXT_ALIGN) != 0) ta.alignment = bta.alignment;
  if ((preserveText & NUC_RN_TEXT_TEXT_TRANSFORM) != 0) ta.textTransform = bta.textTransform;
  if ((preserveText & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0) {
    ta.textDecorationLineType = bta.textDecorationLineType;
  }
  if ((preserveText & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0) {
    ta.textDecorationColor = bta.textDecorationColor;
  }
  if ((preserveText & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0) {
    ta.textDecorationStyle = bta.textDecorationStyle;
  }
  if ((preserveText & NUC_RN_TEXT_TEXT_SHADOW) != 0) {
    ta.textShadowColor = bta.textShadowColor;
    ta.textShadowOffset = bta.textShadowOffset;
    ta.textShadowRadius = bta.textShadowRadius;
  }
  if ((preserveText & (NUC_RN_TEXT_LINE_CLAMP | NUC_RN_TEXT_TEXT_WRAP_MODE)) != 0) {
    dst.paragraphAttributes.maximumNumberOfLines =
        prevBase.paragraphAttributes.maximumNumberOfLines;
  }
  if ((preserveText & NUC_RN_TEXT_TEXT_OVERFLOW) != 0) {
    dst.paragraphAttributes.ellipsizeMode = prevBase.paragraphAttributes.ellipsizeMode;
  }

#ifdef RN_SERIALIZABLE_STATE
  if (dst.rawProps.isObject()) {
    const folly::dynamic* srcRaw = prevBase.rawProps.isObject() ? &prevBase.rawProps : nullptr;
    if ((preserveText & (NUC_RN_TEXT_LINE_CLAMP | NUC_RN_TEXT_TEXT_WRAP_MODE)) != 0) {
      copyOrEraseRawKey(dst.rawProps, srcRaw, "numberOfLines");
    }
    if ((preserveText & NUC_RN_TEXT_TEXT_OVERFLOW) != 0) {
      copyOrEraseRawKey(dst.rawProps, srcRaw, "ellipsizeMode");
    }
    if ((preserveText & NUC_RN_TEXT_TEXT_ALIGN) != 0) {
      copyOrEraseRawKey(dst.rawProps, srcRaw, "textAlign");
    }
  }
#endif
}

void copyBaselineLayoutFields(
    ViewProps& dst,
    const ViewProps& prevBase,
    uint64_t preserveMask,
    bool preserveFlexShorthand = true,
    bool preserveBorderWidth = true) {
  if (preserveMask == 0) {
    return;
  }
  namespace yg = facebook::yoga;
  auto& ys = dst.yogaStyle;
  const auto& bys = prevBase.yogaStyle;
  if ((preserveMask & NUC_RN_LAYOUT_DISPLAY) != 0) ys.setDisplay(bys.display());
  if ((preserveMask & NUC_RN_LAYOUT_POSITION) != 0) ys.setPositionType(bys.positionType());
  if ((preserveMask & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0) ys.setFlexDirection(bys.flexDirection());
  if ((preserveMask & NUC_RN_LAYOUT_FLEX_WRAP) != 0) ys.setFlexWrap(bys.flexWrap());
  if ((preserveMask & NUC_RN_LAYOUT_JUSTIFY_CONTENT) != 0) ys.setJustifyContent(bys.justifyContent());
  if ((preserveMask & NUC_RN_LAYOUT_ALIGN_ITEMS) != 0) ys.setAlignItems(bys.alignItems());
  if ((preserveMask & NUC_RN_LAYOUT_ALIGN_SELF) != 0) ys.setAlignSelf(bys.alignSelf());
  if ((preserveMask & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0) ys.setAlignContent(bys.alignContent());
  if ((preserveMask & NUC_RN_LAYOUT_FLEX_GROW) != 0) ys.setFlexGrow(bys.flexGrow());
  if ((preserveMask & NUC_RN_LAYOUT_FLEX_SHRINK) != 0) ys.setFlexShrink(bys.flexShrink());
  if ((preserveMask & NUC_RN_LAYOUT_FLEX_BASIS) != 0) {
    ys.setFlexBasis(bys.flexBasis());
    if (preserveFlexShorthand) {
      ys.setFlex(bys.flex());
    }
  }
  if ((preserveMask & NUC_RN_LAYOUT_ROW_GAP) != 0) ys.setGap(yg::Gutter::Row, bys.gap(yg::Gutter::Row));
  if ((preserveMask & NUC_RN_LAYOUT_COLUMN_GAP) != 0) ys.setGap(yg::Gutter::Column, bys.gap(yg::Gutter::Column));
  if ((preserveMask & NUC_RN_LAYOUT_WIDTH) != 0) ys.setDimension(yg::Dimension::Width, bys.dimension(yg::Dimension::Width));
  if ((preserveMask & NUC_RN_LAYOUT_HEIGHT) != 0) ys.setDimension(yg::Dimension::Height, bys.dimension(yg::Dimension::Height));
  if ((preserveMask & NUC_RN_LAYOUT_MIN_WIDTH) != 0) ys.setMinDimension(yg::Dimension::Width, bys.minDimension(yg::Dimension::Width));
  if ((preserveMask & NUC_RN_LAYOUT_MIN_HEIGHT) != 0) ys.setMinDimension(yg::Dimension::Height, bys.minDimension(yg::Dimension::Height));
  if ((preserveMask & NUC_RN_LAYOUT_MAX_WIDTH) != 0) ys.setMaxDimension(yg::Dimension::Width, bys.maxDimension(yg::Dimension::Width));
  if ((preserveMask & NUC_RN_LAYOUT_MAX_HEIGHT) != 0) ys.setMaxDimension(yg::Dimension::Height, bys.maxDimension(yg::Dimension::Height));
  if ((preserveMask & NUC_RN_LAYOUT_ASPECT_RATIO) != 0) ys.setAspectRatio(bys.aspectRatio());
  if ((preserveMask & NUC_RN_LAYOUT_PADDING_TOP) != 0) ys.setPadding(yg::Edge::Top, bys.padding(yg::Edge::Top));
  if ((preserveMask & NUC_RN_LAYOUT_PADDING_RIGHT) != 0) ys.setPadding(yg::Edge::Right, bys.padding(yg::Edge::Right));
  if ((preserveMask & NUC_RN_LAYOUT_PADDING_BOTTOM) != 0) ys.setPadding(yg::Edge::Bottom, bys.padding(yg::Edge::Bottom));
  if ((preserveMask & NUC_RN_LAYOUT_PADDING_LEFT) != 0) ys.setPadding(yg::Edge::Left, bys.padding(yg::Edge::Left));
  if ((preserveMask & NUC_RN_LAYOUT_MARGIN_TOP) != 0) ys.setMargin(yg::Edge::Top, bys.margin(yg::Edge::Top));
  if ((preserveMask & NUC_RN_LAYOUT_MARGIN_RIGHT) != 0) ys.setMargin(yg::Edge::Right, bys.margin(yg::Edge::Right));
  if ((preserveMask & NUC_RN_LAYOUT_MARGIN_BOTTOM) != 0) ys.setMargin(yg::Edge::Bottom, bys.margin(yg::Edge::Bottom));
  if ((preserveMask & NUC_RN_LAYOUT_MARGIN_LEFT) != 0) ys.setMargin(yg::Edge::Left, bys.margin(yg::Edge::Left));
  if ((preserveMask & NUC_RN_LAYOUT_TOP) != 0) ys.setPosition(yg::Edge::Top, bys.position(yg::Edge::Top));
  if ((preserveMask & NUC_RN_LAYOUT_RIGHT) != 0) ys.setPosition(yg::Edge::Right, bys.position(yg::Edge::Right));
  if ((preserveMask & NUC_RN_LAYOUT_BOTTOM) != 0) ys.setPosition(yg::Edge::Bottom, bys.position(yg::Edge::Bottom));
  if ((preserveMask & NUC_RN_LAYOUT_LEFT) != 0) ys.setPosition(yg::Edge::Left, bys.position(yg::Edge::Left));
  if ((preserveMask & NUC_RN_LAYOUT_OVERFLOW) != 0) ys.setOverflow(bys.overflow());
  if ((preserveMask & NUC_RN_LAYOUT_DIRECTION) != 0) ys.setDirection(bys.direction());
  if ((preserveMask & NUC_RN_LAYOUT_Z_INDEX) != 0) dst.zIndex = prevBase.zIndex;
  if ((preserveMask & NUC_RN_LAYOUT_BOX_SIZING) != 0) ys.setBoxSizing(bys.boxSizing());
  if ((preserveMask & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0) ys.setBorder(yg::Edge::Top, bys.border(yg::Edge::Top));
  if ((preserveMask & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0) ys.setBorder(yg::Edge::Right, bys.border(yg::Edge::Right));
  if ((preserveMask & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0) ys.setBorder(yg::Edge::Bottom, bys.border(yg::Edge::Bottom));
  if ((preserveMask & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0) ys.setBorder(yg::Edge::Left, bys.border(yg::Edge::Left));
  if (preserveBorderWidth && (preserveMask & kBorderWidthSidesMask) != 0) ys.setBorder(yg::Edge::All, bys.border(yg::Edge::All));
#ifdef RN_SERIALIZABLE_STATE
  if ((preserveMask & (kAndroidRawLayoutMask | kYogaBlockChildFlexItemMask)) != 0 &&
      dst.rawProps.isObject()) {
    const folly::dynamic* srcRaw = prevBase.rawProps.isObject() ? &prevBase.rawProps : nullptr;
    if ((preserveMask & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderTopWidth");
    if ((preserveMask & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderRightWidth");
    if ((preserveMask & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderBottomWidth");
    if ((preserveMask & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderLeftWidth");
    if (preserveBorderWidth && (preserveMask & kBorderWidthSidesMask) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "borderWidth");
    if ((preserveMask & NUC_RN_LAYOUT_OVERFLOW) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "overflow");
    if ((preserveMask & NUC_RN_LAYOUT_Z_INDEX) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "zIndex");
    if ((preserveMask & NUC_RN_LAYOUT_ALIGN_SELF) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "alignSelf");
    if ((preserveMask & NUC_RN_LAYOUT_FLEX_GROW) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "flexGrow");
    if ((preserveMask & NUC_RN_LAYOUT_FLEX_SHRINK) != 0) copyOrEraseRawKey(dst.rawProps, srcRaw, "flexShrink");
    if ((preserveMask & NUC_RN_LAYOUT_FLEX_BASIS) != 0) {
      copyOrEraseRawKey(dst.rawProps, srcRaw, "flexBasis");
      if (preserveFlexShorthand) {
        copyOrEraseRawKey(dst.rawProps, srcRaw, "flex");
      }
    }
  }
#endif
}

uint64_t unchangedOverriddenLayoutBits(
    const ViewProps& incoming,
    const ViewProps& lastApplied,
    uint64_t candidateMask) {
  if (candidateMask == 0) {
    return 0;
  }
  namespace yg = facebook::yoga;
  const auto& iys = incoming.yogaStyle;
  const auto& lys = lastApplied.yogaStyle;
  uint64_t keep = 0;
  if ((candidateMask & NUC_RN_LAYOUT_DISPLAY) != 0 && iys.display() == lys.display()) keep |= NUC_RN_LAYOUT_DISPLAY;
  if ((candidateMask & NUC_RN_LAYOUT_POSITION) != 0 && iys.positionType() == lys.positionType()) keep |= NUC_RN_LAYOUT_POSITION;
  if ((candidateMask & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0 && iys.flexDirection() == lys.flexDirection()) keep |= NUC_RN_LAYOUT_FLEX_DIRECTION;
  if ((candidateMask & NUC_RN_LAYOUT_FLEX_WRAP) != 0 && iys.flexWrap() == lys.flexWrap()) keep |= NUC_RN_LAYOUT_FLEX_WRAP;
  if ((candidateMask & NUC_RN_LAYOUT_JUSTIFY_CONTENT) != 0 && iys.justifyContent() == lys.justifyContent()) keep |= NUC_RN_LAYOUT_JUSTIFY_CONTENT;
  if ((candidateMask & NUC_RN_LAYOUT_ALIGN_ITEMS) != 0 && iys.alignItems() == lys.alignItems()) keep |= NUC_RN_LAYOUT_ALIGN_ITEMS;
  if ((candidateMask & NUC_RN_LAYOUT_ALIGN_SELF) != 0 && iys.alignSelf() == lys.alignSelf()) keep |= NUC_RN_LAYOUT_ALIGN_SELF;
  if ((candidateMask & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0 && iys.alignContent() == lys.alignContent()) keep |= NUC_RN_LAYOUT_ALIGN_CONTENT;
  if ((candidateMask & NUC_RN_LAYOUT_FLEX_GROW) != 0 && iys.flexGrow() == lys.flexGrow()) keep |= NUC_RN_LAYOUT_FLEX_GROW;
  if ((candidateMask & NUC_RN_LAYOUT_FLEX_SHRINK) != 0 && iys.flexShrink() == lys.flexShrink()) keep |= NUC_RN_LAYOUT_FLEX_SHRINK;
  if ((candidateMask & NUC_RN_LAYOUT_FLEX_BASIS) != 0 && iys.flexBasis() == lys.flexBasis() &&
      iys.flex() == lys.flex()) {
    keep |= NUC_RN_LAYOUT_FLEX_BASIS;
  }
  if ((candidateMask & NUC_RN_LAYOUT_ROW_GAP) != 0 && iys.gap(yg::Gutter::Row) == lys.gap(yg::Gutter::Row)) keep |= NUC_RN_LAYOUT_ROW_GAP;
  if ((candidateMask & NUC_RN_LAYOUT_COLUMN_GAP) != 0 && iys.gap(yg::Gutter::Column) == lys.gap(yg::Gutter::Column)) keep |= NUC_RN_LAYOUT_COLUMN_GAP;
  if ((candidateMask & NUC_RN_LAYOUT_WIDTH) != 0 && iys.dimension(yg::Dimension::Width) == lys.dimension(yg::Dimension::Width)) keep |= NUC_RN_LAYOUT_WIDTH;
  if ((candidateMask & NUC_RN_LAYOUT_HEIGHT) != 0 && iys.dimension(yg::Dimension::Height) == lys.dimension(yg::Dimension::Height)) keep |= NUC_RN_LAYOUT_HEIGHT;
  if ((candidateMask & NUC_RN_LAYOUT_MIN_WIDTH) != 0 && iys.minDimension(yg::Dimension::Width) == lys.minDimension(yg::Dimension::Width)) keep |= NUC_RN_LAYOUT_MIN_WIDTH;
  if ((candidateMask & NUC_RN_LAYOUT_MIN_HEIGHT) != 0 && iys.minDimension(yg::Dimension::Height) == lys.minDimension(yg::Dimension::Height)) keep |= NUC_RN_LAYOUT_MIN_HEIGHT;
  if ((candidateMask & NUC_RN_LAYOUT_MAX_WIDTH) != 0 && iys.maxDimension(yg::Dimension::Width) == lys.maxDimension(yg::Dimension::Width)) keep |= NUC_RN_LAYOUT_MAX_WIDTH;
  if ((candidateMask & NUC_RN_LAYOUT_MAX_HEIGHT) != 0 && iys.maxDimension(yg::Dimension::Height) == lys.maxDimension(yg::Dimension::Height)) keep |= NUC_RN_LAYOUT_MAX_HEIGHT;
  if ((candidateMask & NUC_RN_LAYOUT_ASPECT_RATIO) != 0 && iys.aspectRatio() == lys.aspectRatio()) keep |= NUC_RN_LAYOUT_ASPECT_RATIO;
  if ((candidateMask & NUC_RN_LAYOUT_PADDING_TOP) != 0 && iys.padding(yg::Edge::Top) == lys.padding(yg::Edge::Top)) keep |= NUC_RN_LAYOUT_PADDING_TOP;
  if ((candidateMask & NUC_RN_LAYOUT_PADDING_RIGHT) != 0 && iys.padding(yg::Edge::Right) == lys.padding(yg::Edge::Right)) keep |= NUC_RN_LAYOUT_PADDING_RIGHT;
  if ((candidateMask & NUC_RN_LAYOUT_PADDING_BOTTOM) != 0 && iys.padding(yg::Edge::Bottom) == lys.padding(yg::Edge::Bottom)) keep |= NUC_RN_LAYOUT_PADDING_BOTTOM;
  if ((candidateMask & NUC_RN_LAYOUT_PADDING_LEFT) != 0 && iys.padding(yg::Edge::Left) == lys.padding(yg::Edge::Left)) keep |= NUC_RN_LAYOUT_PADDING_LEFT;
  if ((candidateMask & NUC_RN_LAYOUT_MARGIN_TOP) != 0 && iys.margin(yg::Edge::Top) == lys.margin(yg::Edge::Top)) keep |= NUC_RN_LAYOUT_MARGIN_TOP;
  if ((candidateMask & NUC_RN_LAYOUT_MARGIN_RIGHT) != 0 && iys.margin(yg::Edge::Right) == lys.margin(yg::Edge::Right)) keep |= NUC_RN_LAYOUT_MARGIN_RIGHT;
  if ((candidateMask & NUC_RN_LAYOUT_MARGIN_BOTTOM) != 0 && iys.margin(yg::Edge::Bottom) == lys.margin(yg::Edge::Bottom)) keep |= NUC_RN_LAYOUT_MARGIN_BOTTOM;
  if ((candidateMask & NUC_RN_LAYOUT_MARGIN_LEFT) != 0 && iys.margin(yg::Edge::Left) == lys.margin(yg::Edge::Left)) keep |= NUC_RN_LAYOUT_MARGIN_LEFT;
  if ((candidateMask & NUC_RN_LAYOUT_TOP) != 0 && iys.position(yg::Edge::Top) == lys.position(yg::Edge::Top)) keep |= NUC_RN_LAYOUT_TOP;
  if ((candidateMask & NUC_RN_LAYOUT_RIGHT) != 0 && iys.position(yg::Edge::Right) == lys.position(yg::Edge::Right)) keep |= NUC_RN_LAYOUT_RIGHT;
  if ((candidateMask & NUC_RN_LAYOUT_BOTTOM) != 0 && iys.position(yg::Edge::Bottom) == lys.position(yg::Edge::Bottom)) keep |= NUC_RN_LAYOUT_BOTTOM;
  if ((candidateMask & NUC_RN_LAYOUT_LEFT) != 0 && iys.position(yg::Edge::Left) == lys.position(yg::Edge::Left)) keep |= NUC_RN_LAYOUT_LEFT;
  if ((candidateMask & NUC_RN_LAYOUT_OVERFLOW) != 0 && iys.overflow() == lys.overflow()) keep |= NUC_RN_LAYOUT_OVERFLOW;
  if ((candidateMask & NUC_RN_LAYOUT_DIRECTION) != 0 && iys.direction() == lys.direction()) keep |= NUC_RN_LAYOUT_DIRECTION;
  if ((candidateMask & NUC_RN_LAYOUT_Z_INDEX) != 0 && incoming.zIndex == lastApplied.zIndex) keep |= NUC_RN_LAYOUT_Z_INDEX;
  if ((candidateMask & NUC_RN_LAYOUT_BOX_SIZING) != 0 && iys.boxSizing() == lys.boxSizing()) keep |= NUC_RN_LAYOUT_BOX_SIZING;
  if ((candidateMask & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0 && iys.border(yg::Edge::Top) == lys.border(yg::Edge::Top)) keep |= NUC_RN_LAYOUT_BORDER_TOP_WIDTH;
  if ((candidateMask & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0 && iys.border(yg::Edge::Right) == lys.border(yg::Edge::Right)) keep |= NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH;
  if ((candidateMask & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0 && iys.border(yg::Edge::Bottom) == lys.border(yg::Edge::Bottom)) keep |= NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH;
  if ((candidateMask & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0 && iys.border(yg::Edge::Left) == lys.border(yg::Edge::Left)) keep |= NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;
  return keep;
}

} // namespace

uint64_t unchangedOverriddenVisualBits(
    const ViewProps& incoming,
    const ViewProps& lastApplied,
    uint64_t candidateMask) {
  if (candidateMask == 0) {
    return 0;
  }
  uint64_t keep = 0;
  if ((candidateMask & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0 &&
      incoming.backgroundColor == lastApplied.backgroundColor) {
    keep |= NUC_RN_VISUAL_BACKGROUND_COLOR;
  }
  if ((candidateMask & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0 &&
      incoming.borderColors.top == lastApplied.borderColors.top) {
    keep |= NUC_RN_VISUAL_BORDER_TOP_COLOR;
  }
  if ((candidateMask & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0 &&
      incoming.borderColors.right == lastApplied.borderColors.right) {
    keep |= NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
  }
  if ((candidateMask & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0 &&
      incoming.borderColors.bottom == lastApplied.borderColors.bottom) {
    keep |= NUC_RN_VISUAL_BORDER_BOTTOM_COLOR;
  }
  if ((candidateMask & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0 &&
      incoming.borderColors.left == lastApplied.borderColors.left) {
    keep |= NUC_RN_VISUAL_BORDER_LEFT_COLOR;
  }
  if ((candidateMask & NUC_RN_VISUAL_BORDER_STYLE) != 0 &&
      incoming.borderStyles == lastApplied.borderStyles) {
    keep |= NUC_RN_VISUAL_BORDER_STYLE;
  }
  if ((candidateMask & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0 &&
      incoming.borderRadii.topLeft == lastApplied.borderRadii.topLeft) {
    keep |= NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS;
  }
  if ((candidateMask & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0 &&
      incoming.borderRadii.topRight == lastApplied.borderRadii.topRight) {
    keep |= NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS;
  }
  if ((candidateMask & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0 &&
      incoming.borderRadii.bottomRight == lastApplied.borderRadii.bottomRight) {
    keep |= NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS;
  }
  if ((candidateMask & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0 &&
      incoming.borderRadii.bottomLeft == lastApplied.borderRadii.bottomLeft) {
    keep |= NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;
  }
  if ((candidateMask & (NUC_RN_VISUAL_OPACITY | NUC_RN_VISUAL_VISIBILITY)) != 0 &&
      incoming.opacity == lastApplied.opacity) {
    keep |= (candidateMask & (NUC_RN_VISUAL_OPACITY | NUC_RN_VISUAL_VISIBILITY));
  }
  if ((candidateMask & NUC_RN_VISUAL_POINTER_EVENTS) != 0 &&
      incoming.pointerEvents == lastApplied.pointerEvents) {
    keep |= NUC_RN_VISUAL_POINTER_EVENTS;
  }
  if ((candidateMask & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0 &&
      incoming.backfaceVisibility == lastApplied.backfaceVisibility) {
    keep |= NUC_RN_VISUAL_BACKFACE_VISIBILITY;
  }
  if ((candidateMask & NUC_RN_VISUAL_OUTLINE_COLOR) != 0 &&
      incoming.outlineColor == lastApplied.outlineColor) {
    keep |= NUC_RN_VISUAL_OUTLINE_COLOR;
  }
  if ((candidateMask & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0 &&
      incoming.outlineWidth == lastApplied.outlineWidth) {
    keep |= NUC_RN_VISUAL_OUTLINE_WIDTH;
  }
  if ((candidateMask & NUC_RN_VISUAL_OUTLINE_STYLE) != 0 &&
      incoming.outlineStyle == lastApplied.outlineStyle) {
    keep |= NUC_RN_VISUAL_OUTLINE_STYLE;
  }
  if ((candidateMask & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0 &&
      incoming.outlineOffset == lastApplied.outlineOffset) {
    keep |= NUC_RN_VISUAL_OUTLINE_OFFSET;
  }
  if ((candidateMask & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0 &&
      incoming.mixBlendMode == lastApplied.mixBlendMode) {
    keep |= NUC_RN_VISUAL_MIX_BLEND_MODE;
  }
  return keep;
}

uint64_t unchangedOverriddenTextBits(
    const TextAttributes& incoming,
    const TextAttributes& lastApplied,
    uint64_t candidateMask) {
  if (candidateMask == 0) {
    return 0;
  }
  uint64_t keep = 0;
  if ((candidateMask & NUC_RN_TEXT_COLOR) != 0 &&
      incoming.foregroundColor == lastApplied.foregroundColor) {
    keep |= NUC_RN_TEXT_COLOR;
  }
  if ((candidateMask & NUC_RN_TEXT_FONT_FAMILY) != 0 &&
      incoming.fontFamily == lastApplied.fontFamily) {
    keep |= NUC_RN_TEXT_FONT_FAMILY;
  }
  if ((candidateMask & NUC_RN_TEXT_FONT_SIZE) != 0 &&
      incoming.fontSize == lastApplied.fontSize) {
    keep |= NUC_RN_TEXT_FONT_SIZE;
  }
  if ((candidateMask & NUC_RN_TEXT_FONT_WEIGHT) != 0 &&
      incoming.fontWeight == lastApplied.fontWeight) {
    keep |= NUC_RN_TEXT_FONT_WEIGHT;
  }
  if ((candidateMask & NUC_RN_TEXT_FONT_STYLE) != 0 &&
      incoming.fontStyle == lastApplied.fontStyle) {
    keep |= NUC_RN_TEXT_FONT_STYLE;
  }
  if ((candidateMask & NUC_RN_TEXT_LINE_HEIGHT) != 0 &&
      incoming.lineHeight == lastApplied.lineHeight) {
    keep |= NUC_RN_TEXT_LINE_HEIGHT;
  }
  if ((candidateMask & NUC_RN_TEXT_LETTER_SPACING) != 0 &&
      incoming.letterSpacing == lastApplied.letterSpacing) {
    keep |= NUC_RN_TEXT_LETTER_SPACING;
  }
  if ((candidateMask & NUC_RN_TEXT_TEXT_ALIGN) != 0 &&
      incoming.alignment == lastApplied.alignment) {
    keep |= NUC_RN_TEXT_TEXT_ALIGN;
  }
  if ((candidateMask & NUC_RN_TEXT_TEXT_TRANSFORM) != 0 &&
      incoming.textTransform == lastApplied.textTransform) {
    keep |= NUC_RN_TEXT_TEXT_TRANSFORM;
  }
  if ((candidateMask & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0 &&
      incoming.textDecorationLineType == lastApplied.textDecorationLineType) {
    keep |= NUC_RN_TEXT_TEXT_DECORATION_LINE;
  }
  if ((candidateMask & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0 &&
      incoming.textDecorationColor == lastApplied.textDecorationColor) {
    keep |= NUC_RN_TEXT_TEXT_DECORATION_COLOR;
  }
  if ((candidateMask & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0 &&
      incoming.textDecorationStyle == lastApplied.textDecorationStyle) {
    keep |= NUC_RN_TEXT_TEXT_DECORATION_STYLE;
  }
  if ((candidateMask & NUC_RN_TEXT_TEXT_SHADOW) != 0 &&
      incoming.textShadowColor == lastApplied.textShadowColor &&
      incoming.textShadowOffset == lastApplied.textShadowOffset &&
      incoming.textShadowRadius == lastApplied.textShadowRadius) {
    keep |= NUC_RN_TEXT_TEXT_SHADOW;
  }
  return keep;
}

uint64_t materializedFlexGrowCarryoverBit(
    const ViewProps& incoming,
    const ViewProps& prevBase,
    const ViewProps& lastApplied,
    uint64_t prevAppliedLayout) {
  if ((prevAppliedLayout & NUC_RN_LAYOUT_FLEX_BASIS) == 0 ||
      (prevAppliedLayout & NUC_RN_LAYOUT_FLEX_GROW) != 0) {
    return 0;
  }
  const auto& bys = prevBase.yogaStyle;
  const auto& lys = lastApplied.yogaStyle;
  const auto& iys = incoming.yogaStyle;
  if (bys.flex().isDefined() && bys.flex().unwrap() > 0.0f &&
      bys.flexGrow().isUndefined() && lys.flex().isUndefined() &&
      lys.flexGrow() == bys.flex() && iys.flexGrow() == lys.flexGrow()) {
    return NUC_RN_LAYOUT_FLEX_GROW;
  }
  return 0;
}

namespace {

// On Android and Apple Clang the dynamic names use the Itanium ABI. Use
// these only to exclude substituted classes. Importing the classes' RTTI
// is not portable across the prebuilt RN binaries (notably on iOS).
struct StockViewFactory {
  Props::Shared reference;
  const Props::Shared* current{nullptr};

  bool accepts(const Props::Shared& value) const {
    return current && matchesViewReference<ViewProps>(value, reference) &&
        ((value == reference) == samePropsOwner(value, reference)) &&
        ((value == *current) == samePropsOwner(value, *current));
  }

  bool bind(const ShadowNode& node) {
    const auto& family = node.getFamily();
    const auto& descriptor = node.getComponentDescriptor();
    if (family.getComponentName() != ViewComponentName ||
        family.getComponentHandle() != ViewShadowNode::Handle() ||
        &family.getComponentDescriptor() != &descriptor ||
        std::strcmp(typeid(node).name(), "N8facebook5react14ViewShadowNodeE") != 0 ||
        std::strcmp(typeid(descriptor).name(), "N8facebook5react23ViewComponentDescriptorE") != 0 ||
        descriptor.getComponentName() != ViewComponentName ||
        descriptor.getComponentHandle() != ViewShadowNode::Handle()) {
      return false;
    }
    auto container = node.getContextContainer();
    if (!container) return false;
    PropsParserContext context{node.getSurfaceId(), *container};
    // This is the descriptor's shared const default. Never use it as a destination.
    reference = descriptor.cloneProps(context, nullptr, RawProps{});
    if (!reference) return false;
    current = &node.getProps();
    const Props& expected = *reference;
    return std::strcmp(typeid(expected).name(), "N8facebook5react19ViewShadowNodePropsE") == 0 &&
        accepts(node.getProps());
  }

  Props::Shared copy(
      const ShadowNode& node, const Props::Shared& source, RawProps raw) const {
    return freshViewProps<ViewProps>(source, reference, [&](const Props::Shared& base) {
      const auto container = node.getContextContainer();
      PropsParserContext context{node.getSurfaceId(), *container};
      return node.getComponentDescriptor().cloneProps(context, base, std::move(raw));
    });
  }
};

} // namespace

bool validStockViewNode(const ShadowNode& node) {
  return StockViewFactory{}.bind(node);
}

#ifdef __ANDROID__
// Called outside the registry and mounting locks. Never modify a React,
// canonical or cached props object. Only the private copy gets a new raw map.
Props::Shared copyAndroidMountProps(const ShadowNode& node, const folly::dynamic& raw) {
  const auto& src = node.getProps();
  if (!src || !raw.isObject()) return {};
  const auto* view = dynamic_cast<const ViewProps*>(src.get());
  if (!view) return {};
  Props::Shared copy;
  if (node.getComponentName() == ViewComponentName &&
      node.getComponentHandle() == ViewShadowNode::Handle()) {
    if constexpr (kDistinctViewProps) {
      copy = parseStockViewProps(node, src, RawProps{});
    } else {
      // The stock alias can be instantiated in RN or in the app DSO.
      const auto& desc = node.getComponentDescriptor();
      if (desc.getComponentName() != ViewComponentName ||
          desc.getComponentHandle() != ViewShadowNode::Handle() ||
          &node.getFamily().getComponentDescriptor() != &desc ||
          std::strcmp(typeid(node).name(), "N8facebook5react14ViewShadowNodeE") != 0 ||
          std::strcmp(typeid(desc).name(), "N8facebook5react23ViewComponentDescriptorE") != 0 ||
          std::strcmp(typeid(*view).name(), typeid(ViewProps).name()) != 0) return {};
      copy = clonePropsObject(*view, node.getSurfaceId());
    }
  }
#ifdef NUC_RN_FULL
  else if (node.getComponentName() == NucCssViewComponentName &&
           node.getComponentHandle() == CssViewShadowNode::Handle() &&
           dynamic_cast<const CssViewShadowNode*>(&node)) {
    const auto* css = dynamic_cast<const NucCssViewProps*>(src.get());
    if (!css) return {};
    copy = clonePropsObject(*css, node.getSurfaceId());
  }
#endif
  const auto* typed = dynamic_cast<const ViewProps*>(copy.get());
  if (!typed || copy.use_count() != 1 || copy == src || samePropsOwner(copy, src) ||
      typed->nativeId != view->nativeId || typed->yogaStyle != view->yogaStyle ||
      !typed->getDiffProps(view).empty() || !view->getDiffProps(typed).empty()) return {};
  copy->ensureUnsealed();
  std::const_pointer_cast<Props>(copy)->rawProps = raw;
  return copy;
}
#endif

Props::Shared parseStockViewProps(
    const ShadowNode& node, const Props::Shared& source, RawProps raw) {
  StockViewFactory factory;
  if (!factory.bind(node) || !factory.accepts(source)) return {};
  return factory.copy(node, source, std::move(raw));
}

void excludeCleanCloneFields(
    InlineStyleMasks& stale, const Props& incoming, const Props& baseline) {
  if (typeid(incoming) != typeid(baseline)) return;
  InlineStyleMasks raw{};
#if defined(__ANDROID__) && defined(RN_SERIALIZABLE_STATE)
  if (incoming.rawProps.isObject() && !incoming.rawProps.empty()) {
    raw = freshInlineMasks(
        InlineStyleMasks{}, incoming.rawProps.items(),
        [](const auto& key) { return computeInlineStyleMasks(key, 0); },
        [](const auto&) { return true; });
  }
#endif
  const auto compare = comparableCloneFields(stale, raw);
  if (compare.layoutMask || compare.visualMask) {
    const auto* view = dynamic_cast<const ViewProps*>(&incoming);
    const auto* base = dynamic_cast<const ViewProps*>(&baseline);
    if (view && base) {
      stale.layoutMask &= ~unchangedOverriddenLayoutBits(*view, *base, compare.layoutMask);
      stale.visualMask &= ~unchangedOverriddenVisualBits(*view, *base, compare.visualMask);
    }
  }
  if (compare.textMask) {
    const auto attributes = [](const Props& props) -> const TextAttributes* {
      if (auto* p = dynamic_cast<const ParagraphProps*>(&props)) return &p->textAttributes;
      if (auto* p = dynamic_cast<const TextProps*>(&props)) return &p->textAttributes;
#ifdef NUC_RN_HAS_BASE_TEXT_INPUT_PROPS
      if (auto* p = dynamic_cast<const BaseTextInputProps*>(&props)) return &p->textAttributes;
#endif
      return nullptr;
    };
    const auto* text = attributes(incoming);
    const auto* base = attributes(baseline);
    if (text && base) stale.textMask &= ~unchangedOverriddenTextBits(*text, *base, compare.textMask);
  }
}

Props::Shared refreshBaselineProps(
    const ShadowNode& node,
    SurfaceId surfaceId,
    const Props::Shared& prevBaseline,
    const Props::Shared& lastAppliedProps,
    const Props::Shared& incomingProps,
    uint64_t prevAppliedLayout,
    uint64_t prevAppliedVisual,
    uint64_t prevAppliedText,
    uint64_t newInlineLayoutMask,
    uint64_t newInlineVisualMask,
    uint64_t newInlineTextMask,
    bool hasTrackedInlineMasks,
    [[maybe_unused]] bool hasReactDelta) {
  StockViewFactory stock;
  if constexpr (kDistinctViewProps) {
    const char* name = node.getComponentName();
    if (name && std::strcmp(name, "View") == 0 &&
        (!stock.bind(node) || !stock.accepts(incomingProps) ||
         (prevBaseline && !stock.accepts(prevBaseline)) ||
         (lastAppliedProps && !stock.accepts(lastAppliedProps)))) {
      return {};
    }
  }
  if (!incomingProps) {
    return prevBaseline;
  }
  const auto layoutMasks = computeBaselineRefreshLayoutMasks(
      prevAppliedLayout,
      newInlineLayoutMask,
      hasTrackedInlineMasks,
      lastAppliedProps != nullptr);
  uint64_t preserveLayout = layoutMasks.unconditionalPreserve;
  uint64_t preserveVisual = prevAppliedVisual & ~newInlineVisualMask;
  if ((newInlineVisualMask & NUC_RN_VISUAL_OPACITY) != 0) {
    // Inline opacity takes priority over prior visibility:hidden opacity override.
    preserveVisual &= ~NUC_RN_VISUAL_VISIBILITY;
  }
  uint64_t preserveText = prevAppliedText & ~newInlineTextMask;

  // For fields that were previously overridden by CSS `!important` over an inline style
  // (`prevApplied & newInline`), or untracked flex-item suppression on unstyled children, keep
  // `prevBaseline` if React did NOT send a new inline value in this commit
  // (`incoming == lastApplied`), preventing carryover from poisoning `baselineProps`.
  const uint64_t inlineLayoutOverlap = layoutMasks.compareOverlap;
  const uint64_t inlineVisualOverlap = prevAppliedVisual & newInlineVisualMask;
  const uint64_t inlineTextOverlap = prevAppliedText & newInlineTextMask;
  // Do not carry a stale `flex` shorthand from `prevBaseline` when React removed inline `flex`
  // or replaced it with individual `flexGrow`/`flexShrink` on a tracked node (RN `style.flex`
  // always sets all three flex-item mask bits together).
  constexpr uint64_t kFlexShorthandBits =
      NUC_RN_LAYOUT_FLEX_GROW | NUC_RN_LAYOUT_FLEX_SHRINK | NUC_RN_LAYOUT_FLEX_BASIS;
  const bool preserveFlexShorthand =
      !hasTrackedInlineMasks || (newInlineLayoutMask & kFlexShorthandBits) == kFlexShorthandBits;

  if (!prevBaseline ||
      (preserveLayout == 0 && preserveVisual == 0 && preserveText == 0 &&
       inlineLayoutOverlap == 0 && inlineVisualOverlap == 0 && inlineTextOverlap == 0)) {
    return incomingProps;
  }

  // A surviving longhand can still need its old baseline after React
  // changed or removed the shorthand. Do not copy the old aggregate back with it.
  bool preserveBorderColor = true;
  bool preserveBorderWidth = true;
#ifdef RN_SERIALIZABLE_STATE
  const auto& raw = incomingProps->rawProps;
  if (prevAppliedVisual & kBorderColorSidesMask) {
    preserveBorderColor = AndroidShorthandBaseline::keepAll(hasReactDelta, raw, "borderColor");
  }
  if (prevAppliedLayout & kBorderWidthSidesMask) {
    preserveBorderWidth = AndroidShorthandBaseline::keepAll(hasReactDelta, raw, "borderWidth");
  }
#endif

  // Exact leaf type checks prevent object slicing of ViewProps subclasses (e.g. TextInputProps,
  // AndroidTextInputProps, ImageProps, SwitchProps).
  if (typeid(*incomingProps) == typeid(ParagraphProps) &&
      typeid(*prevBaseline) == typeid(ParagraphProps)) {
    const auto* inPara = static_cast<const ParagraphProps*>(incomingProps.get());
    const auto* prevPara = static_cast<const ParagraphProps*>(prevBaseline.get());
    if (lastAppliedProps && typeid(*lastAppliedProps) == typeid(ParagraphProps)) {
      const auto* lastPara = static_cast<const ParagraphProps*>(lastAppliedProps.get());
      preserveLayout |= unchangedOverriddenLayoutBits(*inPara, *lastPara, inlineLayoutOverlap);
      preserveLayout |= materializedFlexGrowCarryoverBit(*inPara, *prevPara, *lastPara, prevAppliedLayout);
      preserveVisual |= unchangedOverriddenVisualBits(*inPara, *lastPara, inlineVisualOverlap);
      preserveText |= unchangedOverriddenTextBits(
          inPara->textAttributes, lastPara->textAttributes, inlineTextOverlap);
    }
    if (preserveLayout == 0 && preserveVisual == 0 && preserveText == 0) {
      return incomingProps;
    }
    auto nextBase = clonePropsObject(*inPara, surfaceId, /*preserveBaselineRaw=*/true);
    copyBaselineLayoutFields(*nextBase, *prevPara, preserveLayout, preserveFlexShorthand, preserveBorderWidth);
    copyBaselineVisualFields(*nextBase, *prevPara, preserveVisual, preserveBorderColor);
    copyBaselineParagraphFields(*nextBase, *prevPara, preserveText);
    return nextBase;
  }

  if (typeid(*incomingProps) == typeid(TextProps) &&
      typeid(*prevBaseline) == typeid(TextProps)) {
    const auto* inText = static_cast<const TextProps*>(incomingProps.get());
    const auto* prevText = static_cast<const TextProps*>(prevBaseline.get());
    if (lastAppliedProps && typeid(*lastAppliedProps) == typeid(TextProps)) {
      const auto* lastText = static_cast<const TextProps*>(lastAppliedProps.get());
      preserveText |= unchangedOverriddenTextBits(
          inText->textAttributes, lastText->textAttributes, inlineTextOverlap);
    }
    if (preserveText == 0) {
      return incomingProps;
    }
    auto nextBase = clonePropsObject(*inText, surfaceId);
    copyBaselineTextAttributes(nextBase->textAttributes, prevText->textAttributes, preserveText);
    return nextBase;
  }

  if (typeid(*incomingProps) == typeid(ViewProps) &&
      typeid(*prevBaseline) == typeid(ViewProps)) {
    const auto* inView = static_cast<const ViewProps*>(incomingProps.get());
    const auto* prevView = static_cast<const ViewProps*>(prevBaseline.get());
    if (lastAppliedProps && typeid(*lastAppliedProps) == typeid(ViewProps)) {
      const auto* lastView = static_cast<const ViewProps*>(lastAppliedProps.get());
      preserveLayout |= unchangedOverriddenLayoutBits(*inView, *lastView, inlineLayoutOverlap);
      preserveLayout |= materializedFlexGrowCarryoverBit(*inView, *prevView, *lastView, prevAppliedLayout);
      preserveVisual |= unchangedOverriddenVisualBits(*inView, *lastView, inlineVisualOverlap);
    }
    if (preserveLayout == 0 && preserveVisual == 0) {
      return incomingProps;
    }
    auto nextBase = clonePropsObject(*inView, surfaceId, /*preserveBaselineRaw=*/true);
    copyBaselineLayoutFields(*nextBase, *prevView, preserveLayout, preserveFlexShorthand, preserveBorderWidth);
    copyBaselineVisualFields(*nextBase, *prevView, preserveVisual, preserveBorderColor);
    return nextBase;
  }

#ifdef NUC_RN_FULL
  if (typeid(*incomingProps) == typeid(NucCssViewProps) &&
      typeid(*prevBaseline) == typeid(NucCssViewProps)) {
    const auto* inCssView = static_cast<const NucCssViewProps*>(incomingProps.get());
    const auto* prevCssView = static_cast<const NucCssViewProps*>(prevBaseline.get());
    if (lastAppliedProps && typeid(*lastAppliedProps) == typeid(NucCssViewProps)) {
      const auto* lastCssView = static_cast<const NucCssViewProps*>(lastAppliedProps.get());
      preserveLayout |= unchangedOverriddenLayoutBits(*inCssView, *lastCssView, inlineLayoutOverlap);
      preserveLayout |= materializedFlexGrowCarryoverBit(
          *inCssView, *prevCssView, *lastCssView, prevAppliedLayout);
      preserveVisual |= unchangedOverriddenVisualBits(*inCssView, *lastCssView, inlineVisualOverlap);
    }
    if (preserveLayout == 0 && preserveVisual == 0) {
      return incomingProps;
    }
    auto nextBase = clonePropsObject(*inCssView, surfaceId, /*preserveBaselineRaw=*/true);
    copyBaselineLayoutFields(*nextBase, *prevCssView, preserveLayout, preserveFlexShorthand, preserveBorderWidth);
    copyBaselineVisualFields(*nextBase, *prevCssView, preserveVisual, preserveBorderColor);
    return nextBase;
  }
#endif

#ifdef NUC_RN_HAS_BASE_TEXT_INPUT_PROPS
  // Preserve un-poisoned baseline defaults & inline values on TextInput / AndroidTextInput
  // without slicing concrete platform subclasses (TextInputProps / AndroidTextInputProps).
  if (const auto* inTi = dynamic_cast<const BaseTextInputProps*>(incomingProps.get());
      inTi != nullptr) {
    if (const auto* prevTi = dynamic_cast<const BaseTextInputProps*>(prevBaseline.get());
        prevTi != nullptr) {
      bool keepStart = false;
      bool keepEnd = false;
      if (lastAppliedProps) {
        if (const auto* lastTi = dynamic_cast<const BaseTextInputProps*>(lastAppliedProps.get());
            lastTi != nullptr) {
#if defined(__ANDROID__) && defined(RN_SERIALIZABLE_STATE)
          // A physical edge can change while the CSS-written logical
          // alias still needs its own baseline, even with no bits to copy.
          if (prevAppliedLayout & AndroidInputPadding::sides) {
            keepStart = AndroidInputPadding::keepAlias(
                prevTi->paddingInlineStart, lastTi->paddingInlineStart, inTi->paddingInlineStart,
                hasReactDelta && raw.isObject() && raw.count("paddingInlineStart"));
            keepEnd = AndroidInputPadding::keepAlias(
                prevTi->paddingInlineEnd, lastTi->paddingInlineEnd, inTi->paddingInlineEnd,
                hasReactDelta && raw.isObject() && raw.count("paddingInlineEnd"));
          }
#endif
          preserveLayout |= unchangedOverriddenLayoutBits(*inTi, *lastTi, inlineLayoutOverlap);
          preserveLayout |= materializedFlexGrowCarryoverBit(*inTi, *prevTi, *lastTi, prevAppliedLayout);
          preserveVisual |= unchangedOverriddenVisualBits(*inTi, *lastTi, inlineVisualOverlap);
          preserveText |= unchangedOverriddenTextBits(
              inTi->textAttributes, lastTi->textAttributes, inlineTextOverlap);
          if ((inlineTextOverlap & NUC_RN_TEXT_PLACEHOLDER_COLOR) != 0 &&
              inTi->placeholderTextColor == lastTi->placeholderTextColor) {
            preserveText |= NUC_RN_TEXT_PLACEHOLDER_COLOR;
          }
        }
      }
      if (preserveLayout == 0 && preserveVisual == 0 && preserveText == 0 && !keepStart && !keepEnd) {
        return incomingProps;
      }
      if (node.getContextContainer() != nullptr) {
        PropsParserContext context{surfaceId, *node.getContextContainer()};
        auto cloned = node.getComponentDescriptor().cloneProps(
            context, incomingProps, RawProps(folly::dynamic::object()));
        if (cloned && cloned.get() != incomingProps.get()) {
          auto* nextTi = const_cast<BaseTextInputProps*>(
              dynamic_cast<const BaseTextInputProps*>(cloned.get()));
          if (nextTi != nullptr) {
#ifdef RN_SERIALIZABLE_STATE
            if (inTi->rawProps.isObject()) {
              nextTi->rawProps = inTi->rawProps;
            } else {
              nextTi->rawProps = folly::dynamic::object();
            }
#endif
            copyBaselineLayoutFields(*nextTi, *prevTi, preserveLayout, preserveFlexShorthand);
#if defined(__ANDROID__) && defined(RN_SERIALIZABLE_STATE)
            if (keepStart) nextTi->paddingInlineStart = prevTi->paddingInlineStart;
            if (keepEnd) nextTi->paddingInlineEnd = prevTi->paddingInlineEnd;
#endif
            copyBaselineVisualFields(*nextTi, *prevTi, preserveVisual);
            copyBaselineTextAttributes(
                nextTi->textAttributes, prevTi->textAttributes, preserveText);
            if ((preserveText & NUC_RN_TEXT_PLACEHOLDER_COLOR) != 0) {
              nextTi->placeholderTextColor = prevTi->placeholderTextColor;
            }
#ifdef RN_SERIALIZABLE_STATE
            if (preserveText != 0 && nextTi->rawProps.isObject()) {
              const folly::dynamic* srcRaw =
                  prevTi->rawProps.isObject() ? &prevTi->rawProps : nullptr;
              if ((preserveText & NUC_RN_TEXT_COLOR) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "color");
              if ((preserveText & NUC_RN_TEXT_FONT_FAMILY) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "fontFamily");
              if ((preserveText & NUC_RN_TEXT_FONT_SIZE) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "fontSize");
              if ((preserveText & NUC_RN_TEXT_FONT_WEIGHT) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "fontWeight");
              if ((preserveText & NUC_RN_TEXT_FONT_STYLE) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "fontStyle");
              if ((preserveText & NUC_RN_TEXT_LINE_HEIGHT) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "lineHeight");
              if ((preserveText & NUC_RN_TEXT_LETTER_SPACING) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "letterSpacing");
              if ((preserveText & NUC_RN_TEXT_TEXT_ALIGN) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "textAlign");
              if ((preserveText & NUC_RN_TEXT_TEXT_TRANSFORM) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "textTransform");
              if ((preserveText & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "textDecorationLine");
              if ((preserveText & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "textDecorationColor");
              if ((preserveText & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "textDecorationStyle");
              if ((preserveText & NUC_RN_TEXT_PLACEHOLDER_COLOR) != 0) copyOrEraseRawKey(nextTi->rawProps, srcRaw, "placeholderTextColor");
            }
#endif
            return cloned;
          }
        }
      }
    }
  }
#endif

  // Generic `ViewProps` subclass fallback (e.g. `ScrollViewProps`, `ImageProps`, `SwitchProps`,
  // `CssViewProps`): clone via the component descriptor so concrete subclass fields are never
  // sliced while preserving un-poisoned baseline layout & visual fields across React updates
  // (e.g. `<ScrollView>` under `YogaBlock` receiving a `scrollEnabled` prop update).
  if (const auto* inView = dynamic_cast<const ViewProps*>(incomingProps.get());
      inView != nullptr) {
    if (const auto* prevView = dynamic_cast<const ViewProps*>(prevBaseline.get());
        prevView != nullptr) {
      if (lastAppliedProps) {
        if (const auto* lastView = dynamic_cast<const ViewProps*>(lastAppliedProps.get());
            lastView != nullptr) {
          preserveLayout |= unchangedOverriddenLayoutBits(*inView, *lastView, inlineLayoutOverlap);
          preserveLayout |=
              materializedFlexGrowCarryoverBit(*inView, *prevView, *lastView, prevAppliedLayout);
          preserveVisual |= unchangedOverriddenVisualBits(*inView, *lastView, inlineVisualOverlap);
        }
      }
      if (preserveLayout == 0 && preserveVisual == 0) {
        return incomingProps;
      }
      if constexpr (kDistinctViewProps) {
        if (stock.reference) {
          auto cloned = stock.copy(node, incomingProps, RawProps{});
          if (!cloned) return {};
          auto& next = *const_cast<ViewProps*>(dynamic_cast<const ViewProps*>(cloned.get()));
#ifdef RN_SERIALIZABLE_STATE
          if (inView->rawProps.isObject()) {
            next.rawProps = inView->rawProps;
          } else {
            next.rawProps = folly::dynamic::object();
          }
#endif
          copyBaselineLayoutFields(next, *prevView, preserveLayout, preserveFlexShorthand, preserveBorderWidth);
          copyBaselineVisualFields(next, *prevView, preserveVisual, preserveBorderColor);
          return cloned;
        }
      }
      if (node.getContextContainer() != nullptr) {
        PropsParserContext context{surfaceId, *node.getContextContainer()};
        auto cloned = node.getComponentDescriptor().cloneProps(
            context, incomingProps, RawProps(folly::dynamic::object()));
        if (cloned && cloned.get() != incomingProps.get()) {
          auto* nextView = const_cast<ViewProps*>(dynamic_cast<const ViewProps*>(cloned.get()));
          if (nextView != nullptr) {
#ifdef RN_SERIALIZABLE_STATE
            if (inView->rawProps.isObject()) {
              nextView->rawProps = inView->rawProps;
            } else {
              nextView->rawProps = folly::dynamic::object();
            }
#endif
            // A stock View alias can reach the descriptor fallback across DSOs.
            bool stockAlias = false;
#if defined(__ANDROID__) && !defined(NUC_RN_FULL)
            stockAlias = !kDistinctViewProps && node.getComponentName() == ViewComponentName;
#endif
            copyBaselineLayoutFields(*nextView, *prevView, preserveLayout, preserveFlexShorthand,
                                     !stockAlias || preserveBorderWidth);
            copyBaselineVisualFields(*nextView, *prevView, preserveVisual,
                                     !stockAlias || preserveBorderColor);
            return cloned;
          }
        }
      }
    }
  }

  (void)node;
  (void)surfaceId;
  return incomingProps;
}

#if defined(__ANDROID__) && !defined(NUC_RN_FULL)
void FastPathRequest::projectAndroidBorders(folly::dynamic& raw, ViewProps* view) const {
  auto route = androidBorders;
  // The first-mount map contains only current CSS. The mount pair / JNI
  // replacement already reconciles the previous map with React's origin.
  if (!view) route.restore = 0;
  if (!(route.mirrored | route.restore)) return;
  const auto* base = dynamic_cast<const ViewProps*>(baselineProps.get());
  if (!base) return;
  if (view) {
    using facebook::yoga::Edge;
    route.writeYogaWidths(view->yogaStyle, base->yogaStyle, Edge::Left, Edge::Right,
                          patch, effPresentLayout);
  }
  if (!raw.isObject()) return;
  // A delta can omit an unchanged shorthand. If the raw writer had no
  // baseline key to restore, recover All without putting it in Yoga sides.
  if (((route.mirrored | route.restore) & AndroidBorderRoute::widths) &&
      raw.count("borderWidth") && raw["borderWidth"].isNull() &&
      (!base->rawProps.isObject() || !base->rawProps.count("borderWidth"))) {
    const auto all = base->yogaStyle.border(facebook::yoga::Edge::All);
    if (all.isPoints()) raw["borderWidth"] = static_cast<double>(all.value().unwrap());
  }
  route.write(raw, patch, effPresentLayout, effPresentVisual,
              [&](const char* key, const char* source) {
    const std::string_view side(source);
    const bool left = side.starts_with("borderLeft");
    if (side.ends_with("Width")) {
      using facebook::yoga::Edge;
      const auto& style = base->yogaStyle;
      const auto width = AndroidBorderRoute::paintWidth(
          style.border(left ? Edge::Left : Edge::Right), style.border(Edge::All));
      if (width.isPoints()) raw[key] = static_cast<double>(width.value().unwrap());
      else raw[key] = nullptr;
      return;
    }
    // Keep the original raw value for dynamic colors.
    if (base->rawProps.isObject()) {
      auto it = base->rawProps.find(source);
      if (it != base->rawProps.items().end()) {
        raw[key] = it->second;
        return;
      }
    }
    const auto& color = left ? base->borderColors.left : base->borderColors.right;
    resetRawColorKey(raw, nullptr, key, color.value_or(SharedColor{}), nullptr);
  });
}
#endif

Props::Shared tryFastPathCloneProps(
    const FastPathRequest& req,
    FastPathCommitCache& cache,
    uint64_t& outAppliedLayout,
    uint64_t& outAppliedVisual,
    uint64_t& outAppliedText) {
  outAppliedLayout = 0;
  outAppliedVisual = 0;
  outAppliedText = 0;

  if constexpr (kDistinctViewProps) cache.rejectedView = false;
  if (req.isCustomTarget) {
    return nullptr;
  }

  const char* compName = req.node.getComponentName();
  if (compName == nullptr || !req.currentProps || !req.baselineProps) {
    return nullptr;
  }

  const bool isStockView =
      (req.componentKind == NUC_RN_KIND_VIEW && std::strcmp(compName, "View") == 0);
#ifdef NUC_RN_FULL
  const bool isCssView =
      (req.componentKind == NUC_RN_KIND_CSS_VIEW && std::strcmp(compName, "NucCssView") == 0);
#else
  constexpr bool isCssView = false;
#endif
  const bool isStockParagraph =
      req.componentKind == NUC_RN_KIND_TEXT &&
      (std::strcmp(compName, "Paragraph") == 0 || std::strcmp(compName, "SelectableParagraph") == 0);
  const bool isStockTextSpan =
      (req.componentKind == NUC_RN_KIND_TEXT_SPAN &&
       (std::strcmp(compName, "Text") == 0 || std::strcmp(compName, "VirtualText") == 0));
  if (!isStockView && !isCssView && !isStockParagraph && !isStockTextSpan) {
    return nullptr;
  }

  StockViewFactory stock;
  auto rejectView = [&]() -> Props::Shared {
    cache.rejectedView = true;
    return {};
  };
  if constexpr (kDistinctViewProps) {
    if (isStockView) {
      if (!stock.bind(req.node) || req.currentProps != req.node.getProps() ||
          !samePropsOwner(req.currentProps, req.node.getProps()) ||
          !stock.accepts(req.baselineProps)) {
        return rejectView();
      }
#ifdef RN_SERIALIZABLE_STATE
      // In Props 1.5 the iterator replays the merged map even for an empty
      // RawProps. Parse the final patch once instead of replaying stale keys.
      if (needsParsedViewPatch(
              detectAndroidRawPropsMode() == AndroidRawPropsMode::AccumulatedProps,
              ReactNativeFeatureFlags::enableCppPropsIteratorSetter(),
              req.currentProps->rawProps.isObject() && !req.currentProps->rawProps.empty())) {
        return nullptr;
      }
#endif
    }
  }

  const uint64_t writeLayout = req.isFullReapply ? req.effPresentLayout : req.effChangedLayout;
  const uint64_t writeVisual = req.isFullReapply ? req.effPresentVisual : req.effChangedVisual;
  const uint64_t writeText = req.isFullReapply ? req.effPresentText : req.effChangedText;

  if (isStockTextSpan) {
    // Nested <Text> (`TextProps`) only carries BaseTextProps::textAttributes (no ViewProps/layout).
    const uint64_t relevantWriteText = writeText & kFastPathTextSpanMask;
    const uint64_t relevantResetText = req.effResetText & kFastPathTextSpanMask;
    if (((writeText | req.effResetText) &
         (NUC_RN_TEXT_FONT_VARIANT)) != 0) {
      return nullptr;
    }
    const auto* srcText = dynamic_cast<const TextProps*>(req.currentProps.get());
    const auto* baseText = dynamic_cast<const TextProps*>(req.baselineProps.get());
    if (srcText == nullptr || baseText == nullptr) {
      return nullptr;
    }
    auto cloned = clonePropsObject(*srcText, req.node.getSurfaceId());
    applyBaseTextAttributes(
        cloned->textAttributes,
        baseText->textAttributes,
        req.patch,
        relevantWriteText,
        relevantResetText,
        cache,
        outAppliedText);
    return cloned;
  }

  // Unsupported layout/visual/text bits -> cleanly fall back to cloneProps(RawProps).
  if (((writeLayout | req.effResetLayout) & ~kFastPathLayoutMask) != 0) {
    return nullptr;
  }
  if (((writeVisual | req.effResetVisual) & ~kFastPathVisualMask) != 0) {
    return nullptr;
  }
  if (isStockParagraph && (((writeText | req.effResetText) & ~kFastPathTextMask) != 0)) {
    return nullptr;
  }

  // Per-commit immutable Props::Shared deduplication:
  // - Relies on Rust's 64-bit `style_hash` (FxHash over all present fields/masks) within a single
  //   commit (collision probability ~n^2/2^64).
  // - On pristine mounts (nodes whose JSX payload carried only nucss metadata or RN's exact
  //   default <Text> props), share both the resulting Props::Shared and canonical baselineProps.
  // - On incremental updates / theme switches, share across nodes with identical
  //   (currentProps, baselineProps) pointers and identical styleHash/masks.
  const bool canMountDedup =
      req.isNewNode &&
      req.isFullReapply &&
      req.pristinePropsKind != 0 &&
      req.effResetLayout == 0 &&
      req.effResetVisual == 0 &&
      req.effResetText == 0 &&
      req.currentProps.get() == req.baselineProps.get() &&
      req.patch.style_hash != 0 &&
      req.currentProps->nativeId.empty();
  MountPropsDedupKey mountKey{};
  if (canMountDedup) {
    mountKey = MountPropsDedupKey{
        .componentKind = req.componentKind,
        .pristineKind = req.pristinePropsKind,
        .wantNonCollapsable = req.wantNonCollapsable,
        .baselineCollapsable = req.baselineCollapsable,
        .styleHash = req.patch.style_hash,
        .effPresentLayout = req.effPresentLayout,
        .effPresentVisual = req.effPresentVisual,
        .effPresentText = req.effPresentText,
    };
    auto mIt = cache.mountPropsCache.find(mountKey);
    if (mIt != cache.mountPropsCache.end()) {
      if constexpr (kDistinctViewProps) {
        const auto& hit = mIt->second;
        if (isStockView &&
            (!stock.accepts(hit.clonedProps) || !stock.accepts(hit.canonicalBaseline) ||
             hit.clonedProps == stock.reference || hit.clonedProps == hit.canonicalBaseline ||
             samePropsOwner(hit.clonedProps, hit.canonicalBaseline) ||
             !hit.origin.matches(hit.canonicalBaseline))) {
          return rejectView();
        }
      }
      outAppliedLayout = mIt->second.appliedLayout;
      outAppliedVisual = mIt->second.appliedVisual;
      outAppliedText = mIt->second.appliedText;
      if (req.outCanonicalBaseline != nullptr && mIt->second.canonicalBaseline) {
        *req.outCanonicalBaseline = mIt->second.canonicalBaseline;
      }
      return mIt->second.clonedProps;
    }
  }

  const bool canUpdateDedup =
#if defined(__ANDROID__) && !defined(NUC_RN_FULL)
      !req.androidBorders.restore &&
#endif
      !req.isFullReapply && req.patch.style_hash != 0;
  UpdatePropsDedupKey updateKey{};
  if (canUpdateDedup) {
    updateKey = UpdatePropsDedupKey{
        .componentKind = req.componentKind,
        .currentPropsPtr = req.currentProps.get(),
        .baselinePropsPtr = req.baselineProps.get(),
        .styleHash = req.patch.style_hash,
        .effPresentLayout = req.effPresentLayout,
        .effPresentVisual = req.effPresentVisual,
        .effPresentText = req.effPresentText,
        .writeLayout = writeLayout,
        .resetLayout = req.effResetLayout,
        .writeVisual = writeVisual,
        .resetVisual = req.effResetVisual,
        .writeText = writeText,
        .resetText = req.effResetText,
        .wantNonCollapsable = req.wantNonCollapsable,
        .prevForcedNonCollapsable = req.prevForcedNonCollapsable,
        .baselineCollapsable = req.baselineCollapsable,
    };
    auto uIt = cache.updatePropsCache.find(updateKey);
    if (uIt != cache.updatePropsCache.end()) {
      if constexpr (kDistinctViewProps) {
        const auto& hit = uIt->second.clonedProps;
        if (isStockView &&
            (!stock.accepts(hit) || hit == stock.reference || hit == req.currentProps ||
             hit == req.baselineProps || samePropsOwner(hit, req.currentProps) ||
             samePropsOwner(hit, req.baselineProps))) {
          return rejectView();
        }
      }
      outAppliedLayout = uIt->second.appliedLayout;
      outAppliedVisual = uIt->second.appliedVisual;
      outAppliedText = uIt->second.appliedText;
      return uIt->second.clonedProps;
    }
  }

  Props::Shared result;

  if (isStockView || isCssView) {
    auto applyViewCommon = [&](auto& dstView, const ViewProps& baseView) {
      applyViewLayoutFields(
          dstView,
          baseView,
          req.patch,
          req.effPresentLayout,
          writeLayout,
          req.effResetLayout,
          outAppliedLayout);
      applyViewVisualFields(
          dstView,
          baseView,
          req.patch,
          req.effPresentVisual,
          req.inlineVisual,
          req.inlineLayout,
          writeVisual,
          req.effResetVisual,
          cache,
          outAppliedVisual);

      bool updateCollapsable = false;
      bool nextCollapsable = dstView.collapsable;
      if (req.wantNonCollapsable) {
        if (dstView.collapsable) {
          dstView.collapsable = false;
          updateCollapsable = true;
          nextCollapsable = false;
        }
      } else if (req.prevForcedNonCollapsable) {
        dstView.collapsable = req.baselineCollapsable;
        updateCollapsable = true;
        nextCollapsable = req.baselineCollapsable;
      }

#ifdef RN_SERIALIZABLE_STATE
      const auto mode = detectAndroidRawPropsMode();
      if (mode == AndroidRawPropsMode::Props20Exclusive) {
        dstView.rawProps = folly::dynamic::object();
      } else if (mode == AndroidRawPropsMode::AccumulatedProps) {
        if (!dstView.rawProps.isObject()) {
          dstView.rawProps = folly::dynamic::object();
        }
        writeViewLayoutRawProps(
            dstView.rawProps,
            &baseView.rawProps,
            req.patch,
            req.effPresentLayout,
            req.inlineLayout,
            writeLayout,
            req.effResetLayout);
        writeViewVisualRawProps(
            dstView.rawProps,
            baseView,
            req.patch,
            req.effPresentVisual,
            req.inlineVisual,
            req.inlineLayout,
            writeVisual,
            req.effResetVisual,
            updateCollapsable,
            nextCollapsable);
      } else {
        // Copyable props already carry the input. Empty-RawProps clones do not.
        prepareAndroidRawDelta(
            dstView.rawProps, req.currentProps->rawProps, req.freshReactProps,
            std::is_copy_constructible_v<std::remove_cvref_t<decltype(dstView)>>);
        writeViewLayoutRawProps(
            dstView.rawProps,
            &baseView.rawProps,
            req.patch,
            req.effPresentLayout,
            req.inlineLayout,
            writeLayout,
            req.effResetLayout);
        writeViewVisualRawProps(
            dstView.rawProps,
            baseView,
            req.patch,
            req.effPresentVisual,
            req.inlineVisual,
            req.inlineLayout,
            writeVisual,
            req.effResetVisual,
            updateCollapsable,
            nextCollapsable);
      }
#if defined(__ANDROID__) && !defined(NUC_RN_FULL)
      if (mode == AndroidRawPropsMode::DeltaRawProps) {
        req.projectAndroidBorders(dstView.rawProps, &dstView);
      }
#endif
#endif
    };

#ifdef NUC_RN_FULL
    if (isCssView) {
      const auto* srcCss = dynamic_cast<const NucCssViewProps*>(req.currentProps.get());
      const auto* baseView = dynamic_cast<const ViewProps*>(req.baselineProps.get());
      if (srcCss == nullptr || baseView == nullptr) {
        return nullptr;
      }
      auto cloned = clonePropsObject(*srcCss, req.node.getSurfaceId());
      applyViewCommon(*cloned, *baseView);
      result = std::move(cloned);
    } else
#endif
    {
      const auto* srcView = dynamic_cast<const ViewProps*>(req.currentProps.get());
      const auto* baseView = dynamic_cast<const ViewProps*>(req.baselineProps.get());
      if (srcView == nullptr || baseView == nullptr) {
        return nullptr;
      }
      if constexpr (kDistinctViewProps) {
        auto cloned = stock.copy(req.node, req.currentProps, RawProps{});
        if (!cloned) return rejectView();
        auto* dst = const_cast<ViewProps*>(dynamic_cast<const ViewProps*>(cloned.get()));
        applyViewCommon(*dst, *baseView);
        result = std::move(cloned);
      } else {
        auto cloned = clonePropsObject(*srcView, req.node.getSurfaceId());
        applyViewCommon(*cloned, *baseView);
        result = std::move(cloned);
      }
    }
  } else {
    // Stock Paragraph component.
    const auto* srcPara = dynamic_cast<const ParagraphProps*>(req.currentProps.get());
    const auto* basePara = dynamic_cast<const ParagraphProps*>(req.baselineProps.get());
    if (srcPara == nullptr || basePara == nullptr) {
      return nullptr;
    }

    auto cloned = clonePropsObject(*srcPara, req.node.getSurfaceId());
    applyViewLayoutFields(
        *cloned,
        *basePara,
        req.patch,
        req.effPresentLayout,
        writeLayout,
        req.effResetLayout,
        outAppliedLayout);
    applyViewVisualFields(
        *cloned,
        *basePara,
        req.patch,
        req.effPresentVisual,
        req.inlineVisual,
        req.inlineLayout,
        writeVisual,
        req.effResetVisual,
        cache,
        outAppliedVisual);
    applyParagraphTextFields(
        *cloned,
        *basePara,
        req.patch,
        req.effPresentText,
        writeText,
        req.effResetText,
        cache,
        outAppliedText);

#ifdef RN_SERIALIZABLE_STATE
    // Paragraph textAttributes & paragraphAttributes are serialized via ParagraphState MapBuffer,
    // while ViewProps visual/layout keys and ReactTextViewManager props (numberOfLines,
    // ellipsizeMode, textAlign) are synced into rawProps in Modes B/C.
    const auto mode = detectAndroidRawPropsMode();
    const bool needLayoutRaw = (((writeLayout | req.effResetLayout) & kAndroidRawLayoutMask) != 0);
    const bool needVisualRaw = (writeVisual != 0 || req.effResetVisual != 0);
    const bool needTextRaw =
        (((writeText | req.effResetText) &
          (NUC_RN_TEXT_LINE_CLAMP | NUC_RN_TEXT_TEXT_WRAP_MODE | NUC_RN_TEXT_TEXT_OVERFLOW |
           NUC_RN_TEXT_TEXT_ALIGN)) != 0);

    if (mode == AndroidRawPropsMode::Props20Exclusive) {
      cloned->rawProps = folly::dynamic::object();
    } else if (mode == AndroidRawPropsMode::AccumulatedProps) {
      if (!cloned->rawProps.isObject()) {
        cloned->rawProps = folly::dynamic::object();
      }
      if (needLayoutRaw) {
        writeViewLayoutRawProps(
            cloned->rawProps,
            &basePara->rawProps,
            req.patch,
            req.effPresentLayout,
            req.inlineLayout,
            writeLayout,
            req.effResetLayout);
      }
      if (needVisualRaw) {
        writeViewVisualRawProps(
            cloned->rawProps,
            *basePara,
            req.patch,
            req.effPresentVisual,
            req.inlineVisual,
            req.inlineLayout,
            writeVisual,
            req.effResetVisual,
            /*updateCollapsable=*/false,
            /*collapsableVal=*/true);
      }
      if (needTextRaw) {
        writeParagraphTextRawProps(
            cloned->rawProps,
            &basePara->rawProps,
            req.patch,
            req.effPresentText,
            writeText,
            req.effResetText);
      }
    } else {
      prepareAndroidRawDelta(
          cloned->rawProps, req.currentProps->rawProps, req.freshReactProps,
          std::is_copy_constructible_v<ParagraphProps>);
      if (needLayoutRaw) {
        writeViewLayoutRawProps(
            cloned->rawProps,
            &basePara->rawProps,
            req.patch,
            req.effPresentLayout,
            req.inlineLayout,
            writeLayout,
            req.effResetLayout);
      }
      if (needVisualRaw) {
        writeViewVisualRawProps(
            cloned->rawProps,
            *basePara,
            req.patch,
            req.effPresentVisual,
            req.inlineVisual,
            req.inlineLayout,
            writeVisual,
            req.effResetVisual,
            /*updateCollapsable=*/false,
            /*collapsableVal=*/true);
      }
      if (needTextRaw) {
        writeParagraphTextRawProps(
            cloned->rawProps,
            &basePara->rawProps,
            req.patch,
            req.effPresentText,
            writeText,
            req.effResetText);
      }
    }
#endif

    result = std::move(cloned);
  }

  if (canMountDedup) {
    cache.mountPropsCache.emplace(
        mountKey,
        CachedFastPathProps{
            .clonedProps = result,
            .canonicalBaseline = req.baselineProps,
            .origin = {isStockView, req.baselineProps},
            .appliedLayout = outAppliedLayout,
            .appliedVisual = outAppliedVisual,
            .appliedText = outAppliedText,
        });
  } else if (canUpdateDedup) {
    cache.updatePropsCache.emplace(
        updateKey,
        CachedFastPathProps{
            .clonedProps = result,
            .canonicalBaseline = nullptr,
            .appliedLayout = outAppliedLayout,
            .appliedVisual = outAppliedVisual,
            .appliedText = outAppliedText,
        });
  }

  return result;
}

namespace {

constexpr double kDegToRad = 3.14159265358979323846 / 180.0;

using Mat4D = std::array<double, 16>;

inline Mat4D mat4Identity() {
  return {
      1.0, 0.0, 0.0, 0.0,
      0.0, 1.0, 0.0, 0.0,
      0.0, 0.0, 1.0, 0.0,
      0.0, 0.0, 0.0, 1.0,
  };
}

inline Mat4D mulMat4(const Mat4D& a, const Mat4D& b) {
  Mat4D out{};
  for (size_t c = 0; c < 4; ++c) {
    for (size_t r = 0; r < 4; ++r) {
      out[c * 4 + r] =
          a[0 * 4 + r] * b[c * 4 + 0] +
          a[1 * 4 + r] * b[c * 4 + 1] +
          a[2 * 4 + r] * b[c * 4 + 2] +
          a[3 * 4 + r] * b[c * 4 + 3];
    }
  }
  return out;
}

inline Mat4D rotate3dMat4(double ax, double ay, double az, double rad) {
  const double len = std::sqrt(ax * ax + ay * ay + az * az);
  if (len <= 1e-9) {
    return mat4Identity();
  }
  const double x = ax / len;
  const double y = ay / len;
  const double z = az / len;
  const double c = std::cos(rad);
  const double s = std::sin(rad);
  const double t = 1.0 - c;
  return {
      t * x * x + c,     t * x * y + s * z, t * x * z - s * y, 0.0,
      t * x * y - s * z, t * y * y + c,     t * y * z + s * x, 0.0,
      t * x * z + s * y, t * y * z - s * x, t * z * z + c,     0.0,
      0.0,               0.0,               0.0,               1.0,
  };
}

inline bool isCanonicalRotateAxis(const NucRnTransformOp& op) {
  const bool xOnly = (op.a != 0.0f && op.b == 0.0f && op.c == 0.0f);
  const bool yOnly = (op.b != 0.0f && op.a == 0.0f && op.c == 0.0f);
  const bool zOnly = (op.c != 0.0f && op.a == 0.0f && op.b == 0.0f);
  const bool zeroAxis = (op.a == 0.0f && op.b == 0.0f && op.c == 0.0f);
  return xOnly || yOnly || zOnly || zeroAxis;
}

inline ValueUnit dimToValueUnit(const NucRnDim& dim, float defaultVal, UnitType defaultUnit) {
  if (dim.unit == NUC_RN_DIM_PT) {
    return ValueUnit(dim.value, UnitType::Point);
  }
  if (dim.unit == NUC_RN_DIM_PERCENT) {
    return ValueUnit(dim.value, UnitType::Percent);
  }
  return ValueUnit(defaultVal, defaultUnit);
}

Transform convertPatchTransform(const NucRnStylePatch& patch) {
  Transform result{};
  if (patch.transforms == nullptr || patch.transform_len == 0) {
    return result;
  }

  // Count matrix-producing ops (each MATRIX_COL group + each arbitrary-axis rotate3d)
  // and detect whether any percentage translate exists.
  uint32_t matrixGroupCount = 0;
  bool hasPercentTranslate = false;
  uint8_t scanMatMask = 0;
  for (uint32_t i = 0; i < patch.transform_len; ++i) {
    const auto& op = patch.transforms[i];
    if (op.kind != NUC_RN_TRANSFORM_MATRIX_COL && scanMatMask != 0) {
      matrixGroupCount++;
      scanMatMask = 0;
    }
    if (op.kind == NUC_RN_TRANSFORM_MATRIX_COL) {
      if (op.x_unit < 4) {
        scanMatMask |= static_cast<uint8_t>(1u << op.x_unit);
        if (scanMatMask == 0x0fu) {
          matrixGroupCount++;
          scanMatMask = 0;
        }
      }
    } else if (op.kind == NUC_RN_TRANSFORM_ROTATE && !isCanonicalRotateAxis(op)) {
      matrixGroupCount++;
    } else if (op.kind == NUC_RN_TRANSFORM_TRANSLATE) {
      if ((op.x_unit == NUC_RN_DIM_PERCENT && op.a != 0.0f) ||
          (op.y_unit == NUC_RN_DIM_PERCENT && op.b != 0.0f)) {
        hasPercentTranslate = true;
      }
    }
  }
  if (scanMatMask != 0) {
    matrixGroupCount++;
  }

  const ValueUnit kZero(0.0f, UnitType::Point);

  // When >= 2 matrix groups exist and there are no percentage translates, multiply the entire
  // transform list into one exact 4x4 column-major matrix (since RN Transform stores one matrix).
  if (matrixGroupCount >= 2 && !hasPercentTranslate) {
    Mat4D cur = mat4Identity();
    Mat4D mat = mat4Identity();
    uint8_t matColMask = 0;
    auto flushIntoCur = [&]() {
      if (matColMask == 0) {
        return;
      }
      cur = mulMat4(cur, mat);
      mat = mat4Identity();
      matColMask = 0;
    };
    for (uint32_t i = 0; i < patch.transform_len; ++i) {
      const auto& op = patch.transforms[i];
      if (op.kind != NUC_RN_TRANSFORM_MATRIX_COL && matColMask != 0) {
        flushIntoCur();
      }
      switch (op.kind) {
        case NUC_RN_TRANSFORM_PERSPECTIVE: {
          Mat4D m = mat4Identity();
          if (op.a > 0.0f) {
            m[11] = -1.0 / static_cast<double>(op.a);
          }
          cur = mulMat4(cur, m);
          break;
        }
        case NUC_RN_TRANSFORM_TRANSLATE: {
          Mat4D m = mat4Identity();
          m[12] = static_cast<double>(op.a);
          m[13] = static_cast<double>(op.b);
          m[14] = static_cast<double>(op.c);
          cur = mulMat4(cur, m);
          break;
        }
        case NUC_RN_TRANSFORM_SCALE: {
          Mat4D m = mat4Identity();
          m[0] = static_cast<double>(op.a);
          m[5] = static_cast<double>(op.b);
          m[10] = static_cast<double>(op.c);
          cur = mulMat4(cur, m);
          break;
        }
        case NUC_RN_TRANSFORM_ROTATE: {
          const double rad = static_cast<double>(op.d) * kDegToRad;
          cur = mulMat4(
              cur,
              rotate3dMat4(
                  static_cast<double>(op.a),
                  static_cast<double>(op.b),
                  static_cast<double>(op.c),
                  rad));
          break;
        }
        case NUC_RN_TRANSFORM_SKEW: {
          Mat4D m = mat4Identity();
          m[4] = std::tan(static_cast<double>(op.a) * kDegToRad);
          m[1] = std::tan(static_cast<double>(op.b) * kDegToRad);
          cur = mulMat4(cur, m);
          break;
        }
        case NUC_RN_TRANSFORM_MATRIX_COL:
          if (op.x_unit < 4) {
            const size_t baseIdx = static_cast<size_t>(op.x_unit) * 4;
            mat[baseIdx + 0] = static_cast<double>(op.a);
            mat[baseIdx + 1] = static_cast<double>(op.b);
            mat[baseIdx + 2] = static_cast<double>(op.c);
            mat[baseIdx + 3] = static_cast<double>(op.d);
            matColMask |= static_cast<uint8_t>(1u << op.x_unit);
            if (matColMask == 0x0fu) {
              flushIntoCur();
            }
          }
          break;
        default:
          break;
      }
    }
    flushIntoCur();
    for (size_t k = 0; k < 16; ++k) {
      result.matrix[k] = static_cast<Float>(cur[k]);
    }
    result.operations.push_back(TransformOperation{
        .type = TransformOperationType::Arbitrary,
        .x = kZero,
        .y = kZero,
        .z = kZero,
    });
    return result;
  }

  Mat4D accMat = mat4Identity();
  bool hasAccMat = false;
  bool emittedArbitrary = false;
  Mat4D mat = mat4Identity();
  uint8_t matColMask = 0;

  auto pushMatrix = [&](const Mat4D& m) {
    accMat = hasAccMat ? mulMat4(accMat, m) : m;
    hasAccMat = true;
    for (size_t k = 0; k < 16; ++k) {
      result.matrix[k] = static_cast<Float>(accMat[k]);
    }
    if (!emittedArbitrary) {
      result.operations.push_back(TransformOperation{
          .type = TransformOperationType::Arbitrary,
          .x = kZero,
          .y = kZero,
          .z = kZero,
      });
      emittedArbitrary = true;
    }
  };

  auto flushMatrix = [&]() {
    if (matColMask == 0) {
      return;
    }
    pushMatrix(mat);
    mat = mat4Identity();
    matColMask = 0;
  };

  for (uint32_t i = 0; i < patch.transform_len; ++i) {
    const auto& op = patch.transforms[i];
    if (op.kind != NUC_RN_TRANSFORM_MATRIX_COL && matColMask != 0) {
      flushMatrix();
    }
    switch (op.kind) {
      case NUC_RN_TRANSFORM_PERSPECTIVE:
        result.operations.push_back(TransformOperation{
            .type = TransformOperationType::Perspective,
            .x = ValueUnit(op.a, UnitType::Point),
            .y = kZero,
            .z = kZero,
        });
        break;
      case NUC_RN_TRANSFORM_TRANSLATE: {
        const UnitType xu =
            (op.x_unit == NUC_RN_DIM_PERCENT) ? UnitType::Percent : UnitType::Point;
        const UnitType yu =
            (op.y_unit == NUC_RN_DIM_PERCENT) ? UnitType::Percent : UnitType::Point;
        result.operations.push_back(TransformOperation{
            .type = TransformOperationType::Translate,
            .x = ValueUnit(op.a, xu),
            .y = ValueUnit(op.b, yu),
            .z = ValueUnit(op.c, UnitType::Point),
        });
        break;
      }
      case NUC_RN_TRANSFORM_SCALE:
        result.operations.push_back(TransformOperation{
            .type = TransformOperationType::Scale,
            .x = ValueUnit(op.a, UnitType::Point),
            .y = ValueUnit(op.b, UnitType::Point),
            .z = ValueUnit(op.c, UnitType::Point),
        });
        break;
      case NUC_RN_TRANSFORM_ROTATE: {
        if (op.a == 0.0f && op.b == 0.0f && op.c == 0.0f) {
          break;
        }
        if (op.a != 0.0f && op.b == 0.0f && op.c == 0.0f) {
          const double signedDeg = (op.a < 0.0f) ? -static_cast<double>(op.d)
                                                 : static_cast<double>(op.d);
          const Float rad = static_cast<Float>(signedDeg * kDegToRad);
          result.operations.push_back(TransformOperation{
              .type = TransformOperationType::Rotate,
              .x = ValueUnit(rad, UnitType::Point),
              .y = kZero,
              .z = kZero,
          });
        } else if (op.b != 0.0f && op.a == 0.0f && op.c == 0.0f) {
          const double signedDeg = (op.b < 0.0f) ? -static_cast<double>(op.d)
                                                 : static_cast<double>(op.d);
          const Float rad = static_cast<Float>(signedDeg * kDegToRad);
          result.operations.push_back(TransformOperation{
              .type = TransformOperationType::Rotate,
              .x = kZero,
              .y = ValueUnit(rad, UnitType::Point),
              .z = kZero,
          });
        } else if (op.c != 0.0f && op.a == 0.0f && op.b == 0.0f) {
          const double signedDeg = (op.c < 0.0f) ? -static_cast<double>(op.d)
                                                 : static_cast<double>(op.d);
          const Float rad = static_cast<Float>(signedDeg * kDegToRad);
          result.operations.push_back(TransformOperation{
              .type = TransformOperationType::Rotate,
              .x = kZero,
              .y = kZero,
              .z = ValueUnit(rad, UnitType::Point),
          });
        } else {
          const double rad = static_cast<double>(op.d) * kDegToRad;
          pushMatrix(rotate3dMat4(
              static_cast<double>(op.a),
              static_cast<double>(op.b),
              static_cast<double>(op.c),
              rad));
        }
        break;
      }
      case NUC_RN_TRANSFORM_SKEW: {
        const Float rx = static_cast<Float>(static_cast<double>(op.a) * kDegToRad);
        const Float ry = static_cast<Float>(static_cast<double>(op.b) * kDegToRad);
        result.operations.push_back(TransformOperation{
            .type = TransformOperationType::Skew,
            .x = ValueUnit(rx, UnitType::Point),
            .y = ValueUnit(ry, UnitType::Point),
            .z = kZero,
        });
        break;
      }
      case NUC_RN_TRANSFORM_MATRIX_COL:
        if (op.x_unit < 4) {
          const size_t baseIdx = static_cast<size_t>(op.x_unit) * 4;
          mat[baseIdx + 0] = static_cast<double>(op.a);
          mat[baseIdx + 1] = static_cast<double>(op.b);
          mat[baseIdx + 2] = static_cast<double>(op.c);
          mat[baseIdx + 3] = static_cast<double>(op.d);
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
  return result;
}

TransformOrigin convertPatchTransformOrigin(const NucRnTransformOrigin& origin) {
  TransformOrigin out{};
  out.xy[0] = dimToValueUnit(origin.x, 50.0f, UnitType::Percent);
  out.xy[1] = dimToValueUnit(origin.y, 50.0f, UnitType::Percent);
  out.z = origin.z;
  return out;
}

std::vector<BoxShadow> convertPatchBoxShadows(
    const NucRnStylePatch& patch,
    FastPathCommitCache& cache) {
  std::vector<BoxShadow> out;
  if (patch.box_shadows == nullptr || patch.box_shadow_len == 0) {
    return out;
  }
  out.reserve(patch.box_shadow_len);
  for (uint32_t i = 0; i < patch.box_shadow_len; ++i) {
    const auto& s = patch.box_shadows[i];
    BoxShadow bs{};
    bs.offsetX = s.offset_x;
    bs.offsetY = s.offset_y;
    bs.blurRadius = s.blur_radius;
    bs.spreadDistance = s.spread_distance;
    bs.color = makeSharedColor(s.color, cache);
    bs.inset = (s.inset != 0);
    out.push_back(std::move(bs));
  }
  return out;
}

std::vector<FilterFunction> convertPatchFilters(
    const NucRnStylePatch& patch,
    FastPathCommitCache& cache) {
  std::vector<FilterFunction> out;
  if (patch.filters == nullptr || patch.filter_len == 0) {
    return out;
  }
  out.reserve(patch.filter_len);
  for (uint32_t i = 0; i < patch.filter_len; ++i) {
    const auto& f = patch.filters[i];
    FilterFunction ff{};
    switch (f.kind) {
      case NUC_RN_FILTER_BLUR:
        ff.type = FilterType::Blur;
        ff.parameters = static_cast<Float>(f.a);
        break;
      case NUC_RN_FILTER_BRIGHTNESS:
        ff.type = FilterType::Brightness;
        ff.parameters = static_cast<Float>(f.a);
        break;
      case NUC_RN_FILTER_CONTRAST:
        ff.type = FilterType::Contrast;
        ff.parameters = static_cast<Float>(f.a);
        break;
      case NUC_RN_FILTER_GRAYSCALE:
        ff.type = FilterType::Grayscale;
        ff.parameters = static_cast<Float>(f.a);
        break;
      case NUC_RN_FILTER_HUE_ROTATE:
        ff.type = FilterType::HueRotate;
        ff.parameters = static_cast<Float>(f.a);
        break;
      case NUC_RN_FILTER_INVERT:
        ff.type = FilterType::Invert;
        ff.parameters = static_cast<Float>(f.a);
        break;
      case NUC_RN_FILTER_OPACITY:
        ff.type = FilterType::Opacity;
        ff.parameters = static_cast<Float>(f.a);
        break;
      case NUC_RN_FILTER_SATURATE:
        ff.type = FilterType::Saturate;
        ff.parameters = static_cast<Float>(f.a);
        break;
      case NUC_RN_FILTER_SEPIA:
        ff.type = FilterType::Sepia;
        ff.parameters = static_cast<Float>(f.a);
        break;
      case NUC_RN_FILTER_DROP_SHADOW: {
        ff.type = FilterType::DropShadow;
        DropShadowParams ds{};
        ds.offsetX = f.a;
        ds.offsetY = f.b;
        ds.standardDeviation = f.c;
        ds.color = makeSharedColor(f.color, cache);
        ff.parameters = ds;
        break;
      }
      default:
        continue;
    }
    out.push_back(std::move(ff));
  }
  return out;
}

inline int64_t packColorDynamic(uint32_t argb) {
  return static_cast<int64_t>(static_cast<int32_t>(argb));
}

inline void writeDimToDynamic(folly::dynamic& obj, const char* key, const NucRnDim& dim) {
  if (dim.unit == NUC_RN_DIM_PT) {
    obj[key] = static_cast<double>(dim.value);
  } else if (dim.unit == NUC_RN_DIM_PERCENT) {
    char buf[48];
    std::snprintf(buf, sizeof(buf), "%.6g%%", static_cast<double>(dim.value));
    obj[key] = std::string(buf);
  }
}

inline const char* motionLineStyleStr(uint8_t s) {
  switch (s) {
    case NUC_RN_BORDER_STYLE_DOTTED: return "dotted";
    case NUC_RN_BORDER_STYLE_DASHED: return "dashed";
    default: return "solid";
  }
}

inline const char* motionPointerEventsStr(uint8_t v) {
  switch (v) {
    case NUC_RN_POINTER_EVENTS_NONE: return "none";
    case NUC_RN_POINTER_EVENTS_BOX_NONE: return "box-none";
    case NUC_RN_POINTER_EVENTS_BOX_ONLY: return "box-only";
    default: return "auto";
  }
}

inline const char* motionPointerEventsModeStr(PointerEventsMode m) {
  switch (m) {
    case PointerEventsMode::None: return "none";
    case PointerEventsMode::BoxNone: return "box-none";
    case PointerEventsMode::BoxOnly: return "box-only";
    default: return "auto";
  }
}

} // namespace

void applyVisualPatchToViewProps(
    ViewProps& dst,
    const ViewProps& base,
    const NucRnStylePatch& patch,
    uint64_t effPresentVisual,
    uint64_t inlineVisual,
    uint64_t inlineLayout,
    uint64_t writeVisual,
    uint64_t resetVisual,
    FastPathCommitCache& cache,
    uint64_t& outAppliedVisual) {
  applyViewVisualFields(
      dst,
      base,
      patch,
      effPresentVisual,
      inlineVisual,
      inlineLayout,
      writeVisual & kFastPathVisualMask,
      resetVisual & kFastPathVisualMask,
      cache,
      outAppliedVisual);

  if ((resetVisual & NUC_RN_VISUAL_TRANSFORM) != 0) {
    dst.transform = base.transform;
  }
  if ((resetVisual & NUC_RN_VISUAL_TRANSFORM_ORIGIN) != 0) {
    dst.transformOrigin = base.transformOrigin;
  }
  if ((resetVisual & NUC_RN_VISUAL_BOX_SHADOW) != 0) {
    dst.boxShadow = base.boxShadow;
  }
  if ((resetVisual & NUC_RN_VISUAL_FILTER) != 0) {
    dst.filter = base.filter;
  }

  if ((writeVisual & NUC_RN_VISUAL_TRANSFORM) != 0) {
    dst.transform = convertPatchTransform(patch);
    outAppliedVisual |= NUC_RN_VISUAL_TRANSFORM;
  }
  if ((writeVisual & NUC_RN_VISUAL_TRANSFORM_ORIGIN) != 0) {
    dst.transformOrigin = convertPatchTransformOrigin(patch.transform_origin);
    outAppliedVisual |= NUC_RN_VISUAL_TRANSFORM_ORIGIN;
  }
  if ((writeVisual & NUC_RN_VISUAL_BOX_SHADOW) != 0) {
    dst.boxShadow = convertPatchBoxShadows(patch, cache);
    outAppliedVisual |= NUC_RN_VISUAL_BOX_SHADOW;
  }
  if ((writeVisual & NUC_RN_VISUAL_FILTER) != 0) {
    dst.filter = convertPatchFilters(patch, cache);
    outAppliedVisual |= NUC_RN_VISUAL_FILTER;
  }
}

folly::dynamic buildMotionVisualDynamic(
    const NucRnStylePatch& patch,
    const Props::Shared& baselineProps,
    uint64_t effPresentVisual,
    uint64_t inlineVisual,
    uint64_t inlineLayout,
    uint64_t writeVisual,
    uint64_t resetVisual) {
  folly::dynamic obj = folly::dynamic::object();
  const auto* baseView =
      baselineProps ? dynamic_cast<const ViewProps*>(baselineProps.get()) : nullptr;

  // 1. Standard visual fields via writeVisual/resetVisual.
  if ((writeVisual & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0) {
    obj["backgroundColor"] = packColorDynamic(patch.background_color);
  } else if ((resetVisual & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0) {
    obj["backgroundColor"] = nullptr;
  }

  if ((writeVisual & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) {
    obj["borderTopColor"] = packColorDynamic(patch.border_top_color);
  } else if ((resetVisual & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0) {
    obj["borderTopColor"] = nullptr;
  }
  if ((writeVisual & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) {
    obj["borderRightColor"] = packColorDynamic(patch.border_right_color);
  } else if ((resetVisual & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0) {
    obj["borderRightColor"] = nullptr;
  }
  if ((writeVisual & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) {
    obj["borderBottomColor"] = packColorDynamic(patch.border_bottom_color);
  } else if ((resetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0) {
    obj["borderBottomColor"] = nullptr;
  }
  if ((writeVisual & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) {
    obj["borderLeftColor"] = packColorDynamic(patch.border_left_color);
  } else if ((resetVisual & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0) {
    obj["borderLeftColor"] = nullptr;
  }
  {
    const folly::dynamic* baselineRaw = nullptr;
#ifdef RN_SERIALIZABLE_STATE
    if (baselineProps && baselineProps->rawProps.isObject()) {
      baselineRaw = &baselineProps->rawProps;
    }
#endif
    syncBorderColorShorthand(
        obj,
        baselineRaw,
        baseView,
        patch,
        effPresentVisual,
        writeVisual | resetVisual,
        inlineVisual,
        inlineLayout);
  }
  if ((writeVisual & NUC_RN_VISUAL_BORDER_STYLE) != 0) {
    obj["borderStyle"] = motionLineStyleStr(patch.border_style);
  } else if ((resetVisual & NUC_RN_VISUAL_BORDER_STYLE) != 0) {
#if defined(RN_SERIALIZABLE_STATE) && !defined(NUC_RN_FULL)
    obj["borderStyle"] = baseView ? androidBorderStyleReset(baseView->borderStyles.all) : "solid";
#else
    obj["borderStyle"] = nullptr;
#endif
  }

  if ((writeVisual & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0) {
    writeDimToDynamic(obj, "borderTopLeftRadius", patch.border_top_left_radius);
  } else if ((resetVisual & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0) {
    obj["borderTopLeftRadius"] = nullptr;
  }
  if ((writeVisual & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0) {
    writeDimToDynamic(obj, "borderTopRightRadius", patch.border_top_right_radius);
  } else if ((resetVisual & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0) {
    obj["borderTopRightRadius"] = nullptr;
  }
  if ((writeVisual & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0) {
    writeDimToDynamic(obj, "borderBottomRightRadius", patch.border_bottom_right_radius);
  } else if ((resetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0) {
    obj["borderBottomRightRadius"] = nullptr;
  }
  if ((writeVisual & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0) {
    writeDimToDynamic(obj, "borderBottomLeftRadius", patch.border_bottom_left_radius);
  } else if ((resetVisual & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0) {
    obj["borderBottomLeftRadius"] = nullptr;
  }

  if (((writeVisual | resetVisual) & (NUC_RN_VISUAL_OPACITY | NUC_RN_VISUAL_VISIBILITY)) != 0) {
    const bool isHidden =
        ((effPresentVisual & NUC_RN_VISUAL_VISIBILITY) != 0) &&
        (patch.visibility == NUC_RN_VISIBILITY_HIDDEN);
    if (isHidden) {
      obj["opacity"] = 0.0;
    } else if ((effPresentVisual & NUC_RN_VISUAL_OPACITY) != 0) {
      obj["opacity"] = static_cast<double>(patch.opacity);
    } else {
      obj["opacity"] = baseView ? static_cast<double>(baseView->opacity) : 1.0;
    }
  }

  if ((writeVisual & NUC_RN_VISUAL_POINTER_EVENTS) != 0) {
    obj["pointerEvents"] = motionPointerEventsStr(patch.pointer_events);
  } else if ((resetVisual & NUC_RN_VISUAL_POINTER_EVENTS) != 0) {
    obj["pointerEvents"] = baseView ? motionPointerEventsModeStr(baseView->pointerEvents) : "auto";
  }
  if ((writeVisual & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0) {
    obj["backfaceVisibility"] =
        (patch.backface_visibility == NUC_RN_BACKFACE_HIDDEN) ? "hidden" : "visible";
  } else if ((resetVisual & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0) {
    obj["backfaceVisibility"] =
        (baseView && baseView->backfaceVisibility == BackfaceVisibility::Hidden) ? "hidden"
                                                                                 : "visible";
  }

  if ((writeVisual & NUC_RN_VISUAL_OUTLINE_COLOR) != 0) {
    obj["outlineColor"] = packColorDynamic(patch.outline_color);
  } else if ((resetVisual & NUC_RN_VISUAL_OUTLINE_COLOR) != 0) {
    obj["outlineColor"] = nullptr;
  }
  if ((writeVisual & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0) {
    obj["outlineWidth"] = static_cast<double>(patch.outline_width);
  } else if ((resetVisual & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0) {
    obj["outlineWidth"] = 0.0;
  }
  if ((writeVisual & NUC_RN_VISUAL_OUTLINE_STYLE) != 0) {
    obj["outlineStyle"] = motionLineStyleStr(patch.outline_style);
  } else if ((resetVisual & NUC_RN_VISUAL_OUTLINE_STYLE) != 0) {
    obj["outlineStyle"] = nullptr;
  }
  if ((writeVisual & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0) {
    obj["outlineOffset"] = static_cast<double>(patch.outline_offset);
  } else if ((resetVisual & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0) {
    obj["outlineOffset"] = 0.0;
  }
  if ((writeVisual & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0) {
    obj["mixBlendMode"] = blendMode<BlendMode>(patch.mix_blend_mode).name;
  } else if ((resetVisual & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0) {
    obj["mixBlendMode"] = "normal";
  }

  if ((writeVisual & NUC_RN_VISUAL_TRANSFORM) != 0) {
    folly::dynamic arr = folly::dynamic::array();
    if (patch.transforms != nullptr && patch.transform_len > 0) {
      float mat[16] = {
          1.0f, 0.0f, 0.0f, 0.0f,
          0.0f, 1.0f, 0.0f, 0.0f,
          0.0f, 0.0f, 1.0f, 0.0f,
          0.0f, 0.0f, 0.0f, 1.0f,
      };
      uint8_t matColMask = 0;
      auto flushMat = [&]() {
        if (matColMask == 0) return;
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
          flushMat();
        }
        switch (op.kind) {
          case NUC_RN_TRANSFORM_TRANSLATE: {
            if (op.a != 0.0f) {
              folly::dynamic t = folly::dynamic::object();
              NucRnDim dx{op.a, op.x_unit, {0, 0, 0}};
              writeDimToDynamic(t, "translateX", dx);
              arr.push_back(std::move(t));
            }
            if (op.b != 0.0f) {
              folly::dynamic t = folly::dynamic::object();
              NucRnDim dy{op.b, op.y_unit, {0, 0, 0}};
              writeDimToDynamic(t, "translateY", dy);
              arr.push_back(std::move(t));
            }
            break;
          }
          case NUC_RN_TRANSFORM_SCALE:
            if (op.a == op.b) {
              arr.push_back(folly::dynamic::object("scale", static_cast<double>(op.a)));
            } else {
              arr.push_back(folly::dynamic::object("scaleX", static_cast<double>(op.a)));
              arr.push_back(folly::dynamic::object("scaleY", static_cast<double>(op.b)));
            }
            break;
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
              const Mat4D m = rotate3dMat4(
                  static_cast<double>(op.a),
                  static_cast<double>(op.b),
                  static_cast<double>(op.c),
                  static_cast<double>(op.d) * kDegToRad);
              folly::dynamic mArr = folly::dynamic::array();
              for (double v : m) {
                mArr.push_back(v);
              }
              arr.push_back(folly::dynamic::object("matrix", std::move(mArr)));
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
              const size_t baseIdx = static_cast<size_t>(op.x_unit) * 4;
              mat[baseIdx + 0] = op.a;
              mat[baseIdx + 1] = op.b;
              mat[baseIdx + 2] = op.c;
              mat[baseIdx + 3] = op.d;
              matColMask |= static_cast<uint8_t>(1u << op.x_unit);
              if (matColMask == 0x0fu) {
                flushMat();
              }
            }
            break;
          default:
            break;
        }
      }
      flushMat();
    }
    obj["transform"] = std::move(arr);
  } else if ((resetVisual & NUC_RN_VISUAL_TRANSFORM) != 0) {
    obj["transform"] = folly::dynamic::array();
  }

  if ((writeVisual & NUC_RN_VISUAL_TRANSFORM_ORIGIN) != 0) {
    folly::dynamic origin = folly::dynamic::array();
    folly::dynamic tmp = folly::dynamic::object();
    writeDimToDynamic(tmp, "x", patch.transform_origin.x);
    origin.push_back(tmp.count("x") ? tmp["x"] : folly::dynamic("50%"));
    writeDimToDynamic(tmp, "y", patch.transform_origin.y);
    origin.push_back(tmp.count("y") ? tmp["y"] : folly::dynamic("50%"));
    origin.push_back(static_cast<double>(patch.transform_origin.z));
    obj["transformOrigin"] = std::move(origin);
  } else if ((resetVisual & NUC_RN_VISUAL_TRANSFORM_ORIGIN) != 0) {
    obj["transformOrigin"] = folly::dynamic::array("50%", "50%", 0.0);
  }

  if ((writeVisual & NUC_RN_VISUAL_BOX_SHADOW) != 0) {
    folly::dynamic shadows = folly::dynamic::array();
    if (patch.box_shadows != nullptr && patch.box_shadow_len > 0) {
      for (uint32_t i = 0; i < patch.box_shadow_len; ++i) {
        const auto& sh = patch.box_shadows[i];
        folly::dynamic s = folly::dynamic::object();
        s["offsetX"] = static_cast<double>(sh.offset_x);
        s["offsetY"] = static_cast<double>(sh.offset_y);
        s["blurRadius"] = static_cast<double>(sh.blur_radius);
        s["spreadDistance"] = static_cast<double>(sh.spread_distance);
        s["color"] = packColorDynamic(sh.color);
        s["inset"] = (sh.inset != 0);
        shadows.push_back(std::move(s));
      }
    }
    obj["boxShadow"] = std::move(shadows);
  } else if ((resetVisual & NUC_RN_VISUAL_BOX_SHADOW) != 0) {
    obj["boxShadow"] = folly::dynamic::array();
  }

  if ((writeVisual & NUC_RN_VISUAL_FILTER) != 0) {
    const bool nativeCssParsing = ReactNativeFeatureFlags::enableNativeCSSParsing();
    folly::dynamic arr = folly::dynamic::array();
    if (patch.filters != nullptr && patch.filter_len > 0) {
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
            ds["color"] = packColorDynamic(f.color);
            arr.push_back(folly::dynamic::object(
                nativeCssParsing ? "drop-shadow" : "dropShadow", std::move(ds)));
            break;
          }
          default:
            break;
        }
      }
    }
    obj["filter"] = std::move(arr);
  } else if ((resetVisual & NUC_RN_VISUAL_FILTER) != 0) {
    obj["filter"] = folly::dynamic::array();
  }

  return obj;
}

} // namespace nucss::rnlite
