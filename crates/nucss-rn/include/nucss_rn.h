/*
 * nucss_rn.h - Stable C99 / C++20 ABI for crates/nucss-rn (@nucss/rn-lite).
 *
 * Threading model:
 *   - Zero thread-local engine state. All state lives inside an opaque NucRnEngine*.
 *   - A single NucRnEngine* is NOT internally synchronized; the host synchronizes access
 *     with an external mutex. Independent NucRnEngine* instances may be used concurrently
 *     on different threads, and an engine may be moved across threads under external sync.
 *
 * Slice lifetimes:
 *   - Pointer+length slices inside NucRnStylePatch (font_family, transforms, box_shadows,
 *     filters) delivered to NucRnPatchCallback are valid for the duration of the callback.
 *   - Slices returned by nuc_rn_get_resolved() borrow directly from the engine's stored
 *     resolved style and remain valid until the next mutating call on that NucRnEngine*.
 *
 * Color encoding:
 *   - All uint32_t colors are packed 0xAARRGGBB (8-bit straight alpha in bits 24..31).
 */

#ifndef NUCSS_RN_H
#define NUCSS_RN_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define NUC_RN_ABI_VERSION 1u

/* Capabilities returned by nuc_rn_capabilities() */
#define NUC_RN_CAP_VARS            (1u << 0)
#define NUC_RN_CAP_LOGICAL_RTL     (1u << 1)
#define NUC_RN_CAP_MOTION          (1u << 2)
#define NUC_RN_CAP_IMPORTANT_MASKS (1u << 3)
#define NUC_RN_CAP_FULL            (1u << 4) /* Taffy islands, @container, CssPaint/CssMotion wire */

/* Pass as surface_id to commit all surfaces or address virtual :root in get_var */
#define NUC_RN_ALL_SURFACES (-1)

/* Number of system color roles (css_schema::ColorRole 0..=25) */
#define NUC_RN_COLOR_ROLE_COUNT 26u

typedef struct NucRnEngine NucRnEngine;

/* Component kinds mapped to css_schema::catalog::component IDs */
typedef enum NucRnComponentKind {
  NUC_RN_KIND_VIEW               = 0,  /* component::BOX */
  NUC_RN_KIND_TEXT               = 1,  /* component::TEXT */
  NUC_RN_KIND_TEXT_INPUT         = 2,  /* component::TEXT_FIELD */
  NUC_RN_KIND_IMAGE              = 3,  /* component::IMAGE */
  NUC_RN_KIND_SCROLL_VIEW        = 4,  /* component::SCROLL */
  NUC_RN_KIND_SVG                = 5,  /* component::ICON + inherited color */
  NUC_RN_KIND_LIQUID_GLASS       = 6,  /* component::BOX + tint_color */
  NUC_RN_KIND_SYMBOL             = 7,  /* component::ICON + inherited color / tint_color */
  NUC_RN_KIND_SWITCH             = 8,  /* component::TOGGLE + tint_color */
  NUC_RN_KIND_ACTIVITY_INDICATOR = 9,  /* component::PROGRESS + inherited color */
  NUC_RN_KIND_PRESSABLE          = 10, /* component::BUTTON */
  NUC_RN_KIND_TEXT_SPAN          = 11, /* component::SPAN (nested <Text>) */
  NUC_RN_KIND_CSS_VIEW           = 12, /* component::BOX managed by Taffy + CssPaint (--features full) */
} NucRnComponentKind;

/* Interactive state bits (matches lower bits of css_schema::State) */
typedef enum NucRnStateBits {
  NUC_RN_STATE_NONE         = 0u,
  NUC_RN_STATE_ACTIVE       = 1u << 0, /* :active / State::PRESSED */
  NUC_RN_STATE_FOCUS        = 1u << 1, /* :focus / State::FOCUSED */
  NUC_RN_STATE_CHECKED      = 1u << 2, /* :checked / State::CHECKED */
  NUC_RN_STATE_DISABLED     = 1u << 3, /* :disabled / State::DISABLED */
  NUC_RN_STATE_HOVER        = 1u << 4, /* :hover / State::HOVER */
  NUC_RN_STATE_INVALID      = 1u << 5, /* :invalid / State::INVALID */
  NUC_RN_STATE_FOCUS_WITHIN = 1u << 6, /* :focus-within (maintained by engine) */
} NucRnStateBits;

/* Key-value pair for attributes (data-*, aria-*, role, dir) and inline CSS variables (--*) */
typedef struct NucRnAttr {
  const char* key;
  size_t      key_len;
  const char* val;
  size_t      val_len;
} NucRnAttr;

/* Dimension unit codes */
typedef enum NucRnDimUnit {
  NUC_RN_DIM_UNDEFINED = 0,
  NUC_RN_DIM_AUTO      = 1,
  NUC_RN_DIM_PT        = 2,
  NUC_RN_DIM_PERCENT   = 3,
} NucRnDimUnit;

typedef struct NucRnDim {
  float   value;
  uint8_t unit;
  uint8_t _pad[3];
} NucRnDim;

typedef struct NucRnTransformOrigin {
  NucRnDim x;
  NucRnDim y;
  float    z;
  uint32_t _pad;
} NucRnTransformOrigin;

/* Transform operation kinds */
typedef enum NucRnTransformKind {
  NUC_RN_TRANSFORM_TRANSLATE   = 0, /* a=tx, b=ty, c=tz; x_unit/y_unit = PT or PERCENT */
  NUC_RN_TRANSFORM_SCALE       = 1, /* a=sx, b=sy, c=sz */
  NUC_RN_TRANSFORM_ROTATE      = 2, /* a=ax, b=ay, c=az, d=angle_deg */
  NUC_RN_TRANSFORM_SKEW        = 3, /* a=skew_x_deg, b=skew_y_deg */
  NUC_RN_TRANSFORM_PERSPECTIVE = 4, /* a=distance_pt */
  NUC_RN_TRANSFORM_MATRIX_COL  = 5, /* x_unit=col (0..3); a,b,c,d = column values */
} NucRnTransformKind;

typedef struct NucRnTransformOp {
  uint8_t kind;
  uint8_t x_unit;
  uint8_t y_unit;
  uint8_t _pad;
  float   a;
  float   b;
  float   c;
  float   d;
} NucRnTransformOp;

typedef struct NucRnBoxShadow {
  float    offset_x;
  float    offset_y;
  float    blur_radius;
  float    spread_distance;
  uint32_t color;
  uint8_t  inset;
  uint8_t  _pad[3];
} NucRnBoxShadow;

