//! C-compatible ABI types, 3x64-bit property masks, resolved style storage, and diffing.

use std::ffi::{c_char, c_void};
use std::hash::{Hash, Hasher};
use std::ptr;

use css_match::FxHasher;

pub const NUC_RN_ABI_VERSION: u32 = 1;

pub const NUC_RN_CAP_VARS: u32 = 1 << 0;
pub const NUC_RN_CAP_LOGICAL_RTL: u32 = 1 << 1;
pub const NUC_RN_CAP_MOTION: u32 = 1 << 2;
pub const NUC_RN_CAP_IMPORTANT_MASKS: u32 = 1 << 3;
pub const NUC_RN_CAP_FULL: u32 = 1 << 4;

pub const NUC_RN_ALL_SURFACES: i32 = -1;
pub const NUC_RN_COLOR_ROLE_COUNT: usize = 26;

/* ---- State bits ---- */
pub const NUC_RN_STATE_NONE: u32 = 0;
pub const NUC_RN_STATE_ACTIVE: u32 = 1 << 0;
pub const NUC_RN_STATE_FOCUS: u32 = 1 << 1;
pub const NUC_RN_STATE_CHECKED: u32 = 1 << 2;
pub const NUC_RN_STATE_DISABLED: u32 = 1 << 3;
pub const NUC_RN_STATE_HOVER: u32 = 1 << 4;
pub const NUC_RN_STATE_INVALID: u32 = 1 << 5;
pub const NUC_RN_STATE_FOCUS_WITHIN: u32 = 1 << 6;

/* ---- Dimension units ---- */
pub const NUC_RN_DIM_UNDEFINED: u8 = 0;
pub const NUC_RN_DIM_AUTO: u8 = 1;
pub const NUC_RN_DIM_PT: u8 = 2;
pub const NUC_RN_DIM_PERCENT: u8 = 3;

/* ---- Transform kinds ---- */
pub const NUC_RN_TRANSFORM_TRANSLATE: u8 = 0;
pub const NUC_RN_TRANSFORM_SCALE: u8 = 1;
pub const NUC_RN_TRANSFORM_ROTATE: u8 = 2;
pub const NUC_RN_TRANSFORM_SKEW: u8 = 3;
pub const NUC_RN_TRANSFORM_PERSPECTIVE: u8 = 4;
pub const NUC_RN_TRANSFORM_MATRIX_COL: u8 = 5;

/* ---- Filter kinds ---- */
pub const NUC_RN_FILTER_BLUR: u8 = 0;
pub const NUC_RN_FILTER_BRIGHTNESS: u8 = 1;
pub const NUC_RN_FILTER_CONTRAST: u8 = 2;
pub const NUC_RN_FILTER_DROP_SHADOW: u8 = 3;
pub const NUC_RN_FILTER_GRAYSCALE: u8 = 4;
pub const NUC_RN_FILTER_HUE_ROTATE: u8 = 5;
pub const NUC_RN_FILTER_INVERT: u8 = 6;
pub const NUC_RN_FILTER_OPACITY: u8 = 7;
pub const NUC_RN_FILTER_SATURATE: u8 = 8;
pub const NUC_RN_FILTER_SEPIA: u8 = 9;

/* ---- Patch flags ---- */
pub const NUC_RN_PATCH_FLAG_HAS_MOTION: u32 = 1 << 0;
pub const NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE: u32 = 1 << 1;
pub const NUC_RN_PATCH_FLAG_HAS_IMPORTANT: u32 = 1 << 2;
pub const NUC_RN_PATCH_FLAG_FORMS_VIEW: u32 = 1 << 3;

/* ---- Full profile (NUC_RN_CAP_FULL) constants ---- */
pub const NUC_RN_SPACE_DEFINITE: u8 = 0;
pub const NUC_RN_SPACE_MIN_CONTENT: u8 = 1;
pub const NUC_RN_SPACE_MAX_CONTENT: u8 = 2;

pub const NUC_RN_LAYOUT_FLAG_NONE: u32 = 0;
pub const NUC_RN_LAYOUT_FLAG_MEASURE_ONLY: u32 = 1 << 0;

pub const NUC_RN_FRAME_FLAG_CSS_VIEW: u32 = 1 << 0;
pub const NUC_RN_FRAME_FLAG_HIDDEN: u32 = 1 << 1;
pub const NUC_RN_FRAME_FLAG_CONTENTS: u32 = 1 << 2;
pub const NUC_RN_FRAME_FLAG_FORMS_VIEW: u32 = 1 << 3;
pub const NUC_RN_FRAME_FLAG_OOF_HOISTED: u32 = 1 << 4;

/* ---- Layout enum values ---- */
pub const NUC_RN_DISPLAY_FLEX: u8 = 0;
pub const NUC_RN_DISPLAY_NONE: u8 = 1;
pub const NUC_RN_DISPLAY_CONTENTS: u8 = 2;

pub const NUC_RN_POSITION_STATIC: u8 = 0;
pub const NUC_RN_POSITION_RELATIVE: u8 = 1;
pub const NUC_RN_POSITION_ABSOLUTE: u8 = 2;

pub const NUC_RN_FLEX_DIR_ROW: u8 = 0;
pub const NUC_RN_FLEX_DIR_COLUMN: u8 = 1;
pub const NUC_RN_FLEX_DIR_ROW_REVERSE: u8 = 2;
pub const NUC_RN_FLEX_DIR_COLUMN_REVERSE: u8 = 3;

pub const NUC_RN_FLEX_WRAP_NOWRAP: u8 = 0;
pub const NUC_RN_FLEX_WRAP_WRAP: u8 = 1;
pub const NUC_RN_FLEX_WRAP_WRAP_REVERSE: u8 = 2;

pub const NUC_RN_JUSTIFY_FLEX_START: u8 = 0;
pub const NUC_RN_JUSTIFY_FLEX_END: u8 = 1;
pub const NUC_RN_JUSTIFY_CENTER: u8 = 2;
pub const NUC_RN_JUSTIFY_SPACE_BETWEEN: u8 = 3;
pub const NUC_RN_JUSTIFY_SPACE_AROUND: u8 = 4;
pub const NUC_RN_JUSTIFY_SPACE_EVENLY: u8 = 5;

pub const NUC_RN_ALIGN_ITEMS_FLEX_START: u8 = 0;
pub const NUC_RN_ALIGN_ITEMS_FLEX_END: u8 = 1;
pub const NUC_RN_ALIGN_ITEMS_CENTER: u8 = 2;
pub const NUC_RN_ALIGN_ITEMS_STRETCH: u8 = 3;
pub const NUC_RN_ALIGN_ITEMS_BASELINE: u8 = 4;

pub const NUC_RN_ALIGN_SELF_AUTO: u8 = 0;
pub const NUC_RN_ALIGN_SELF_FLEX_START: u8 = 1;
pub const NUC_RN_ALIGN_SELF_FLEX_END: u8 = 2;
pub const NUC_RN_ALIGN_SELF_CENTER: u8 = 3;
pub const NUC_RN_ALIGN_SELF_STRETCH: u8 = 4;
pub const NUC_RN_ALIGN_SELF_BASELINE: u8 = 5;

pub const NUC_RN_ALIGN_CONTENT_FLEX_START: u8 = 0;
pub const NUC_RN_ALIGN_CONTENT_FLEX_END: u8 = 1;
pub const NUC_RN_ALIGN_CONTENT_CENTER: u8 = 2;
pub const NUC_RN_ALIGN_CONTENT_STRETCH: u8 = 3;
pub const NUC_RN_ALIGN_CONTENT_SPACE_BETWEEN: u8 = 4;
pub const NUC_RN_ALIGN_CONTENT_SPACE_AROUND: u8 = 5;
pub const NUC_RN_ALIGN_CONTENT_SPACE_EVENLY: u8 = 6;

pub const NUC_RN_OVERFLOW_VISIBLE: u8 = 0;
pub const NUC_RN_OVERFLOW_HIDDEN: u8 = 1;
pub const NUC_RN_OVERFLOW_SCROLL: u8 = 2;

pub const NUC_RN_DIRECTION_INHERIT: u8 = 0;
pub const NUC_RN_DIRECTION_LTR: u8 = 1;
pub const NUC_RN_DIRECTION_RTL: u8 = 2;

pub const NUC_RN_BOX_SIZING_BORDER_BOX: u8 = 0;
pub const NUC_RN_BOX_SIZING_CONTENT_BOX: u8 = 1;

/* ---- Visual enum values ---- */
pub const NUC_RN_BORDER_STYLE_SOLID: u8 = 0;
pub const NUC_RN_BORDER_STYLE_DOTTED: u8 = 1;
pub const NUC_RN_BORDER_STYLE_DASHED: u8 = 2;

pub const NUC_RN_POINTER_EVENTS_AUTO: u8 = 0;
pub const NUC_RN_POINTER_EVENTS_NONE: u8 = 1;
pub const NUC_RN_POINTER_EVENTS_BOX_NONE: u8 = 2;
pub const NUC_RN_POINTER_EVENTS_BOX_ONLY: u8 = 3;

pub const NUC_RN_BACKFACE_VISIBLE: u8 = 0;
pub const NUC_RN_BACKFACE_HIDDEN: u8 = 1;

pub const NUC_RN_OBJECT_FIT_COVER: u8 = 0;
pub const NUC_RN_OBJECT_FIT_CONTAIN: u8 = 1;
pub const NUC_RN_OBJECT_FIT_FILL: u8 = 2;
pub const NUC_RN_OBJECT_FIT_NONE: u8 = 3;

pub const NUC_RN_VISIBILITY_VISIBLE: u8 = 0;
pub const NUC_RN_VISIBILITY_HIDDEN: u8 = 1;

pub const NUC_RN_BLEND_MODE_NORMAL: u8 = 0;
pub const NUC_RN_BLEND_MODE_MULTIPLY: u8 = 1;
pub const NUC_RN_BLEND_MODE_SCREEN: u8 = 2;
pub const NUC_RN_BLEND_MODE_OVERLAY: u8 = 3;
pub const NUC_RN_BLEND_MODE_DARKEN: u8 = 4;
pub const NUC_RN_BLEND_MODE_LIGHTEN: u8 = 5;
pub const NUC_RN_BLEND_MODE_COLOR_DODGE: u8 = 6;
pub const NUC_RN_BLEND_MODE_COLOR_BURN: u8 = 7;
pub const NUC_RN_BLEND_MODE_HARD_LIGHT: u8 = 8;
pub const NUC_RN_BLEND_MODE_SOFT_LIGHT: u8 = 9;
pub const NUC_RN_BLEND_MODE_DIFFERENCE: u8 = 10;
pub const NUC_RN_BLEND_MODE_EXCLUSION: u8 = 11;
pub const NUC_RN_BLEND_MODE_HUE: u8 = 12;
pub const NUC_RN_BLEND_MODE_SATURATION: u8 = 13;
pub const NUC_RN_BLEND_MODE_COLOR: u8 = 14;
pub const NUC_RN_BLEND_MODE_LUMINOSITY: u8 = 15;
pub const NUC_RN_BLEND_MODE_PLUS_LIGHTER: u8 = 16;

