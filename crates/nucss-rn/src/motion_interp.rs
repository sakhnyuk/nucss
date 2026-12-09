//! RN-specific value extraction, application, interpolation (premultiplied sRGB,
//! percentage-preserving dims, pairwise + 4x4 matrix-decomposed transforms, shadows,
//! filters), and `animation-composition` (`add` / `accumulate`) for `crates/nucss-rn`.

use std::sync::Arc;

use css_paint::value::{
    ColorValue, Filter, HostColor, LengthValue, Shadow, StyleValue, Transform3Fn,
};
use css_schema::StyleProp;
use css_schema::motion::Composition;

use crate::patch::*;

/// Individual CSS Transforms L2 channels kept separately for nodes with motion so
/// animating one channel (e.g. `translate`) never disturbs another (e.g. `scale` or `rotate`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransformChannels {
    pub perspective: Option<u32>, // f32::to_bits() for Eq; > 0.0 when present
    pub translate: Option<Box<[NucRnTransformOp]>>,
    pub rotate: Option<Box<[NucRnTransformOp]>>,
    pub scale: Option<Box<[NucRnTransformOp]>>,
    pub transform: Option<Box<[NucRnTransformOp]>>,
}

impl TransformChannels {
    pub fn is_empty(&self) -> bool {
        self.perspective.is_none()
            && self.translate.is_none()
            && self.rotate.is_none()
            && self.scale.is_none()
            && self.transform.is_none()
    }

    pub fn perspective_f32(&self) -> Option<f32> {
        self.perspective.map(f32::from_bits)
    }

    /// Composes channels in CSS Transforms L2 order:
    /// `perspective` -> `translate` -> `rotate` -> `scale` -> `transform`.
    pub fn compose(&self) -> Box<[NucRnTransformOp]> {
        let mut combined = Vec::new();
        if let Some(bits) = self.perspective {
            let dist = f32::from_bits(bits);
            if dist.is_finite() && dist > 0.0 {
                combined.push(NucRnTransformOp {
                    kind: NUC_RN_TRANSFORM_PERSPECTIVE,
                    x_unit: 0,
                    y_unit: 0,
                    _pad: 0,
                    a: dist,
                    b: 0.0,
                    c: 0.0,
                    d: 0.0,
                });
            }
        }
        if let Some(ops) = &self.translate {
            combined.extend_from_slice(ops);
        }
        if let Some(ops) = &self.rotate {
            combined.extend_from_slice(ops);
        }
        if let Some(ops) = &self.scale {
            combined.extend_from_slice(ops);
        }
        if let Some(ops) = &self.transform {
            combined.extend_from_slice(ops);
        }
        combined.into_boxed_slice()
    }
}

/// Lossless animated value representation for RN style properties.
#[derive(Clone, Debug, PartialEq)]
pub enum RnAnimValue {
    None,
    Number(f32),
    Color(u32),
    Dim(NucRnDim),
    Transforms(Box<[NucRnTransformOp]>),
    TransformOrigin(NucRnTransformOrigin),
    BoxShadows(Box<[NucRnBoxShadow]>),
    Filters(Box<[NucRnFilterOp]>),
    TextShadow(NucRnTextShadow),
    Keyword(u8),
    Int(i32),
    Uint16(u16),
}

impl Eq for RnAnimValue {}

/// All RN style properties tracked by transitions (visual + layout + text + discrete).
pub const TRACKED_PROPS: &[StyleProp] = &[
    // Visual continuous
    StyleProp::Opacity,
    StyleProp::BackgroundColor,
    StyleProp::BorderTopColor,
    StyleProp::BorderRightColor,
    StyleProp::BorderBottomColor,
    StyleProp::BorderLeftColor,
    StyleProp::BorderTopLeftRadius,
    StyleProp::BorderTopRightRadius,
    StyleProp::BorderBottomRightRadius,
    StyleProp::BorderBottomLeftRadius,
    StyleProp::Perspective,
    StyleProp::Translate,
    StyleProp::Rotate,
    StyleProp::Scale,
    StyleProp::Transform,
    StyleProp::TransformOrigin,
    StyleProp::BoxShadow,
    StyleProp::Filter,
    StyleProp::OutlineColor,
    StyleProp::OutlineWidth,
    StyleProp::OutlineOffset,
    StyleProp::AccentColor,
    // Visual discrete
    StyleProp::BorderTopStyle,
    StyleProp::OutlineStyle,
    StyleProp::PointerEvents,
    StyleProp::BackfaceVisibility,
    StyleProp::ObjectFit,
    StyleProp::Visibility,
    StyleProp::MixBlendMode,
    // Layout continuous
    StyleProp::Width,
    StyleProp::Height,
    StyleProp::MinWidth,
    StyleProp::MinHeight,
    StyleProp::MaxWidth,
    StyleProp::MaxHeight,
    StyleProp::FlexBasis,
    StyleProp::RowGap,
    StyleProp::ColumnGap,
    StyleProp::PaddingTop,
    StyleProp::PaddingRight,
    StyleProp::PaddingBottom,
    StyleProp::PaddingLeft,
    StyleProp::MarginTop,
    StyleProp::MarginRight,
    StyleProp::MarginBottom,
    StyleProp::MarginLeft,
    StyleProp::Top,
    StyleProp::Right,
    StyleProp::Bottom,
    StyleProp::Left,
    StyleProp::FlexGrow,
    StyleProp::FlexShrink,
    StyleProp::BorderTopWidth,
    StyleProp::BorderRightWidth,
    StyleProp::BorderBottomWidth,
    StyleProp::BorderLeftWidth,
    // Layout discrete
    StyleProp::Display,
    StyleProp::Position,
    StyleProp::FlexDirection,
    StyleProp::FlexWrap,
    StyleProp::JustifyContent,
    StyleProp::AlignItems,
    StyleProp::AlignSelf,
    StyleProp::AlignContent,
    StyleProp::OverflowX,
    StyleProp::Direction,
    StyleProp::ZIndex,
    StyleProp::BoxSizing,
    // Text continuous
    StyleProp::Color,
    StyleProp::FontSize,
    StyleProp::LineHeight,
    StyleProp::LetterSpacing,
    StyleProp::TextDecorationColor,
    StyleProp::TextShadow,
    // Text discrete
    StyleProp::FontWeight,
    StyleProp::FontStyle,
    StyleProp::TextAlign,
    StyleProp::TextTransform,
    StyleProp::TextDecorationLine,
    StyleProp::TextDecorationStyle,
    StyleProp::UserSelect,
    StyleProp::TextOverflow,
];

/// Returns true if `prop` won via `!important` in `style` (so `@keyframes` must not override it).
pub fn is_important(prop: StyleProp, style: &ResolvedStyle) -> bool {
    let Some(ex) = style.extras.as_deref() else {
        return false;
    };
    let (l, v, t) = prop_masks(prop);
    (ex.important_layout_mask & l) != 0
        || (ex.important_visual_mask & v) != 0
        || (ex.important_text_mask & t) != 0
}

/// Maps a `StyleProp` to its `(layout_mask, visual_mask, text_mask)` bit.
pub fn prop_masks(prop: StyleProp) -> (u64, u64, u64) {
    use StyleProp as P;
    match prop {
        // Layout
        P::Display => (NUC_RN_LAYOUT_DISPLAY, 0, 0),
        P::Position => (NUC_RN_LAYOUT_POSITION, 0, 0),
        P::FlexDirection => (NUC_RN_LAYOUT_FLEX_DIRECTION, 0, 0),
        P::FlexWrap => (NUC_RN_LAYOUT_FLEX_WRAP, 0, 0),
        P::JustifyContent => (NUC_RN_LAYOUT_JUSTIFY_CONTENT, 0, 0),
        P::AlignItems => (NUC_RN_LAYOUT_ALIGN_ITEMS, 0, 0),
        P::AlignSelf => (NUC_RN_LAYOUT_ALIGN_SELF, 0, 0),
        P::AlignContent => (NUC_RN_LAYOUT_ALIGN_CONTENT, 0, 0),
        P::FlexGrow => (NUC_RN_LAYOUT_FLEX_GROW, 0, 0),
        P::FlexShrink => (NUC_RN_LAYOUT_FLEX_SHRINK, 0, 0),
        P::FlexBasis => (NUC_RN_LAYOUT_FLEX_BASIS, 0, 0),
        P::RowGap => (NUC_RN_LAYOUT_ROW_GAP, 0, 0),
        P::ColumnGap => (NUC_RN_LAYOUT_COLUMN_GAP, 0, 0),
        P::Width => (NUC_RN_LAYOUT_WIDTH, 0, 0),
        P::Height => (NUC_RN_LAYOUT_HEIGHT, 0, 0),
        P::MinWidth => (NUC_RN_LAYOUT_MIN_WIDTH, 0, 0),
        P::MinHeight => (NUC_RN_LAYOUT_MIN_HEIGHT, 0, 0),
        P::MaxWidth => (NUC_RN_LAYOUT_MAX_WIDTH, 0, 0),
        P::MaxHeight => (NUC_RN_LAYOUT_MAX_HEIGHT, 0, 0),
        P::AspectRatio => (NUC_RN_LAYOUT_ASPECT_RATIO, 0, 0),
        P::PaddingTop => (NUC_RN_LAYOUT_PADDING_TOP, 0, 0),
        P::PaddingRight => (NUC_RN_LAYOUT_PADDING_RIGHT, 0, 0),
        P::PaddingBottom => (NUC_RN_LAYOUT_PADDING_BOTTOM, 0, 0),
        P::PaddingLeft => (NUC_RN_LAYOUT_PADDING_LEFT, 0, 0),
        P::MarginTop => (NUC_RN_LAYOUT_MARGIN_TOP, 0, 0),
        P::MarginRight => (NUC_RN_LAYOUT_MARGIN_RIGHT, 0, 0),
        P::MarginBottom => (NUC_RN_LAYOUT_MARGIN_BOTTOM, 0, 0),
        P::MarginLeft => (NUC_RN_LAYOUT_MARGIN_LEFT, 0, 0),
        P::Top => (NUC_RN_LAYOUT_TOP, 0, 0),
        P::Right => (NUC_RN_LAYOUT_RIGHT, 0, 0),
        P::Bottom => (NUC_RN_LAYOUT_BOTTOM, 0, 0),
        P::Left => (NUC_RN_LAYOUT_LEFT, 0, 0),
        P::OverflowX => (NUC_RN_LAYOUT_OVERFLOW, 0, 0),
        P::Direction => (NUC_RN_LAYOUT_DIRECTION, 0, 0),
        P::ZIndex => (NUC_RN_LAYOUT_Z_INDEX, 0, 0),
        P::BoxSizing => (NUC_RN_LAYOUT_BOX_SIZING, 0, 0),
        P::BorderTopWidth => (NUC_RN_LAYOUT_BORDER_TOP_WIDTH, 0, 0),
        P::BorderRightWidth => (NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH, 0, 0),
        P::BorderBottomWidth => (NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH, 0, 0),
        P::BorderLeftWidth => (NUC_RN_LAYOUT_BORDER_LEFT_WIDTH, 0, 0),
        // Visual
        P::BackgroundColor => (0, NUC_RN_VISUAL_BACKGROUND_COLOR, 0),
        P::BorderTopColor => (0, NUC_RN_VISUAL_BORDER_TOP_COLOR, 0),
        P::BorderRightColor => (0, NUC_RN_VISUAL_BORDER_RIGHT_COLOR, 0),
        P::BorderBottomColor => (0, NUC_RN_VISUAL_BORDER_BOTTOM_COLOR, 0),
        P::BorderLeftColor => (0, NUC_RN_VISUAL_BORDER_LEFT_COLOR, 0),
        P::BorderTopStyle | P::BorderRightStyle | P::BorderBottomStyle | P::BorderLeftStyle => {
            (0, NUC_RN_VISUAL_BORDER_STYLE, 0)
        }
        P::BorderTopLeftRadius => (0, NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS, 0),
        P::BorderTopRightRadius => (0, NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS, 0),
        P::BorderBottomRightRadius => (0, NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS, 0),
        P::BorderBottomLeftRadius => (0, NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS, 0),
        P::Opacity => (0, NUC_RN_VISUAL_OPACITY, 0),
        P::Perspective | P::Translate | P::Rotate | P::Scale | P::Transform => {
            (0, NUC_RN_VISUAL_TRANSFORM, 0)
        }
        P::TransformOrigin => (0, NUC_RN_VISUAL_TRANSFORM_ORIGIN, 0),
        P::BoxShadow => (0, NUC_RN_VISUAL_BOX_SHADOW, 0),
        P::Filter => (0, NUC_RN_VISUAL_FILTER, 0),
        P::PointerEvents => (0, NUC_RN_VISUAL_POINTER_EVENTS, 0),
        P::BackfaceVisibility => (0, NUC_RN_VISUAL_BACKFACE_VISIBILITY, 0),
        P::OutlineColor => (0, NUC_RN_VISUAL_OUTLINE_COLOR, 0),
        P::OutlineWidth => (0, NUC_RN_VISUAL_OUTLINE_WIDTH, 0),
        P::OutlineStyle => (0, NUC_RN_VISUAL_OUTLINE_STYLE, 0),
        P::OutlineOffset => (0, NUC_RN_VISUAL_OUTLINE_OFFSET, 0),
        P::AccentColor => (0, NUC_RN_VISUAL_TINT_COLOR, 0),
        P::ObjectFit => (0, NUC_RN_VISUAL_OBJECT_FIT, 0),
        P::Visibility => (0, NUC_RN_VISUAL_VISIBILITY, 0),
        P::MixBlendMode => (0, NUC_RN_VISUAL_MIX_BLEND_MODE, 0),
        // Text
        P::Color => (0, 0, NUC_RN_TEXT_COLOR),
        P::FontSize => (0, 0, NUC_RN_TEXT_FONT_SIZE),
        P::FontWeight => (0, 0, NUC_RN_TEXT_FONT_WEIGHT),
        P::FontStyle => (0, 0, NUC_RN_TEXT_FONT_STYLE),
        P::LineHeight => (0, 0, NUC_RN_TEXT_LINE_HEIGHT),
        P::LetterSpacing => (0, 0, NUC_RN_TEXT_LETTER_SPACING),
        P::TextAlign => (0, 0, NUC_RN_TEXT_TEXT_ALIGN),
        P::TextTransform => (0, 0, NUC_RN_TEXT_TEXT_TRANSFORM),
        P::TextDecorationLine => (0, 0, NUC_RN_TEXT_TEXT_DECORATION_LINE),
        P::TextDecorationColor => (0, 0, NUC_RN_TEXT_TEXT_DECORATION_COLOR),
        P::TextDecorationStyle => (0, 0, NUC_RN_TEXT_TEXT_DECORATION_STYLE),
        P::TextShadow => (0, 0, NUC_RN_TEXT_TEXT_SHADOW),
        P::UserSelect => (0, 0, NUC_RN_TEXT_USER_SELECT),
        P::TextOverflow => (0, 0, NUC_RN_TEXT_TEXT_OVERFLOW),
        _ => (0, 0, 0),
    }
}