/* Filter operation kinds */
typedef enum NucRnFilterKind {
  NUC_RN_FILTER_BLUR        = 0, /* a=radius_pt */
  NUC_RN_FILTER_BRIGHTNESS  = 1, /* a=amount */
  NUC_RN_FILTER_CONTRAST    = 2, /* a=amount */
  NUC_RN_FILTER_DROP_SHADOW = 3, /* a=dx, b=dy, c=blur_pt, color=0xAARRGGBB */
  NUC_RN_FILTER_GRAYSCALE   = 4, /* a=amount */
  NUC_RN_FILTER_HUE_ROTATE  = 5, /* a=angle_deg */
  NUC_RN_FILTER_INVERT      = 6, /* a=amount */
  NUC_RN_FILTER_OPACITY     = 7, /* a=amount */
  NUC_RN_FILTER_SATURATE    = 8, /* a=amount */
  NUC_RN_FILTER_SEPIA       = 9, /* a=amount */
} NucRnFilterKind;

typedef struct NucRnFilterOp {
  uint8_t  kind;
  uint8_t  _pad[3];
  float    a;
  float    b;
  float    c;
  uint32_t color;
} NucRnFilterOp;

typedef struct NucRnTextShadow {
  float    offset_x;
  float    offset_y;
  float    radius;
  uint32_t color;
} NucRnTextShadow;

/* Patch flags */
#define NUC_RN_PATCH_FLAG_HAS_MOTION            (1u << 0)
#define NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE (1u << 1)
#define NUC_RN_PATCH_FLAG_HAS_IMPORTANT         (1u << 2)
#define NUC_RN_PATCH_FLAG_FORMS_VIEW            (1u << 3) /* CssView needs a native view (cannot be flattened) */

/* ---- Layout enum values ---- */
#define NUC_RN_DISPLAY_FLEX     0u
#define NUC_RN_DISPLAY_NONE     1u
#define NUC_RN_DISPLAY_CONTENTS 2u

#define NUC_RN_POSITION_STATIC   0u
#define NUC_RN_POSITION_RELATIVE 1u
#define NUC_RN_POSITION_ABSOLUTE 2u

#define NUC_RN_FLEX_DIR_ROW            0u
#define NUC_RN_FLEX_DIR_COLUMN         1u
#define NUC_RN_FLEX_DIR_ROW_REVERSE    2u
#define NUC_RN_FLEX_DIR_COLUMN_REVERSE 3u

#define NUC_RN_FLEX_WRAP_NOWRAP       0u
#define NUC_RN_FLEX_WRAP_WRAP         1u
#define NUC_RN_FLEX_WRAP_WRAP_REVERSE 2u

#define NUC_RN_JUSTIFY_FLEX_START    0u
#define NUC_RN_JUSTIFY_FLEX_END      1u
#define NUC_RN_JUSTIFY_CENTER        2u
#define NUC_RN_JUSTIFY_SPACE_BETWEEN 3u
#define NUC_RN_JUSTIFY_SPACE_AROUND  4u
#define NUC_RN_JUSTIFY_SPACE_EVENLY  5u

#define NUC_RN_ALIGN_ITEMS_FLEX_START 0u
#define NUC_RN_ALIGN_ITEMS_FLEX_END   1u
#define NUC_RN_ALIGN_ITEMS_CENTER     2u
#define NUC_RN_ALIGN_ITEMS_STRETCH    3u
#define NUC_RN_ALIGN_ITEMS_BASELINE   4u

#define NUC_RN_ALIGN_SELF_AUTO       0u
#define NUC_RN_ALIGN_SELF_FLEX_START 1u
#define NUC_RN_ALIGN_SELF_FLEX_END   2u
#define NUC_RN_ALIGN_SELF_CENTER     3u
#define NUC_RN_ALIGN_SELF_STRETCH    4u
#define NUC_RN_ALIGN_SELF_BASELINE   5u

#define NUC_RN_ALIGN_CONTENT_FLEX_START    0u
#define NUC_RN_ALIGN_CONTENT_FLEX_END      1u
#define NUC_RN_ALIGN_CONTENT_CENTER        2u
#define NUC_RN_ALIGN_CONTENT_STRETCH       3u
#define NUC_RN_ALIGN_CONTENT_SPACE_BETWEEN 4u
#define NUC_RN_ALIGN_CONTENT_SPACE_AROUND  5u
#define NUC_RN_ALIGN_CONTENT_SPACE_EVENLY  6u

#define NUC_RN_OVERFLOW_VISIBLE 0u
#define NUC_RN_OVERFLOW_HIDDEN  1u
#define NUC_RN_OVERFLOW_SCROLL  2u

#define NUC_RN_DIRECTION_INHERIT 0u
#define NUC_RN_DIRECTION_LTR     1u
#define NUC_RN_DIRECTION_RTL     2u

#define NUC_RN_BOX_SIZING_BORDER_BOX  0u
#define NUC_RN_BOX_SIZING_CONTENT_BOX 1u

/* ---- Visual enum values ---- */
#define NUC_RN_BORDER_STYLE_SOLID  0u
#define NUC_RN_BORDER_STYLE_DOTTED 1u
#define NUC_RN_BORDER_STYLE_DASHED 2u

#define NUC_RN_POINTER_EVENTS_AUTO     0u
#define NUC_RN_POINTER_EVENTS_NONE     1u
#define NUC_RN_POINTER_EVENTS_BOX_NONE 2u
#define NUC_RN_POINTER_EVENTS_BOX_ONLY 3u

#define NUC_RN_BACKFACE_VISIBLE 0u
#define NUC_RN_BACKFACE_HIDDEN  1u

#define NUC_RN_OBJECT_FIT_COVER   0u
#define NUC_RN_OBJECT_FIT_CONTAIN 1u
#define NUC_RN_OBJECT_FIT_FILL    2u
#define NUC_RN_OBJECT_FIT_NONE    3u

#define NUC_RN_VISIBILITY_VISIBLE 0u
#define NUC_RN_VISIBILITY_HIDDEN  1u

#define NUC_RN_BLEND_MODE_NORMAL      0u
#define NUC_RN_BLEND_MODE_MULTIPLY    1u
#define NUC_RN_BLEND_MODE_SCREEN      2u
#define NUC_RN_BLEND_MODE_OVERLAY     3u
#define NUC_RN_BLEND_MODE_DARKEN      4u
#define NUC_RN_BLEND_MODE_LIGHTEN     5u
#define NUC_RN_BLEND_MODE_COLOR_DODGE 6u
#define NUC_RN_BLEND_MODE_COLOR_BURN  7u
#define NUC_RN_BLEND_MODE_HARD_LIGHT  8u
#define NUC_RN_BLEND_MODE_SOFT_LIGHT  9u
#define NUC_RN_BLEND_MODE_DIFFERENCE  10u
#define NUC_RN_BLEND_MODE_EXCLUSION   11u
#define NUC_RN_BLEND_MODE_HUE         12u
#define NUC_RN_BLEND_MODE_SATURATION  13u
#define NUC_RN_BLEND_MODE_COLOR       14u
#define NUC_RN_BLEND_MODE_LUMINOSITY  15u
#define NUC_RN_BLEND_MODE_PLUS_LIGHTER 16u