/* ---- Text enum values ---- */
pub const NUC_RN_FONT_STYLE_NORMAL: u8 = 0;
pub const NUC_RN_FONT_STYLE_ITALIC: u8 = 1;
pub const NUC_RN_FONT_STYLE_OBLIQUE: u8 = 2;

pub const NUC_RN_TEXT_ALIGN_AUTO: u8 = 0;
pub const NUC_RN_TEXT_ALIGN_LEFT: u8 = 1;
pub const NUC_RN_TEXT_ALIGN_RIGHT: u8 = 2;
pub const NUC_RN_TEXT_ALIGN_CENTER: u8 = 3;
pub const NUC_RN_TEXT_ALIGN_JUSTIFY: u8 = 4;

pub const NUC_RN_TEXT_TRANSFORM_NONE: u8 = 0;
pub const NUC_RN_TEXT_TRANSFORM_UPPERCASE: u8 = 1;
pub const NUC_RN_TEXT_TRANSFORM_LOWERCASE: u8 = 2;
pub const NUC_RN_TEXT_TRANSFORM_CAPITALIZE: u8 = 3;

pub const NUC_RN_TEXT_DECORATION_LINE_NONE: u8 = 0;
pub const NUC_RN_TEXT_DECORATION_LINE_UNDERLINE: u8 = 1 << 0;
pub const NUC_RN_TEXT_DECORATION_LINE_LINE_THROUGH: u8 = 1 << 1;

pub const NUC_RN_TEXT_DECORATION_STYLE_SOLID: u8 = 0;
pub const NUC_RN_TEXT_DECORATION_STYLE_DOUBLE: u8 = 1;
pub const NUC_RN_TEXT_DECORATION_STYLE_DOTTED: u8 = 2;
pub const NUC_RN_TEXT_DECORATION_STYLE_DASHED: u8 = 3;

pub const NUC_RN_USER_SELECT_AUTO: u8 = 0;
pub const NUC_RN_USER_SELECT_TEXT: u8 = 1;
pub const NUC_RN_USER_SELECT_NONE: u8 = 2;
pub const NUC_RN_USER_SELECT_ALL: u8 = 3;

pub const NUC_RN_FONT_VARIANT_SMALL_CAPS: u32 = 1 << 0;
pub const NUC_RN_FONT_VARIANT_OLDSTYLE_NUMS: u32 = 1 << 1;
pub const NUC_RN_FONT_VARIANT_LINING_NUMS: u32 = 1 << 2;
pub const NUC_RN_FONT_VARIANT_TABULAR_NUMS: u32 = 1 << 3;
pub const NUC_RN_FONT_VARIANT_PROPORTIONAL_NUMS: u32 = 1 << 4;

pub const NUC_RN_TEXT_OVERFLOW_CLIP: u8 = 0;
pub const NUC_RN_TEXT_OVERFLOW_ELLIPSIS: u8 = 1;

pub const NUC_RN_TEXT_WRAP_WRAP: u8 = 0;
pub const NUC_RN_TEXT_WRAP_NOWRAP: u8 = 1;

/* ---- Layout mask bits (bits 0..=39) ---- */
pub const NUC_RN_LAYOUT_DISPLAY: u64 = 1 << 0;
pub const NUC_RN_LAYOUT_POSITION: u64 = 1 << 1;
pub const NUC_RN_LAYOUT_FLEX_DIRECTION: u64 = 1 << 2;
pub const NUC_RN_LAYOUT_FLEX_WRAP: u64 = 1 << 3;
pub const NUC_RN_LAYOUT_JUSTIFY_CONTENT: u64 = 1 << 4;
pub const NUC_RN_LAYOUT_ALIGN_ITEMS: u64 = 1 << 5;
pub const NUC_RN_LAYOUT_ALIGN_SELF: u64 = 1 << 6;
pub const NUC_RN_LAYOUT_ALIGN_CONTENT: u64 = 1 << 7;
pub const NUC_RN_LAYOUT_FLEX_GROW: u64 = 1 << 8;
pub const NUC_RN_LAYOUT_FLEX_SHRINK: u64 = 1 << 9;
pub const NUC_RN_LAYOUT_FLEX_BASIS: u64 = 1 << 10;
pub const NUC_RN_LAYOUT_ROW_GAP: u64 = 1 << 11;
pub const NUC_RN_LAYOUT_COLUMN_GAP: u64 = 1 << 12;
pub const NUC_RN_LAYOUT_WIDTH: u64 = 1 << 13;
pub const NUC_RN_LAYOUT_HEIGHT: u64 = 1 << 14;
pub const NUC_RN_LAYOUT_MIN_WIDTH: u64 = 1 << 15;
pub const NUC_RN_LAYOUT_MIN_HEIGHT: u64 = 1 << 16;
pub const NUC_RN_LAYOUT_MAX_WIDTH: u64 = 1 << 17;
pub const NUC_RN_LAYOUT_MAX_HEIGHT: u64 = 1 << 18;
pub const NUC_RN_LAYOUT_ASPECT_RATIO: u64 = 1 << 19;
pub const NUC_RN_LAYOUT_PADDING_TOP: u64 = 1 << 20;
pub const NUC_RN_LAYOUT_PADDING_RIGHT: u64 = 1 << 21;
pub const NUC_RN_LAYOUT_PADDING_BOTTOM: u64 = 1 << 22;
pub const NUC_RN_LAYOUT_PADDING_LEFT: u64 = 1 << 23;
pub const NUC_RN_LAYOUT_MARGIN_TOP: u64 = 1 << 24;
pub const NUC_RN_LAYOUT_MARGIN_RIGHT: u64 = 1 << 25;
pub const NUC_RN_LAYOUT_MARGIN_BOTTOM: u64 = 1 << 26;
pub const NUC_RN_LAYOUT_MARGIN_LEFT: u64 = 1 << 27;
pub const NUC_RN_LAYOUT_TOP: u64 = 1 << 28;
pub const NUC_RN_LAYOUT_RIGHT: u64 = 1 << 29;
pub const NUC_RN_LAYOUT_BOTTOM: u64 = 1 << 30;
pub const NUC_RN_LAYOUT_LEFT: u64 = 1 << 31;
pub const NUC_RN_LAYOUT_OVERFLOW: u64 = 1 << 32;
pub const NUC_RN_LAYOUT_DIRECTION: u64 = 1 << 33;
pub const NUC_RN_LAYOUT_Z_INDEX: u64 = 1 << 34;
pub const NUC_RN_LAYOUT_BOX_SIZING: u64 = 1 << 35;
pub const NUC_RN_LAYOUT_BORDER_TOP_WIDTH: u64 = 1 << 36;
pub const NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH: u64 = 1 << 37;
pub const NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH: u64 = 1 << 38;
pub const NUC_RN_LAYOUT_BORDER_LEFT_WIDTH: u64 = 1 << 39;

/* ---- Visual mask bits (bits 0..=24) ---- */
pub const NUC_RN_VISUAL_BACKGROUND_COLOR: u64 = 1 << 0;
pub const NUC_RN_VISUAL_BORDER_TOP_COLOR: u64 = 1 << 1;
pub const NUC_RN_VISUAL_BORDER_RIGHT_COLOR: u64 = 1 << 2;
pub const NUC_RN_VISUAL_BORDER_BOTTOM_COLOR: u64 = 1 << 3;
pub const NUC_RN_VISUAL_BORDER_LEFT_COLOR: u64 = 1 << 4;
pub const NUC_RN_VISUAL_BORDER_STYLE: u64 = 1 << 5;
pub const NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS: u64 = 1 << 6;
pub const NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS: u64 = 1 << 7;
pub const NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS: u64 = 1 << 8;
pub const NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS: u64 = 1 << 9;
pub const NUC_RN_VISUAL_OPACITY: u64 = 1 << 10;
pub const NUC_RN_VISUAL_TRANSFORM: u64 = 1 << 11;
pub const NUC_RN_VISUAL_TRANSFORM_ORIGIN: u64 = 1 << 12;
pub const NUC_RN_VISUAL_BOX_SHADOW: u64 = 1 << 13;
pub const NUC_RN_VISUAL_FILTER: u64 = 1 << 14;
pub const NUC_RN_VISUAL_POINTER_EVENTS: u64 = 1 << 15;
pub const NUC_RN_VISUAL_BACKFACE_VISIBILITY: u64 = 1 << 16;
pub const NUC_RN_VISUAL_OUTLINE_COLOR: u64 = 1 << 17;
pub const NUC_RN_VISUAL_OUTLINE_WIDTH: u64 = 1 << 18;
pub const NUC_RN_VISUAL_OUTLINE_STYLE: u64 = 1 << 19;
pub const NUC_RN_VISUAL_OUTLINE_OFFSET: u64 = 1 << 20;
pub const NUC_RN_VISUAL_TINT_COLOR: u64 = 1 << 21;
pub const NUC_RN_VISUAL_OBJECT_FIT: u64 = 1 << 22;
pub const NUC_RN_VISUAL_VISIBILITY: u64 = 1 << 23;
pub const NUC_RN_VISUAL_MIX_BLEND_MODE: u64 = 1 << 24;

/* ---- Text mask bits (bits 0..=18) ---- */
pub const NUC_RN_TEXT_COLOR: u64 = 1 << 0;
pub const NUC_RN_TEXT_FONT_FAMILY: u64 = 1 << 1;
pub const NUC_RN_TEXT_FONT_SIZE: u64 = 1 << 2;
pub const NUC_RN_TEXT_FONT_WEIGHT: u64 = 1 << 3;
pub const NUC_RN_TEXT_FONT_STYLE: u64 = 1 << 4;
pub const NUC_RN_TEXT_LINE_HEIGHT: u64 = 1 << 5;
pub const NUC_RN_TEXT_LETTER_SPACING: u64 = 1 << 6;
pub const NUC_RN_TEXT_TEXT_ALIGN: u64 = 1 << 7;
pub const NUC_RN_TEXT_TEXT_TRANSFORM: u64 = 1 << 8;
pub const NUC_RN_TEXT_TEXT_DECORATION_LINE: u64 = 1 << 9;
pub const NUC_RN_TEXT_TEXT_DECORATION_COLOR: u64 = 1 << 10;
pub const NUC_RN_TEXT_TEXT_DECORATION_STYLE: u64 = 1 << 11;
pub const NUC_RN_TEXT_TEXT_SHADOW: u64 = 1 << 12;
pub const NUC_RN_TEXT_USER_SELECT: u64 = 1 << 13;
pub const NUC_RN_TEXT_LINE_CLAMP: u64 = 1 << 14;
pub const NUC_RN_TEXT_FONT_VARIANT: u64 = 1 << 15;
pub const NUC_RN_TEXT_PLACEHOLDER_COLOR: u64 = 1 << 16;
pub const NUC_RN_TEXT_TEXT_OVERFLOW: u64 = 1 << 17;
pub const NUC_RN_TEXT_TEXT_WRAP_MODE: u64 = 1 << 18;