/// Extracts `prop`'s value from a `ResolvedStyle` (+ optional separate `TransformChannels`).
pub fn extract_value(
    prop: StyleProp,
    style: &ResolvedStyle,
    channels: Option<&TransformChannels>,
) -> RnAnimValue {
    use StyleProp as P;
    let p = &style.patch;
    let lm = p.present_layout_mask;
    let vm = p.present_visual_mask;
    let tm = p.present_text_mask;

    match prop {
        // Transform channels
        P::Perspective => channels
            .and_then(|c| c.perspective_f32())
            .map_or(RnAnimValue::None, RnAnimValue::Number),
        P::Translate => channels
            .and_then(|c| c.translate.as_ref())
            .map_or(RnAnimValue::None, |v| RnAnimValue::Transforms(v.clone())),
        P::Rotate => channels
            .and_then(|c| c.rotate.as_ref())
            .map_or(RnAnimValue::None, |v| RnAnimValue::Transforms(v.clone())),
        P::Scale => channels
            .and_then(|c| c.scale.as_ref())
            .map_or(RnAnimValue::None, |v| RnAnimValue::Transforms(v.clone())),
        P::Transform => {
            if let Some(ch) = channels {
                ch.transform
                    .as_ref()
                    .map_or(RnAnimValue::None, |v| RnAnimValue::Transforms(v.clone()))
            } else if (vm & NUC_RN_VISUAL_TRANSFORM) != 0 {
                style
                    .extras
                    .as_deref()
                    .map_or(RnAnimValue::None, |e| RnAnimValue::Transforms(e.transforms.clone()))
            } else {
                RnAnimValue::None
            }
        }
        // Visual
        P::Opacity => {
            if (vm & NUC_RN_VISUAL_OPACITY) != 0 {
                RnAnimValue::Number(p.opacity)
            } else {
                RnAnimValue::None
            }
        }
        P::BackgroundColor => {
            if (vm & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0 {
                RnAnimValue::Color(p.background_color)
            } else {
                RnAnimValue::None
            }
        }
        P::BorderTopColor => {
            if (vm & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0 {
                RnAnimValue::Color(p.border_top_color)
            } else {
                RnAnimValue::None
            }
        }
        P::BorderRightColor => {
            if (vm & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0 {
                RnAnimValue::Color(p.border_right_color)
            } else {
                RnAnimValue::None
            }
        }
        P::BorderBottomColor => {
            if (vm & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0 {
                RnAnimValue::Color(p.border_bottom_color)
            } else {
                RnAnimValue::None
            }
        }
        P::BorderLeftColor => {
            if (vm & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0 {
                RnAnimValue::Color(p.border_left_color)
            } else {
                RnAnimValue::None
            }
        }
        P::BorderTopLeftRadius => {
            if (vm & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0 {
                RnAnimValue::Dim(p.border_top_left_radius)
            } else {
                RnAnimValue::None
            }
        }
        P::BorderTopRightRadius => {
            if (vm & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0 {
                RnAnimValue::Dim(p.border_top_right_radius)
            } else {
                RnAnimValue::None
            }
        }
        P::BorderBottomRightRadius => {
            if (vm & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0 {
                RnAnimValue::Dim(p.border_bottom_right_radius)
            } else {
                RnAnimValue::None
            }
        }
        P::BorderBottomLeftRadius => {
            if (vm & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0 {
                RnAnimValue::Dim(p.border_bottom_left_radius)
            } else {
                RnAnimValue::None
            }
        }
        P::TransformOrigin => {
            if (vm & NUC_RN_VISUAL_TRANSFORM_ORIGIN) != 0 {
                RnAnimValue::TransformOrigin(p.transform_origin)
            } else {
                RnAnimValue::None
            }
        }
        P::BoxShadow => {
            if (vm & NUC_RN_VISUAL_BOX_SHADOW) != 0 {
                style
                    .extras
                    .as_deref()
                    .map_or(RnAnimValue::None, |e| RnAnimValue::BoxShadows(e.box_shadows.clone()))
            } else {
                RnAnimValue::None
            }
        }
        P::Filter => {
            if (vm & NUC_RN_VISUAL_FILTER) != 0 {
                style
                    .extras
                    .as_deref()
                    .map_or(RnAnimValue::None, |e| RnAnimValue::Filters(e.filters.clone()))
            } else {
                RnAnimValue::None
            }
        }
        P::OutlineColor => {
            if (vm & NUC_RN_VISUAL_OUTLINE_COLOR) != 0 {
                RnAnimValue::Color(p.outline_color)
            } else {
                RnAnimValue::None
            }
        }
        P::OutlineWidth => {
            if (vm & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0 {
                RnAnimValue::Number(p.outline_width)
            } else {
                RnAnimValue::None
            }
        }
        P::OutlineOffset => {
            if (vm & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0 {
                RnAnimValue::Number(p.outline_offset)
            } else {
                RnAnimValue::None
            }
        }
        P::AccentColor => {
            if (vm & NUC_RN_VISUAL_TINT_COLOR) != 0 {
                RnAnimValue::Color(p.tint_color)
            } else {
                RnAnimValue::None
            }
        }
        P::BorderTopStyle => {
            if (vm & NUC_RN_VISUAL_BORDER_STYLE) != 0 {
                RnAnimValue::Keyword(p.border_style)
            } else {
                RnAnimValue::None
            }
        }
        P::OutlineStyle => {
            if (vm & NUC_RN_VISUAL_OUTLINE_STYLE) != 0 {
                RnAnimValue::Keyword(p.outline_style)
            } else {
                RnAnimValue::None
            }
        }
        P::PointerEvents => {
            if (vm & NUC_RN_VISUAL_POINTER_EVENTS) != 0 {
                RnAnimValue::Keyword(p.pointer_events)
            } else {
                RnAnimValue::None
            }
        }
        P::BackfaceVisibility => {
            if (vm & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0 {
                RnAnimValue::Keyword(p.backface_visibility)
            } else {
                RnAnimValue::None
            }
        }
        P::ObjectFit => {
            if (vm & NUC_RN_VISUAL_OBJECT_FIT) != 0 {
                RnAnimValue::Keyword(p.object_fit)
            } else {
                RnAnimValue::None
            }
        }
        P::Visibility => {
            if (vm & NUC_RN_VISUAL_VISIBILITY) != 0 {
                RnAnimValue::Keyword(p.visibility)
            } else {
                RnAnimValue::None
            }
        }
        P::MixBlendMode => {
            if (vm & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0 {
                RnAnimValue::Keyword(p.mix_blend_mode)
            } else {
                RnAnimValue::None
            }
        }
        // Layout
        P::Width => if (lm & NUC_RN_LAYOUT_WIDTH) != 0 { RnAnimValue::Dim(p.width) } else { RnAnimValue::None },
        P::Height => if (lm & NUC_RN_LAYOUT_HEIGHT) != 0 { RnAnimValue::Dim(p.height) } else { RnAnimValue::None },
        P::MinWidth => if (lm & NUC_RN_LAYOUT_MIN_WIDTH) != 0 { RnAnimValue::Dim(p.min_width) } else { RnAnimValue::None },
        P::MinHeight => if (lm & NUC_RN_LAYOUT_MIN_HEIGHT) != 0 { RnAnimValue::Dim(p.min_height) } else { RnAnimValue::None },
        P::MaxWidth => if (lm & NUC_RN_LAYOUT_MAX_WIDTH) != 0 { RnAnimValue::Dim(p.max_width) } else { RnAnimValue::None },
        P::MaxHeight => if (lm & NUC_RN_LAYOUT_MAX_HEIGHT) != 0 { RnAnimValue::Dim(p.max_height) } else { RnAnimValue::None },
        P::FlexBasis => if (lm & NUC_RN_LAYOUT_FLEX_BASIS) != 0 { RnAnimValue::Dim(p.flex_basis) } else { RnAnimValue::None },
        P::RowGap => if (lm & NUC_RN_LAYOUT_ROW_GAP) != 0 { RnAnimValue::Dim(p.row_gap) } else { RnAnimValue::None },
        P::ColumnGap => if (lm & NUC_RN_LAYOUT_COLUMN_GAP) != 0 { RnAnimValue::Dim(p.column_gap) } else { RnAnimValue::None },
        P::PaddingTop => if (lm & NUC_RN_LAYOUT_PADDING_TOP) != 0 { RnAnimValue::Dim(p.padding_top) } else { RnAnimValue::None },
        P::PaddingRight => if (lm & NUC_RN_LAYOUT_PADDING_RIGHT) != 0 { RnAnimValue::Dim(p.padding_right) } else { RnAnimValue::None },
        P::PaddingBottom => if (lm & NUC_RN_LAYOUT_PADDING_BOTTOM) != 0 { RnAnimValue::Dim(p.padding_bottom) } else { RnAnimValue::None },
        P::PaddingLeft => if (lm & NUC_RN_LAYOUT_PADDING_LEFT) != 0 { RnAnimValue::Dim(p.padding_left) } else { RnAnimValue::None },
        P::MarginTop => if (lm & NUC_RN_LAYOUT_MARGIN_TOP) != 0 { RnAnimValue::Dim(p.margin_top) } else { RnAnimValue::None },
        P::MarginRight => if (lm & NUC_RN_LAYOUT_MARGIN_RIGHT) != 0 { RnAnimValue::Dim(p.margin_right) } else { RnAnimValue::None },
        P::MarginBottom => if (lm & NUC_RN_LAYOUT_MARGIN_BOTTOM) != 0 { RnAnimValue::Dim(p.margin_bottom) } else { RnAnimValue::None },
        P::MarginLeft => if (lm & NUC_RN_LAYOUT_MARGIN_LEFT) != 0 { RnAnimValue::Dim(p.margin_left) } else { RnAnimValue::None },
        P::Top => if (lm & NUC_RN_LAYOUT_TOP) != 0 { RnAnimValue::Dim(p.top) } else { RnAnimValue::None },
        P::Right => if (lm & NUC_RN_LAYOUT_RIGHT) != 0 { RnAnimValue::Dim(p.right) } else { RnAnimValue::None },
        P::Bottom => if (lm & NUC_RN_LAYOUT_BOTTOM) != 0 { RnAnimValue::Dim(p.bottom) } else { RnAnimValue::None },
        P::Left => if (lm & NUC_RN_LAYOUT_LEFT) != 0 { RnAnimValue::Dim(p.left) } else { RnAnimValue::None },
        P::FlexGrow => if (lm & NUC_RN_LAYOUT_FLEX_GROW) != 0 { RnAnimValue::Number(p.flex_grow) } else { RnAnimValue::None },
        P::FlexShrink => if (lm & NUC_RN_LAYOUT_FLEX_SHRINK) != 0 { RnAnimValue::Number(p.flex_shrink) } else { RnAnimValue::None },
        P::BorderTopWidth => if (lm & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0 { RnAnimValue::Number(p.border_top_width) } else { RnAnimValue::None },
        P::BorderRightWidth => if (lm & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0 { RnAnimValue::Number(p.border_right_width) } else { RnAnimValue::None },
        P::BorderBottomWidth => if (lm & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0 { RnAnimValue::Number(p.border_bottom_width) } else { RnAnimValue::None },
        P::BorderLeftWidth => if (lm & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0 { RnAnimValue::Number(p.border_left_width) } else { RnAnimValue::None },
        P::Display => if (lm & NUC_RN_LAYOUT_DISPLAY) != 0 { RnAnimValue::Keyword(p.display) } else { RnAnimValue::None },
        P::Position => if (lm & NUC_RN_LAYOUT_POSITION) != 0 { RnAnimValue::Keyword(p.position) } else { RnAnimValue::None },
        P::FlexDirection => if (lm & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0 { RnAnimValue::Keyword(p.flex_direction) } else { RnAnimValue::None },
        P::FlexWrap => if (lm & NUC_RN_LAYOUT_FLEX_WRAP) != 0 { RnAnimValue::Keyword(p.flex_wrap) } else { RnAnimValue::None },
        P::JustifyContent => if (lm & NUC_RN_LAYOUT_JUSTIFY_CONTENT) != 0 { RnAnimValue::Keyword(p.justify_content) } else { RnAnimValue::None },
        P::AlignItems => if (lm & NUC_RN_LAYOUT_ALIGN_ITEMS) != 0 { RnAnimValue::Keyword(p.align_items) } else { RnAnimValue::None },
        P::AlignSelf => if (lm & NUC_RN_LAYOUT_ALIGN_SELF) != 0 { RnAnimValue::Keyword(p.align_self) } else { RnAnimValue::None },
        P::AlignContent => if (lm & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0 { RnAnimValue::Keyword(p.align_content) } else { RnAnimValue::None },
        P::OverflowX => if (lm & NUC_RN_LAYOUT_OVERFLOW) != 0 { RnAnimValue::Keyword(p.overflow) } else { RnAnimValue::None },
        P::Direction => if (lm & NUC_RN_LAYOUT_DIRECTION) != 0 { RnAnimValue::Keyword(p.direction) } else { RnAnimValue::None },
        P::ZIndex => if (lm & NUC_RN_LAYOUT_Z_INDEX) != 0 { RnAnimValue::Int(p.z_index) } else { RnAnimValue::None },
        P::BoxSizing => if (lm & NUC_RN_LAYOUT_BOX_SIZING) != 0 { RnAnimValue::Keyword(p.box_sizing) } else { RnAnimValue::None },
        // Text
        P::Color => if (tm & NUC_RN_TEXT_COLOR) != 0 { RnAnimValue::Color(p.color) } else { RnAnimValue::None },
        P::FontSize => if (tm & NUC_RN_TEXT_FONT_SIZE) != 0 { RnAnimValue::Number(p.font_size) } else { RnAnimValue::None },
        P::LineHeight => if (tm & NUC_RN_TEXT_LINE_HEIGHT) != 0 { RnAnimValue::Number(p.line_height) } else { RnAnimValue::None },
        P::LetterSpacing => if (tm & NUC_RN_TEXT_LETTER_SPACING) != 0 { RnAnimValue::Number(p.letter_spacing) } else { RnAnimValue::None },
        P::TextDecorationColor => if (tm & NUC_RN_TEXT_TEXT_DECORATION_COLOR) != 0 { RnAnimValue::Color(p.text_decoration_color) } else { RnAnimValue::None },
        P::TextShadow => if (tm & NUC_RN_TEXT_TEXT_SHADOW) != 0 { RnAnimValue::TextShadow(p.text_shadow) } else { RnAnimValue::None },
        P::FontWeight => if (tm & NUC_RN_TEXT_FONT_WEIGHT) != 0 { RnAnimValue::Uint16(p.font_weight) } else { RnAnimValue::None },
        P::FontStyle => if (tm & NUC_RN_TEXT_FONT_STYLE) != 0 { RnAnimValue::Keyword(p.font_style) } else { RnAnimValue::None },
        P::TextAlign => if (tm & NUC_RN_TEXT_TEXT_ALIGN) != 0 { RnAnimValue::Keyword(p.text_align) } else { RnAnimValue::None },
        P::TextTransform => if (tm & NUC_RN_TEXT_TEXT_TRANSFORM) != 0 { RnAnimValue::Keyword(p.text_transform) } else { RnAnimValue::None },
        P::TextDecorationLine => if (tm & NUC_RN_TEXT_TEXT_DECORATION_LINE) != 0 { RnAnimValue::Keyword(p.text_decoration_line) } else { RnAnimValue::None },
        P::TextDecorationStyle => if (tm & NUC_RN_TEXT_TEXT_DECORATION_STYLE) != 0 { RnAnimValue::Keyword(p.text_decoration_style) } else { RnAnimValue::None },
        P::UserSelect => if (tm & NUC_RN_TEXT_USER_SELECT) != 0 { RnAnimValue::Keyword(p.user_select) } else { RnAnimValue::None },
        P::TextOverflow => if (tm & NUC_RN_TEXT_TEXT_OVERFLOW) != 0 { RnAnimValue::Keyword(p.text_overflow) } else { RnAnimValue::None },
        _ => RnAnimValue::None,
    }
}

/// Applies `val` for `prop` onto `style` (+ optional `TransformChannels`).
/// For transform channel properties, updates `channels` and returns `true` so caller recomposes
/// `extras.transforms` once after all properties are applied.
pub fn apply_value(
    prop: StyleProp,
    val: &RnAnimValue,
    style: &mut ResolvedStyle,
    channels: Option<&mut TransformChannels>,
) -> bool {
    use StyleProp as P;

    // Transform channels
    match prop {
        P::Perspective => {
            if let Some(ch) = channels {
                ch.perspective = match val {
                    RnAnimValue::Number(v) if v.is_finite() && *v > 0.0 => Some(v.to_bits()),
                    _ => None,
                };
                return true;
            }
            return false;
        }
        P::Translate => {
            if let Some(ch) = channels {
                ch.translate = match val {
                    RnAnimValue::Transforms(ops) if !ops.is_empty() => Some(ops.clone()),
                    _ => None,
                };
                return true;
            }
            return false;
        }
        P::Rotate => {
            if let Some(ch) = channels {
                ch.rotate = match val {
                    RnAnimValue::Transforms(ops) if !ops.is_empty() => Some(ops.clone()),
                    _ => None,
                };
                return true;
            }
            return false;
        }
        P::Scale => {
            if let Some(ch) = channels {
                ch.scale = match val {
                    RnAnimValue::Transforms(ops) if !ops.is_empty() => Some(ops.clone()),
                    _ => None,
                };
                return true;
            }
            return false;
        }
        P::Transform => {
            if let Some(ch) = channels {
                ch.transform = match val {
                    RnAnimValue::Transforms(ops) if !ops.is_empty() => Some(ops.clone()),
                    _ => None,
                };
                return true;
            }
            match val {
                RnAnimValue::Transforms(ops) if !ops.is_empty() => {
                    style.ensure_extras_mut().transforms = ops.clone();
                    style.patch.present_visual_mask |= NUC_RN_VISUAL_TRANSFORM;
                }
                _ => {
                    if let Some(ex) = style.extras.as_deref_mut() {
                        ex.transforms = Box::new([]);
                    }
                    style.patch.present_visual_mask &= !NUC_RN_VISUAL_TRANSFORM;
                }
            }
            return false;
        }
        _ => {}
    }

    macro_rules! set_v_num {
        ($field:ident, $bit:expr) => {
            match val {
                RnAnimValue::Number(v) => {
                    style.patch.$field = *v;
                    style.patch.present_visual_mask |= $bit;
                }
                _ => style.patch.present_visual_mask &= !$bit,
            }
        };
    }
    macro_rules! set_v_col {
        ($field:ident, $bit:expr) => {
            match val {
                RnAnimValue::Color(c) => {
                    style.patch.$field = *c;
                    style.patch.present_visual_mask |= $bit;
                }
                _ => style.patch.present_visual_mask &= !$bit,
            }
        };
    }
    macro_rules! set_v_dim {
        ($field:ident, $bit:expr) => {
            match val {
                RnAnimValue::Dim(d) => {
                    style.patch.$field = *d;
                    style.patch.present_visual_mask |= $bit;
                }
                _ => style.patch.present_visual_mask &= !$bit,
            }
        };
    }
    macro_rules! set_v_kw {
        ($field:ident, $bit:expr) => {
            match val {
                RnAnimValue::Keyword(k) => {
                    style.patch.$field = *k;
                    style.patch.present_visual_mask |= $bit;
                }
                _ => {
                    style.patch.$field = 0;
                    style.patch.present_visual_mask &= !$bit;
                }
            }
        };
    }
    macro_rules! set_l_dim {
        ($field:ident, $bit:expr) => {
            match val {
                RnAnimValue::Dim(d) => {
                    style.patch.$field = *d;
                    style.patch.present_layout_mask |= $bit;
                }
                _ => style.patch.present_layout_mask &= !$bit,
            }
        };
    }
    macro_rules! set_l_num {
        ($field:ident, $bit:expr) => {
            match val {
                RnAnimValue::Number(v) => {
                    style.patch.$field = *v;
                    style.patch.present_layout_mask |= $bit;
                }
                _ => style.patch.present_layout_mask &= !$bit,
            }
        };
    }
    macro_rules! set_l_kw {
        ($field:ident, $bit:expr) => {
            match val {
                RnAnimValue::Keyword(k) => {
                    style.patch.$field = *k;
                    style.patch.present_layout_mask |= $bit;
                }
                _ => style.patch.present_layout_mask &= !$bit,
            }
        };
    }

    match prop {
        // Visual
        P::Opacity => set_v_num!(opacity, NUC_RN_VISUAL_OPACITY),
        P::BackgroundColor => set_v_col!(background_color, NUC_RN_VISUAL_BACKGROUND_COLOR),
        P::BorderTopColor => set_v_col!(border_top_color, NUC_RN_VISUAL_BORDER_TOP_COLOR),
        P::BorderRightColor => set_v_col!(border_right_color, NUC_RN_VISUAL_BORDER_RIGHT_COLOR),
        P::BorderBottomColor => set_v_col!(border_bottom_color, NUC_RN_VISUAL_BORDER_BOTTOM_COLOR),
        P::BorderLeftColor => set_v_col!(border_left_color, NUC_RN_VISUAL_BORDER_LEFT_COLOR),
        P::BorderTopLeftRadius => set_v_dim!(border_top_left_radius, NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS),
        P::BorderTopRightRadius => set_v_dim!(border_top_right_radius, NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS),
        P::BorderBottomRightRadius => set_v_dim!(border_bottom_right_radius, NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS),
        P::BorderBottomLeftRadius => set_v_dim!(border_bottom_left_radius, NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS),
        P::TransformOrigin => match val {
            RnAnimValue::TransformOrigin(o) => {
                style.patch.transform_origin = *o;
                style.patch.present_visual_mask |= NUC_RN_VISUAL_TRANSFORM_ORIGIN;
            }
            _ => style.patch.present_visual_mask &= !NUC_RN_VISUAL_TRANSFORM_ORIGIN,
        },
        P::BoxShadow => match val {
            RnAnimValue::BoxShadows(s) if !s.is_empty() => {
                style.ensure_extras_mut().box_shadows = s.clone();
                style.patch.present_visual_mask |= NUC_RN_VISUAL_BOX_SHADOW;
            }
            _ => {
                if let Some(ex) = style.extras.as_deref_mut() {
                    ex.box_shadows = Box::new([]);
                }
                style.patch.present_visual_mask &= !NUC_RN_VISUAL_BOX_SHADOW;
            }
        },
        P::Filter => match val {
            RnAnimValue::Filters(f) if !f.is_empty() => {
                style.ensure_extras_mut().filters = f.clone();
                style.patch.present_visual_mask |= NUC_RN_VISUAL_FILTER;
            }
            _ => {
                if let Some(ex) = style.extras.as_deref_mut() {
                    ex.filters = Box::new([]);
                }
                style.patch.present_visual_mask &= !NUC_RN_VISUAL_FILTER;
            }
        },
        P::OutlineColor => set_v_col!(outline_color, NUC_RN_VISUAL_OUTLINE_COLOR),
        P::OutlineWidth => set_v_num!(outline_width, NUC_RN_VISUAL_OUTLINE_WIDTH),
        P::OutlineOffset => set_v_num!(outline_offset, NUC_RN_VISUAL_OUTLINE_OFFSET),
        P::AccentColor => set_v_col!(tint_color, NUC_RN_VISUAL_TINT_COLOR),
        P::BorderTopStyle => set_v_kw!(border_style, NUC_RN_VISUAL_BORDER_STYLE),
        P::OutlineStyle => set_v_kw!(outline_style, NUC_RN_VISUAL_OUTLINE_STYLE),
        P::PointerEvents => set_v_kw!(pointer_events, NUC_RN_VISUAL_POINTER_EVENTS),
        P::BackfaceVisibility => set_v_kw!(backface_visibility, NUC_RN_VISUAL_BACKFACE_VISIBILITY),
        P::ObjectFit => set_v_kw!(object_fit, NUC_RN_VISUAL_OBJECT_FIT),
        P::Visibility => set_v_kw!(visibility, NUC_RN_VISUAL_VISIBILITY),
        P::MixBlendMode => set_v_kw!(mix_blend_mode, NUC_RN_VISUAL_MIX_BLEND_MODE),
        // Layout
        P::Width => set_l_dim!(width, NUC_RN_LAYOUT_WIDTH),
        P::Height => set_l_dim!(height, NUC_RN_LAYOUT_HEIGHT),
        P::MinWidth => set_l_dim!(min_width, NUC_RN_LAYOUT_MIN_WIDTH),
        P::MinHeight => set_l_dim!(min_height, NUC_RN_LAYOUT_MIN_HEIGHT),
        P::MaxWidth => set_l_dim!(max_width, NUC_RN_LAYOUT_MAX_WIDTH),
        P::MaxHeight => set_l_dim!(max_height, NUC_RN_LAYOUT_MAX_HEIGHT),
        P::FlexBasis => set_l_dim!(flex_basis, NUC_RN_LAYOUT_FLEX_BASIS),
        P::RowGap => set_l_dim!(row_gap, NUC_RN_LAYOUT_ROW_GAP),
        P::ColumnGap => set_l_dim!(column_gap, NUC_RN_LAYOUT_COLUMN_GAP),
        P::PaddingTop => set_l_dim!(padding_top, NUC_RN_LAYOUT_PADDING_TOP),
        P::PaddingRight => set_l_dim!(padding_right, NUC_RN_LAYOUT_PADDING_RIGHT),
        P::PaddingBottom => set_l_dim!(padding_bottom, NUC_RN_LAYOUT_PADDING_BOTTOM),
        P::PaddingLeft => set_l_dim!(padding_left, NUC_RN_LAYOUT_PADDING_LEFT),
        P::MarginTop => set_l_dim!(margin_top, NUC_RN_LAYOUT_MARGIN_TOP),
        P::MarginRight => set_l_dim!(margin_right, NUC_RN_LAYOUT_MARGIN_RIGHT),
        P::MarginBottom => set_l_dim!(margin_bottom, NUC_RN_LAYOUT_MARGIN_BOTTOM),
        P::MarginLeft => set_l_dim!(margin_left, NUC_RN_LAYOUT_MARGIN_LEFT),
        P::Top => set_l_dim!(top, NUC_RN_LAYOUT_TOP),
        P::Right => set_l_dim!(right, NUC_RN_LAYOUT_RIGHT),
        P::Bottom => set_l_dim!(bottom, NUC_RN_LAYOUT_BOTTOM),
        P::Left => set_l_dim!(left, NUC_RN_LAYOUT_LEFT),
        P::FlexGrow => set_l_num!(flex_grow, NUC_RN_LAYOUT_FLEX_GROW),
        P::FlexShrink => set_l_num!(flex_shrink, NUC_RN_LAYOUT_FLEX_SHRINK),
        P::BorderTopWidth => set_l_num!(border_top_width, NUC_RN_LAYOUT_BORDER_TOP_WIDTH),
        P::BorderRightWidth => set_l_num!(border_right_width, NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH),
        P::BorderBottomWidth => set_l_num!(border_bottom_width, NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH),
        P::BorderLeftWidth => set_l_num!(border_left_width, NUC_RN_LAYOUT_BORDER_LEFT_WIDTH),
        P::Display => set_l_kw!(display, NUC_RN_LAYOUT_DISPLAY),
        P::Position => set_l_kw!(position, NUC_RN_LAYOUT_POSITION),
        P::FlexDirection => set_l_kw!(flex_direction, NUC_RN_LAYOUT_FLEX_DIRECTION),
        P::FlexWrap => set_l_kw!(flex_wrap, NUC_RN_LAYOUT_FLEX_WRAP),
        P::JustifyContent => set_l_kw!(justify_content, NUC_RN_LAYOUT_JUSTIFY_CONTENT),
        P::AlignItems => set_l_kw!(align_items, NUC_RN_LAYOUT_ALIGN_ITEMS),
        P::AlignSelf => set_l_kw!(align_self, NUC_RN_LAYOUT_ALIGN_SELF),
        P::AlignContent => set_l_kw!(align_content, NUC_RN_LAYOUT_ALIGN_CONTENT),
        P::OverflowX => set_l_kw!(overflow, NUC_RN_LAYOUT_OVERFLOW),
        P::Direction => set_l_kw!(direction, NUC_RN_LAYOUT_DIRECTION),
        P::ZIndex => match val {
            RnAnimValue::Int(z) => {
                style.patch.z_index = *z;
                style.patch.present_layout_mask |= NUC_RN_LAYOUT_Z_INDEX;
            }
            _ => style.patch.present_layout_mask &= !NUC_RN_LAYOUT_Z_INDEX,
        },
        P::BoxSizing => set_l_kw!(box_sizing, NUC_RN_LAYOUT_BOX_SIZING),
        // Text
        P::Color => match val {
            RnAnimValue::Color(c) => {
                style.patch.color = *c;
                style.patch.present_text_mask |= NUC_RN_TEXT_COLOR;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_COLOR,
        },
        P::FontSize => match val {
            RnAnimValue::Number(v) => {
                style.patch.font_size = *v;
                style.patch.present_text_mask |= NUC_RN_TEXT_FONT_SIZE;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_FONT_SIZE,
        },
        P::LineHeight => match val {
            RnAnimValue::Number(v) => {
                style.patch.line_height = *v;
                style.patch.present_text_mask |= NUC_RN_TEXT_LINE_HEIGHT;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_LINE_HEIGHT,
        },
        P::LetterSpacing => match val {
            RnAnimValue::Number(v) => {
                style.patch.letter_spacing = *v;
                style.patch.present_text_mask |= NUC_RN_TEXT_LETTER_SPACING;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_LETTER_SPACING,
        },
        P::TextDecorationColor => match val {
            RnAnimValue::Color(c) => {
                style.patch.text_decoration_color = *c;
                style.patch.present_text_mask |= NUC_RN_TEXT_TEXT_DECORATION_COLOR;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_TEXT_DECORATION_COLOR,
        },
        P::TextShadow => match val {
            RnAnimValue::TextShadow(s) => {
                style.patch.text_shadow = *s;
                style.patch.present_text_mask |= NUC_RN_TEXT_TEXT_SHADOW;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_TEXT_SHADOW,
        },
        P::FontWeight => match val {
            RnAnimValue::Uint16(w) => {
                style.patch.font_weight = *w;
                style.patch.present_text_mask |= NUC_RN_TEXT_FONT_WEIGHT;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_FONT_WEIGHT,
        },
        P::FontStyle => match val {
            RnAnimValue::Keyword(k) => {
                style.patch.font_style = *k;
                style.patch.present_text_mask |= NUC_RN_TEXT_FONT_STYLE;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_FONT_STYLE,
        },
        P::TextAlign => match val {
            RnAnimValue::Keyword(k) => {
                style.patch.text_align = *k;
                style.patch.present_text_mask |= NUC_RN_TEXT_TEXT_ALIGN;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_TEXT_ALIGN,
        },
        P::TextTransform => match val {
            RnAnimValue::Keyword(k) => {
                style.patch.text_transform = *k;
                style.patch.present_text_mask |= NUC_RN_TEXT_TEXT_TRANSFORM;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_TEXT_TRANSFORM,
        },
        P::TextDecorationLine => match val {
            RnAnimValue::Keyword(k) => {
                style.patch.text_decoration_line = *k;
                style.patch.present_text_mask |= NUC_RN_TEXT_TEXT_DECORATION_LINE;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_TEXT_DECORATION_LINE,
        },
        P::TextDecorationStyle => match val {
            RnAnimValue::Keyword(k) => {
                style.patch.text_decoration_style = *k;
                style.patch.present_text_mask |= NUC_RN_TEXT_TEXT_DECORATION_STYLE;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_TEXT_DECORATION_STYLE,
        },
        P::UserSelect => match val {
            RnAnimValue::Keyword(k) => {
                style.patch.user_select = *k;
                style.patch.present_text_mask |= NUC_RN_TEXT_USER_SELECT;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_USER_SELECT,
        },
        P::TextOverflow => match val {
            RnAnimValue::Keyword(k) => {
                style.patch.text_overflow = *k;
                style.patch.present_text_mask |= NUC_RN_TEXT_TEXT_OVERFLOW;
            }
            _ => style.patch.present_text_mask &= !NUC_RN_TEXT_TEXT_OVERFLOW,
        },
        _ => {}
    }
    false
}

/// Applies composed `TransformChannels` onto `style.extras.transforms` and `present_visual_mask`.
pub fn sync_transform_channels(channels: &TransformChannels, style: &mut ResolvedStyle) {
    let composed = channels.compose();
    if composed.is_empty() {
        if let Some(ex) = style.extras.as_deref_mut() {
            ex.transforms = Box::new([]);
        }
        style.patch.present_visual_mask &= !NUC_RN_VISUAL_TRANSFORM;
    } else {
        style.ensure_extras_mut().transforms = composed;
        style.patch.present_visual_mask |= NUC_RN_VISUAL_TRANSFORM;
    }
}

/// Converts an `RnAnimValue` into a `css_paint::StyleValue` for `css_motion::Transitions::change`.
/// Ensures `css_motion::interp::interpolable` matches RN's exact capabilities and enables
/// `css_motion`'s built-in velocity inheritance for springs (`Opacity`, `Translate`, `Scale`,
/// `Rotate`, layout lengths/numbers, and text metrics).
pub fn to_css_motion_value(prop: StyleProp, val: &RnAnimValue) -> StyleValue {
    match val {
        RnAnimValue::None => StyleValue::Null,
        RnAnimValue::Number(n) => {
            if matches!(
                prop,
                StyleProp::BorderTopWidth
                    | StyleProp::BorderRightWidth
                    | StyleProp::BorderBottomWidth
                    | StyleProp::BorderLeftWidth
            ) {
                StyleValue::Lengths(Arc::from([LengthValue::Pt(*n)]))
            } else {
                StyleValue::Number(*n)
            }
        }
        RnAnimValue::Color(argb) => argb_to_style_value(*argb),
        RnAnimValue::Dim(d) => match d.unit {
            NUC_RN_DIM_PT => {
                if prop.is_radius() {
                    StyleValue::Number(d.value)
                } else {
                    StyleValue::Lengths(Arc::from([LengthValue::Pt(d.value)]))
                }
            }
            NUC_RN_DIM_PERCENT => {
                if prop.is_radius() {
                    StyleValue::Pair(d.value, -1.0) // distinguish % radius from pt
                } else {
                    StyleValue::Lengths(Arc::from([LengthValue::Percent(d.value / 100.0)]))
                }
            }
            _ => StyleValue::Null,
        },
        RnAnimValue::Transforms(ops) => {
            let fns: Vec<Transform3Fn> = ops
                .iter()
                .map(|op| match op.kind {
                    NUC_RN_TRANSFORM_TRANSLATE => Transform3Fn::Translate(op.a, op.b, op.c),
                    NUC_RN_TRANSFORM_SCALE => Transform3Fn::Scale(op.a, op.b, op.c),
                    NUC_RN_TRANSFORM_ROTATE => Transform3Fn::Rotate(op.a, op.b, op.c, op.d),
                    NUC_RN_TRANSFORM_SKEW => Transform3Fn::Skew(op.a, op.b),
                    NUC_RN_TRANSFORM_PERSPECTIVE => Transform3Fn::Perspective(op.a),
                    _ => Transform3Fn::Translate(op.a, op.b, op.c),
                })
                .collect();
            StyleValue::Transform3(fns.into())
        }
        RnAnimValue::TransformOrigin(o) => {
            StyleValue::Numbers(Arc::from([o.x.value, o.y.value, o.z]))
        }
        RnAnimValue::BoxShadows(list) => {
            let shadows: Vec<Shadow> = list
                .iter()
                .map(|s| Shadow {
                    x: s.offset_x,
                    y: s.offset_y,
                    blur: s.blur_radius,
                    spread: s.spread_distance,
                    inset: s.inset != 0,
                    color: ColorValue::Color(argb_to_host_color(s.color)),
                })
                .collect();
            StyleValue::Shadows(shadows.into())
        }
        RnAnimValue::Filters(list) => {
            let filters: Vec<Filter> = list
                .iter()
                .map(|f| match f.kind {
                    NUC_RN_FILTER_BLUR => Filter::Blur(f.a),
                    NUC_RN_FILTER_BRIGHTNESS => Filter::Brightness(f.a),
                    NUC_RN_FILTER_CONTRAST => Filter::Contrast(f.a),
                    NUC_RN_FILTER_DROP_SHADOW => Filter::DropShadow {
                        x: f.a,
                        y: f.b,
                        blur: f.c,
                        color: ColorValue::Color(argb_to_host_color(f.color)),
                    },
                    NUC_RN_FILTER_GRAYSCALE => Filter::Grayscale(f.a),
                    NUC_RN_FILTER_HUE_ROTATE => Filter::HueRotate(f.a),
                    NUC_RN_FILTER_INVERT => Filter::Invert(f.a),
                    NUC_RN_FILTER_OPACITY => Filter::Opacity(f.a),
                    NUC_RN_FILTER_SATURATE => Filter::Saturate(f.a),
                    _ => Filter::Sepia(f.a),
                })
                .collect();
            StyleValue::Filters(filters.into())
        }
        RnAnimValue::TextShadow(ts) => {
            StyleValue::Numbers(Arc::from([ts.offset_x, ts.offset_y, ts.radius, ts.color as f32]))
        }
        RnAnimValue::Keyword(k) => StyleValue::Keyword(u16::from(*k)),
        RnAnimValue::Int(i) => StyleValue::Keyword((*i as u16).wrapping_add(1)),
        RnAnimValue::Uint16(w) => StyleValue::Keyword(*w),
    }
}

/// Deterministic 32-bit FNV-1a token for any `RnAnimValue`, used to give discrete
/// transitions stable identities across commits (e.g. reversal detection before 50%).
pub fn discrete_token(val: &RnAnimValue) -> i32 {
    const FNV_OFFSET: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;

    struct Hasher(u64);
    impl Hasher {
        fn write_bytes(&mut self, bytes: &[u8]) {
            for &b in bytes {
                self.0 ^= u64::from(b);
                self.0 = self.0.wrapping_mul(FNV_PRIME);
            }
        }
        fn write_u8(&mut self, v: u8) {
            self.write_bytes(&[v]);
        }
        fn write_u16(&mut self, v: u16) {
            self.write_bytes(&v.to_le_bytes());
        }
        fn write_u32(&mut self, v: u32) {
            self.write_bytes(&v.to_le_bytes());
        }
        fn write_i32(&mut self, v: i32) {
            self.write_bytes(&v.to_le_bytes());
        }
        fn write_f32(&mut self, v: f32) {
            // Normalize -0.0 to +0.0 so equal float values hash identically.
            let norm = if v == 0.0 { 0.0f32 } else { v };
            self.write_u32(norm.to_bits());
        }
        fn write_dim(&mut self, d: NucRnDim) {
            self.write_u8(d.unit);
            self.write_f32(d.value);
        }
    }

    let mut h = Hasher(FNV_OFFSET);
    match val {
        RnAnimValue::None => h.write_u8(0),
        RnAnimValue::Number(v) => {
            h.write_u8(1);
            h.write_f32(*v);
        }
        RnAnimValue::Color(c) => {
            h.write_u8(2);
            h.write_u32(*c);
        }
        RnAnimValue::Dim(d) => {
            h.write_u8(3);
            h.write_dim(*d);
        }
        RnAnimValue::Transforms(ops) => {
            h.write_u8(4);
            h.write_u32(ops.len() as u32);
            for op in ops {
                h.write_u8(op.kind);
                h.write_u8(op.x_unit);
                h.write_u8(op.y_unit);
                h.write_f32(op.a);
                h.write_f32(op.b);
                h.write_f32(op.c);
                h.write_f32(op.d);
            }
        }
        RnAnimValue::TransformOrigin(o) => {
            h.write_u8(5);
            h.write_dim(o.x);
            h.write_dim(o.y);
            h.write_f32(o.z);
        }
        RnAnimValue::BoxShadows(list) => {
            h.write_u8(6);
            h.write_u32(list.len() as u32);
            for s in list {
                h.write_f32(s.offset_x);
                h.write_f32(s.offset_y);
                h.write_f32(s.blur_radius);
                h.write_f32(s.spread_distance);
                h.write_u32(s.color);
                h.write_u8(s.inset);
            }
        }
        RnAnimValue::Filters(list) => {
            h.write_u8(7);
            h.write_u32(list.len() as u32);
            for f in list {
                h.write_u8(f.kind);
                h.write_f32(f.a);
                h.write_f32(f.b);
                h.write_f32(f.c);
                h.write_u32(f.color);
            }
        }
        RnAnimValue::TextShadow(ts) => {
            h.write_u8(8);
            h.write_f32(ts.offset_x);
            h.write_f32(ts.offset_y);
            h.write_f32(ts.radius);
            h.write_u32(ts.color);
        }
        RnAnimValue::Keyword(k) => {
            h.write_u8(9);
            h.write_u8(*k);
        }
        RnAnimValue::Int(i) => {
            h.write_u8(10);
            h.write_i32(*i);
        }
        RnAnimValue::Uint16(w) => {
            h.write_u8(11);
            h.write_u16(*w);
        }
    }
    ((h.0 ^ (h.0 >> 32)) as u32) as i32
}

/// Checks whether two `RnAnimValue`s can be smoothly interpolated in RN without mixed `calc()`.
pub fn rn_interpolable(prop: StyleProp, a: &RnAnimValue, b: &RnAnimValue) -> bool {
    use StyleProp as P;
    match prop {
        P::Opacity
        | P::OutlineWidth
        | P::OutlineOffset
        | P::FlexGrow
        | P::FlexShrink
        | P::BorderTopWidth
        | P::BorderRightWidth
        | P::BorderBottomWidth
        | P::BorderLeftWidth => {
            matches!(a, RnAnimValue::None | RnAnimValue::Number(_))
                && matches!(b, RnAnimValue::None | RnAnimValue::Number(_))
        }
        P::Perspective | P::FontSize | P::LineHeight | P::LetterSpacing => {
            matches!((a, b), (RnAnimValue::Number(_), RnAnimValue::Number(_)))
        }
        P::BackgroundColor
        | P::BorderTopColor
        | P::BorderRightColor
        | P::BorderBottomColor
        | P::BorderLeftColor
        | P::OutlineColor
        | P::AccentColor
        | P::Color
        | P::TextDecorationColor => {
            matches!(a, RnAnimValue::None | RnAnimValue::Color(_))
                && matches!(b, RnAnimValue::None | RnAnimValue::Color(_))
        }
        p if p.is_radius() => dims_interpolable(dim_or_zero(a), dim_or_zero(b)),
        P::Width
        | P::Height
        | P::MinWidth
        | P::MinHeight
        | P::MaxWidth
        | P::MaxHeight
        | P::FlexBasis
        | P::RowGap
        | P::ColumnGap
        | P::PaddingTop
        | P::PaddingRight
        | P::PaddingBottom
        | P::PaddingLeft
        | P::MarginTop
        | P::MarginRight
        | P::MarginBottom
        | P::MarginLeft
        | P::Top
        | P::Right
        | P::Bottom
        | P::Left => {
            let da = match a {
                RnAnimValue::Dim(d) => Some(*d),
                RnAnimValue::None if zero_default_layout_prop(prop) => Some(NucRnDim::pt(0.0)),
                _ => None,
            };
            let db = match b {
                RnAnimValue::Dim(d) => Some(*d),
                RnAnimValue::None if zero_default_layout_prop(prop) => Some(NucRnDim::pt(0.0)),
                _ => None,
            };
            match (da, db) {
                (Some(x), Some(y)) => dims_interpolable(x, y),
                _ => false,
            }
        }
        P::Translate | P::Rotate | P::Scale | P::Transform => {
            if !(matches!(a, RnAnimValue::None | RnAnimValue::Transforms(_))
                && matches!(b, RnAnimValue::None | RnAnimValue::Transforms(_)))
            {
                return false;
            }
            let oa = match a {
                RnAnimValue::Transforms(v) => &v[..],
                _ => &[],
            };
            let ob = match b {
                RnAnimValue::Transforms(v) => &v[..],
                _ => &[],
            };
            if let Some((pa, pb)) = pair_with_identities(oa, ob)
                && try_lerp_pairwise(&pa, &pb, 0.5).is_some()
            {
                return true;
            }
            // Matrix fallback cannot convert non-zero percentage translates without box dimensions.
            !has_nonzero_percent_translate(oa) && !has_nonzero_percent_translate(ob)
        }
        P::Visibility => {
            matches!(a, RnAnimValue::None | RnAnimValue::Keyword(_))
                && matches!(b, RnAnimValue::None | RnAnimValue::Keyword(_))
        }
        P::TransformOrigin => match (a, b) {
            (RnAnimValue::TransformOrigin(x), RnAnimValue::TransformOrigin(y)) => {
                dims_interpolable(x.x, y.x) && dims_interpolable(x.y, y.y)
            }
            _ => false,
        },
        P::BoxShadow => match (a, b) {
            (RnAnimValue::BoxShadows(x), RnAnimValue::BoxShadows(y)) => {
                x.iter().zip(y.iter()).all(|(l, r)| l.inset == r.inset)
            }
            (RnAnimValue::None, RnAnimValue::BoxShadows(_))
            | (RnAnimValue::BoxShadows(_), RnAnimValue::None) => true,
            _ => false,
        },
        P::Filter => match (a, b) {
            (RnAnimValue::Filters(x), RnAnimValue::Filters(y)) => {
                x.iter().zip(y.iter()).all(|(l, r)| l.kind == r.kind)
            }
            (RnAnimValue::None, RnAnimValue::Filters(_))
            | (RnAnimValue::Filters(_), RnAnimValue::None) => true,
            _ => false,
        },
        P::TextShadow => matches!(
            (a, b),
            (RnAnimValue::TextShadow(_), RnAnimValue::TextShadow(_))
                | (RnAnimValue::None, RnAnimValue::TextShadow(_))
                | (RnAnimValue::TextShadow(_), RnAnimValue::None)
        ),
        _ => false,
    }
}

fn zero_default_layout_prop(prop: StyleProp) -> bool {
    matches!(
        prop,
        StyleProp::PaddingTop
            | StyleProp::PaddingRight
            | StyleProp::PaddingBottom
            | StyleProp::PaddingLeft
            | StyleProp::MarginTop
            | StyleProp::MarginRight
            | StyleProp::MarginBottom
            | StyleProp::MarginLeft
            | StyleProp::RowGap
            | StyleProp::ColumnGap
    )
}

fn non_negative_dim_prop(prop: StyleProp) -> bool {
    prop.is_radius()
        || matches!(
            prop,
            StyleProp::Width
                | StyleProp::Height
                | StyleProp::MinWidth
                | StyleProp::MinHeight
                | StyleProp::MaxWidth
                | StyleProp::MaxHeight
                | StyleProp::FlexBasis
                | StyleProp::RowGap
                | StyleProp::ColumnGap
                | StyleProp::PaddingTop
                | StyleProp::PaddingRight
                | StyleProp::PaddingBottom
                | StyleProp::PaddingLeft
        )
}

fn dim_or_zero(v: &RnAnimValue) -> NucRnDim {
    match v {
        RnAnimValue::Dim(d) => *d,
        _ => NucRnDim::pt(0.0),
    }
}

fn dims_interpolable(a: NucRnDim, b: NucRnDim) -> bool {
    match (a.unit, b.unit) {
        (NUC_RN_DIM_PT, NUC_RN_DIM_PT) | (NUC_RN_DIM_PERCENT, NUC_RN_DIM_PERCENT) => true,
        (NUC_RN_DIM_PT, NUC_RN_DIM_PERCENT) => a.value == 0.0,
        (NUC_RN_DIM_PERCENT, NUC_RN_DIM_PT) => b.value == 0.0,
        _ => false,
    }
}

fn lerp_f64(a: f32, b: f32, p: f64) -> f32 {
    (f64::from(a) + (f64::from(b) - f64::from(a)) * p) as f32
}

fn lerp_dim(a: NucRnDim, b: NucRnDim, p: f64, non_negative: bool) -> NucRnDim {
    let (unit, va, vb) = match (a.unit, b.unit) {
        (NUC_RN_DIM_PT, NUC_RN_DIM_PT) => (NUC_RN_DIM_PT, a.value, b.value),
        (NUC_RN_DIM_PERCENT, NUC_RN_DIM_PERCENT) => (NUC_RN_DIM_PERCENT, a.value, b.value),
        (NUC_RN_DIM_PT, NUC_RN_DIM_PERCENT) if a.value == 0.0 => {
            (NUC_RN_DIM_PERCENT, 0.0, b.value)
        }
        (NUC_RN_DIM_PERCENT, NUC_RN_DIM_PT) if b.value == 0.0 => {
            (NUC_RN_DIM_PERCENT, a.value, 0.0)
        }
        _ => return if p < 0.5 { a } else { b },
    };
    let v = lerp_f64(va, vb, p);
    NucRnDim {
        value: if non_negative { v.max(0.0) } else { v },
        unit,
        _pad: [0; 3],
    }
}

/// Premultiplied sRGB interpolation of packed `0xAARRGGBB` colors (CSS Color 4 §12).
pub fn lerp_argb_premultiplied(a: u32, b: u32, p: f64) -> u32 {
    let a0 = f64::from((a >> 24) & 0xFF) / 255.0;
    let r0 = f64::from((a >> 16) & 0xFF) / 255.0;
    let g0 = f64::from((a >> 8) & 0xFF) / 255.0;
    let b0 = f64::from(a & 0xFF) / 255.0;

    let a1 = f64::from((b >> 24) & 0xFF) / 255.0;
    let r1 = f64::from((b >> 16) & 0xFF) / 255.0;
    let g1 = f64::from((b >> 8) & 0xFF) / 255.0;
    let b1 = f64::from(b & 0xFF) / 255.0;

    let alpha = (a0 + (a1 - a0) * p).clamp(0.0, 1.0);
    if alpha <= 1e-6 {
        return 0;
    }
    let pr = r0 * a0 + (r1 * a1 - r0 * a0) * p;
    let pg = g0 * a0 + (g1 * a1 - g0 * a0) * p;
    let pb = b0 * a0 + (b1 * a1 - b0 * a0) * p;

    let out_a = (alpha * 255.0).round().clamp(0.0, 255.0) as u32;
    let out_r = ((pr / alpha) * 255.0).round().clamp(0.0, 255.0) as u32;
    let out_g = ((pg / alpha) * 255.0).round().clamp(0.0, 255.0) as u32;
    let out_b = ((pb / alpha) * 255.0).round().clamp(0.0, 255.0) as u32;
    (out_a << 24) | (out_r << 16) | (out_g << 8) | out_b
}

/// Interpolates `prop` between `from` and `to` at easing output `p` (which may overshoot for springs).
pub fn interpolate(
    prop: StyleProp,
    from: &RnAnimValue,
    to: &RnAnimValue,
    p: f64,
) -> RnAnimValue {
    if p == 0.0 {
        return from.clone();
    }
    if p == 1.0 {
        return to.clone();
    }
    if !rn_interpolable(prop, from, to) {
        return if p < 0.5 { from.clone() } else { to.clone() };
    }

    use StyleProp as P;
    match prop {
        P::Opacity => {
            let a = match from { RnAnimValue::Number(v) => *v, _ => 1.0 };
            let b = match to { RnAnimValue::Number(v) => *v, _ => 1.0 };
            RnAnimValue::Number(lerp_f64(a, b, p).clamp(0.0, 1.0))
        }
        P::OutlineWidth
        | P::FlexGrow
        | P::FlexShrink
        | P::BorderTopWidth
        | P::BorderRightWidth
        | P::BorderBottomWidth
        | P::BorderLeftWidth
        | P::FontSize
        | P::LineHeight => {
            let a = match from { RnAnimValue::Number(v) => *v, _ => 0.0 };
            let b = match to { RnAnimValue::Number(v) => *v, _ => 0.0 };
            RnAnimValue::Number(lerp_f64(a, b, p).max(0.0))
        }
        P::Perspective => {
            let a = match from { RnAnimValue::Number(v) => *v, _ => 0.0 };
            let b = match to { RnAnimValue::Number(v) => *v, _ => 0.0 };
            RnAnimValue::Number(lerp_f64(a, b, p).max(1.0))
        }
        P::OutlineOffset | P::LetterSpacing => {
            let a = match from { RnAnimValue::Number(v) => *v, _ => 0.0 };
            let b = match to { RnAnimValue::Number(v) => *v, _ => 0.0 };
            RnAnimValue::Number(lerp_f64(a, b, p))
        }
        P::BackgroundColor
        | P::BorderTopColor
        | P::BorderRightColor
        | P::BorderBottomColor
        | P::BorderLeftColor
        | P::OutlineColor
        | P::AccentColor
        | P::Color
        | P::TextDecorationColor => {
            let a = match from { RnAnimValue::Color(c) => *c, _ => 0 };
            let b = match to { RnAnimValue::Color(c) => *c, _ => 0 };
            RnAnimValue::Color(lerp_argb_premultiplied(a, b, p))
        }
        prop if prop.is_radius()
            || matches!(
                prop,
                P::Width
                    | P::Height
                    | P::MinWidth
                    | P::MinHeight
                    | P::MaxWidth
                    | P::MaxHeight
                    | P::FlexBasis
                    | P::RowGap
                    | P::ColumnGap
                    | P::PaddingTop
                    | P::PaddingRight
                    | P::PaddingBottom
                    | P::PaddingLeft
                    | P::MarginTop
                    | P::MarginRight
                    | P::MarginBottom
                    | P::MarginLeft
                    | P::Top
                    | P::Right
                    | P::Bottom
                    | P::Left
            ) =>
        {
            let da = dim_or_zero(from);
            let db = dim_or_zero(to);
            RnAnimValue::Dim(lerp_dim(da, db, p, non_negative_dim_prop(prop)))
        }
        P::Translate | P::Rotate | P::Scale | P::Transform => {
            let a = match from { RnAnimValue::Transforms(v) => &v[..], _ => &[] };
            let b = match to { RnAnimValue::Transforms(v) => &v[..], _ => &[] };
            RnAnimValue::Transforms(lerp_transforms(a, b, p))
        }
        P::TransformOrigin => match (from, to) {
            (RnAnimValue::TransformOrigin(a), RnAnimValue::TransformOrigin(b)) => {
                RnAnimValue::TransformOrigin(NucRnTransformOrigin {
                    x: lerp_dim(a.x, b.x, p, false),
                    y: lerp_dim(a.y, b.y, p, false),
                    z: lerp_f64(a.z, b.z, p),
                    _pad: 0,
                })
            }
            _ => if p < 0.5 { from.clone() } else { to.clone() },
        },
        P::BoxShadow => {
            let a = match from { RnAnimValue::BoxShadows(v) => &v[..], _ => &[] };
            let b = match to { RnAnimValue::BoxShadows(v) => &v[..], _ => &[] };
            RnAnimValue::BoxShadows(lerp_shadows(a, b, p))
        }
        P::Filter => {
            let a = match from { RnAnimValue::Filters(v) => &v[..], _ => &[] };
            let b = match to { RnAnimValue::Filters(v) => &v[..], _ => &[] };
            RnAnimValue::Filters(lerp_filters(a, b, p))
        }
        P::TextShadow => {
            let zero = NucRnTextShadow {
                offset_x: 0.0,
                offset_y: 0.0,
                radius: 0.0,
                color: 0,
            };
            let a = match from { RnAnimValue::TextShadow(s) => *s, _ => zero };
            let b = match to { RnAnimValue::TextShadow(s) => *s, _ => zero };
            RnAnimValue::TextShadow(NucRnTextShadow {
                offset_x: lerp_f64(a.offset_x, b.offset_x, p),
                offset_y: lerp_f64(a.offset_y, b.offset_y, p),
                radius: lerp_f64(a.radius, b.radius, p).max(0.0),
                color: lerp_argb_premultiplied(a.color, b.color, p),
            })
        }
        P::Visibility => {
            // CSS Transitions 1 §7.1: `visibility` is `visible` for all p in (0, 1);
            // `hidden` only at the endpoint (p <= 0 when from==hidden, p >= 1 when to==hidden).
            let a_hidden = matches!(from, RnAnimValue::Keyword(NUC_RN_VISIBILITY_HIDDEN));
            let b_hidden = matches!(to, RnAnimValue::Keyword(NUC_RN_VISIBILITY_HIDDEN));
            if a_hidden == b_hidden {
                to.clone()
            } else if p <= 0.0 {
                from.clone()
            } else if p >= 1.0 {
                to.clone()
            } else {
                RnAnimValue::Keyword(NUC_RN_VISIBILITY_VISIBLE)
            }
        }
        _ => if p < 0.5 { from.clone() } else { to.clone() },
    }
}

/// Composes a keyframe `frame` over `base` according to `animation-composition`.
pub fn compose_rn(
    prop: StyleProp,
    base: &RnAnimValue,
    frame: &RnAnimValue,
    mode: Composition,
) -> RnAnimValue {
    let accumulate = match mode {
        Composition::Add => false,
        Composition::Accumulate => true,
        _ => return frame.clone(),
    };
    use StyleProp as P;
    if matches!(base, RnAnimValue::None) {
        if prop == P::Opacity
            && let RnAnimValue::Number(v) = frame
        {
            return RnAnimValue::Number((1.0 + v).clamp(0.0, 1.0));
        }
        return frame.clone();
    }
    match (base, frame) {
        (RnAnimValue::Number(a), RnAnimValue::Number(b)) => {
            let sum = a + b;
            RnAnimValue::Number(if prop == P::Opacity {
                sum.clamp(0.0, 1.0)
            } else {
                sum
            })
        }
        (RnAnimValue::Color(a), RnAnimValue::Color(b)) => {
            let aa = ((a >> 24) & 0xFF).saturating_add((b >> 24) & 0xFF).min(255);
            let rr = ((a >> 16) & 0xFF).saturating_add((b >> 16) & 0xFF).min(255);
            let gg = ((a >> 8) & 0xFF).saturating_add((b >> 8) & 0xFF).min(255);
            let bb = (a & 0xFF).saturating_add(b & 0xFF).min(255);
            RnAnimValue::Color((aa << 24) | (rr << 16) | (gg << 8) | bb)
        }
        (RnAnimValue::Dim(a), RnAnimValue::Dim(b)) if dims_interpolable(*a, *b) => {
            let unit = if a.unit == b.unit {
                a.unit
            } else if a.value == 0.0 {
                b.unit
            } else {
                a.unit
            };
            let v = a.value + b.value;
            RnAnimValue::Dim(NucRnDim {
                value: if non_negative_dim_prop(prop) { v.max(0.0) } else { v },
                unit,
                _pad: [0; 3],
            })
        }
        (RnAnimValue::Transforms(a), RnAnimValue::Transforms(b)) => {
            RnAnimValue::Transforms(compose_transforms(a, b, accumulate))
        }
        (RnAnimValue::BoxShadows(a), RnAnimValue::BoxShadows(b)) => {
            if accumulate && a.iter().zip(b.iter()).all(|(x, y)| x.inset == y.inset) {
                let n = a.len().max(b.len());
                let out: Vec<NucRnBoxShadow> = (0..n)
                    .map(|i| match (a.get(i), b.get(i)) {
                        (Some(x), Some(y)) => NucRnBoxShadow {
                            offset_x: x.offset_x + y.offset_x,
                            offset_y: x.offset_y + y.offset_y,
                            blur_radius: (x.blur_radius + y.blur_radius).max(0.0),
                            spread_distance: x.spread_distance + y.spread_distance,
                            color: add_argb(x.color, y.color),
                            inset: x.inset,
                            _pad: [0; 3],
                        },
                        (Some(s), None) | (None, Some(s)) => *s,
                        (None, None) => unreachable!(),
                    })
                    .collect();
                RnAnimValue::BoxShadows(out.into_boxed_slice())
            } else {
                let mut out = Vec::with_capacity(a.len() + b.len());
                out.extend_from_slice(a);
                out.extend_from_slice(b);
                RnAnimValue::BoxShadows(out.into_boxed_slice())
            }
        }
        (RnAnimValue::Filters(a), RnAnimValue::Filters(b)) => {
            if accumulate && a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.kind == y.kind) {
                let out: Vec<NucRnFilterOp> = a
                    .iter()
                    .zip(b.iter())
                    .map(|(x, y)| accumulate_filter(*x, *y))
                    .collect();
                RnAnimValue::Filters(out.into_boxed_slice())
            } else {
                let mut out = Vec::with_capacity(a.len() + b.len());
                out.extend_from_slice(a);
                out.extend_from_slice(b);
                RnAnimValue::Filters(out.into_boxed_slice())
            }
        }
        _ => frame.clone(),
    }
}

/// Computes velocity share (normalized velocity per unit new distance) when a spring transition
/// on `StyleProp::Transform` interrupts an existing transition in flight.
pub fn transform_spring_velocity_share(
    old_from: &RnAnimValue,
    old_to: &RnAnimValue,
    cur: &RnAnimValue,
    new_to: &RnAnimValue,
    old_rate: f64,
) -> f64 {
    if old_rate == 0.0 || !old_rate.is_finite() {
        return 0.0;
    }
    let (
        RnAnimValue::Transforms(of),
        RnAnimValue::Transforms(ot),
        RnAnimValue::Transforms(cf),
        RnAnimValue::Transforms(nt),
    ) = (old_from, old_to, cur, new_to)
    else {
        return 0.0;
    };
    let Some(old_c) = simple_transform_components(of, ot) else {
        return 0.0;
    };
    let Some(new_c) = simple_transform_components(cf, nt) else {
        return 0.0;
    };
    if old_c.len() != new_c.len() {
        return 0.0;
    }
    let mut max_share = 0.0f64;
    for ((oa, ob), (na, nb)) in old_c.iter().zip(new_c.iter()) {
        let new_dist = nb - na;
        if new_dist.abs() > 1e-6 {
            let vel = (ob - oa) * old_rate;
            let share = vel / new_dist;
            if share.is_finite() && share.abs() > max_share.abs() {
                max_share = share;
            }
        }
    }
    max_share
}

fn simple_transform_components(
    a: &[NucRnTransformOp],
    b: &[NucRnTransformOp],
) -> Option<Vec<(f64, f64)>> {
    let (pa, pb) = pair_with_identities(a, b)?;
    let mut out = Vec::new();
    for (x, y) in pa.iter().zip(pb.iter()) {
        if x.kind != y.kind {
            return None;
        }
        match x.kind {
            NUC_RN_TRANSFORM_TRANSLATE => {
                if (x.x_unit == y.x_unit || x.a == 0.0 || y.a == 0.0)
                    && (x.y_unit == y.y_unit || x.b == 0.0 || y.b == 0.0)
                {
                    out.push((f64::from(x.a), f64::from(y.a)));
                    out.push((f64::from(x.b), f64::from(y.b)));
                    out.push((f64::from(x.c), f64::from(y.c)));
                } else {
                    return None;
                }
            }
            NUC_RN_TRANSFORM_SCALE => {
                out.push((f64::from(x.a), f64::from(y.a)));
                out.push((f64::from(x.b), f64::from(y.b)));
                out.push((f64::from(x.c), f64::from(y.c)));
            }
            NUC_RN_TRANSFORM_ROTATE => {
                out.push((f64::from(x.d), f64::from(y.d)));
            }
            NUC_RN_TRANSFORM_SKEW => {
                out.push((f64::from(x.a), f64::from(y.a)));
                out.push((f64::from(x.b), f64::from(y.b)));
            }
            _ => return None,
        }
    }
    Some(out)
}

fn add_argb(a: u32, b: u32) -> u32 {
    let aa = ((a >> 24) & 0xFF).saturating_add((b >> 24) & 0xFF).min(255);
    let rr = ((a >> 16) & 0xFF).saturating_add((b >> 16) & 0xFF).min(255);
    let gg = ((a >> 8) & 0xFF).saturating_add((b >> 8) & 0xFF).min(255);
    let bb = (a & 0xFF).saturating_add(b & 0xFF).min(255);
    (aa << 24) | (rr << 16) | (gg << 8) | bb
}

fn argb_to_host_color(argb: u32) -> HostColor {
    HostColor::Rgba {
        a: ((argb >> 24) & 0xFF) as u8,
        r: ((argb >> 16) & 0xFF) as u8,
        g: ((argb >> 8) & 0xFF) as u8,
        b: (argb & 0xFF) as u8,
    }
}

fn argb_to_style_value(argb: u32) -> StyleValue {
    StyleValue::Rgba {
        a: ((argb >> 24) & 0xFF) as u8,
        r: ((argb >> 16) & 0xFF) as u8,
        g: ((argb >> 8) & 0xFF) as u8,
        b: (argb & 0xFF) as u8,
    }
}

fn lerp_shadows(a: &[NucRnBoxShadow], b: &[NucRnBoxShadow], p: f64) -> Box<[NucRnBoxShadow]> {
    let n = a.len().max(b.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (x, y) = match (a.get(i), b.get(i)) {
            (Some(x), Some(y)) => (*x, *y),
            (Some(x), None) => (
                *x,
                NucRnBoxShadow {
                    offset_x: 0.0,
                    offset_y: 0.0,
                    blur_radius: 0.0,
                    spread_distance: 0.0,
                    color: 0,
                    inset: x.inset,
                    _pad: [0; 3],
                },
            ),
            (None, Some(y)) => (
                NucRnBoxShadow {
                    offset_x: 0.0,
                    offset_y: 0.0,
                    blur_radius: 0.0,
                    spread_distance: 0.0,
                    color: 0,
                    inset: y.inset,
                    _pad: [0; 3],
                },
                *y,
            ),
            (None, None) => unreachable!(),
        };
        out.push(NucRnBoxShadow {
            offset_x: lerp_f64(x.offset_x, y.offset_x, p),
            offset_y: lerp_f64(x.offset_y, y.offset_y, p),
            blur_radius: lerp_f64(x.blur_radius, y.blur_radius, p).max(0.0),
            spread_distance: lerp_f64(x.spread_distance, y.spread_distance, p),
            color: lerp_argb_premultiplied(x.color, y.color, p),
            inset: x.inset,
            _pad: [0; 3],
        });
    }
    out.into_boxed_slice()
}

fn identity_filter(kind: u8) -> NucRnFilterOp {
    let a = match kind {
        NUC_RN_FILTER_BRIGHTNESS
        | NUC_RN_FILTER_CONTRAST
        | NUC_RN_FILTER_OPACITY
        | NUC_RN_FILTER_SATURATE => 1.0,
        _ => 0.0,
    };
    NucRnFilterOp {
        kind,
        _pad: [0; 3],
        a,
        b: 0.0,
        c: 0.0,
        color: 0,
    }
}

fn lerp_filters(a: &[NucRnFilterOp], b: &[NucRnFilterOp], p: f64) -> Box<[NucRnFilterOp]> {
    let n = a.len().max(b.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (x, y) = match (a.get(i), b.get(i)) {
            (Some(x), Some(y)) => (*x, *y),
            (Some(x), None) => (*x, identity_filter(x.kind)),
            (None, Some(y)) => (identity_filter(y.kind), *y),
            (None, None) => unreachable!(),
        };
        let mut op = NucRnFilterOp {
            kind: x.kind,
            _pad: [0; 3],
            a: lerp_f64(x.a, y.a, p),
            b: lerp_f64(x.b, y.b, p),
            c: lerp_f64(x.c, y.c, p),
            color: lerp_argb_premultiplied(x.color, y.color, p),
        };
        match op.kind {
            NUC_RN_FILTER_BLUR => op.a = op.a.max(0.0),
            NUC_RN_FILTER_BRIGHTNESS | NUC_RN_FILTER_CONTRAST | NUC_RN_FILTER_SATURATE => {
                op.a = op.a.max(0.0);
            }
            NUC_RN_FILTER_GRAYSCALE
            | NUC_RN_FILTER_INVERT
            | NUC_RN_FILTER_OPACITY
            | NUC_RN_FILTER_SEPIA => {
                op.a = op.a.clamp(0.0, 1.0);
            }
            NUC_RN_FILTER_DROP_SHADOW => {
                op.c = op.c.max(0.0);
            }
            _ => {}
        }
        out.push(op);
    }
    out.into_boxed_slice()
}

fn accumulate_filter(x: NucRnFilterOp, y: NucRnFilterOp) -> NucRnFilterOp {
    match x.kind {
        NUC_RN_FILTER_BLUR => NucRnFilterOp { a: (x.a + y.a).max(0.0), ..x },
        NUC_RN_FILTER_BRIGHTNESS | NUC_RN_FILTER_CONTRAST | NUC_RN_FILTER_SATURATE => {
            NucRnFilterOp { a: (x.a + y.a - 1.0).max(0.0), ..x }
        }
        NUC_RN_FILTER_OPACITY => {
            NucRnFilterOp { a: (x.a + y.a - 1.0).clamp(0.0, 1.0), ..x }
        }
        NUC_RN_FILTER_GRAYSCALE | NUC_RN_FILTER_INVERT | NUC_RN_FILTER_SEPIA => {
            NucRnFilterOp { a: (x.a + y.a).clamp(0.0, 1.0), ..x }
        }
        NUC_RN_FILTER_HUE_ROTATE => NucRnFilterOp { a: x.a + y.a, ..x },
        NUC_RN_FILTER_DROP_SHADOW => NucRnFilterOp {
            a: x.a + y.a,
            b: x.b + y.b,
            c: (x.c + y.c).max(0.0),
            color: add_argb(x.color, y.color),
            ..x
        },
        _ => y,
    }
}

fn compose_transforms(
    a: &[NucRnTransformOp],
    b: &[NucRnTransformOp],
    accumulate: bool,
) -> Box<[NucRnTransformOp]> {
    if accumulate && a.len() == b.len() {
        let mut pairs = Vec::with_capacity(a.len());
        let mut ok = true;
        for (x, y) in a.iter().zip(b.iter()) {
            if x.kind != y.kind {
                ok = false;
                break;
            }
            match x.kind {
                NUC_RN_TRANSFORM_TRANSLATE
                    if (x.x_unit == y.x_unit || x.a == 0.0 || y.a == 0.0)
                        && (x.y_unit == y.y_unit || x.b == 0.0 || y.b == 0.0) =>
                {
                    pairs.push(NucRnTransformOp {
                        kind: NUC_RN_TRANSFORM_TRANSLATE,
                        x_unit: if x.a == 0.0 { y.x_unit } else { x.x_unit },
                        y_unit: if x.b == 0.0 { y.y_unit } else { x.y_unit },
                        _pad: 0,
                        a: x.a + y.a,
                        b: x.b + y.b,
                        c: x.c + y.c,
                        d: 0.0,
                    });
                }
                NUC_RN_TRANSFORM_SCALE => pairs.push(NucRnTransformOp {
                    kind: NUC_RN_TRANSFORM_SCALE,
                    x_unit: 0,
                    y_unit: 0,
                    _pad: 0,
                    a: x.a + y.a - 1.0,
                    b: x.b + y.b - 1.0,
                    c: x.c + y.c - 1.0,
                    d: 0.0,
                }),
                NUC_RN_TRANSFORM_ROTATE
                    if x.a == y.a && x.b == y.b && x.c == y.c =>
                {
                    pairs.push(NucRnTransformOp { d: x.d + y.d, ..*x });
                }
                NUC_RN_TRANSFORM_SKEW => pairs.push(NucRnTransformOp {
                    a: x.a + y.a,
                    b: x.b + y.b,
                    ..*x
                }),
                NUC_RN_TRANSFORM_PERSPECTIVE => {
                    pairs.push(NucRnTransformOp { a: x.a + y.a, ..*x });
                }
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            return pairs.into_boxed_slice();
        }
    }
    if let ([x], [y]) = (a, b)
        && x.kind == y.kind
    {
        match x.kind {
            NUC_RN_TRANSFORM_TRANSLATE
                if (x.x_unit == y.x_unit || x.a == 0.0 || y.a == 0.0)
                    && (x.y_unit == y.y_unit || x.b == 0.0 || y.b == 0.0) =>
            {
                return Box::from([NucRnTransformOp {
                    kind: NUC_RN_TRANSFORM_TRANSLATE,
                    x_unit: if x.a == 0.0 { y.x_unit } else { x.x_unit },
                    y_unit: if x.b == 0.0 { y.y_unit } else { x.y_unit },
                    _pad: 0,
                    a: x.a + y.a,
                    b: x.b + y.b,
                    c: x.c + y.c,
                    d: 0.0,
                }]);
            }
            NUC_RN_TRANSFORM_SCALE => {
                return Box::from([NucRnTransformOp {
                    kind: NUC_RN_TRANSFORM_SCALE,
                    x_unit: 0,
                    y_unit: 0,
                    _pad: 0,
                    a: x.a * y.a,
                    b: x.b * y.b,
                    c: x.c * y.c,
                    d: 0.0,
                }]);
            }
            NUC_RN_TRANSFORM_ROTATE if x.a == y.a && x.b == y.b && x.c == y.c => {
                return Box::from([NucRnTransformOp { d: x.d + y.d, ..*x }]);
            }
            _ => {}
        }
    }
    let mut out = Vec::with_capacity(a.len() + b.len());
    out.extend_from_slice(a);
    out.extend_from_slice(b);
    out.into_boxed_slice()
}

fn identity_op_for(op: &NucRnTransformOp) -> Option<NucRnTransformOp> {
    match op.kind {
        NUC_RN_TRANSFORM_TRANSLATE => Some(NucRnTransformOp {
            kind: NUC_RN_TRANSFORM_TRANSLATE,
            x_unit: op.x_unit,
            y_unit: op.y_unit,
            _pad: 0,
            a: 0.0,
            b: 0.0,
            c: 0.0,
            d: 0.0,
        }),
        NUC_RN_TRANSFORM_SCALE => Some(NucRnTransformOp {
            kind: NUC_RN_TRANSFORM_SCALE,
            x_unit: 0,
            y_unit: 0,
            _pad: 0,
            a: 1.0,
            b: 1.0,
            c: 1.0,
            d: 0.0,
        }),
        NUC_RN_TRANSFORM_ROTATE => Some(NucRnTransformOp {
            kind: NUC_RN_TRANSFORM_ROTATE,
            x_unit: 0,
            y_unit: 0,
            _pad: 0,
            a: op.a,
            b: op.b,
            c: op.c,
            d: 0.0,
        }),
        NUC_RN_TRANSFORM_SKEW => Some(NucRnTransformOp {
            kind: NUC_RN_TRANSFORM_SKEW,
            x_unit: 0,
            y_unit: 0,
            _pad: 0,
            a: 0.0,
            b: 0.0,
            c: 0.0,
            d: 0.0,
        }),
        NUC_RN_TRANSFORM_PERSPECTIVE => Some(NucRnTransformOp {
            kind: NUC_RN_TRANSFORM_PERSPECTIVE,
            x_unit: 0,
            y_unit: 0,
            _pad: 0,
            a: 0.0, // infinite perspective (1/d = 0)
            b: 0.0,
            c: 0.0,
            d: 0.0,
        }),
        _ => None,
    }
}

fn has_nonzero_percent_translate(ops: &[NucRnTransformOp]) -> bool {
    ops.iter().any(|op| {
        op.kind == NUC_RN_TRANSFORM_TRANSLATE
            && ((op.x_unit == NUC_RN_DIM_PERCENT && op.a != 0.0)
                || (op.y_unit == NUC_RN_DIM_PERCENT && op.b != 0.0))
    })
}

fn pair_with_identities(
    a: &[NucRnTransformOp],
    b: &[NucRnTransformOp],
) -> Option<(Vec<NucRnTransformOp>, Vec<NucRnTransformOp>)> {
    if a.is_empty() && b.is_empty() {
        return Some((Vec::new(), Vec::new()));
    }
    if a.len() == b.len() {
        return Some((a.to_vec(), b.to_vec()));
    }
    // CSS Transforms 2: pad the shorter transform list with matching identity functions
    // so e.g. `translateX(-50%)` -> `translateX(-50%) scale(2)` interpolates pairwise
    // while preserving `%` units.
    if a.len() < b.len() {
        let mut pa = Vec::with_capacity(b.len());
        pa.extend_from_slice(a);
        for op in &b[a.len()..] {
            pa.push(identity_op_for(op)?);
        }
        return Some((pa, b.to_vec()));
    }
    let mut pb = Vec::with_capacity(a.len());
    pb.extend_from_slice(b);
    for op in &a[b.len()..] {
        pb.push(identity_op_for(op)?);
    }
    Some((a.to_vec(), pb))
}

fn lerp_transforms(
    a: &[NucRnTransformOp],
    b: &[NucRnTransformOp],
    p: f64,
) -> Box<[NucRnTransformOp]> {
    if a.is_empty() && b.is_empty() {
        return Box::new([]);
    }
    // Fast path: matching function lists (or shorter list padded with identity functions).
    if let Some((pa, pb)) = pair_with_identities(a, b)
        && let Some(interp) = try_lerp_pairwise(&pa, &pb, p)
    {
        return interp.into_boxed_slice();
    }
    // Fallback: CSS Transforms L2 4x4 matrix decomposition + quaternion slerp.
    // Refuse the matrix path if either side contains a non-zero `%` translate (never treat `%` as `pt`).
    if let (Some(ma), Some(mb)) = (ops_to_mat4(a), ops_to_mat4(b)) {
        let m = lerp_mat4(&ma, &mb, p);
        return mat4_to_ops(&m);
    }
    if p < 0.5 {
        a.to_vec().into_boxed_slice()
    } else {
        b.to_vec().into_boxed_slice()
    }
}

fn try_lerp_pairwise(
    a: &[NucRnTransformOp],
    b: &[NucRnTransformOp],
    p: f64,
) -> Option<Vec<NucRnTransformOp>> {
    let mut out = Vec::with_capacity(a.len());
    for (x, y) in a.iter().zip(b.iter()) {
        if x.kind != y.kind {
            return None;
        }
        match x.kind {
            NUC_RN_TRANSFORM_TRANSLATE => {
                let x_unit = if x.x_unit == y.x_unit {
                    x.x_unit
                } else if x.a == 0.0 {
                    y.x_unit
                } else if y.a == 0.0 {
                    x.x_unit
                } else {
                    return None;
                };
                let y_unit = if x.y_unit == y.y_unit {
                    x.y_unit
                } else if x.b == 0.0 {
                    y.y_unit
                } else if y.b == 0.0 {
                    x.y_unit
                } else {
                    return None;
                };
                out.push(NucRnTransformOp {
                    kind: NUC_RN_TRANSFORM_TRANSLATE,
                    x_unit,
                    y_unit,
                    _pad: 0,
                    a: lerp_f64(x.a, y.a, p),
                    b: lerp_f64(x.b, y.b, p),
                    c: lerp_f64(x.c, y.c, p),
                    d: 0.0,
                });
            }
            NUC_RN_TRANSFORM_SCALE => {
                out.push(NucRnTransformOp {
                    kind: NUC_RN_TRANSFORM_SCALE,
                    x_unit: 0,
                    y_unit: 0,
                    _pad: 0,
                    a: lerp_f64(x.a, y.a, p),
                    b: lerp_f64(x.b, y.b, p),
                    c: lerp_f64(x.c, y.c, p),
                    d: 0.0,
                });
            }
            NUC_RN_TRANSFORM_ROTATE => {
                let (ax, ay, az) = normalize3(f64::from(x.a), f64::from(x.b), f64::from(x.c));
                let (bx, by, bz) = normalize3(f64::from(y.a), f64::from(y.b), f64::from(y.c));
                let dot = ax * bx + ay * by + az * bz;
                if (dot - 1.0).abs() < 1e-4 {
                    out.push(NucRnTransformOp {
                        kind: NUC_RN_TRANSFORM_ROTATE,
                        x_unit: 0,
                        y_unit: 0,
                        _pad: 0,
                        a: ax as f32,
                        b: ay as f32,
                        c: az as f32,
                        d: lerp_f64(x.d, y.d, p),
                    });
                } else if (dot + 1.0).abs() < 1e-4 {
                    out.push(NucRnTransformOp {
                        kind: NUC_RN_TRANSFORM_ROTATE,
                        x_unit: 0,
                        y_unit: 0,
                        _pad: 0,
                        a: ax as f32,
                        b: ay as f32,
                        c: az as f32,
                        d: lerp_f64(x.d, -y.d, p),
                    });
                } else {
                    return None;
                }
            }
            NUC_RN_TRANSFORM_SKEW => {
                out.push(NucRnTransformOp {
                    kind: NUC_RN_TRANSFORM_SKEW,
                    x_unit: 0,
                    y_unit: 0,
                    _pad: 0,
                    a: lerp_f64(x.a, y.a, p),
                    b: lerp_f64(x.b, y.b, p),
                    c: 0.0,
                    d: 0.0,
                });
            }
            NUC_RN_TRANSFORM_PERSPECTIVE => {
                // CSS Transforms 2 §21: interpolate inverse perspective (-1/d).
                let inv_a = if x.a > 0.0 { 1.0 / f64::from(x.a) } else { 0.0 };
                let inv_b = if y.a > 0.0 { 1.0 / f64::from(y.a) } else { 0.0 };
                let inv = inv_a + (inv_b - inv_a) * p;
                let dist = if inv > 1e-6 { (1.0 / inv) as f32 } else { 1e6 };
                out.push(NucRnTransformOp {
                    kind: NUC_RN_TRANSFORM_PERSPECTIVE,
                    x_unit: 0,
                    y_unit: 0,
                    _pad: 0,
                    a: dist,
                    b: 0.0,
                    c: 0.0,
                    d: 0.0,
                });
            }
            _ => return None,
        }
    }
    Some(out)
}

/* ---- 4x4 Column-Major Matrix Math & CSS Transforms L2 Decomposition ---- */

/// Column-major 4x4 matrix: `m[col][row]`.
type Mat4 = [[f64; 4]; 4];

const MAT4_IDENTITY: Mat4 = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

fn mat4_mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [[0.0; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            out[c][r] = a[0][r] * b[c][0]
                + a[1][r] * b[c][1]
                + a[2][r] * b[c][2]
                + a[3][r] * b[c][3];
        }
    }
    out
}

fn ops_to_mat4(ops: &[NucRnTransformOp]) -> Option<Mat4> {
    let mut cur = MAT4_IDENTITY;
    let mut i = 0;
    while i < ops.len() {
        let op = &ops[i];
        let m = match op.kind {
            NUC_RN_TRANSFORM_TRANSLATE => {
                if (op.x_unit == NUC_RN_DIM_PERCENT && op.a != 0.0)
                    || (op.y_unit == NUC_RN_DIM_PERCENT && op.b != 0.0)
                {
                    // Never treat percentage translate offsets as points in a pixel 4x4 matrix.
                    return None;
                }
                [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [f64::from(op.a), f64::from(op.b), f64::from(op.c), 1.0],
                ]
            }
            NUC_RN_TRANSFORM_SCALE => [
                [f64::from(op.a), 0.0, 0.0, 0.0],
                [0.0, f64::from(op.b), 0.0, 0.0],
                [0.0, 0.0, f64::from(op.c), 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            NUC_RN_TRANSFORM_ROTATE => {
                let (x, y, z) = normalize3(f64::from(op.a), f64::from(op.b), f64::from(op.c));
                let rad = f64::from(op.d).to_radians();
                let (s, c) = rad.sin_cos();
                let t = 1.0 - c;
                [
                    [t * x * x + c, t * x * y + s * z, t * x * z - s * y, 0.0],
                    [t * x * y - s * z, t * y * y + c, t * y * z + s * x, 0.0],
                    [t * x * z + s * y, t * y * z - s * x, t * z * z + c, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ]
            }
            NUC_RN_TRANSFORM_SKEW => {
                let tx = f64::from(op.a).to_radians().tan();
                let ty = f64::from(op.b).to_radians().tan();
                [
                    [1.0, ty, 0.0, 0.0],
                    [tx, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ]
            }
            NUC_RN_TRANSFORM_PERSPECTIVE => {
                let inv = if op.a > 0.0 { -1.0 / f64::from(op.a) } else { 0.0 };
                [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, inv],
                    [0.0, 0.0, 0.0, 1.0],
                ]
            }
            NUC_RN_TRANSFORM_MATRIX_COL => {
                let mut mat = MAT4_IDENTITY;
                let mut k = 0;
                while k < 4 && i + k < ops.len() && ops[i + k].kind == NUC_RN_TRANSFORM_MATRIX_COL {
                    let col = ops[i + k].x_unit as usize;
                    if col < 4 {
                        mat[col] = [
                            f64::from(ops[i + k].a),
                            f64::from(ops[i + k].b),
                            f64::from(ops[i + k].c),
                            f64::from(ops[i + k].d),
                        ];
                    }
                    k += 1;
                }
                cur = mat4_mul(&cur, &mat);
                i += k;
                continue;
            }
            _ => MAT4_IDENTITY,
        };
        cur = mat4_mul(&cur, &m);
        i += 1;
    }
    Some(cur)
}

fn mat4_to_ops(m: &Mat4) -> Box<[NucRnTransformOp]> {
    Box::from([
        NucRnTransformOp {
            kind: NUC_RN_TRANSFORM_MATRIX_COL,
            x_unit: 0,
            y_unit: 0,
            _pad: 0,
            a: m[0][0] as f32,
            b: m[0][1] as f32,
            c: m[0][2] as f32,
            d: m[0][3] as f32,
        },
        NucRnTransformOp {
            kind: NUC_RN_TRANSFORM_MATRIX_COL,
            x_unit: 1,
            y_unit: 0,
            _pad: 0,
            a: m[1][0] as f32,
            b: m[1][1] as f32,
            c: m[1][2] as f32,
            d: m[1][3] as f32,
        },
        NucRnTransformOp {
            kind: NUC_RN_TRANSFORM_MATRIX_COL,
            x_unit: 2,
            y_unit: 0,
            _pad: 0,
            a: m[2][0] as f32,
            b: m[2][1] as f32,
            c: m[2][2] as f32,
            d: m[2][3] as f32,
        },
        NucRnTransformOp {
            kind: NUC_RN_TRANSFORM_MATRIX_COL,
            x_unit: 3,
            y_unit: 0,
            _pad: 0,
            a: m[3][0] as f32,
            b: m[3][1] as f32,
            c: m[3][2] as f32,
            d: m[3][3] as f32,
        },
    ])
}

#[derive(Clone, Copy, Debug)]
struct Decomposed3D {
    translate: [f64; 3],
    scale: [f64; 3],
    skew: [f64; 3], // xy, xz, yz
    perspective: [f64; 4],
    quat: [f64; 4], // x, y, z, w
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn len3(v: [f64; 3]) -> f64 {
    dot3(v, v).sqrt()
}

fn normalize3(x: f64, y: f64, z: f64) -> (f64, f64, f64) {
    let l = (x * x + y * y + z * z).sqrt();
    if l < 1e-9 {
        (0.0, 0.0, 1.0)
    } else {
        (x / l, y / l, z / l)
    }
}

fn scale3(v: [f64; 3], s: f64) -> [f64; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn combine3(a: [f64; 3], b: [f64; 3], sa: f64, sb: f64) -> [f64; 3] {
    [a[0] * sa + b[0] * sb, a[1] * sa + b[1] * sb, a[2] * sa + b[2] * sb]
}

fn det3(m: &Mat4, skip_col: usize, skip_row: usize) -> f64 {
    let mut sub = [[0.0; 3]; 3];
    let mut sc = 0;
    for (c, col) in m.iter().enumerate() {
        if c == skip_col {
            continue;
        }
        let mut sr = 0;
        for (r, &val) in col.iter().enumerate() {
            if r == skip_row {
                continue;
            }
            sub[sc][sr] = val;
            sr += 1;
        }
        sc += 1;
    }
    sub[0][0] * (sub[1][1] * sub[2][2] - sub[2][1] * sub[1][2])
        - sub[1][0] * (sub[0][1] * sub[2][2] - sub[2][1] * sub[0][2])
        + sub[2][0] * (sub[0][1] * sub[1][2] - sub[1][1] * sub[0][2])
}

fn invert_mat4(m: &Mat4) -> Option<Mat4> {
    let mut cof = [[0.0; 4]; 4];
    for (c, col) in cof.iter_mut().enumerate() {
        for (r, slot) in col.iter_mut().enumerate() {
            let sign = if (c + r) % 2 == 0 { 1.0 } else { -1.0 };
            *slot = sign * det3(m, c, r);
        }
    }
    let det = m[0][0] * cof[0][0]
        + m[1][0] * cof[1][0]
        + m[2][0] * cof[2][0]
        + m[3][0] * cof[3][0];
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let inv_det = 1.0 / det;
    let mut inv = [[0.0; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            inv[r][c] = cof[c][r] * inv_det;
        }
    }
    Some(inv)
}

fn decompose_mat4(m: &Mat4) -> Option<Decomposed3D> {
    if m[3][3].abs() < 1e-12 {
        return None;
    }
    let mut mat = *m;
    let w = mat[3][3];
    for col in &mut mat {
        for v in col {
            *v /= w;
        }
    }

    // CSS Transforms 2 §2.3: solve `perspective = transpose(inverse(perspectiveMatrix)) * rhs`.
    let mut perspective_matrix = mat;
    perspective_matrix[0][3] = 0.0;
    perspective_matrix[1][3] = 0.0;
    perspective_matrix[2][3] = 0.0;
    perspective_matrix[3][3] = 1.0;

    let inv_persp = invert_mat4(&perspective_matrix)?;
    let perspective = if mat[0][3] != 0.0 || mat[1][3] != 0.0 || mat[2][3] != 0.0 {
        let rhs = [mat[0][3], mat[1][3], mat[2][3], mat[3][3]];
        let mut p = [0.0; 4];
        for r in 0..4 {
            p[r] = inv_persp[r][0] * rhs[0]
                + inv_persp[r][1] * rhs[1]
                + inv_persp[r][2] * rhs[2]
                + inv_persp[r][3] * rhs[3];
        }
        p
    } else {
        [0.0, 0.0, 0.0, 1.0]
    };

    let translate = [mat[3][0], mat[3][1], mat[3][2]];

    // Extract upper-left 3x3 basis vectors (columns 0, 1, 2).
    let mut row = [
        [mat[0][0], mat[0][1], mat[0][2]],
        [mat[1][0], mat[1][1], mat[1][2]],
        [mat[2][0], mat[2][1], mat[2][2]],
    ];

    let mut scale = [0.0; 3];
    let mut skew = [0.0; 3];

    scale[0] = len3(row[0]);
    if scale[0] < 1e-9 {
        return None;
    }
    row[0] = scale3(row[0], 1.0 / scale[0]);

    skew[0] = dot3(row[0], row[1]);
    row[1] = combine3(row[1], row[0], 1.0, -skew[0]);

    scale[1] = len3(row[1]);
    if scale[1] < 1e-9 {
        return None;
    }
    row[1] = scale3(row[1], 1.0 / scale[1]);
    skew[0] /= scale[1];

    skew[1] = dot3(row[0], row[2]);
    row[2] = combine3(row[2], row[0], 1.0, -skew[1]);
    skew[2] = dot3(row[1], row[2]);
    row[2] = combine3(row[2], row[1], 1.0, -skew[2]);

    scale[2] = len3(row[2]);
    if scale[2] < 1e-9 {
        return None;
    }
    row[2] = scale3(row[2], 1.0 / scale[2]);
    skew[1] /= scale[2];
    skew[2] /= scale[2];

    if dot3(row[0], cross3(row[1], row[2])) < 0.0 {
        for i in 0..3 {
            scale[i] = -scale[i];
            row[i] = scale3(row[i], -1.0);
        }
    }

    // Extract quaternion from orthonormal rotation matrix `row`.
    let trace = row[0][0] + row[1][1] + row[2][2];
    let quat = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [
            (row[1][2] - row[2][1]) / s,
            (row[2][0] - row[0][2]) / s,
            (row[0][1] - row[1][0]) / s,
            0.25 * s,
        ]
    } else if row[0][0] > row[1][1] && row[0][0] > row[2][2] {
        let s = (1.0 + row[0][0] - row[1][1] - row[2][2]).sqrt() * 2.0;
        [
            0.25 * s,
            (row[1][0] + row[0][1]) / s,
            (row[2][0] + row[0][2]) / s,
            (row[1][2] - row[2][1]) / s,
        ]
    } else if row[1][1] > row[2][2] {
        let s = (1.0 + row[1][1] - row[0][0] - row[2][2]).sqrt() * 2.0;
        [
            (row[1][0] + row[0][1]) / s,
            0.25 * s,
            (row[2][1] + row[1][2]) / s,
            (row[2][0] - row[0][2]) / s,
        ]
    } else {
        let s = (1.0 + row[2][2] - row[0][0] - row[1][1]).sqrt() * 2.0;
        [
            (row[2][0] + row[0][2]) / s,
            (row[2][1] + row[1][2]) / s,
            0.25 * s,
            (row[0][1] - row[1][0]) / s,
        ]
    };

    Some(Decomposed3D {
        translate,
        scale,
        skew,
        perspective,
        quat,
    })
}

fn slerp(a: [f64; 4], mut b: [f64; 4], t: f64) -> [f64; 4] {
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        dot = -dot;
        for v in &mut b {
            *v = -*v;
        }
    }
    let dot = dot.clamp(-1.0, 1.0);
    if dot > 0.9995 {
        let q = [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ];
        let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        return if l > 1e-12 {
            [q[0] / l, q[1] / l, q[2] / l, q[3] / l]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        };
    }
    let theta = dot.acos();
    let sin_theta = theta.sin();
    let wa = ((1.0 - t) * theta).sin() / sin_theta;
    let wb = (t * theta).sin() / sin_theta;
    [
        a[0] * wa + b[0] * wb,
        a[1] * wa + b[1] * wb,
        a[2] * wa + b[2] * wb,
        a[3] * wa + b[3] * wb,
    ]
}

fn recompose_mat4(d: &Decomposed3D) -> Mat4 {
    let mut m = MAT4_IDENTITY;
    for i in 0..4 {
        m[i][3] = d.perspective[i];
    }
    let trans: Mat4 = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [d.translate[0], d.translate[1], d.translate[2], 1.0],
    ];
    m = mat4_mul(&m, &trans);
    let [x, y, z, w] = d.quat;
    let rot: Mat4 = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w), 0.0],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w), 0.0],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y), 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    m = mat4_mul(&m, &rot);

    if d.skew[2] != 0.0 {
        let mut s = MAT4_IDENTITY;
        s[2][1] = d.skew[2];
        m = mat4_mul(&m, &s);
    }
    if d.skew[1] != 0.0 {
        let mut s = MAT4_IDENTITY;
        s[2][0] = d.skew[1];
        m = mat4_mul(&m, &s);
    }
    if d.skew[0] != 0.0 {
        let mut s = MAT4_IDENTITY;
        s[1][0] = d.skew[0];
        m = mat4_mul(&m, &s);
    }

    for (col, &s) in m.iter_mut().take(3).zip(&d.scale) {
        for cell in col.iter_mut().take(3) {
            *cell *= s;
        }
    }
    m
}

fn lerp_mat4(a: &Mat4, b: &Mat4, p: f64) -> Mat4 {
    let (Some(da), Some(db)) = (decompose_mat4(a), decompose_mat4(b)) else {
        return if p < 0.5 { *a } else { *b };
    };
    let mix = |x: f64, y: f64| x + (y - x) * p;
    let d = Decomposed3D {
        translate: [
            mix(da.translate[0], db.translate[0]),
            mix(da.translate[1], db.translate[1]),
            mix(da.translate[2], db.translate[2]),
        ],
        scale: [
            mix(da.scale[0], db.scale[0]),
            mix(da.scale[1], db.scale[1]),
            mix(da.scale[2], db.scale[2]),
        ],
        skew: [
            mix(da.skew[0], db.skew[0]),
            mix(da.skew[1], db.skew[1]),
            mix(da.skew[2], db.skew[2]),
        ],
        perspective: [
            mix(da.perspective[0], db.perspective[0]),
            mix(da.perspective[1], db.perspective[1]),
            mix(da.perspective[2], db.perspective[2]),
            mix(da.perspective[3], db.perspective[3]),
        ],
        quat: slerp(da.quat, db.quat, p),
    };
    recompose_mat4(&d)
}