/* ---- Text enum values ---- */
#define NUC_RN_FONT_STYLE_NORMAL  0u
#define NUC_RN_FONT_STYLE_ITALIC  1u
#define NUC_RN_FONT_STYLE_OBLIQUE 2u

#define NUC_RN_TEXT_ALIGN_AUTO    0u
#define NUC_RN_TEXT_ALIGN_LEFT    1u
#define NUC_RN_TEXT_ALIGN_RIGHT   2u
#define NUC_RN_TEXT_ALIGN_CENTER  3u
#define NUC_RN_TEXT_ALIGN_JUSTIFY 4u

#define NUC_RN_TEXT_TRANSFORM_NONE       0u
#define NUC_RN_TEXT_TRANSFORM_UPPERCASE  1u
#define NUC_RN_TEXT_TRANSFORM_LOWERCASE  2u
#define NUC_RN_TEXT_TRANSFORM_CAPITALIZE 3u

#define NUC_RN_TEXT_DECORATION_LINE_NONE         0u
#define NUC_RN_TEXT_DECORATION_LINE_UNDERLINE    (1u << 0)
#define NUC_RN_TEXT_DECORATION_LINE_LINE_THROUGH (1u << 1)

#define NUC_RN_TEXT_DECORATION_STYLE_SOLID  0u
#define NUC_RN_TEXT_DECORATION_STYLE_DOUBLE 1u
#define NUC_RN_TEXT_DECORATION_STYLE_DOTTED 2u
#define NUC_RN_TEXT_DECORATION_STYLE_DASHED 3u

#define NUC_RN_USER_SELECT_AUTO 0u
#define NUC_RN_USER_SELECT_TEXT 1u
#define NUC_RN_USER_SELECT_NONE 2u
#define NUC_RN_USER_SELECT_ALL  3u

#define NUC_RN_FONT_VARIANT_SMALL_CAPS        (1u << 0)
#define NUC_RN_FONT_VARIANT_OLDSTYLE_NUMS     (1u << 1)
#define NUC_RN_FONT_VARIANT_LINING_NUMS       (1u << 2)
#define NUC_RN_FONT_VARIANT_TABULAR_NUMS      (1u << 3)
#define NUC_RN_FONT_VARIANT_PROPORTIONAL_NUMS (1u << 4)

#define NUC_RN_TEXT_OVERFLOW_CLIP     0u
#define NUC_RN_TEXT_OVERFLOW_ELLIPSIS 1u

#define NUC_RN_TEXT_WRAP_WRAP   0u
#define NUC_RN_TEXT_WRAP_NOWRAP 1u

/* ---- Layout mask bits (uint64_t, bits 0..=39) ---- */
#define NUC_RN_LAYOUT_DISPLAY             (1ull << 0)
#define NUC_RN_LAYOUT_POSITION            (1ull << 1)
#define NUC_RN_LAYOUT_FLEX_DIRECTION      (1ull << 2)
#define NUC_RN_LAYOUT_FLEX_WRAP           (1ull << 3)
#define NUC_RN_LAYOUT_JUSTIFY_CONTENT     (1ull << 4)
#define NUC_RN_LAYOUT_ALIGN_ITEMS         (1ull << 5)
#define NUC_RN_LAYOUT_ALIGN_SELF          (1ull << 6)
#define NUC_RN_LAYOUT_ALIGN_CONTENT       (1ull << 7)
#define NUC_RN_LAYOUT_FLEX_GROW           (1ull << 8)
#define NUC_RN_LAYOUT_FLEX_SHRINK         (1ull << 9)
#define NUC_RN_LAYOUT_FLEX_BASIS          (1ull << 10)
#define NUC_RN_LAYOUT_ROW_GAP             (1ull << 11)
#define NUC_RN_LAYOUT_COLUMN_GAP          (1ull << 12)
#define NUC_RN_LAYOUT_WIDTH               (1ull << 13)
#define NUC_RN_LAYOUT_HEIGHT              (1ull << 14)
#define NUC_RN_LAYOUT_MIN_WIDTH           (1ull << 15)
#define NUC_RN_LAYOUT_MIN_HEIGHT          (1ull << 16)
#define NUC_RN_LAYOUT_MAX_WIDTH           (1ull << 17)
#define NUC_RN_LAYOUT_MAX_HEIGHT          (1ull << 18)
#define NUC_RN_LAYOUT_ASPECT_RATIO        (1ull << 19)
#define NUC_RN_LAYOUT_PADDING_TOP         (1ull << 20)
#define NUC_RN_LAYOUT_PADDING_RIGHT       (1ull << 21)
#define NUC_RN_LAYOUT_PADDING_BOTTOM      (1ull << 22)
#define NUC_RN_LAYOUT_PADDING_LEFT        (1ull << 23)
#define NUC_RN_LAYOUT_MARGIN_TOP          (1ull << 24)
#define NUC_RN_LAYOUT_MARGIN_RIGHT        (1ull << 25)
#define NUC_RN_LAYOUT_MARGIN_BOTTOM       (1ull << 26)
#define NUC_RN_LAYOUT_MARGIN_LEFT         (1ull << 27)
#define NUC_RN_LAYOUT_TOP                 (1ull << 28)
#define NUC_RN_LAYOUT_RIGHT               (1ull << 29)
#define NUC_RN_LAYOUT_BOTTOM              (1ull << 30)
#define NUC_RN_LAYOUT_LEFT                (1ull << 31)
#define NUC_RN_LAYOUT_OVERFLOW            (1ull << 32)
#define NUC_RN_LAYOUT_DIRECTION           (1ull << 33)
#define NUC_RN_LAYOUT_Z_INDEX             (1ull << 34)
#define NUC_RN_LAYOUT_BOX_SIZING          (1ull << 35)
#define NUC_RN_LAYOUT_BORDER_TOP_WIDTH    (1ull << 36)
#define NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH  (1ull << 37)
#define NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH (1ull << 38)
#define NUC_RN_LAYOUT_BORDER_LEFT_WIDTH   (1ull << 39)

