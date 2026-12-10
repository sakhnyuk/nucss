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

#include "NucRnMotion.h"
#include "NucRnPropsFastPath.h"
#include "NucRnRegistry.h"
#include "NucRnRuntime.h"
#include "NucRnTargetRegistry.h"

namespace nucss::rnlite {

namespace {

using namespace facebook::react;

constexpr uint64_t kBorderWidthLayoutMask =
    NUC_RN_LAYOUT_BORDER_TOP_WIDTH | NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH |
    NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH | NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;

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

inline const char* blendModeString(uint8_t v) {
  switch (v) {
    case NUC_RN_BLEND_MODE_MULTIPLY: return "multiply";
    case NUC_RN_BLEND_MODE_SCREEN: return "screen";
    case NUC_RN_BLEND_MODE_OVERLAY: return "overlay";
    case NUC_RN_BLEND_MODE_DARKEN: return "darken";
    case NUC_RN_BLEND_MODE_LIGHTEN: return "lighten";
    case NUC_RN_BLEND_MODE_COLOR_DODGE: return "color-dodge";
    case NUC_RN_BLEND_MODE_COLOR_BURN: return "color-burn";
    case NUC_RN_BLEND_MODE_HARD_LIGHT: return "hard-light";
    case NUC_RN_BLEND_MODE_SOFT_LIGHT: return "soft-light";
    case NUC_RN_BLEND_MODE_DIFFERENCE: return "difference";
    case NUC_RN_BLEND_MODE_EXCLUSION: return "exclusion";
    case NUC_RN_BLEND_MODE_HUE: return "hue";
    case NUC_RN_BLEND_MODE_SATURATION: return "saturation";
    case NUC_RN_BLEND_MODE_COLOR: return "color";
    case NUC_RN_BLEND_MODE_LUMINOSITY: return "luminosity";
    default: return "normal";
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
    obj["mixBlendMode"] = blendModeString(patch.mix_blend_mode);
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
    obj["fontFamily"] = std::string(patch.font_family, patch.font_family_len);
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

bool inlineKeysContains(const std::string& csv, std::string_view key) {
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
      if ((remResetVisual & NUC_RN_VISUAL_BORDER_STYLE) != 0) obj["borderStyle"] = nullptr;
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

  // 6. collapsable guard on View for interactive pseudo-classes.
  if (kind == NUC_RN_KIND_VIEW) {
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
      visualMask,
      textMask,
      layoutMask & kBorderWidthLayoutMask,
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
  std::unordered_set<Tag> seenTags;
  std::unordered_set<Tag> reapplyTags;
  std::unordered_set<Tag> newNodeTags;
  std::unordered_set<Tag> exactPristineNewTags;
  std::unordered_set<Tag> preallocatableNewTags;
  std::vector<std::shared_ptr<const ShadowNode>> removedRoots;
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

  // Resolve B1 metadata bound to this exact ShadowNode* revision.
  // Wave 1a seam #1: if setNodeMeta was not called (e.g. inline style value changed with same keys),
  // inherit the committed NodeMeta (preserving className + inlineStyleMasks!).
  SharedNodeMeta effectiveMeta = emptyNodeMeta();
  bool hasPendingMeta = false;
  auto pmIt = surface.pendingMetaByNode.find(newNode.get());
  if (pmIt != surface.pendingMetaByNode.end() && !pmIt->second.nodeWeak.expired()) {
    if (pmIt->second.meta) {
      effectiveMeta = pmIt->second.meta;
    }
    hasPendingMeta = true;
    ctx.pending->consumedPendingMetaPtrs.push_back(newNode.get());
  } else if (!isNew) {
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

  const Props::Shared& incomingProps = newNode->getProps();
  const bool prevPropsMatch =
      (!isNew && committedIt->second.lastAppliedProps.lock() == incomingProps);

  if (isNew) {
    ctx.newNodeTags.insert(tag);
    if (hasPendingMeta &&
        (effectiveMeta->inlineFlags &
         (kInlineFlagPristinePure | kInlineFlagPristineDefaultText)) != 0) {
      ctx.exactPristineNewTags.insert(tag);
    }
    if (newNode->getTraits().check(ShadowNodeTraits::Trait::FormsView)) {
      ctx.preallocatableNewTags.insert(tag);
    }
  }

  const bool needsUpsert =
      isNew ||
      committedIt->second.parent != parentTag ||
      committedIt->second.componentKind != kind ||
      committedIt->second.syncedMetaVersion != effectiveMeta->version;

  // Detect React overwriting props on an existing node (including same-keys inline style value updates).
  const bool reactUpdatedProps = (!isNew && !prevPropsMatch);
  const NodeMeta& committedMeta =
      (!isNew && committedIt->second.meta) ? *committedIt->second.meta : *emptyNodeMeta();
  const bool inlineMaskChanged =
      (!isNew && hasPendingMeta &&
       (committedMeta.inlineMasks.layoutMask != effectiveMeta->inlineMasks.layoutMask ||
        committedMeta.inlineMasks.visualMask != effectiveMeta->inlineMasks.visualMask ||
        committedMeta.inlineMasks.textMask != effectiveMeta->inlineMasks.textMask));

  if (reactUpdatedProps || inlineMaskChanged) {
    ctx.reapplyTags.insert(tag);
  }

  if (needsUpsert || reactUpdatedProps || inlineMaskChanged ||
      (!isNew && committedIt->second.shadowNativeId != incomingProps->nativeId)) {
    auto& staged = ensureStagedNode(surface, *ctx.pending, tag);
    if (isNew) {
      staged.firstSeenCommit = ctx.commitIndex;
      staged.baselineProps = incomingProps;
      if (const auto* vp = dynamic_cast<const ViewProps*>(incomingProps.get())) {
        staged.baselineCollapsable = vp->collapsable;
      }
      staged.componentName = (compName != nullptr) ? compName : "";
    } else if (reactUpdatedProps) {
      // Refresh baselineProps from React's latest incomingProps while retaining prevBaseline
      // values only for CSS-overwritten fields not set inline (preventing CSS override carryover
      // via RuntimeShadowNodeReferenceUpdate from poisoning baselineProps).
      staged.baselineProps = refreshBaselineProps(
          *newNode,
          ctx.surfaceId,
          staged.baselineProps,
          staged.lastAppliedProps.lock(),
          incomingProps,
          staged.applied.appliedLayoutMask,
          staged.applied.appliedVisualMask,
          staged.applied.appliedTextMask,
          effectiveMeta->inlineMasks.layoutMask,
          effectiveMeta->inlineMasks.visualMask,
          effectiveMeta->inlineMasks.textMask);
      if (const auto* vp = dynamic_cast<const ViewProps*>(incomingProps.get())) {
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

    if (needsUpsert) {
      EngineUndoOp undo{};
      undo.tag = tag;
      if (isNew) {
        undo.kind = EngineUndoKind::RemoveInsertedNode;
      } else {
        undo.kind = EngineUndoKind::RestoreUpsertedNode;
        undo.prevState = committedIt->second;
      }
      ctx.pending->undoOps.push_back(std::move(undo));
      ctx.pending->upsertedTags.insert(tag);

      staged.syncedMetaVersion = effectiveMeta->version;
      reg.upsertNodeInEngineLocked(ctx.surfaceId, tag, staged);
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
        EngineUndoOp stUndo{};
        stUndo.kind = EngineUndoKind::RestoreStateBits;
        stUndo.tag = tag;
        stUndo.prevStateBits = curJsxBits;
        ctx.pending->undoOps.push_back(std::move(stUndo));

        const uint32_t nextBits = (curBits & ~kJsxManagedStateMask) | wantJsxBits;
        ctx.pending->jsxStateChanges[tag] = wantJsxBits;
        reg.setNodeStateLocked(ctx.surfaceId, tag, nextBits, /*bumpEngineEpoch=*/false);
      }
    }
  }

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
      EngineUndoOp undo{};
      undo.kind = EngineUndoKind::RestoreChildren;
      undo.tag = tag;
      undo.prevState.children = committedIt->second.children;
      ctx.pending->undoOps.push_back(std::move(undo));
    }
    auto& staged = ensureStagedNode(surface, *ctx.pending, tag);
    staged.children = newChildTags.empty()
        ? emptyChildrenList()
        : std::make_shared<const std::vector<Tag>>(std::move(newChildTags));
    ctx.pending->childrenChangedTags.insert(tag);
    nuc_rn_set_children(
        reg.engineLocked(),
        ctx.surfaceId,
        tag,
        staged.children->empty() ? nullptr : staged.children->data(),
        staged.children->size());
    ctx.treeOrMetaChanged = true;
  }
}

void removeSubtreeStaged(
    NucRnRegistry& reg,
    SurfaceState& surface,
    SurfaceId surfaceId,
    const std::shared_ptr<const ShadowNode>& node,
    const std::unordered_set<Tag>& seenTags,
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
  if (seenTags.find(tag) != seenTags.end()) {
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
    EngineUndoOp undo{};
    undo.kind = EngineUndoKind::RestoreRemovedNode;
    undo.tag = tag;
    undo.prevState = cIt->second;
    auto stIt = surface.stateBits.find(tag);
    if (stIt != surface.stateBits.end()) {
      undo.prevStateBits = stIt->second;
    }
    pending.undoOps.push_back(std::move(undo));
  }
  nuc_rn_remove_node(reg.engineLocked(), surfaceId, tag);
  treeChanged = true;
}

void collectPatchCallback(const NucRnStylePatch* patch, void* ctx) {
  if (patch == nullptr || ctx == nullptr) {
    return;
  }
  auto* map = static_cast<std::unordered_map<Tag, OwnedStylePatch>*>(ctx);
  map->insert_or_assign(patch->tag, OwnedStylePatch(*patch));
}

#ifdef __ANDROID__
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

struct CloneStats {
  uint32_t propsCloned{0};
  uint32_t fastPathCloned{0};
  bool needsPreallocPatch{false};
  FastPathCommitCache fastPathCache;
#ifdef __ANDROID__
  std::unordered_map<PreallocDedupKey, SharedDynamic, PreallocDedupKeyHash> preallocPropsCache;
#endif
};

std::shared_ptr<const ShadowNode> applyClones(
    NucRnRegistry& reg,
    SurfaceState& surface,
    PendingCommitState& pending,
    const TargetTable& targetTable,
    const std::unordered_set<Tag>& pointerBoxNonePromotedTags,
    const std::shared_ptr<const ShadowNode>& node,
    SurfaceId surfaceId,
    uint64_t commitIndex,
    const std::unordered_set<Tag>& dirtyPathTags,
    const std::unordered_map<Tag, OwnedStylePatch>& changedPatches,
    const std::unordered_set<Tag>& reapplyTags,
    const std::unordered_set<Tag>& newNodeTags,
    const std::unordered_set<Tag>& exactPristineNewTags,
    const std::unordered_set<Tag>& preallocatableNewTags,
    CloneStats& stats) {
  if (!node) {
    return node;
  }
  const Tag tag = node->getTag();
  if (dirtyPathTags.find(tag) == dirtyPathTags.end()) {
    return node;
  }

  std::shared_ptr<std::vector<std::shared_ptr<const ShadowNode>>> newChildren;
  const auto& children = node->getChildren();
  for (size_t i = 0; i < children.size(); ++i) {
    const auto& child = children[i];
    if (dirtyPathTags.find(child->getTag()) == dirtyPathTags.end()) {
      continue;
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
        newNodeTags,
        exactPristineNewTags,
        preallocatableNewTags,
        stats);
    if (clonedChild != child) {
      if (!newChildren) {
        newChildren = std::make_shared<std::vector<std::shared_ptr<const ShadowNode>>>(children);
      }
      (*newChildren)[i] = std::move(clonedChild);
    }
  }

  Props::Shared newProps;
  auto changedIt = changedPatches.find(tag);
  const bool isChanged = (changedIt != changedPatches.end());
  const bool isReapply = (reapplyTags.find(tag) != reapplyTags.end());
  const bool isNew = (newNodeTags.find(tag) != newNodeTags.end());
  // Never clone RootView's RootProps via CSS (e.g. Tailwind's `* { box-sizing: border-box }`):
  // on RN 0.82–0.86 RootProps(context, sourceProps, rawProps) resets layoutConstraints &
  // layoutContext (viewport size + pointScaleFactor) to empty defaults.
  const bool isRootView =
      (node->getComponentName() != nullptr && std::strcmp(node->getComponentName(), "RootView") == 0);

  if (!isRootView && (isChanged || isReapply)) {
    const NucRnStylePatch* patchPtr = nullptr;
    OwnedStylePatch localOwnedPatch;
    bool havePatch = false;
    const auto* existingNode = findNodeState(surface, pending, tag);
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
          (existingNode->applied.appliedLayoutMask != 0 ||
           existingNode->applied.appliedVisualMask != 0 ||
           existingNode->applied.appliedTextMask != 0 ||
           existingNode->applied.forcedNonCollapsable)) {
        // All CSS properties were cleared (e.g. after a rolled-back speculative commit):
        // synthesize a reset-only patch against previously applied masks.
        patchPtr = &localOwnedPatch.patch;
        havePatch = true;
      }
    }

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
      if (!isChanged || needsPointerPromotion) {
        if (isChanged) {
          localOwnedPatch = changedIt->second;
          patchPtr = &localOwnedPatch.patch;
        }
        if (!isChanged) {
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

      const auto& patch = *patchPtr;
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
      if ((patch.flags & NUC_RN_PATCH_FLAG_HAS_IMPORTANT) != 0) {
        NucRnImportantMasks impMasks{};
        impMasks.struct_size = sizeof(NucRnImportantMasks);
        if (nuc_rn_get_important_masks(reg.engineLocked(), surfaceId, tag, &impMasks) == 1) {
          impLayout = impMasks.layout_mask;
          impVisual = impMasks.visual_mask;
          impText = impMasks.text_mask;
        }
      }

      const InlineStyleMasks effInlineMasks{
          .layoutMask = inlineMasks.layoutMask & ~impLayout,
          .visualMask = inlineMasks.visualMask & ~impVisual,
          .textMask = inlineMasks.textMask & ~impText,
      };

      const uint64_t effPresentLayout = patch.present_layout_mask & ~effInlineMasks.layoutMask;
      const uint64_t effChangedLayout = patch.changed_layout_mask & ~effInlineMasks.layoutMask;
      const uint64_t effResetLayout = patch.reset_layout_mask & ~effInlineMasks.layoutMask;

      const uint64_t effPresentVisual = patch.present_visual_mask & ~effInlineMasks.visualMask;
      const uint64_t effChangedVisual = patch.changed_visual_mask & ~effInlineMasks.visualMask;
      const uint64_t effResetVisual = patch.reset_visual_mask & ~effInlineMasks.visualMask;

      const uint64_t effPresentText = patch.present_text_mask & ~effInlineMasks.textMask;
      const uint64_t effChangedText = patch.changed_text_mask & ~effInlineMasks.textMask;
      const uint64_t effResetText = patch.reset_text_mask & ~effInlineMasks.textMask;

      // Properties previously applied via `!important` that are now blocked again by inline style
      // must be restored from `staged.baselineProps`.
      const uint64_t restoredToInlineLayout =
          staged.applied.appliedLayoutMask & effInlineMasks.layoutMask;
      const uint64_t restoredToInlineVisual =
          staged.applied.appliedVisualMask & effInlineMasks.visualMask;
      const uint64_t restoredToInlineText =
          staged.applied.appliedTextMask & effInlineMasks.textMask;
      const bool anyRestoredToInline =
          (restoredToInlineLayout | restoredToInlineVisual | restoredToInlineText) != 0;

      const bool wantNonCollapsable =
          (kind == NUC_RN_KIND_VIEW) &&
          (((patch.flags & NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE) != 0) ||
           ((patch.watched_states &
             (NUC_RN_STATE_ACTIVE | NUC_RN_STATE_FOCUS | NUC_RN_STATE_HOVER)) != 0));
      const bool prevForcedNonCollapsable = staged.applied.forcedNonCollapsable;
      const bool collapsableChanged = (wantNonCollapsable != prevForcedNonCollapsable);

      const bool anyReset =
          (effResetLayout != 0 || effResetVisual != 0 || effResetText != 0 || anyRestoredToInline);
      const bool anyPresent =
          (effPresentLayout != 0 || effPresentVisual != 0 || effPresentText != 0 ||
           wantNonCollapsable);
      const bool anyChanged =
          (effChangedLayout != 0 || effChangedVisual != 0 || effChangedText != 0 ||
           collapsableChanged);
      const bool hadPreviouslyApplied =
          (staged.applied.appliedLayoutMask != 0 || staged.applied.appliedVisualMask != 0 ||
           staged.applied.appliedTextMask != 0 || prevForcedNonCollapsable);

      const bool restoreBaselineCollapsable = (prevForcedNonCollapsable && !wantNonCollapsable);
      const bool needFullReapply = isNew || isReapply;

      const bool shouldUpdate =
          anyChanged || anyReset || restoreBaselineCollapsable ||
          (needFullReapply && (anyPresent || hadPreviouslyApplied));

      if (shouldUpdate) {
        uint8_t pristinePropsKind = 0;
        if (isNew && exactPristineNewTags.find(tag) != exactPristineNewTags.end()) {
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

            if (syncLayout != 0 && (syncRuleFlags & kTargetFlagSkipLayout) == 0 &&
                kind != NUC_RN_KIND_TEXT_SPAN) {
              if ((syncLayout & NUC_RN_LAYOUT_DISPLAY) != 0) restoreKey("display");
              if ((syncLayout & NUC_RN_LAYOUT_POSITION) != 0) restoreKey("position");
              if ((syncLayout & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0) restoreKey("flexDirection");
              if ((syncLayout & NUC_RN_LAYOUT_FLEX_WRAP) != 0) restoreKey("flexWrap");
              if ((syncLayout & NUC_RN_LAYOUT_JUSTIFY_CONTENT) != 0) restoreKey("justifyContent");
              if ((syncLayout & NUC_RN_LAYOUT_ALIGN_ITEMS) != 0) restoreKey("alignItems");
              if ((syncLayout & NUC_RN_LAYOUT_ALIGN_SELF) != 0) restoreKey("alignSelf");
              if ((syncLayout & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0) restoreKey("alignContent");
              if ((syncLayout & NUC_RN_LAYOUT_FLEX_GROW) != 0) restoreKey("flexGrow");
              if ((syncLayout & NUC_RN_LAYOUT_FLEX_SHRINK) != 0) restoreKey("flexShrink");
              if ((syncLayout & NUC_RN_LAYOUT_FLEX_BASIS) != 0) restoreKey("flexBasis");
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
              if ((syncLayout & kBorderWidthLayoutMask) != 0) restoreKey("borderWidth");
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
                if ((syncVisual & NUC_RN_VISUAL_BORDER_STYLE) != 0) restoreKey("borderStyle");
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
                if ((syncVisual & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0) restoreKey("mixBlendMode");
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

          if (!dynPatch.empty() || cloneFromBaseline) {
            PropsParserContext context{surfaceId, *node->getContextContainer()};
            const Props::Shared& sourceProps =
                cloneFromBaseline ? staged.baselineProps : node->getProps();
            newProps = node->getComponentDescriptor().cloneProps(
                context, sourceProps, RawProps(std::move(dynPatch)));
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
          staged.lastAppliedProps = newProps;
          staged.applied.styleHash = patch.style_hash;
          staged.applied.appliedLayoutMask = nextAppliedLayout;
          staged.applied.appliedVisualMask = nextAppliedVisual;
          staged.applied.appliedTextMask = nextAppliedText;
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
          // Req #1: Track newly created FormsView nodes that Android preallocated before
          // shadowTreeWillCommit so NucPreallocPatcher applies visual/text/border-width CSS
          // synchronously in UIManagerListener.didMountItems() before frame 1.
          // For Paragraph (NUC_RN_KIND_TEXT), rendered glyph attributes (color, fontSize,
          // fontWeight, lineHeight, fontFamily, letterSpacing) are serialized via ParagraphState
          // MapBuffer spans (matching `needTextRaw` in NucRnPropsFastPath.cpp); only ViewManager
          // layout/wrap props (`numberOfLines`, `ellipsizeMode`, `textAlign`, `selectable`) need
          // prealloc rawProps sync, avoiding redundant folly::dynamic + JNI calls on plain <Text>.
          if (stats.needsPreallocPatch &&
              preallocatableNewTags.find(tag) != preallocatableNewTags.end()) {
            const uint64_t preallocLayout = nextAppliedLayout & kBorderWidthLayoutMask;
            constexpr uint64_t kAndroidPreallocParagraphTextMask =
                NUC_RN_TEXT_LINE_CLAMP | NUC_RN_TEXT_TEXT_WRAP_MODE |
                NUC_RN_TEXT_TEXT_OVERFLOW | NUC_RN_TEXT_TEXT_ALIGN | NUC_RN_TEXT_USER_SELECT;
            const uint64_t preallocText = (kind == NUC_RN_KIND_TEXT)
                ? (nextAppliedText & kAndroidPreallocParagraphTextMask)
                : nextAppliedText;
            if (nextAppliedVisual != 0 || preallocText != 0 || preallocLayout != 0) {
              SharedDynamic sharedDelta;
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
                    .baselinePtr = ((nextAppliedVisual & NUC_RN_VISUAL_VISIBILITY) != 0)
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
                if (!visualDelta.empty()) {
                  sharedDelta = std::make_shared<const folly::dynamic>(std::move(visualDelta));
                }
              }
              if (sharedDelta) {
                pending.stagedPreallocPatches.push_back(PendingPreallocPatch{
                    .surfaceId = surfaceId,
                    .tag = tag,
                    .commitIndex = commitIndex,
                    .retries = 0,
                    .props = std::move(sharedDelta),
                });
              }
            }
          }
#endif
        } else {
          // Even when no props were cloned (e.g. LiquidGlassView with only skipped backgroundColor),
          // keep applied masks accurate.
          staged.applied.appliedLayoutMask = nextAppliedLayout;
          staged.applied.appliedVisualMask = nextAppliedVisual;
          staged.applied.appliedTextMask = nextAppliedText;
          staged.applied.forcedNonCollapsable = wantNonCollapsable;
        }
      }
    }
  }

  if (!newProps && !newChildren) {
    return node;
  }

  return node->clone(ShadowNodeFragment{
      .props = newProps ? newProps : ShadowNodeFragment::propsPlaceholder(),
      .children = newChildren
                      ? std::shared_ptr<const std::vector<std::shared_ptr<const ShadowNode>>>(newChildren)
                      : ShadowNodeFragment::childrenPlaceholder(),
  });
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

} // namespace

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
  const double motionNowMs = NucRnMotion::nowMs();
  std::string deferredLog;
  std::vector<Tag> deferredSvgInvalidations;
  std::vector<Tag> deferredRemovedMotionTags;
  NucRnMotionSchedule motionSchedule{};
  motionSchedule.struct_size = sizeof(NucRnMotionSchedule);
  uint64_t motionScheduleSeq = 0;
  bool hasMotionSchedule = false;
  RootShadowNode::Unshared resultRoot = newRootShadowNode;

  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());

    clearPreviousThreadInFlightLocked(reg);

    const double t0 = nowUs();
    auto& surface = surfaceId >= 0 ? reg.surfaces_[surfaceId] : reg.surfaces_[0];

    // B2: Prune any expired speculative commits first.
    reg.pruneExpiredInFlightLocked(surfaceId, surface);

    // B2: If an in-flight commit ALREADY won in Fabric (`resultRoot == oldRootShadowNode`) before
    // its shadowTreeDidCommit ran, finalize it now instead of rolling it back!
    if (oldRootShadowNode) {
      for (size_t i = 0; i < surface.inFlightCommits.size(); ++i) {
        auto& entry = surface.inFlightCommits[i];
        if (entry && entry->resultRoot.lock().get() == oldRootShadowNode.get()) {
          reg.finalizePendingCommitLocked(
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
    std::unordered_map<Tag, OwnedStylePatch> changedPatches;
    if (diffCtx.newNodeTags.size() >= 64) {
      changedPatches.reserve(diffCtx.newNodeTags.size());
    }
    if (diffCtx.treeOrMetaChanged || surface.needsEngineCommit) {
      auto* eng = reg.engineLocked();
      nuc_rn_set_now_ms(eng, motionNowMs);
      nuc_rn_commit(eng, surfaceId, collectPatchCallback, &changedPatches);
      nuc_rn_motion_get_schedule(eng, motionNowMs, &motionSchedule);
      motionScheduleSeq = NucRnMotion::instance().nextScheduleSeq();
      hasMotionSchedule = true;
      surface.needsEngineCommit = false;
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
            pending->removedTags.find(t) == pending->removedTags.end()) {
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
      if (pending->removedTags.find(abortedTag) != pending->removedTags.end()) {
        continue;
      }
      if (changedPatches.find(abortedTag) == changedPatches.end()) {
        diffCtx.reapplyTags.insert(abortedTag);
      }
    }
    const double t2 = nowUs();

    pending->newNodeTags = diffCtx.newNodeTags;

    // Phase 3: Early exit when nothing changed and nothing needs re-apply.
    if (changedPatches.empty() && diffCtx.reapplyTags.empty()) {
      const double t3 = nowUs();
      const uint32_t totalNodes =
          static_cast<uint32_t>(surface.committedNodes.size() + diffCtx.newNodeTags.size());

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
      reg.recordMetricsLocked(sample);

      pending->resultRoot = resultRoot;
      pending->activeInEngine = true;
      pending->awaitingDidCommit =
          HasShadowTreeDidCommit<facebook::react::UIManagerCommitHook>::value;
      pending->willCommitTime = std::chrono::steady_clock::now();
      tlLastInFlightCommit = ThreadInFlightCommit{.surfaceId = surfaceId, .commitIndex = commitIndex};
      surface.inFlightCommits.push_back(std::move(pending));

      if (commitIndex <= 5) {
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
      std::unordered_set<Tag> dirtyPathTags;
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
      dirtyPathTags.insert(newRootShadowNode->getTag());

      CloneStats cloneStats;
#ifdef __ANDROID__
      cloneStats.needsPreallocPatch =
          !ReactNativeFeatureFlags::disableViewPreallocationAndroid() &&
          !ReactNativeFeatureFlags::enableAccumulatedUpdatesInRawPropsAndroid();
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
          diffCtx.newNodeTags,
          diffCtx.exactPristineNewTags,
          diffCtx.preallocatableNewTags,
          cloneStats);

      const double t3 = nowUs();
      const uint32_t totalNodes =
          static_cast<uint32_t>(surface.committedNodes.size() + diffCtx.newNodeTags.size());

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
      reg.recordMetricsLocked(sample);

      for (const auto& [tag, _] : changedPatches) {
        pending->emittedPatchTags.insert(tag);
      }
      for (Tag tag : diffCtx.reapplyTags) {
        pending->emittedPatchTags.insert(tag);
      }

      resultRoot = std::static_pointer_cast<RootShadowNode>(
          std::const_pointer_cast<ShadowNode>(clonedRoot));

      pending->resultRoot = resultRoot;
      pending->activeInEngine = true;
      pending->awaitingDidCommit =
          HasShadowTreeDidCommit<facebook::react::UIManagerCommitHook>::value;
      pending->willCommitTime = std::chrono::steady_clock::now();
      tlLastInFlightCommit = ThreadInFlightCommit{.surfaceId = surfaceId, .commitIndex = commitIndex};
      surface.inFlightCommits.push_back(std::move(pending));

      if (commitIndex <= 10 || cloneStats.propsCloned > 0) {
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
    }
  }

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

  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());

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
      if (entry && entry->resultRoot.lock().get() == rootShadowNode.get()) {
        reg.finalizePendingCommitLocked(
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
          reg.finalizePendingCommitLocked(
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
  // On RN 0.82–0.86 (where UIManagerCommitHook::shadowTreeDidCommit does not exist), finalize
  // the winning commit here before draining SVG invalidations. On RN 0.87+ this is an O(1) no-op
  // when shadowTreeDidCommit already finalized it.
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