/* ---- Var kinds ---- */
pub const NUC_RN_VAR_NONE: u8 = 0;
pub const NUC_RN_VAR_TEXT: u8 = 1;
pub const NUC_RN_VAR_NUMBER: u8 = 2;
pub const NUC_RN_VAR_COLOR: u8 = 3;

/* ---- Motion wake modes ---- */
pub const NUC_RN_WAKE_OFF: u8 = 0;
pub const NUC_RN_WAKE_EVERY_FRAME: u8 = 1;
pub const NUC_RN_WAKE_ONCE: u8 = 2;

/* ---- Motion event kinds ---- */
pub const NUC_RN_MOTION_EVENT_NONE: u8 = 0;
pub const NUC_RN_MOTION_EVENT_TRANSITION_RUN: u8 = 1 << 0;
pub const NUC_RN_MOTION_EVENT_TRANSITION_START: u8 = 1 << 1;
pub const NUC_RN_MOTION_EVENT_TRANSITION_END: u8 = 1 << 2;
pub const NUC_RN_MOTION_EVENT_TRANSITION_CANCEL: u8 = 1 << 3;
pub const NUC_RN_MOTION_EVENT_ANIMATION_START: u8 = 1 << 4;
pub const NUC_RN_MOTION_EVENT_ANIMATION_ITERATION: u8 = 1 << 5;
pub const NUC_RN_MOTION_EVENT_ANIMATION_END: u8 = 1 << 6;
pub const NUC_RN_MOTION_EVENT_ANIMATION_CANCEL: u8 = 1 << 7;
pub const NUC_RN_MOTION_EVENTS_TRANSITIONS: u8 = 0x0F;
pub const NUC_RN_MOTION_EVENTS_ANIMATIONS: u8 = 0xF0;

/* ---- Motion frame flags ---- */
pub const NUC_RN_MOTION_FRAME_VISUAL_ONLY: u32 = 1 << 0;
pub const NUC_RN_MOTION_FRAME_LAYOUT: u32 = 1 << 1;
pub const NUC_RN_MOTION_FRAME_FINAL_SYNC: u32 = 1 << 2;
pub const NUC_RN_MOTION_FRAME_CSS_VIEW_PAINT: u32 = 1 << 3;
pub const NUC_RN_MOTION_FRAME_CSS_VIEW_LAYOUT: u32 = 1 << 4;