/* ---- Visual mask bits (uint64_t, bits 0..=24) ---- */
#define NUC_RN_VISUAL_BACKGROUND_COLOR           (1ull << 0)
#define NUC_RN_VISUAL_BORDER_TOP_COLOR           (1ull << 1)
#define NUC_RN_VISUAL_BORDER_RIGHT_COLOR         (1ull << 2)
#define NUC_RN_VISUAL_BORDER_BOTTOM_COLOR        (1ull << 3)
#define NUC_RN_VISUAL_BORDER_LEFT_COLOR          (1ull << 4)
#define NUC_RN_VISUAL_BORDER_STYLE               (1ull << 5)
#define NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS     (1ull << 6)
#define NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS    (1ull << 7)
#define NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS (1ull << 8)
#define NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS  (1ull << 9)
#define NUC_RN_VISUAL_OPACITY                    (1ull << 10)
#define NUC_RN_VISUAL_TRANSFORM                  (1ull << 11)
#define NUC_RN_VISUAL_TRANSFORM_ORIGIN           (1ull << 12)
#define NUC_RN_VISUAL_BOX_SHADOW                 (1ull << 13)
#define NUC_RN_VISUAL_FILTER                     (1ull << 14)
#define NUC_RN_VISUAL_POINTER_EVENTS             (1ull << 15)
#define NUC_RN_VISUAL_BACKFACE_VISIBILITY        (1ull << 16)
#define NUC_RN_VISUAL_OUTLINE_COLOR              (1ull << 17)
#define NUC_RN_VISUAL_OUTLINE_WIDTH              (1ull << 18)
#define NUC_RN_VISUAL_OUTLINE_STYLE              (1ull << 19)
#define NUC_RN_VISUAL_OUTLINE_OFFSET             (1ull << 20)
#define NUC_RN_VISUAL_TINT_COLOR                 (1ull << 21)
#define NUC_RN_VISUAL_OBJECT_FIT                 (1ull << 22)
#define NUC_RN_VISUAL_VISIBILITY                 (1ull << 23)
#define NUC_RN_VISUAL_MIX_BLEND_MODE             (1ull << 24)

/* ---- Text / Inherited mask bits (uint64_t, bits 0..=18) ---- */
#define NUC_RN_TEXT_COLOR                 (1ull << 0)
#define NUC_RN_TEXT_FONT_FAMILY           (1ull << 1)
#define NUC_RN_TEXT_FONT_SIZE             (1ull << 2)
#define NUC_RN_TEXT_FONT_WEIGHT           (1ull << 3)
#define NUC_RN_TEXT_FONT_STYLE            (1ull << 4)
#define NUC_RN_TEXT_LINE_HEIGHT           (1ull << 5)
#define NUC_RN_TEXT_LETTER_SPACING        (1ull << 6)
#define NUC_RN_TEXT_TEXT_ALIGN            (1ull << 7)
#define NUC_RN_TEXT_TEXT_TRANSFORM        (1ull << 8)
#define NUC_RN_TEXT_TEXT_DECORATION_LINE  (1ull << 9)
#define NUC_RN_TEXT_TEXT_DECORATION_COLOR (1ull << 10)
#define NUC_RN_TEXT_TEXT_DECORATION_STYLE (1ull << 11)
#define NUC_RN_TEXT_TEXT_SHADOW           (1ull << 12)
#define NUC_RN_TEXT_USER_SELECT           (1ull << 13)
#define NUC_RN_TEXT_LINE_CLAMP            (1ull << 14)
#define NUC_RN_TEXT_FONT_VARIANT          (1ull << 15)
#define NUC_RN_TEXT_PLACEHOLDER_COLOR     (1ull << 16)
#define NUC_RN_TEXT_TEXT_OVERFLOW         (1ull << 17)
#define NUC_RN_TEXT_TEXT_WRAP_MODE        (1ull << 18)

typedef struct NucRnStylePatch {
  int32_t  surface_id;
  int32_t  tag;

  uint64_t present_layout_mask;
  uint64_t changed_layout_mask;
  uint64_t reset_layout_mask;

  uint64_t present_visual_mask;
  uint64_t changed_visual_mask;
  uint64_t reset_visual_mask;

  uint64_t present_text_mask;
  uint64_t changed_text_mask;
  uint64_t reset_text_mask;

  uint32_t watched_states;
  uint32_t flags;
  uint64_t style_hash;
  uint32_t _reserved[2];

  /* --- Layout --- */
  NucRnDim width;
  NucRnDim height;
  NucRnDim min_width;
  NucRnDim min_height;
  NucRnDim max_width;
  NucRnDim max_height;
  NucRnDim flex_basis;
  NucRnDim row_gap;
  NucRnDim column_gap;
  NucRnDim padding_top;
  NucRnDim padding_right;
  NucRnDim padding_bottom;
  NucRnDim padding_left;
  NucRnDim margin_top;
  NucRnDim margin_right;
  NucRnDim margin_bottom;
  NucRnDim margin_left;
  NucRnDim top;
  NucRnDim right;
  NucRnDim bottom;
  NucRnDim left;

  float    flex_grow;
  float    flex_shrink;
  float    aspect_ratio;
  float    border_top_width;
  float    border_right_width;
  float    border_bottom_width;
  float    border_left_width;
  int32_t  z_index;

  uint8_t  display;
  uint8_t  position;
  uint8_t  flex_direction;
  uint8_t  flex_wrap;
  uint8_t  justify_content;
  uint8_t  align_items;
  uint8_t  align_self;
  uint8_t  align_content;
  uint8_t  overflow;
  uint8_t  direction;
  uint8_t  box_sizing;
  uint8_t  _layout_pad[5];

  /* --- Visual --- */
  const NucRnTransformOp* transforms;
  uint32_t                transform_len;
  uint32_t                _pad_transforms;

  const NucRnBoxShadow*   box_shadows;
  uint32_t                box_shadow_len;
  uint32_t                _pad_box_shadows;

  const NucRnFilterOp*    filters;
  uint32_t                filter_len;
  uint32_t                _pad_filters;

  NucRnDim                border_top_left_radius;
  NucRnDim                border_top_right_radius;
  NucRnDim                border_bottom_right_radius;
  NucRnDim                border_bottom_left_radius;
  NucRnTransformOrigin    transform_origin;

  uint32_t background_color;
  uint32_t border_top_color;
  uint32_t border_right_color;
  uint32_t border_bottom_color;
  uint32_t border_left_color;
  uint32_t outline_color;
  uint32_t tint_color;

  float    opacity;
  float    outline_width;
  float    outline_offset;

  uint8_t  border_style;
  uint8_t  outline_style;
  uint8_t  pointer_events;
  uint8_t  backface_visibility;
  uint8_t  object_fit;
  uint8_t  visibility;
  uint8_t  mix_blend_mode;
  uint8_t  _visual_pad;

  /* --- Text / Inherited --- */
  const char*     font_family;
  uint32_t        font_family_len;
  uint32_t        font_family_is_generic; /* CSS generics bypass the sheet's named faces. */

  NucRnTextShadow text_shadow;

  uint32_t color;
  uint32_t text_decoration_color;
  uint32_t placeholder_color;
  uint32_t font_variant;

  float    font_size;
  float    line_height;
  float    letter_spacing;
  int32_t  line_clamp;

  uint16_t font_weight;
  uint8_t  font_style;
  uint8_t  text_align;
  uint8_t  text_transform;
  uint8_t  text_decoration_line;
  uint8_t  text_decoration_style;
  uint8_t  user_select;
  uint8_t  text_overflow;
  uint8_t  text_wrap_mode;
  uint8_t  _text_pad[6];
} NucRnStylePatch;

/* Caller MUST set struct_size = sizeof(NucRnEnvironment) before calling nuc_rn_set_environment(). */
typedef struct NucRnEnvironment {
  uint32_t struct_size;
  float    width;
  float    height;
  float    scale;
  float    font_scale;
  float    safe_area_top;
  float    safe_area_right;
  float    safe_area_bottom;
  float    safe_area_left;
  float    keyboard_bottom;
  uint8_t  dark;
  uint8_t  reduced_motion;
  uint8_t  high_contrast;
  uint8_t  _pad;
} NucRnEnvironment;

typedef enum NucRnVarKind {
  NUC_RN_VAR_NONE   = 0,
  NUC_RN_VAR_TEXT   = 1,
  NUC_RN_VAR_NUMBER = 2,
  NUC_RN_VAR_COLOR  = 3,
} NucRnVarKind;

typedef struct NucRnVarValue {
  uint8_t  kind;
  uint8_t  _pad[3];
  float    number;
  uint32_t color;
  uint32_t text_len;
} NucRnVarValue;

/* Caller MUST set struct_size = sizeof(NucRnImportantMasks) before calling nuc_rn_get_important_masks(). */
typedef struct NucRnImportantMasks {
  uint32_t struct_size;
  uint32_t _pad;
  uint64_t layout_mask;
  uint64_t visual_mask;
  uint64_t text_mask;
} NucRnImportantMasks;

/* Caller MUST set struct_size = sizeof(NucRnMetrics) before calling nuc_rn_get_metrics(). */
typedef struct NucRnMetrics {
  uint32_t struct_size;
  uint32_t surface_count;
  uint32_t node_count;
  uint32_t styled_node_count;
  uint32_t class_set_count;
  uint32_t attr_node_count;
  uint32_t inline_var_node_count;
  uint32_t rule_count;
  uint64_t total_commits;
  uint64_t last_commit_visited;
  uint64_t last_commit_emitted;
  uint64_t last_commit_layout_changed;
} NucRnMetrics;

typedef void (*NucRnPatchCallback)(const NucRnStylePatch* patch, void* ctx);

/* Version and capabilities */
uint32_t nuc_rn_abi_version(void);
uint32_t nuc_rn_capabilities(void);

/* Lifecycle (zero thread-local state) */
NucRnEngine* nuc_rn_create(void);
void         nuc_rn_destroy(NucRnEngine* engine);

/* Binary StyleSheet (postcard bytes from nuc-css-wasm); supports hot CSS reload */
int32_t nuc_rn_set_stylesheet(NucRnEngine* engine, const uint8_t* bytes, size_t len);
size_t  nuc_rn_last_error(const NucRnEngine* engine, char* buf, size_t cap);

/* Environment, color roles, and virtual :root (documentElement) */
int32_t nuc_rn_set_environment(NucRnEngine* engine, const NucRnEnvironment* env);
int32_t nuc_rn_set_color_roles(
    NucRnEngine* engine,
    uint8_t dark,
    const uint32_t* argb_roles,
    size_t count);
int32_t nuc_rn_set_root_classes(NucRnEngine* engine, const char* classes, size_t len);
int32_t nuc_rn_set_root_attr(
    NucRnEngine* engine,
    const char* key,
    size_t key_len,
    const char* val,
    size_t val_len);
int32_t nuc_rn_set_root_var(
    NucRnEngine* engine,
    const char* name,
    size_t name_len,
    const char* val,
    size_t val_len);

/* Multi-surface node tree (SurfaceId) */
int32_t nuc_rn_upsert_node(
    NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag,
    int32_t parent_tag,
    uint32_t component_kind,
    const char* class_name,
    size_t class_len,
    const NucRnAttr* attrs,
    size_t attr_count,
    const NucRnAttr* inline_vars,
    size_t var_count);
void nuc_rn_set_children(
    NucRnEngine* engine,
    int32_t surface_id,
    int32_t parent_tag,
    const int32_t* child_tags,
    size_t count);
void nuc_rn_remove_node(NucRnEngine* engine, int32_t surface_id, int32_t tag);
void nuc_rn_remove_surface(NucRnEngine* engine, int32_t surface_id);

/* Interactive states and subscriptions */
int32_t  nuc_rn_set_state(NucRnEngine* engine, int32_t surface_id, int32_t tag, uint32_t state_bits);
uint32_t nuc_rn_node_watched_states(const NucRnEngine* engine, int32_t surface_id, int32_t tag);
uint32_t nuc_rn_sheet_watched_states(const NucRnEngine* engine);

/* Incremental cascade commit and lookup */
uint32_t nuc_rn_commit(
    NucRnEngine* engine,
    int32_t surface_id,
    NucRnPatchCallback out_cb,
    void* ctx);
int32_t nuc_rn_get_resolved(
    const NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag,
    NucRnStylePatch* out_patch);
int32_t nuc_rn_get_important_masks(
    const NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag,
    NucRnImportantMasks* out_masks);

/* Computed CSS custom property query (surface_id == -1 && tag <= 0 queries :root) */
int32_t nuc_rn_get_var(
    const NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag,
    const char* name,
    size_t name_len,
    NucRnVarValue* out_val,
    char* text_buf,
    size_t text_cap);

/* Diagnostics and metrics */
void nuc_rn_get_metrics(const NucRnEngine* engine, NucRnMetrics* out_metrics);

/* ---- Additive Motion ABI (NUC_RN_CAP_MOTION) ---- */

/* Motion wake modes */
typedef enum NucRnMotionWakeMode {
  NUC_RN_WAKE_OFF         = 0, /* Idle: stop display link & timers */
  NUC_RN_WAKE_EVERY_FRAME = 1, /* Active motion: tick every vsync (60/120 Hz) */
  NUC_RN_WAKE_ONCE        = 2, /* Delayed start / discrete flip / event: one-shot timer */
} NucRnMotionWakeMode;

/* Motion event bits (8 CSS transition/animation events) */
typedef enum NucRnMotionEventKind {
  NUC_RN_MOTION_EVENT_NONE                = 0u,
  NUC_RN_MOTION_EVENT_TRANSITION_RUN      = 1u << 0,
  NUC_RN_MOTION_EVENT_TRANSITION_START    = 1u << 1,
  NUC_RN_MOTION_EVENT_TRANSITION_END      = 1u << 2,
  NUC_RN_MOTION_EVENT_TRANSITION_CANCEL   = 1u << 3,
  NUC_RN_MOTION_EVENT_ANIMATION_START     = 1u << 4,
  NUC_RN_MOTION_EVENT_ANIMATION_ITERATION = 1u << 5,
  NUC_RN_MOTION_EVENT_ANIMATION_END       = 1u << 6,
  NUC_RN_MOTION_EVENT_ANIMATION_CANCEL    = 1u << 7,
} NucRnMotionEventKind;