/* ---- Reset motion flags ---- */
pub const NUC_RN_RESET_MOTION_SUBTREE: u32 = 1 << 0;
pub const NUC_RN_RESET_MOTION_EMIT_CANCEL: u32 = 1 << 1;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NucRnAttr {
    pub key: *const c_char,
    pub key_len: usize,
    pub val: *const c_char,
    pub val_len: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NucRnDim {
    pub value: f32,
    pub unit: u8,
    pub _pad: [u8; 3],
}

impl NucRnDim {
    pub const UNDEFINED: Self = Self {
        value: 0.0,
        unit: NUC_RN_DIM_UNDEFINED,
        _pad: [0; 3],
    };

    pub const AUTO: Self = Self {
        value: 0.0,
        unit: NUC_RN_DIM_AUTO,
        _pad: [0; 3],
    };

    pub const fn pt(value: f32) -> Self {
        Self {
            value,
            unit: NUC_RN_DIM_PT,
            _pad: [0; 3],
        }
    }

    pub const fn percent(value: f32) -> Self {
        Self {
            value,
            unit: NUC_RN_DIM_PERCENT,
            _pad: [0; 3],
        }
    }

    #[inline]
    pub fn bit_eq(&self, other: &Self) -> bool {
        self.unit == other.unit && self.value.to_bits() == other.value.to_bits()
    }
}

impl PartialEq for NucRnDim {
    fn eq(&self, other: &Self) -> bool {
        self.bit_eq(other)
    }
}

impl Eq for NucRnDim {}

impl Hash for NucRnDim {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.unit.hash(state);
        self.value.to_bits().hash(state);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NucRnTransformOrigin {
    pub x: NucRnDim,
    pub y: NucRnDim,
    pub z: f32,
    pub _pad: u32,
}

impl PartialEq for NucRnTransformOrigin {
    fn eq(&self, other: &Self) -> bool {
        self.x == other.x && self.y == other.y && self.z.to_bits() == other.z.to_bits()
    }
}

impl Eq for NucRnTransformOrigin {}

impl Hash for NucRnTransformOrigin {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.x.hash(state);
        self.y.hash(state);
        self.z.to_bits().hash(state);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NucRnTransformOp {
    pub kind: u8,
    pub x_unit: u8,
    pub y_unit: u8,
    pub _pad: u8,
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
}

impl PartialEq for NucRnTransformOp {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.x_unit == other.x_unit
            && self.y_unit == other.y_unit
            && self.a.to_bits() == other.a.to_bits()
            && self.b.to_bits() == other.b.to_bits()
            && self.c.to_bits() == other.c.to_bits()
            && self.d.to_bits() == other.d.to_bits()
    }
}

impl Eq for NucRnTransformOp {}

impl Hash for NucRnTransformOp {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.kind.hash(state);
        self.x_unit.hash(state);
        self.y_unit.hash(state);
        self.a.to_bits().hash(state);
        self.b.to_bits().hash(state);
        self.c.to_bits().hash(state);
        self.d.to_bits().hash(state);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NucRnBoxShadow {
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur_radius: f32,
    pub spread_distance: f32,
    pub color: u32,
    pub inset: u8,
    pub _pad: [u8; 3],
}

impl PartialEq for NucRnBoxShadow {
    fn eq(&self, other: &Self) -> bool {
        self.offset_x.to_bits() == other.offset_x.to_bits()
            && self.offset_y.to_bits() == other.offset_y.to_bits()
            && self.blur_radius.to_bits() == other.blur_radius.to_bits()
            && self.spread_distance.to_bits() == other.spread_distance.to_bits()
            && self.color == other.color
            && self.inset == other.inset
    }
}

impl Eq for NucRnBoxShadow {}

impl Hash for NucRnBoxShadow {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.offset_x.to_bits().hash(state);
        self.offset_y.to_bits().hash(state);
        self.blur_radius.to_bits().hash(state);
        self.spread_distance.to_bits().hash(state);
        self.color.hash(state);
        self.inset.hash(state);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NucRnFilterOp {
    pub kind: u8,
    pub _pad: [u8; 3],
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub color: u32,
}

impl PartialEq for NucRnFilterOp {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.a.to_bits() == other.a.to_bits()
            && self.b.to_bits() == other.b.to_bits()
            && self.c.to_bits() == other.c.to_bits()
            && self.color == other.color
    }
}

impl Eq for NucRnFilterOp {}

impl Hash for NucRnFilterOp {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.kind.hash(state);
        self.a.to_bits().hash(state);
        self.b.to_bits().hash(state);
        self.c.to_bits().hash(state);
        self.color.hash(state);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NucRnTextShadow {
    pub offset_x: f32,
    pub offset_y: f32,
    pub radius: f32,
    pub color: u32,
}

impl PartialEq for NucRnTextShadow {
    fn eq(&self, other: &Self) -> bool {
        self.offset_x.to_bits() == other.offset_x.to_bits()
            && self.offset_y.to_bits() == other.offset_y.to_bits()
            && self.radius.to_bits() == other.radius.to_bits()
            && self.color == other.color
    }
}

impl Eq for NucRnTextShadow {}

impl Hash for NucRnTextShadow {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.offset_x.to_bits().hash(state);
        self.offset_y.to_bits().hash(state);
        self.radius.to_bits().hash(state);
        self.color.hash(state);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NucRnStylePatch {
    pub surface_id: i32,
    pub tag: i32,

    pub present_layout_mask: u64,
    pub changed_layout_mask: u64,
    pub reset_layout_mask: u64,

    pub present_visual_mask: u64,
    pub changed_visual_mask: u64,
    pub reset_visual_mask: u64,

    pub present_text_mask: u64,
    pub changed_text_mask: u64,
    pub reset_text_mask: u64,

    pub watched_states: u32,
    pub flags: u32,
    pub style_hash: u64,
    pub _reserved: [u32; 2],

    /* --- Layout --- */
    pub width: NucRnDim,
    pub height: NucRnDim,
    pub min_width: NucRnDim,
    pub min_height: NucRnDim,
    pub max_width: NucRnDim,
    pub max_height: NucRnDim,
    pub flex_basis: NucRnDim,
    pub row_gap: NucRnDim,
    pub column_gap: NucRnDim,
    pub padding_top: NucRnDim,
    pub padding_right: NucRnDim,
    pub padding_bottom: NucRnDim,
    pub padding_left: NucRnDim,
    pub margin_top: NucRnDim,
    pub margin_right: NucRnDim,
    pub margin_bottom: NucRnDim,
    pub margin_left: NucRnDim,
    pub top: NucRnDim,
    pub right: NucRnDim,
    pub bottom: NucRnDim,
    pub left: NucRnDim,

    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub aspect_ratio: f32,
    pub border_top_width: f32,
    pub border_right_width: f32,
    pub border_bottom_width: f32,
    pub border_left_width: f32,
    pub z_index: i32,

    pub display: u8,
    pub position: u8,
    pub flex_direction: u8,
    pub flex_wrap: u8,
    pub justify_content: u8,
    pub align_items: u8,
    pub align_self: u8,
    pub align_content: u8,
    pub overflow: u8,
    pub direction: u8,
    pub box_sizing: u8,
    pub _layout_pad: [u8; 5],

    /* --- Visual --- */
    pub transforms: *const NucRnTransformOp,
    pub transform_len: u32,
    pub _pad_transforms: u32,

    pub box_shadows: *const NucRnBoxShadow,
    pub box_shadow_len: u32,
    pub _pad_box_shadows: u32,

    pub filters: *const NucRnFilterOp,
    pub filter_len: u32,
    pub _pad_filters: u32,

    pub border_top_left_radius: NucRnDim,
    pub border_top_right_radius: NucRnDim,
    pub border_bottom_right_radius: NucRnDim,
    pub border_bottom_left_radius: NucRnDim,
    pub transform_origin: NucRnTransformOrigin,

    pub background_color: u32,
    pub border_top_color: u32,
    pub border_right_color: u32,
    pub border_bottom_color: u32,
    pub border_left_color: u32,
    pub outline_color: u32,
    pub tint_color: u32,

    pub opacity: f32,
    pub outline_width: f32,
    pub outline_offset: f32,

    pub border_style: u8,
    pub outline_style: u8,
    pub pointer_events: u8,
    pub backface_visibility: u8,
    pub object_fit: u8,
    pub visibility: u8,
    pub mix_blend_mode: u8,
    pub _visual_pad: u8,

    /* --- Text / Inherited --- */
    pub font_family: *const c_char,
    pub font_family_len: u32,
    pub font_family_is_generic: u32,

    pub text_shadow: NucRnTextShadow,

    pub color: u32,
    pub text_decoration_color: u32,
    pub placeholder_color: u32,
    pub font_variant: u32,

    pub font_size: f32,
    pub line_height: f32,
    pub letter_spacing: f32,
    pub line_clamp: i32,

    pub font_weight: u16,
    pub font_style: u8,
    pub text_align: u8,
    pub text_transform: u8,
    pub text_decoration_line: u8,
    pub text_decoration_style: u8,
    pub user_select: u8,
    pub text_overflow: u8,
    pub text_wrap_mode: u8,
    pub _text_pad: [u8; 6],
}

impl Default for NucRnStylePatch {
    fn default() -> Self {
        Self {
            surface_id: 0,
            tag: 0,
            present_layout_mask: 0,
            changed_layout_mask: 0,
            reset_layout_mask: 0,
            present_visual_mask: 0,
            changed_visual_mask: 0,
            reset_visual_mask: 0,
            present_text_mask: 0,
            changed_text_mask: 0,
            reset_text_mask: 0,
            watched_states: 0,
            flags: 0,
            style_hash: 0,
            _reserved: [0; 2],
            width: NucRnDim::UNDEFINED,
            height: NucRnDim::UNDEFINED,
            min_width: NucRnDim::UNDEFINED,
            min_height: NucRnDim::UNDEFINED,
            max_width: NucRnDim::UNDEFINED,
            max_height: NucRnDim::UNDEFINED,
            flex_basis: NucRnDim::UNDEFINED,
            row_gap: NucRnDim::UNDEFINED,
            column_gap: NucRnDim::UNDEFINED,
            padding_top: NucRnDim::UNDEFINED,
            padding_right: NucRnDim::UNDEFINED,
            padding_bottom: NucRnDim::UNDEFINED,
            padding_left: NucRnDim::UNDEFINED,
            margin_top: NucRnDim::UNDEFINED,
            margin_right: NucRnDim::UNDEFINED,
            margin_bottom: NucRnDim::UNDEFINED,
            margin_left: NucRnDim::UNDEFINED,
            top: NucRnDim::UNDEFINED,
            right: NucRnDim::UNDEFINED,
            bottom: NucRnDim::UNDEFINED,
            left: NucRnDim::UNDEFINED,
            flex_grow: 0.0,
            flex_shrink: 0.0,
            aspect_ratio: 0.0,
            border_top_width: 0.0,
            border_right_width: 0.0,
            border_bottom_width: 0.0,
            border_left_width: 0.0,
            z_index: 0,
            display: NUC_RN_DISPLAY_FLEX,
            position: NUC_RN_POSITION_RELATIVE,
            flex_direction: NUC_RN_FLEX_DIR_COLUMN,
            flex_wrap: NUC_RN_FLEX_WRAP_NOWRAP,
            justify_content: NUC_RN_JUSTIFY_FLEX_START,
            align_items: NUC_RN_ALIGN_ITEMS_STRETCH,
            align_self: NUC_RN_ALIGN_SELF_AUTO,
            align_content: NUC_RN_ALIGN_CONTENT_FLEX_START,
            overflow: NUC_RN_OVERFLOW_VISIBLE,
            direction: NUC_RN_DIRECTION_INHERIT,
            box_sizing: NUC_RN_BOX_SIZING_BORDER_BOX,
            _layout_pad: [0; 5],
            transforms: ptr::null(),
            transform_len: 0,
            _pad_transforms: 0,
            box_shadows: ptr::null(),
            box_shadow_len: 0,
            _pad_box_shadows: 0,
            filters: ptr::null(),
            filter_len: 0,
            _pad_filters: 0,
            border_top_left_radius: NucRnDim::UNDEFINED,
            border_top_right_radius: NucRnDim::UNDEFINED,
            border_bottom_right_radius: NucRnDim::UNDEFINED,
            border_bottom_left_radius: NucRnDim::UNDEFINED,
            transform_origin: NucRnTransformOrigin::default(),
            background_color: 0,
            border_top_color: 0,
            border_right_color: 0,
            border_bottom_color: 0,
            border_left_color: 0,
            outline_color: 0,
            tint_color: 0,
            opacity: 1.0,
            outline_width: 0.0,
            outline_offset: 0.0,
            border_style: NUC_RN_BORDER_STYLE_SOLID,
            outline_style: NUC_RN_BORDER_STYLE_SOLID,
            pointer_events: NUC_RN_POINTER_EVENTS_AUTO,
            backface_visibility: NUC_RN_BACKFACE_VISIBLE,
            object_fit: NUC_RN_OBJECT_FIT_COVER,
            visibility: NUC_RN_VISIBILITY_VISIBLE,
            mix_blend_mode: 0,
            _visual_pad: 0,
            font_family: ptr::null(),
            font_family_len: 0,
            font_family_is_generic: 0,
            text_shadow: NucRnTextShadow::default(),
            color: 0,
            text_decoration_color: 0,
            placeholder_color: 0,
            font_variant: 0,
            font_size: 0.0,
            line_height: 0.0,
            letter_spacing: 0.0,
            line_clamp: 0,
            font_weight: 400,
            font_style: NUC_RN_FONT_STYLE_NORMAL,
            text_align: NUC_RN_TEXT_ALIGN_AUTO,
            text_transform: NUC_RN_TEXT_TRANSFORM_NONE,
            text_decoration_line: NUC_RN_TEXT_DECORATION_LINE_NONE,
            text_decoration_style: NUC_RN_TEXT_DECORATION_STYLE_SOLID,
            user_select: NUC_RN_USER_SELECT_AUTO,
            text_overflow: NUC_RN_TEXT_OVERFLOW_CLIP,
            text_wrap_mode: NUC_RN_TEXT_WRAP_WRAP,
            _text_pad: [0; 6],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NucRnEnvironment {
    pub struct_size: u32,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub font_scale: f32,
    pub safe_area_top: f32,
    pub safe_area_right: f32,
    pub safe_area_bottom: f32,
    pub safe_area_left: f32,
    pub keyboard_bottom: f32,
    pub dark: u8,
    pub reduced_motion: u8,
    pub high_contrast: u8,
    pub _pad: u8,
}

impl Default for NucRnEnvironment {
    fn default() -> Self {
        Self {
            struct_size: std::mem::size_of::<Self>() as u32,
            width: 390.0,
            height: 844.0,
            scale: 1.0,
            font_scale: 1.0,
            safe_area_top: 0.0,
            safe_area_right: 0.0,
            safe_area_bottom: 0.0,
            safe_area_left: 0.0,
            keyboard_bottom: 0.0,
            dark: 0,
            reduced_motion: 0,
            high_contrast: 0,
            _pad: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NucRnVarValue {
    pub kind: u8,
    pub _pad: [u8; 3],
    pub number: f32,
    pub color: u32,
    pub text_len: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NucRnImportantMasks {
    pub struct_size: u32,
    pub _pad: u32,
    pub layout_mask: u64,
    pub visual_mask: u64,
    pub text_mask: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NucRnMetrics {
    pub struct_size: u32,
    pub surface_count: u32,
    pub node_count: u32,
    pub styled_node_count: u32,
    pub class_set_count: u32,
    pub attr_node_count: u32,
    pub inline_var_node_count: u32,
    pub rule_count: u32,
    pub total_commits: u64,
    pub last_commit_visited: u64,
    pub last_commit_emitted: u64,
    pub last_commit_layout_changed: u64,
}

pub type NucRnPatchCallback = Option<extern "C" fn(patch: *const NucRnStylePatch, ctx: *mut c_void)>;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NucRnMotionEvent {
    pub surface_id: i32,
    pub tag: i32,
    pub kind: u8,
    pub _pad: [u8; 3],
    pub name_len: u32,
    pub name: *const c_char,
    pub elapsed_time: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NucRnMotionSchedule {
    pub struct_size: u32,
    pub mode: u8,
    pub _pad: [u8; 3],
    pub delay_ms: f64,
    pub active_nodes: u32,
    pub _pad2: u32,
}

impl Default for NucRnMotionSchedule {
    fn default() -> Self {
        Self {
            struct_size: std::mem::size_of::<Self>() as u32,
            mode: NUC_RN_WAKE_OFF,
            _pad: [0; 3],
            delay_ms: 0.0,
            active_nodes: 0,
            _pad2: 0,
        }
    }
}

pub type NucRnMotionFrameCallback =
    Option<extern "C" fn(patch: *const NucRnStylePatch, frame_flags: u32, ctx: *mut c_void)>;
pub type NucRnMotionEventCallback =
    Option<extern "C" fn(event: *const NucRnMotionEvent, ctx: *mut c_void)>;

/* ---- Additive Full Profile ABI Types (NUC_RN_CAP_FULL) ---- */

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NucRnSize {
    pub width: f32,
    pub height: f32,
}

pub type NucRnMeasureFn = Option<
    extern "C" fn(
        tag: i32,
        known_w: f32,
        known_h: f32,
        avail_w: f32,
        avail_h: f32,
        avail_w_mode: u8,
        avail_h_mode: u8,
        ctx: *mut c_void,
    ) -> NucRnSize,
>;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NucRnLayoutFrame {
    pub tag: i32,
    pub parent_tag: i32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub border_top: f32,
    pub border_right: f32,
    pub border_bottom: f32,
    pub border_left: f32,
    pub padding_top: f32,
    pub padding_right: f32,
    pub padding_bottom: f32,
    pub padding_left: f32,
    pub content_width: f32,
    pub content_height: f32,
    pub flags: u32,
    pub z_index: i32,
    pub paint_rev: u64,
    pub motion_rev: u64,
}

pub type NucRnFrameCallback = Option<extern "C" fn(frame: *const NucRnLayoutFrame, ctx: *mut c_void)>;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NucRnIslandResult {
    pub struct_size: u32,
    pub frame_count: u32,
    pub root_width: f32,
    pub root_height: f32,
    pub container_passes: u32,
    pub restyled_foreign_count: u32,
    pub needs_commit: u8,
    pub _pad: [u8; 3],
}

impl Default for NucRnIslandResult {
    fn default() -> Self {
        Self {
            struct_size: std::mem::size_of::<Self>() as u32,
            frame_count: 0,
            root_width: 0.0,
            root_height: 0.0,
            container_passes: 0,
            restyled_foreign_count: 0,
            needs_commit: 0,
            _pad: [0; 3],
        }
    }
}

pub const NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT: u32 = 1 << 0;
pub const NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH: u32 = 1 << 1;
pub const NUC_RN_CSS_VIEW_FLAG_HAS_Z_INDEX: u32 = 1 << 2;
pub const NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK: u32 = 1 << 3;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NucRnCssViewMeta {
    pub struct_size: u32,
    pub is_css_view: u8,
    pub is_taffy_island_root: u8,
    pub needs_view: u8,
    pub layout_dirty: u8,
    pub paint_rev: u64,
    pub motion_rev: u64,
    pub z_index: i32,
    pub flags: u32,
}

impl Default for NucRnCssViewMeta {
    fn default() -> Self {
        Self {
            struct_size: std::mem::size_of::<Self>() as u32,
            is_css_view: 0,
            is_taffy_island_root: 0,
            needs_view: 0,
            layout_dirty: 0,
            paint_rev: 0,
            motion_rev: 0,
            z_index: 0,
            flags: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NucRnInlineLayout {
    pub struct_size: u32,
    pub _pad0: u32,
    pub layout_mask: u64,
    pub visual_mask: u64,

    pub width: NucRnDim,
    pub height: NucRnDim,
    pub min_width: NucRnDim,
    pub min_height: NucRnDim,
    pub max_width: NucRnDim,
    pub max_height: NucRnDim,
    pub flex_basis: NucRnDim,
    pub row_gap: NucRnDim,
    pub column_gap: NucRnDim,
    pub padding_top: NucRnDim,
    pub padding_right: NucRnDim,
    pub padding_bottom: NucRnDim,
    pub padding_left: NucRnDim,
    pub margin_top: NucRnDim,
    pub margin_right: NucRnDim,
    pub margin_bottom: NucRnDim,
    pub margin_left: NucRnDim,
    pub top: NucRnDim,
    pub right: NucRnDim,
    pub bottom: NucRnDim,
    pub left: NucRnDim,

    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub aspect_ratio: f32,
    pub border_top_width: f32,
    pub border_right_width: f32,
    pub border_bottom_width: f32,
    pub border_left_width: f32,
    pub z_index: i32,

    pub display: u8,
    pub position: u8,
    pub flex_direction: u8,
    pub flex_wrap: u8,
    pub justify_content: u8,
    pub align_items: u8,
    pub align_self: u8,
    pub align_content: u8,
    pub overflow: u8,
    pub direction: u8,
    pub box_sizing: u8,
    pub _pad1: [u8; 5],
}

impl Default for NucRnInlineLayout {
    fn default() -> Self {
        Self {
            struct_size: std::mem::size_of::<Self>() as u32,
            _pad0: 0,
            layout_mask: 0,
            visual_mask: 0,
            width: NucRnDim::default(),
            height: NucRnDim::default(),
            min_width: NucRnDim::default(),
            min_height: NucRnDim::default(),
            max_width: NucRnDim::default(),
            max_height: NucRnDim::default(),
            flex_basis: NucRnDim::default(),
            row_gap: NucRnDim::default(),
            column_gap: NucRnDim::default(),
            padding_top: NucRnDim::default(),
            padding_right: NucRnDim::default(),
            padding_bottom: NucRnDim::default(),
            padding_left: NucRnDim::default(),
            margin_top: NucRnDim::default(),
            margin_right: NucRnDim::default(),
            margin_bottom: NucRnDim::default(),
            margin_left: NucRnDim::default(),
            top: NucRnDim::default(),
            right: NucRnDim::default(),
            bottom: NucRnDim::default(),
            left: NucRnDim::default(),
            flex_grow: 0.0,
            flex_shrink: 0.0,
            aspect_ratio: f32::NAN,
            border_top_width: 0.0,
            border_right_width: 0.0,
            border_bottom_width: 0.0,
            border_left_width: 0.0,
            z_index: 0,
            display: NUC_RN_DISPLAY_FLEX,
            position: NUC_RN_POSITION_RELATIVE,
            flex_direction: NUC_RN_FLEX_DIR_COLUMN,
            flex_wrap: NUC_RN_FLEX_WRAP_NOWRAP,
            justify_content: NUC_RN_JUSTIFY_FLEX_START,
            align_items: NUC_RN_ALIGN_ITEMS_STRETCH,
            align_self: NUC_RN_ALIGN_SELF_AUTO,
            align_content: NUC_RN_ALIGN_CONTENT_FLEX_START,
            overflow: NUC_RN_OVERFLOW_VISIBLE,
            direction: NUC_RN_DIRECTION_INHERIT,
            box_sizing: NUC_RN_BOX_SIZING_BORDER_BOX,
            _pad1: [0; 5],
        }
    }
}

impl NucRnInlineLayout {
    #[inline]
    pub fn is_empty(&self) -> bool {
        (self.layout_mask | self.visual_mask) == 0
    }

    /// Bitwise equality over masked layout fields only (ignores `visual_mask`).
    pub fn eq_layout_masked(&self, other: &Self) -> bool {
        if self.layout_mask != other.layout_mask {
            return false;
        }
        let m = self.layout_mask;
        if m == 0 {
            return true;
        }
        let dim_eq = |bit: u64, a: NucRnDim, b: NucRnDim| -> bool {
            (m & bit) == 0 || (a.unit == b.unit && a.value.to_bits() == b.value.to_bits())
        };
        let f32_eq = |bit: u64, a: f32, b: f32| -> bool {
            (m & bit) == 0 || a.to_bits() == b.to_bits()
        };
        let u8_eq = |bit: u64, a: u8, b: u8| -> bool { (m & bit) == 0 || a == b };
        dim_eq(NUC_RN_LAYOUT_WIDTH, self.width, other.width)
            && dim_eq(NUC_RN_LAYOUT_HEIGHT, self.height, other.height)
            && dim_eq(NUC_RN_LAYOUT_MIN_WIDTH, self.min_width, other.min_width)
            && dim_eq(NUC_RN_LAYOUT_MIN_HEIGHT, self.min_height, other.min_height)
            && dim_eq(NUC_RN_LAYOUT_MAX_WIDTH, self.max_width, other.max_width)
            && dim_eq(NUC_RN_LAYOUT_MAX_HEIGHT, self.max_height, other.max_height)
            && dim_eq(NUC_RN_LAYOUT_FLEX_BASIS, self.flex_basis, other.flex_basis)
            && dim_eq(NUC_RN_LAYOUT_ROW_GAP, self.row_gap, other.row_gap)
            && dim_eq(NUC_RN_LAYOUT_COLUMN_GAP, self.column_gap, other.column_gap)
            && dim_eq(NUC_RN_LAYOUT_PADDING_TOP, self.padding_top, other.padding_top)
            && dim_eq(NUC_RN_LAYOUT_PADDING_RIGHT, self.padding_right, other.padding_right)
            && dim_eq(NUC_RN_LAYOUT_PADDING_BOTTOM, self.padding_bottom, other.padding_bottom)
            && dim_eq(NUC_RN_LAYOUT_PADDING_LEFT, self.padding_left, other.padding_left)
            && dim_eq(NUC_RN_LAYOUT_MARGIN_TOP, self.margin_top, other.margin_top)
            && dim_eq(NUC_RN_LAYOUT_MARGIN_RIGHT, self.margin_right, other.margin_right)
            && dim_eq(NUC_RN_LAYOUT_MARGIN_BOTTOM, self.margin_bottom, other.margin_bottom)
            && dim_eq(NUC_RN_LAYOUT_MARGIN_LEFT, self.margin_left, other.margin_left)
            && dim_eq(NUC_RN_LAYOUT_TOP, self.top, other.top)
            && dim_eq(NUC_RN_LAYOUT_RIGHT, self.right, other.right)
            && dim_eq(NUC_RN_LAYOUT_BOTTOM, self.bottom, other.bottom)
            && dim_eq(NUC_RN_LAYOUT_LEFT, self.left, other.left)
            && f32_eq(NUC_RN_LAYOUT_FLEX_GROW, self.flex_grow, other.flex_grow)
            && f32_eq(NUC_RN_LAYOUT_FLEX_SHRINK, self.flex_shrink, other.flex_shrink)
            && f32_eq(NUC_RN_LAYOUT_ASPECT_RATIO, self.aspect_ratio, other.aspect_ratio)
            && f32_eq(
                NUC_RN_LAYOUT_BORDER_TOP_WIDTH,
                self.border_top_width,
                other.border_top_width,
            )
            && f32_eq(
                NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH,
                self.border_right_width,
                other.border_right_width,
            )
            && f32_eq(
                NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH,
                self.border_bottom_width,
                other.border_bottom_width,
            )
            && f32_eq(
                NUC_RN_LAYOUT_BORDER_LEFT_WIDTH,
                self.border_left_width,
                other.border_left_width,
            )
            && ((m & NUC_RN_LAYOUT_Z_INDEX) == 0 || self.z_index == other.z_index)
            && u8_eq(NUC_RN_LAYOUT_DISPLAY, self.display, other.display)
            && u8_eq(NUC_RN_LAYOUT_POSITION, self.position, other.position)
            && u8_eq(
                NUC_RN_LAYOUT_FLEX_DIRECTION,
                self.flex_direction,
                other.flex_direction,
            )
            && u8_eq(NUC_RN_LAYOUT_FLEX_WRAP, self.flex_wrap, other.flex_wrap)
            && u8_eq(
                NUC_RN_LAYOUT_JUSTIFY_CONTENT,
                self.justify_content,
                other.justify_content,
            )
            && u8_eq(NUC_RN_LAYOUT_ALIGN_ITEMS, self.align_items, other.align_items)
            && u8_eq(NUC_RN_LAYOUT_ALIGN_SELF, self.align_self, other.align_self)
            && u8_eq(
                NUC_RN_LAYOUT_ALIGN_CONTENT,
                self.align_content,
                other.align_content,
            )
            && u8_eq(NUC_RN_LAYOUT_OVERFLOW, self.overflow, other.overflow)
            && u8_eq(NUC_RN_LAYOUT_DIRECTION, self.direction, other.direction)
            && u8_eq(NUC_RN_LAYOUT_BOX_SIZING, self.box_sizing, other.box_sizing)
    }

    /// Bitwise equality over masked layout + visual fields (safe for NaN, ignores inactive slots).
    pub fn eq_masked(&self, other: &Self) -> bool {
        self.visual_mask == other.visual_mask && self.eq_layout_masked(other)
    }
}

// Compile-time ABI layout check matching `include/nucss_rn.h` (`struct NucRnInlineLayout`):
// 8 (header) + 16 (masks) + 21*8 (dims) + 8*4 (floats + z_index) + 16 (11 u8 + 5 pad) = 240 bytes.
const _: () = assert!(std::mem::size_of::<NucRnInlineLayout>() == 240);
const _: () = assert!(std::mem::align_of::<NucRnInlineLayout>() == 8);

/// Owned variable-length arrays backing the slice pointers in `NucRnStylePatch`
/// plus optional `!important` property masks (0 bytes on nodes without `!important`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolvedExtras {
    pub font_family: Option<Box<str>>,
    pub transforms: Box<[NucRnTransformOp]>,
    pub box_shadows: Box<[NucRnBoxShadow]>,
    pub filters: Box<[NucRnFilterOp]>,
    pub important_layout_mask: u64,
    pub important_visual_mask: u64,
    pub important_text_mask: u64,
}

/// Stored resolved style of a node for incremental diffing and O(1) `get_resolved`.
#[derive(Clone, Debug, Default)]
pub struct ResolvedStyle {
    pub patch: NucRnStylePatch,
    pub extras: Option<Box<ResolvedExtras>>,
}

impl ResolvedStyle {
    pub fn ensure_extras_mut(&mut self) -> &mut ResolvedExtras {
        self.extras
            .get_or_insert_with(|| Box::new(ResolvedExtras::default()))
    }

    /// Materializes a `NucRnStylePatch` with live pointers borrowing from `self.extras`.
    pub fn as_c_patch(&self) -> NucRnStylePatch {
        let mut out = self.patch;
        if let Some(ex) = self.extras.as_deref() {
            if let Some(ff) = ex.font_family.as_deref() {
                out.font_family = ff.as_ptr().cast::<c_char>();
                out.font_family_len = ff.len() as u32;
            } else {
                out.font_family = ptr::null();
                out.font_family_len = 0;
            }
            if !ex.transforms.is_empty() {
                out.transforms = ex.transforms.as_ptr();
                out.transform_len = ex.transforms.len() as u32;
            } else {
                out.transforms = ptr::null();
                out.transform_len = 0;
            }
            if !ex.box_shadows.is_empty() {
                out.box_shadows = ex.box_shadows.as_ptr();
                out.box_shadow_len = ex.box_shadows.len() as u32;
            } else {
                out.box_shadows = ptr::null();
                out.box_shadow_len = 0;
            }
            if !ex.filters.is_empty() {
                out.filters = ex.filters.as_ptr();
                out.filter_len = ex.filters.len() as u32;
            } else {
                out.filters = ptr::null();
                out.filter_len = 0;
            }
        } else {
            out.font_family = ptr::null();
            out.font_family_len = 0;
            out.transforms = ptr::null();
            out.transform_len = 0;
            out.box_shadows = ptr::null();
            out.box_shadow_len = 0;
            out.filters = ptr::null();
            out.filter_len = 0;
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.patch.present_layout_mask == 0
            && self.patch.present_visual_mask == 0
            && self.patch.present_text_mask == 0
            && self.patch.watched_states == 0
            && self.patch.flags == 0
    }

    pub fn important_masks(&self) -> Option<NucRnImportantMasks> {
        let ex = self.extras.as_deref()?;
        if (ex.important_layout_mask | ex.important_visual_mask | ex.important_text_mask) == 0 {
            return None;
        }
        Some(NucRnImportantMasks {
            struct_size: std::mem::size_of::<NucRnImportantMasks>() as u32,
            _pad: 0,
            layout_mask: ex.important_layout_mask,
            visual_mask: ex.important_visual_mask,
            text_mask: ex.important_text_mask,
        })
    }

    /// Computes `changed_*_mask`, `reset_*_mask`, and 64-bit `style_hash` against `prev`.
    /// Returns `true` if a patch should be emitted to the host callback.
    pub fn diff_against(&mut self, prev: Option<&ResolvedStyle>) -> bool {
        let hash = self.compute_style_hash();
        self.patch.style_hash = hash;

        let Some(prev) = prev else {
            self.patch.changed_layout_mask = self.patch.present_layout_mask;
            self.patch.changed_visual_mask = self.patch.present_visual_mask;
            self.patch.changed_text_mask = self.patch.present_text_mask;
            self.patch.reset_layout_mask = 0;
            self.patch.reset_visual_mask = 0;
            self.patch.reset_text_mask = 0;
            return !self.is_empty();
        };

        let p = &prev.patch;
        let n = &self.patch;

        let reset_layout = p.present_layout_mask & !n.present_layout_mask;
        let reset_visual = p.present_visual_mask & !n.present_visual_mask;
        let reset_text = p.present_text_mask & !n.present_text_mask;

        let mut changed_layout = n.present_layout_mask & !p.present_layout_mask;
        let mut changed_visual = n.present_visual_mask & !p.present_visual_mask;
        let mut changed_text = n.present_text_mask & !p.present_text_mask;

        let both_layout = p.present_layout_mask & n.present_layout_mask;
        if both_layout != 0 {
            macro_rules! cmp_l {
                ($bit:expr, $eq:expr) => {
                    if (both_layout & $bit) != 0 && !$eq {
                        changed_layout |= $bit;
                    }
                };
            }
            cmp_l!(NUC_RN_LAYOUT_DISPLAY, p.display == n.display);
            cmp_l!(NUC_RN_LAYOUT_POSITION, p.position == n.position);
            cmp_l!(NUC_RN_LAYOUT_FLEX_DIRECTION, p.flex_direction == n.flex_direction);
            cmp_l!(NUC_RN_LAYOUT_FLEX_WRAP, p.flex_wrap == n.flex_wrap);
            cmp_l!(NUC_RN_LAYOUT_JUSTIFY_CONTENT, p.justify_content == n.justify_content);
            cmp_l!(NUC_RN_LAYOUT_ALIGN_ITEMS, p.align_items == n.align_items);
            cmp_l!(NUC_RN_LAYOUT_ALIGN_SELF, p.align_self == n.align_self);
            cmp_l!(NUC_RN_LAYOUT_ALIGN_CONTENT, p.align_content == n.align_content);
            cmp_l!(NUC_RN_LAYOUT_FLEX_GROW, p.flex_grow.to_bits() == n.flex_grow.to_bits());
            cmp_l!(NUC_RN_LAYOUT_FLEX_SHRINK, p.flex_shrink.to_bits() == n.flex_shrink.to_bits());
            cmp_l!(NUC_RN_LAYOUT_FLEX_BASIS, p.flex_basis == n.flex_basis);
            cmp_l!(NUC_RN_LAYOUT_ROW_GAP, p.row_gap == n.row_gap);
            cmp_l!(NUC_RN_LAYOUT_COLUMN_GAP, p.column_gap == n.column_gap);
            cmp_l!(NUC_RN_LAYOUT_WIDTH, p.width == n.width);
            cmp_l!(NUC_RN_LAYOUT_HEIGHT, p.height == n.height);
            cmp_l!(NUC_RN_LAYOUT_MIN_WIDTH, p.min_width == n.min_width);
            cmp_l!(NUC_RN_LAYOUT_MIN_HEIGHT, p.min_height == n.min_height);
            cmp_l!(NUC_RN_LAYOUT_MAX_WIDTH, p.max_width == n.max_width);
            cmp_l!(NUC_RN_LAYOUT_MAX_HEIGHT, p.max_height == n.max_height);
            cmp_l!(NUC_RN_LAYOUT_ASPECT_RATIO, p.aspect_ratio.to_bits() == n.aspect_ratio.to_bits());
            cmp_l!(NUC_RN_LAYOUT_PADDING_TOP, p.padding_top == n.padding_top);
            cmp_l!(NUC_RN_LAYOUT_PADDING_RIGHT, p.padding_right == n.padding_right);
            cmp_l!(NUC_RN_LAYOUT_PADDING_BOTTOM, p.padding_bottom == n.padding_bottom);
            cmp_l!(NUC_RN_LAYOUT_PADDING_LEFT, p.padding_left == n.padding_left);
            cmp_l!(NUC_RN_LAYOUT_MARGIN_TOP, p.margin_top == n.margin_top);
            cmp_l!(NUC_RN_LAYOUT_MARGIN_RIGHT, p.margin_right == n.margin_right);
            cmp_l!(NUC_RN_LAYOUT_MARGIN_BOTTOM, p.margin_bottom == n.margin_bottom);
            cmp_l!(NUC_RN_LAYOUT_MARGIN_LEFT, p.margin_left == n.margin_left);
            cmp_l!(NUC_RN_LAYOUT_TOP, p.top == n.top);
            cmp_l!(NUC_RN_LAYOUT_RIGHT, p.right == n.right);
            cmp_l!(NUC_RN_LAYOUT_BOTTOM, p.bottom == n.bottom);
            cmp_l!(NUC_RN_LAYOUT_LEFT, p.left == n.left);
            cmp_l!(NUC_RN_LAYOUT_OVERFLOW, p.overflow == n.overflow);
            cmp_l!(NUC_RN_LAYOUT_DIRECTION, p.direction == n.direction);
            cmp_l!(NUC_RN_LAYOUT_Z_INDEX, p.z_index == n.z_index);
            cmp_l!(NUC_RN_LAYOUT_BOX_SIZING, p.box_sizing == n.box_sizing);
            cmp_l!(NUC_RN_LAYOUT_BORDER_TOP_WIDTH, p.border_top_width.to_bits() == n.border_top_width.to_bits());
            cmp_l!(NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH, p.border_right_width.to_bits() == n.border_right_width.to_bits());
            cmp_l!(NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH, p.border_bottom_width.to_bits() == n.border_bottom_width.to_bits());
            cmp_l!(NUC_RN_LAYOUT_BORDER_LEFT_WIDTH, p.border_left_width.to_bits() == n.border_left_width.to_bits());
        }

        let both_visual = p.present_visual_mask & n.present_visual_mask;
        if both_visual != 0 {
            macro_rules! cmp_v {
                ($bit:expr, $eq:expr) => {
                    if (both_visual & $bit) != 0 && !$eq {
                        changed_visual |= $bit;
                    }
                };
            }
            cmp_v!(NUC_RN_VISUAL_BACKGROUND_COLOR, p.background_color == n.background_color);
            cmp_v!(NUC_RN_VISUAL_BORDER_TOP_COLOR, p.border_top_color == n.border_top_color);
            cmp_v!(NUC_RN_VISUAL_BORDER_RIGHT_COLOR, p.border_right_color == n.border_right_color);
            cmp_v!(NUC_RN_VISUAL_BORDER_BOTTOM_COLOR, p.border_bottom_color == n.border_bottom_color);
            cmp_v!(NUC_RN_VISUAL_BORDER_LEFT_COLOR, p.border_left_color == n.border_left_color);
            cmp_v!(NUC_RN_VISUAL_BORDER_STYLE, p.border_style == n.border_style);
            cmp_v!(NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS, p.border_top_left_radius == n.border_top_left_radius);
            cmp_v!(NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS, p.border_top_right_radius == n.border_top_right_radius);
            cmp_v!(NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS, p.border_bottom_right_radius == n.border_bottom_right_radius);
            cmp_v!(NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS, p.border_bottom_left_radius == n.border_bottom_left_radius);
            cmp_v!(NUC_RN_VISUAL_OPACITY, p.opacity.to_bits() == n.opacity.to_bits());
            if (both_visual & NUC_RN_VISUAL_TRANSFORM) != 0 {
                let pa = prev.extras.as_deref().map_or(&[][..], |e| &*e.transforms);
                let na = self.extras.as_deref().map_or(&[][..], |e| &*e.transforms);
                if pa != na {
                    changed_visual |= NUC_RN_VISUAL_TRANSFORM;
                }
            }
            cmp_v!(NUC_RN_VISUAL_TRANSFORM_ORIGIN, p.transform_origin == n.transform_origin);
            if (both_visual & NUC_RN_VISUAL_BOX_SHADOW) != 0 {
                let pa = prev.extras.as_deref().map_or(&[][..], |e| &*e.box_shadows);
                let na = self.extras.as_deref().map_or(&[][..], |e| &*e.box_shadows);
                if pa != na {
                    changed_visual |= NUC_RN_VISUAL_BOX_SHADOW;
                }
            }
            if (both_visual & NUC_RN_VISUAL_FILTER) != 0 {
                let pa = prev.extras.as_deref().map_or(&[][..], |e| &*e.filters);
                let na = self.extras.as_deref().map_or(&[][..], |e| &*e.filters);
                if pa != na {
                    changed_visual |= NUC_RN_VISUAL_FILTER;
                }
            }
            cmp_v!(NUC_RN_VISUAL_POINTER_EVENTS, p.pointer_events == n.pointer_events);
            cmp_v!(NUC_RN_VISUAL_BACKFACE_VISIBILITY, p.backface_visibility == n.backface_visibility);
            cmp_v!(NUC_RN_VISUAL_OUTLINE_COLOR, p.outline_color == n.outline_color);
            cmp_v!(NUC_RN_VISUAL_OUTLINE_WIDTH, p.outline_width.to_bits() == n.outline_width.to_bits());
            cmp_v!(NUC_RN_VISUAL_OUTLINE_STYLE, p.outline_style == n.outline_style);
            cmp_v!(NUC_RN_VISUAL_OUTLINE_OFFSET, p.outline_offset.to_bits() == n.outline_offset.to_bits());
            cmp_v!(NUC_RN_VISUAL_TINT_COLOR, p.tint_color == n.tint_color);
            cmp_v!(NUC_RN_VISUAL_OBJECT_FIT, p.object_fit == n.object_fit);
            cmp_v!(NUC_RN_VISUAL_VISIBILITY, p.visibility == n.visibility);
            cmp_v!(NUC_RN_VISUAL_MIX_BLEND_MODE, p.mix_blend_mode == n.mix_blend_mode);
        }

        let both_text = p.present_text_mask & n.present_text_mask;
        if both_text != 0 {
            macro_rules! cmp_t {
                ($bit:expr, $eq:expr) => {
                    if (both_text & $bit) != 0 && !$eq {
                        changed_text |= $bit;
                    }
                };
            }
            cmp_t!(NUC_RN_TEXT_COLOR, p.color == n.color);
            if (both_text & NUC_RN_TEXT_FONT_FAMILY) != 0 {
                let pa = prev.extras.as_deref().and_then(|e| e.font_family.as_deref());
                let na = self.extras.as_deref().and_then(|e| e.font_family.as_deref());
                if pa != na || p.font_family_is_generic != n.font_family_is_generic {
                    changed_text |= NUC_RN_TEXT_FONT_FAMILY;
                }
            }
            cmp_t!(NUC_RN_TEXT_FONT_SIZE, p.font_size.to_bits() == n.font_size.to_bits());
            cmp_t!(NUC_RN_TEXT_FONT_WEIGHT, p.font_weight == n.font_weight);
            cmp_t!(NUC_RN_TEXT_FONT_STYLE, p.font_style == n.font_style);
            cmp_t!(NUC_RN_TEXT_LINE_HEIGHT, p.line_height.to_bits() == n.line_height.to_bits());
            cmp_t!(NUC_RN_TEXT_LETTER_SPACING, p.letter_spacing.to_bits() == n.letter_spacing.to_bits());
            cmp_t!(NUC_RN_TEXT_TEXT_ALIGN, p.text_align == n.text_align);
            cmp_t!(NUC_RN_TEXT_TEXT_TRANSFORM, p.text_transform == n.text_transform);
            cmp_t!(NUC_RN_TEXT_TEXT_DECORATION_LINE, p.text_decoration_line == n.text_decoration_line);
            cmp_t!(NUC_RN_TEXT_TEXT_DECORATION_COLOR, p.text_decoration_color == n.text_decoration_color);
            cmp_t!(NUC_RN_TEXT_TEXT_DECORATION_STYLE, p.text_decoration_style == n.text_decoration_style);
            cmp_t!(NUC_RN_TEXT_TEXT_SHADOW, p.text_shadow == n.text_shadow);
            cmp_t!(NUC_RN_TEXT_USER_SELECT, p.user_select == n.user_select);
            cmp_t!(NUC_RN_TEXT_LINE_CLAMP, p.line_clamp == n.line_clamp);
            cmp_t!(NUC_RN_TEXT_FONT_VARIANT, p.font_variant == n.font_variant);
            cmp_t!(NUC_RN_TEXT_PLACEHOLDER_COLOR, p.placeholder_color == n.placeholder_color);
            cmp_t!(NUC_RN_TEXT_TEXT_OVERFLOW, p.text_overflow == n.text_overflow);
            cmp_t!(NUC_RN_TEXT_TEXT_WRAP_MODE, p.text_wrap_mode == n.text_wrap_mode);
        }

        let (p_imp_l, p_imp_v, p_imp_t) = prev.extras.as_deref().map_or((0, 0, 0), |e| {
            (
                e.important_layout_mask,
                e.important_visual_mask,
                e.important_text_mask,
            )
        });
        let (n_imp_l, n_imp_v, n_imp_t) = self.extras.as_deref().map_or((0, 0, 0), |e| {
            (
                e.important_layout_mask,
                e.important_visual_mask,
                e.important_text_mask,
            )
        });
        changed_layout |= (p_imp_l ^ n_imp_l) & n.present_layout_mask;
        changed_visual |= (p_imp_v ^ n_imp_v) & n.present_visual_mask;
        changed_text |= (p_imp_t ^ n_imp_t) & n.present_text_mask;

        let watched_changed = p.watched_states != n.watched_states;
        let flags_changed = p.flags != n.flags;

        self.patch.changed_layout_mask = changed_layout;
        self.patch.changed_visual_mask = changed_visual;
        self.patch.changed_text_mask = changed_text;
        self.patch.reset_layout_mask = reset_layout;
        self.patch.reset_visual_mask = reset_visual;
        self.patch.reset_text_mask = reset_text;

        (changed_layout
            | reset_layout
            | changed_visual
            | reset_visual
            | changed_text
            | reset_text)
            != 0
            || watched_changed
            || flags_changed
    }

    fn compute_style_hash(&self) -> u64 {
        let mut h = FxHasher::default();
        let n = &self.patch;
        n.present_layout_mask.hash(&mut h);
        n.present_visual_mask.hash(&mut h);
        n.present_text_mask.hash(&mut h);
        n.watched_states.hash(&mut h);
        n.flags.hash(&mut h);
        if (n.flags & NUC_RN_PATCH_FLAG_HAS_IMPORTANT) != 0
            && let Some(ex) = self.extras.as_deref()
        {
            ex.important_layout_mask.hash(&mut h);
            ex.important_visual_mask.hash(&mut h);
            ex.important_text_mask.hash(&mut h);
        }

        if n.present_layout_mask != 0 {
            let m = n.present_layout_mask;
            if m & NUC_RN_LAYOUT_DISPLAY != 0 { n.display.hash(&mut h); }
            if m & NUC_RN_LAYOUT_POSITION != 0 { n.position.hash(&mut h); }
            if m & NUC_RN_LAYOUT_FLEX_DIRECTION != 0 { n.flex_direction.hash(&mut h); }
            if m & NUC_RN_LAYOUT_FLEX_WRAP != 0 { n.flex_wrap.hash(&mut h); }
            if m & NUC_RN_LAYOUT_JUSTIFY_CONTENT != 0 { n.justify_content.hash(&mut h); }
            if m & NUC_RN_LAYOUT_ALIGN_ITEMS != 0 { n.align_items.hash(&mut h); }
            if m & NUC_RN_LAYOUT_ALIGN_SELF != 0 { n.align_self.hash(&mut h); }
            if m & NUC_RN_LAYOUT_ALIGN_CONTENT != 0 { n.align_content.hash(&mut h); }
            if m & NUC_RN_LAYOUT_FLEX_GROW != 0 { n.flex_grow.to_bits().hash(&mut h); }
            if m & NUC_RN_LAYOUT_FLEX_SHRINK != 0 { n.flex_shrink.to_bits().hash(&mut h); }
            if m & NUC_RN_LAYOUT_FLEX_BASIS != 0 { n.flex_basis.hash(&mut h); }
            if m & NUC_RN_LAYOUT_ROW_GAP != 0 { n.row_gap.hash(&mut h); }
            if m & NUC_RN_LAYOUT_COLUMN_GAP != 0 { n.column_gap.hash(&mut h); }
            if m & NUC_RN_LAYOUT_WIDTH != 0 { n.width.hash(&mut h); }
            if m & NUC_RN_LAYOUT_HEIGHT != 0 { n.height.hash(&mut h); }
            if m & NUC_RN_LAYOUT_MIN_WIDTH != 0 { n.min_width.hash(&mut h); }
            if m & NUC_RN_LAYOUT_MIN_HEIGHT != 0 { n.min_height.hash(&mut h); }
            if m & NUC_RN_LAYOUT_MAX_WIDTH != 0 { n.max_width.hash(&mut h); }
            if m & NUC_RN_LAYOUT_MAX_HEIGHT != 0 { n.max_height.hash(&mut h); }
            if m & NUC_RN_LAYOUT_ASPECT_RATIO != 0 { n.aspect_ratio.to_bits().hash(&mut h); }
            if m & NUC_RN_LAYOUT_PADDING_TOP != 0 { n.padding_top.hash(&mut h); }
            if m & NUC_RN_LAYOUT_PADDING_RIGHT != 0 { n.padding_right.hash(&mut h); }
            if m & NUC_RN_LAYOUT_PADDING_BOTTOM != 0 { n.padding_bottom.hash(&mut h); }
            if m & NUC_RN_LAYOUT_PADDING_LEFT != 0 { n.padding_left.hash(&mut h); }
            if m & NUC_RN_LAYOUT_MARGIN_TOP != 0 { n.margin_top.hash(&mut h); }
            if m & NUC_RN_LAYOUT_MARGIN_RIGHT != 0 { n.margin_right.hash(&mut h); }
            if m & NUC_RN_LAYOUT_MARGIN_BOTTOM != 0 { n.margin_bottom.hash(&mut h); }
            if m & NUC_RN_LAYOUT_MARGIN_LEFT != 0 { n.margin_left.hash(&mut h); }
            if m & NUC_RN_LAYOUT_TOP != 0 { n.top.hash(&mut h); }
            if m & NUC_RN_LAYOUT_RIGHT != 0 { n.right.hash(&mut h); }
            if m & NUC_RN_LAYOUT_BOTTOM != 0 { n.bottom.hash(&mut h); }
            if m & NUC_RN_LAYOUT_LEFT != 0 { n.left.hash(&mut h); }
            if m & NUC_RN_LAYOUT_OVERFLOW != 0 { n.overflow.hash(&mut h); }
            if m & NUC_RN_LAYOUT_DIRECTION != 0 { n.direction.hash(&mut h); }
            if m & NUC_RN_LAYOUT_Z_INDEX != 0 { n.z_index.hash(&mut h); }
            if m & NUC_RN_LAYOUT_BOX_SIZING != 0 { n.box_sizing.hash(&mut h); }
            if m & NUC_RN_LAYOUT_BORDER_TOP_WIDTH != 0 { n.border_top_width.to_bits().hash(&mut h); }
            if m & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH != 0 { n.border_right_width.to_bits().hash(&mut h); }
            if m & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH != 0 { n.border_bottom_width.to_bits().hash(&mut h); }
            if m & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH != 0 { n.border_left_width.to_bits().hash(&mut h); }
        }

        if n.present_visual_mask != 0 {
            let m = n.present_visual_mask;
            if m & NUC_RN_VISUAL_BACKGROUND_COLOR != 0 { n.background_color.hash(&mut h); }
            if m & NUC_RN_VISUAL_BORDER_TOP_COLOR != 0 { n.border_top_color.hash(&mut h); }
            if m & NUC_RN_VISUAL_BORDER_RIGHT_COLOR != 0 { n.border_right_color.hash(&mut h); }
            if m & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR != 0 { n.border_bottom_color.hash(&mut h); }
            if m & NUC_RN_VISUAL_BORDER_LEFT_COLOR != 0 { n.border_left_color.hash(&mut h); }
            if m & NUC_RN_VISUAL_BORDER_STYLE != 0 { n.border_style.hash(&mut h); }
            if m & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS != 0 { n.border_top_left_radius.hash(&mut h); }
            if m & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS != 0 { n.border_top_right_radius.hash(&mut h); }
            if m & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS != 0 { n.border_bottom_right_radius.hash(&mut h); }
            if m & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS != 0 { n.border_bottom_left_radius.hash(&mut h); }
            if m & NUC_RN_VISUAL_OPACITY != 0 { n.opacity.to_bits().hash(&mut h); }
            if m & NUC_RN_VISUAL_TRANSFORM != 0
                && let Some(ex) = self.extras.as_deref()
            {
                ex.transforms.hash(&mut h);
            }
            if m & NUC_RN_VISUAL_TRANSFORM_ORIGIN != 0 { n.transform_origin.hash(&mut h); }
            if m & NUC_RN_VISUAL_BOX_SHADOW != 0
                && let Some(ex) = self.extras.as_deref()
            {
                ex.box_shadows.hash(&mut h);
            }
            if m & NUC_RN_VISUAL_FILTER != 0
                && let Some(ex) = self.extras.as_deref()
            {
                ex.filters.hash(&mut h);
            }
            if m & NUC_RN_VISUAL_POINTER_EVENTS != 0 { n.pointer_events.hash(&mut h); }
            if m & NUC_RN_VISUAL_BACKFACE_VISIBILITY != 0 { n.backface_visibility.hash(&mut h); }
            if m & NUC_RN_VISUAL_OUTLINE_COLOR != 0 { n.outline_color.hash(&mut h); }
            if m & NUC_RN_VISUAL_OUTLINE_WIDTH != 0 { n.outline_width.to_bits().hash(&mut h); }
            if m & NUC_RN_VISUAL_OUTLINE_STYLE != 0 { n.outline_style.hash(&mut h); }
            if m & NUC_RN_VISUAL_OUTLINE_OFFSET != 0 { n.outline_offset.to_bits().hash(&mut h); }
            if m & NUC_RN_VISUAL_TINT_COLOR != 0 { n.tint_color.hash(&mut h); }
            if m & NUC_RN_VISUAL_OBJECT_FIT != 0 { n.object_fit.hash(&mut h); }
            if m & NUC_RN_VISUAL_VISIBILITY != 0 { n.visibility.hash(&mut h); }
            if m & NUC_RN_VISUAL_MIX_BLEND_MODE != 0 { n.mix_blend_mode.hash(&mut h); }
        }

        if n.present_text_mask != 0 {
            let m = n.present_text_mask;
            if m & NUC_RN_TEXT_COLOR != 0 { n.color.hash(&mut h); }
            if m & NUC_RN_TEXT_FONT_FAMILY != 0
                && let Some(ex) = self.extras.as_deref()
            {
                ex.font_family.hash(&mut h);
                n.font_family_is_generic.hash(&mut h);
            }
            if m & NUC_RN_TEXT_FONT_SIZE != 0 { n.font_size.to_bits().hash(&mut h); }
            if m & NUC_RN_TEXT_FONT_WEIGHT != 0 { n.font_weight.hash(&mut h); }
            if m & NUC_RN_TEXT_FONT_STYLE != 0 { n.font_style.hash(&mut h); }
            if m & NUC_RN_TEXT_LINE_HEIGHT != 0 { n.line_height.to_bits().hash(&mut h); }
            if m & NUC_RN_TEXT_LETTER_SPACING != 0 { n.letter_spacing.to_bits().hash(&mut h); }
            if m & NUC_RN_TEXT_TEXT_ALIGN != 0 { n.text_align.hash(&mut h); }
            if m & NUC_RN_TEXT_TEXT_TRANSFORM != 0 { n.text_transform.hash(&mut h); }
            if m & NUC_RN_TEXT_TEXT_DECORATION_LINE != 0 { n.text_decoration_line.hash(&mut h); }
            if m & NUC_RN_TEXT_TEXT_DECORATION_COLOR != 0 { n.text_decoration_color.hash(&mut h); }
            if m & NUC_RN_TEXT_TEXT_DECORATION_STYLE != 0 { n.text_decoration_style.hash(&mut h); }
            if m & NUC_RN_TEXT_TEXT_SHADOW != 0 { n.text_shadow.hash(&mut h); }
            if m & NUC_RN_TEXT_USER_SELECT != 0 { n.user_select.hash(&mut h); }
            if m & NUC_RN_TEXT_LINE_CLAMP != 0 { n.line_clamp.hash(&mut h); }
            if m & NUC_RN_TEXT_FONT_VARIANT != 0 { n.font_variant.hash(&mut h); }
            if m & NUC_RN_TEXT_PLACEHOLDER_COLOR != 0 { n.placeholder_color.hash(&mut h); }
            if m & NUC_RN_TEXT_TEXT_OVERFLOW != 0 { n.text_overflow.hash(&mut h); }
            if m & NUC_RN_TEXT_TEXT_WRAP_MODE != 0 { n.text_wrap_mode.hash(&mut h); }
        }

        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn c_abi_struct_layouts_match_header() {
        assert_eq!(size_of::<NucRnDim>(), 8);
        assert_eq!(align_of::<NucRnDim>(), 4);
        assert_eq!(size_of::<NucRnTransformOrigin>(), 24);
        assert_eq!(align_of::<NucRnTransformOrigin>(), 4);
        assert_eq!(size_of::<NucRnTransformOp>(), 20);
        assert_eq!(align_of::<NucRnTransformOp>(), 4);
        assert_eq!(size_of::<NucRnBoxShadow>(), 24);
        assert_eq!(align_of::<NucRnBoxShadow>(), 4);
        assert_eq!(size_of::<NucRnFilterOp>(), 20);
        assert_eq!(align_of::<NucRnFilterOp>(), 4);
        assert_eq!(size_of::<NucRnTextShadow>(), 16);
        assert_eq!(align_of::<NucRnTextShadow>(), 4);
        assert_eq!(size_of::<NucRnEnvironment>(), 44);
        assert_eq!(size_of::<NucRnVarValue>(), 16);
        assert_eq!(size_of::<NucRnImportantMasks>(), 32);
        assert_eq!(align_of::<NucRnImportantMasks>(), 8);
        assert_eq!(size_of::<NucRnMetrics>(), 64);
        assert_eq!(size_of::<NucRnMotionSchedule>(), 24);
        assert_eq!(align_of::<NucRnMotionSchedule>(), 8);
        assert_eq!(size_of::<NucRnSize>(), 8);
        assert_eq!(align_of::<NucRnSize>(), 4);
        assert_eq!(size_of::<NucRnLayoutFrame>(), 88);
        assert_eq!(align_of::<NucRnLayoutFrame>(), 8);
        assert_eq!(offset_of!(NucRnLayoutFrame, paint_rev), 72);
        assert_eq!(offset_of!(NucRnLayoutFrame, motion_rev), 80);
        assert_eq!(size_of::<NucRnIslandResult>(), 28);
        assert_eq!(align_of::<NucRnIslandResult>(), 4);
        assert_eq!(size_of::<NucRnCssViewMeta>(), 32);
        assert_eq!(align_of::<NucRnCssViewMeta>(), 8);
        assert_eq!(align_of::<NucRnStylePatch>(), 8);
        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(size_of::<NucRnMotionEvent>(), 32);
            assert_eq!(align_of::<NucRnMotionEvent>(), 8);
            assert_eq!(size_of::<NucRnStylePatch>(), 552);
            assert_eq!(offset_of!(NucRnStylePatch, width), 104);
            assert_eq!(offset_of!(NucRnStylePatch, display), 304);
            assert_eq!(offset_of!(NucRnStylePatch, transforms), 320);
            assert_eq!(offset_of!(NucRnStylePatch, background_color), 424);
            assert_eq!(offset_of!(NucRnStylePatch, font_family), 472);
            assert_eq!(offset_of!(NucRnStylePatch, text_wrap_mode), 545);
        }
    }
}