/* Frame delivery classification flags passed to NucRnMotionFrameCallback */
#define NUC_RN_MOTION_FRAME_VISUAL_ONLY    (1u << 0) /* Direct UI-thread update (no Yoga) */
#define NUC_RN_MOTION_FRAME_LAYOUT         (1u << 1) /* Needs ShadowTree::commit (layout or text) */
#define NUC_RN_MOTION_FRAME_FINAL_SYNC     (1u << 2) /* Motion settled/ended: commit final ShadowTree state */
#define NUC_RN_MOTION_FRAME_CSS_VIEW_PAINT  (1u << 3) /* Full profile: CssView discrete transition flipped paint_bytes/paint_rev; pull via nuc_rn_get_paint_bytes() */
#define NUC_RN_MOTION_FRAME_CSS_VIEW_LAYOUT (1u << 4) /* Full profile: CssView layout transition stepped layout_style; relayout island root without props/paint reapply */

/* Flags for nuc_rn_node_reset_motion() */
#define NUC_RN_RESET_MOTION_SUBTREE     (1u << 0)
#define NUC_RN_RESET_MOTION_EMIT_CANCEL (1u << 1)

typedef struct NucRnMotionEvent {
  int32_t     surface_id;
  int32_t     tag;
  uint8_t     kind;         /* Single NucRnMotionEventKind bit */
  uint8_t     _pad[3];
  uint32_t    name_len;
  const char* name;         /* UTF-8 CSS property or @keyframes name (valid during callback) */
  double      elapsed_time; /* Seconds */
} NucRnMotionEvent;

/* Caller MUST set struct_size = sizeof(NucRnMotionSchedule) (or 0). */
typedef struct NucRnMotionSchedule {
  uint32_t struct_size;
  uint8_t  mode;            /* NucRnMotionWakeMode */
  uint8_t  _pad[3];
  double   delay_ms;        /* Valid when mode == NUC_RN_WAKE_ONCE (>= 0.0) */
  uint32_t active_nodes;    /* Nodes with live motion state */
  uint32_t _pad2;
} NucRnMotionSchedule;

/* Frame delivery callback invoked during `nuc_rn_motion_tick()`.
 *
 * RE-ENTRANCY PROHIBITED: Callbacks MUST NOT call any `nuc_rn_*` function on the same
 * `NucRnEngine*` (including `nuc_rn_get_resolved`, `nuc_rn_get_important_masks`,
 * `nuc_rn_motion_get_schedule`, etc.). Doing so violates exclusive Rust `&mut` borrowing (UB).
 * Copy any needed patch data and query the engine strictly AFTER `nuc_rn_motion_tick()` returns.
 */
typedef void (*NucRnMotionFrameCallback)(
    const NucRnStylePatch* patch,
    uint32_t frame_flags,
    void* ctx);

/* Motion event callback invoked during `nuc_rn_motion_tick()`.
 *
 * RE-ENTRANCY PROHIBITED: Must not call any `nuc_rn_*` function on the same `NucRnEngine*`.
 */
typedef void (*NucRnMotionEventCallback)(
    const NucRnMotionEvent* event,
    void* ctx);

/* Sets current monotonic clock timestamp (ms) before nuc_rn_commit() / state changes. */
void nuc_rn_set_now_ms(NucRnEngine* engine, double now_ms);

/* Queries next wake mode & delay after nuc_rn_commit() or reset (O(1) when idle). */
void nuc_rn_motion_get_schedule(
    const NucRnEngine* engine,
    double now_ms,
    NucRnMotionSchedule* out_schedule);

/* Advances all active transitions, @keyframes, discrete holds, and events to `now_ms`.
 * Emits per-node diffs to `frame_cb` and due events to `event_cb`.
 * Writes next wake requirement to `out_schedule` (if non-NULL).
 * Returns count of emitted frame patches. */
uint32_t nuc_rn_motion_tick(
    NucRnEngine* engine,
    double now_ms,
    NucRnMotionFrameCallback frame_cb,
    void* frame_ctx,
    NucRnMotionEventCallback event_cb,
    void* event_ctx,
    NucRnMotionSchedule* out_schedule);

/* Sets which motion events a node listens to (`NucRnMotionEventKind` bitmask).
 * 0 disables event tracking for the node (zero overhead when absent). */
int32_t nuc_rn_node_set_motion_events(
    NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag,
    uint32_t event_mask);

/* Cancels active transitions/animations on `(surface_id, tag)` (and optionally its subtree)
 * and marks `skip_next_transition` (bounded to a 500ms recycling window so a stale reset without
 * updated props never disables transitions indefinitely) so recycled views snap without animating
 * from stale state.
 * Returns number of reset nodes (>= 0), or -1 on invalid engine. */
int32_t nuc_rn_node_reset_motion(
    NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag,
    uint32_t flags);

/* Begins a speculative commit transaction for motion state on `surface_id`.
 * Returns a non-zero transaction ID if motion tracking is active, or 0 (O(1), zero allocations)
 * when the stylesheet declares no motion and no nodes have live motion state.
 * Every motion mutation before commit/rollback is snapshotted so speculative rollbacks restore
 * live transitions, @keyframes, and `HAS_MOTION` flags without cancelling active animations. */
uint64_t nuc_rn_motion_begin_commit(NucRnEngine* engine, int32_t surface_id);

/* Finalizes a speculative motion transaction, discarding its rollback snapshot. No-op if 0. */
void nuc_rn_motion_commit_txn(NucRnEngine* engine, uint64_t txn_id);

/* Rolls back a speculative motion transaction, restoring exact pre-commit `NodeMotion`,
 * `HAS_MOTION` flags, and resolved targets without cancelling live animations or arming
 * `skip_next_transition`. No-op if 0. */
void nuc_rn_motion_rollback_txn(NucRnEngine* engine, uint64_t txn_id);

/* ---- Additive Full Profile ABI (NUC_RN_CAP_FULL) ---- */

/* Available-space modes for NucRnMeasureFn and nuc_rn_layout_island() */
#define NUC_RN_SPACE_DEFINITE    0u
#define NUC_RN_SPACE_MIN_CONTENT 1u
#define NUC_RN_SPACE_MAX_CONTENT 2u

/* Flags for nuc_rn_layout_island() */
#define NUC_RN_LAYOUT_FLAG_NONE         0u
#define NUC_RN_LAYOUT_FLAG_MEASURE_ONLY (1u << 0) /* Speculative measure: computes root border-box size against last committed container_box without emitting frames or mutating container_box/paint/motion/resolved state */

/* Per-frame flags on NucRnLayoutFrame */
#define NUC_RN_FRAME_FLAG_CSS_VIEW    (1u << 0) /* Node is a CssView (vs direct foreign leaf) */
#define NUC_RN_FRAME_FLAG_HIDDEN      (1u << 1) /* display: none */
#define NUC_RN_FRAME_FLAG_CONTENTS    (1u << 2) /* display: contents pass-through */
#define NUC_RN_FRAME_FLAG_FORMS_VIEW  (1u << 3) /* CssView requires a native view (cannot be flattened) */
#define NUC_RN_FRAME_FLAG_OOF_HOISTED (1u << 4) /* Out-of-flow descendant hoisted to an ancestor containing block */

typedef struct NucRnSize {
  float width;
  float height;
} NucRnSize;

/* Host measure callback invoked by Taffy ONLY for direct foreign leaves (non-CssView children)
 * inside a Taffy island when at least one axis is not fixed by CSS.
 *
 * Box-model contract:
 *   - All dimensions passed into and returned from `NucRnMeasureFn` (`known_w`/`known_h`,
 *     `avail_w`/`avail_h`, and the returned `NucRnSize`) are **border-box** dimensions in logical
 *     points.
 *   - Taffy preserves the leaf's real CSS `padding` and `border` on its `LayoutStyle` so CSS
 *     `box-sizing` (`content-box` vs `border-box`), explicit `width`/`height`, and `min-width`/
 *     `min-height` match CSS/Chrome; inside the measure closure, Taffy converts its content-box
 *     arguments into border-box for `NucRnMeasureFn` (adding `padding + border`) and converts the
 *     returned border-box size back into content-box (subtracting `padding + border`, clamped >= 0),
 *     preventing double padding/border with Fabric's `LayoutableShadowNode::measure()`.
 *
 * RE-ENTRANCY PROHIBITED: Must not call any `nuc_rn_*` function on the same `NucRnEngine*`.
 *
 * - known_w / known_h: finite border-box pt if definite, NaN if unknown.
 * - avail_w / avail_h: finite border-box pt when corresponding avail_*_mode == NUC_RN_SPACE_DEFINITE, else NaN.
 */
typedef NucRnSize (*NucRnMeasureFn)(
    int32_t tag,
    float known_w,
    float known_h,
    float avail_w,
    float avail_h,
    uint8_t avail_w_mode,
    uint8_t avail_h_mode,
    void* ctx);

/* Unrounded (raw f32) layout frame relative to the node's immediate parent in the island
 * (island root has x = 0, y = 0). The Fabric host rounds to the physical pixel grid `1 / pointScaleFactor`. */
typedef struct NucRnLayoutFrame {
  int32_t  tag;
  int32_t  parent_tag;
  float    x;
  float    y;
  float    width;
  float    height;
  float    border_top;
  float    border_right;
  float    border_bottom;
  float    border_left;
  float    padding_top;
  float    padding_right;
  float    padding_bottom;
  float    padding_left;
  float    content_width;
  float    content_height;
  uint32_t flags;
  int32_t  z_index;
  uint64_t paint_rev;
  uint64_t motion_rev;
} NucRnLayoutFrame;

/* Frame delivery callback invoked during `nuc_rn_layout_island()`.
 *
 * RE-ENTRANCY PROHIBITED: Must not call any `nuc_rn_*` function on the same `NucRnEngine*`. */
typedef void (*NucRnFrameCallback)(const NucRnLayoutFrame* frame, void* ctx);

/* Caller MUST set struct_size = sizeof(NucRnIslandResult) (or 0). */
typedef struct NucRnIslandResult {
  uint32_t struct_size;
  uint32_t frame_count;
  float    root_width;             /* Border-box width in logical points */
  float    root_height;            /* Border-box height in logical points */
  uint32_t container_passes;
  uint32_t restyled_foreign_count; /* Direct foreign leaves whose style changed via @container */
  uint8_t  needs_commit;           /* 1 if foreign leaves or cross-island descendants were marked dirty and require a follow-up nuc_rn_commit() */
  uint8_t  _pad[3];
} NucRnIslandResult;

/* Flags on NucRnCssViewMeta::flags */
#define NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT     (1u << 0) /* Visual props rendered natively via RN ViewProps (empty paint_bytes, no CssPaint) */
#define NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH (1u << 1) /* Layout delegated natively to Yoga (not Taffy; is_taffy_island_root == 0) */
#define NUC_RN_CSS_VIEW_FLAG_HAS_Z_INDEX      (1u << 2) /* Node declared explicit CSS z-index (even 0), forming a stacking context */
#define NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK       (1u << 3) /* YogaPassthrough node uses CSS display:block/flow-root (column + child flex-item suppression) */

/* Caller MUST set struct_size = sizeof(NucRnCssViewMeta) (or 0). */
typedef struct NucRnCssViewMeta {
  uint32_t struct_size;
  uint8_t  is_css_view;
  uint8_t  is_taffy_island_root;
  uint8_t  needs_view;
  uint8_t  layout_dirty;
  uint64_t paint_rev;
  uint64_t motion_rev;
  int32_t  z_index;
  uint32_t flags;
} NucRnCssViewMeta;

/* Runs Taffy layout (with multi-pass @container convergence and post-layout CssPaint/CssMotion
 * finalization when NUC_RN_LAYOUT_FLAG_MEASURE_ONLY is not set) for the CssView island rooted at
 * `(surface_id, root_tag)`.
 *
 * Contract:
 *   - `root_tag` MUST be a Taffy island root (`is_taffy_island_root == 1`, i.e. a `CssView` whose
 *     parent is not a `CssView`). Calling `nuc_rn_layout_island()` on a non-root `CssView` or a
 *     non-`CssView` node returns -1 (and zeroes `out_result` if non-NULL and valid).
 *   - `known_w`/`known_h`, `avail_w`/`avail_h`, and `out_result->root_width`/`root_height` are
 *     **border-box** dimensions in logical points regardless of the root's `box-sizing`.
 *   - If `out_result->needs_commit != 0`, the host should schedule a follow-up `nuc_rn_commit()`
 *     so foreign leaves and cross-island descendants receive their updated `NucRnStylePatch`es.
 *   - All non-NULL output pointers (`out_result`, `out_meta`, `out_ptr`, `out_len`, `out_rev`)
 *     MUST be naturally aligned to their C type; unaligned pointers are rejected with -1.
 *
 * Returns 0 on success, or -1 if invalid / non-root / unaligned / built without NUC_RN_CAP_FULL. */
int32_t nuc_rn_layout_island(
    NucRnEngine* engine,
    int32_t surface_id,
    int32_t root_tag,
    float known_w,
    float known_h,
    float avail_w,
    float avail_h,
    uint8_t avail_w_mode,
    uint8_t avail_h_mode,
    float point_scale,
    uint32_t flags,
    NucRnMeasureFn measure_fn,
    void* measure_ctx,
    NucRnFrameCallback frame_cb,
    void* frame_ctx,
    NucRnIslandResult* out_result);

/* Pulls the encoded `css-paint` wire buffer and monotonic revision for a CssView node.
 *
 * Paint revision contract:
 *   - Buffer encodes a self-contained snapshot of all active visual properties plus `StyleValue::Null`
 *     resets for properties previously painted on this node and later removed.
 *   - `paint_rev` increments ONLY when the encoded bytes actually change (no-op commits/layouts
 *     leave `paint_rev` unchanged so Fabric avoids unnecessary ConcreteState clones).
 *   - `*out_ptr` borrows directly from the engine and stays valid until the next mutating call on
 *     that `NucRnEngine*` (under the host's external mutex).
 *
 * Returns 1 if `(surface_id, tag)` is a live CssView, 0 if not found or not a CssView,
 * or -1 on invalid arguments / built without NUC_RN_CAP_FULL. */
int32_t nuc_rn_get_paint_bytes(
    const NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag,
    const uint8_t** out_ptr,
    size_t* out_len,
    uint64_t* out_rev);

/* Pulls the encoded `css-motion` wire buffer and monotonic revision for a CssView node.
 *
 * Motion revision & accumulation contract:
 *   - The host (C++ / native view) stores `lastAppliedMotionRev` (initialized to 0) and applies
 *     `motion_bytes` to the native compositor ONLY when `motion_rev > lastAppliedMotionRev`.
 *   - Records accumulate (with per-property coalescing) across `nuc_rn_commit()` and
 *     `nuc_rn_layout_island()` until the host calls `nuc_rn_ack_motion(engine, surface_id, tag, rev)`.
 *     This guarantees transitions generated in `commit()` are never overwritten by a subsequent
 *     `@container` or box-dependent transition in `layout_island()` before the host reads them.
 *   - On `nuc_rn_commit()` or `nuc_rn_layout_island()` with no new transition, cancel, or animation
 *     list changes, `motion_rev` does NOT change so transitions are never re-triggered.
 *   - Scope note: visual `CssMotion` transitions, `@keyframes`, `@starting-style`, `-nuc-spring()`,
 *     and discrete `allow-discrete` holds (which flip during `nuc_rn_motion_tick()` and notify
 *     via `NUC_RN_MOTION_FRAME_CSS_VIEW_PAINT`) are active on `CssView`; layout-property
 *     animations (`width`, `margin`, `interpolate-size`) on `CssView` are deferred to `rn-full-s2`
 *     (`motion_layout`).
 *   - `*out_ptr` borrows directly from the engine and stays valid until the next mutating call on
 *     that `NucRnEngine*` (under the host's external mutex).
 *
 * Returns 1 if `(surface_id, tag)` is a live CssView, 0 if not found or not a CssView,
 * or -1 on invalid arguments / built without NUC_RN_CAP_FULL. */
int32_t nuc_rn_get_motion_bytes(
    const NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag,
    const uint8_t** out_ptr,
    size_t* out_len,
    uint64_t* out_rev);

/* Acknowledges that the host has consumed `CssMotion` wire records up to `acked_rev` for
 * `(surface_id, tag)`. Prunes all pending records tagged with `rev <= acked_rev` and re-encodes
 * `motion_bytes` from any remaining records with `rev > acked_rev` (zero replay on partial acks),
 * while preserving `motion_rev`.
 *
 * Returns 1 if any records were pruned or `acked_rev >= motion_rev`, 0 if not found / not a
 * CssView / nothing pruned with newer records pending, or -1 on invalid arguments / built without
 * NUC_RN_CAP_FULL. */
int32_t nuc_rn_ack_motion(
    NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag,
    uint64_t acked_rev);

/* Reads CssView / Taffy island metadata (`is_css_view`, `is_taffy_island_root`, `needs_view`,
 * `layout_dirty`, `paint_rev`, `motion_rev`, `z_index`).
 * Returns 1 if found, 0 if not found, or -1 on invalid arguments / built without NUC_RN_CAP_FULL. */
int32_t nuc_rn_get_css_view_meta(
    const NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag,
    NucRnCssViewMeta* out_meta);

/* Marks `(surface_id, tag)` and its CssView ancestors up to the island root layout-dirty
 * (clearing Taffy caches so changed foreign leaves like <Text> are re-measured on next layout).
 * Returns 1 if found, 0 if not found, or -1 on invalid arguments / built without NUC_RN_CAP_FULL. */
int32_t nuc_rn_mark_layout_dirty(
    NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag);

/* Inline React Native `style` overrides for Taffy islands (`CssView` and direct foreign children).
 * Caller MUST set struct_size = sizeof(NucRnInlineLayout) before calling nuc_rn_set_inline_layout().
 *
 * - Fields selected by `layout_mask` override non-`!important` CSS layout declarations in Taffy.
 * - Bits in `visual_mask` (and border-width / overflow bits in `layout_mask`) suppress
 *   non-`!important` CSS visual properties in `CssPaint` wire snapshots so inline React Native
 *   `style` wins over normal CSS while `!important` CSS wins over inline `style`. */
typedef struct NucRnInlineLayout {
  uint32_t struct_size;
  uint32_t _pad0;
  uint64_t layout_mask;
  uint64_t visual_mask;

  NucRnDim width;
  NucRnDim height;
  NucRnDim min_width;
  NucRnDim min_height;
  NucRnDim max_width;
  NucRnDim max_height;
  NucRnDim flex_basis;
  NucRnDim row_gap;
  NucRnDim column_gap;
  NucRnDim padding_top;
  NucRnDim padding_right;
  NucRnDim padding_bottom;
  NucRnDim padding_left;
  NucRnDim margin_top;
  NucRnDim margin_right;
  NucRnDim margin_bottom;
  NucRnDim margin_left;
  NucRnDim top;
  NucRnDim right;
  NucRnDim bottom;
  NucRnDim left;

  float    flex_grow;
  float    flex_shrink;
  float    aspect_ratio;
  float    border_top_width;
  float    border_right_width;
  float    border_bottom_width;
  float    border_left_width;
  int32_t  z_index;

  uint8_t  display;
  uint8_t  position;
  uint8_t  flex_direction;
  uint8_t  flex_wrap;
  uint8_t  justify_content;
  uint8_t  align_items;
  uint8_t  align_self;
  uint8_t  align_content;
  uint8_t  overflow;
  uint8_t  direction;
  uint8_t  box_sizing;
  uint8_t  _pad1[5];
} NucRnInlineLayout;

/* Sets or clears inline React Native layout & visual override masks for `(surface_id, tag)`.
 * Pass NULL (or `layout_mask == 0 && visual_mask == 0`) to clear.
 * Returns 1 if changed, 0 if unchanged or node not found, or -1 on invalid arguments / built
 * without NUC_RN_CAP_FULL. */
int32_t nuc_rn_set_inline_layout(
    NucRnEngine* engine,
    int32_t surface_id,
    int32_t tag,
    const NucRnInlineLayout* inline_layout);

#ifdef __cplusplus
}
#endif

#endif /* NUCSS_RN_H */
