//! Component ids and the visual style sets painting reads.
//!
//! The ids are those of the `core/1` catalog; a type selector names
//! one (`View` is `BOX`, see the compiler's `ELEMENTS`) and a compiled stylesheet carries it, so
//! numbers are explicit and stable: a number, once assigned, is never reused. The snapshot test
//! in this module shows every renumbering in review.

/// Component ids of `core/1`.
pub mod component {
    use crate::ComponentId;

    const fn core(index: u16) -> ComponentId {
        ComponentId { catalog: 0, index }
    }

    pub const SCREEN: ComponentId = core(0);
    pub const BOX: ComponentId = core(1);
    pub const ROW: ComponentId = core(2);
    pub const COLUMN: ComponentId = core(3);
    pub const SCROLL: ComponentId = core(4);
    pub const LIST: ComponentId = core(5);
    pub const TEXT: ComponentId = core(6);
    pub const IMAGE: ComponentId = core(7);
    pub const ICON: ComponentId = core(8);
    pub const BUTTON: ComponentId = core(9);
    pub const TEXT_FIELD: ComponentId = core(10);
    pub const TOGGLE: ComponentId = core(11);
    pub const PROGRESS: ComponentId = core(12);
    pub const DIVIDER: ComponentId = core(13);
    pub const SPACER: ComponentId = core(14);
    pub const TOOLBAR_ITEM: ComponentId = core(15);
    pub const SWIPE_ACTIONS: ComponentId = core(16);
    pub const SWIPE_ACTION: ComponentId = core(17);
    /// The app's root element, every surface's `<html>`: its classes and declarations
    /// go on every surface root. It has no view.
    pub const HTML: ComponentId = core(18);
    /// An inline fragment of a text: a child of a `core.text` or of another span. It has
    /// no view: the core sends a text's spans as its runs (`SetRuns`).
    pub const SPAN: ComponentId = core(19);
    /// A choice of a few options side by side: `UISegmentedControl`.
    pub const SEGMENTED: ComponentId = core(20);
    /// A value in a range, dragged: HTML's `<input type="range">`.
    pub const SLIDER: ComponentId = core(21);
    /// A number stepped by minus and plus: `UIStepper`.
    pub const STEPPER: ComponentId = core(22);
    /// A choice from a list: HTML's `<select>`.
    pub const PICKER: ComponentId = core(23);
    /// A date, a time or both: HTML's `<input type="date">`.
    pub const DATE_PICKER: ComponentId = core(24);
    /// An option of a picker or a segmented control: HTML's `<option>`. A view the host
    /// places in its control, out of layout.
    pub const OPTION: ComponentId = core(25);
    /// The gesture elements: out of flow, no view of their own; a host
    /// recognizes them on the parent's view.
    pub const PAN: ComponentId = core(26);
    pub const PINCH: ComponentId = core(27);
    pub const ROTATE: ComponentId = core(28);
    pub const TAP: ComponentId = core(29);
    pub const LONG_PRESS: ComponentId = core(30);
}

/// Visual style sets of components, sorted by code. Every view takes
/// `color-scheme`, the platform's per-view scheme override, and the engine's `-nuc-stack` and
/// `-nuc-hit` (its order among its siblings, how it takes presses).
pub mod styles {
    use crate::StyleProp::{self, *};

    /// `core.text`: text styling plus everything a box takes, and its own padding: it draws
    /// its content inside it.
    pub const TEXT: &[StyleProp] = &[
        PaddingTop,
        PaddingRight,
        PaddingBottom,
        PaddingLeft,
        OverflowX,
        Color,
        BackgroundColor,
        Opacity,
        BorderTopWidth,
        BorderRightWidth,
        BorderBottomWidth,
        BorderLeftWidth,
        BorderTopColor,
        BorderRightColor,
        BorderBottomColor,
        BorderLeftColor,
        BorderTopLeftRadius,
        BorderTopRightRadius,
        BorderBottomRightRadius,
        BorderBottomLeftRadius,
        FontSize,
        FontWeight,
        TextAlign,
        LineClamp,
        Transform,
        LineHeight,
        LetterSpacing,
        FontStyle,
        FontFamily,
        TextDecorationLine,
        TextDecorationColor,
        TextDecorationStyle,
        OverflowWrap,
        WordBreak,
        Hyphens,
        BoxShadow,
        CornerShape,
        TextTransform,
        ColorScheme,
        OverflowY,
        Visibility,
        PointerEvents,
        UserSelect,
        BackgroundImage,
        BorderTopStyle,
        BorderRightStyle,
        BorderBottomStyle,
        BorderLeftStyle,
        OutlineWidth,
        OutlineStyle,
        OutlineColor,
        OutlineOffset,
        ClipPath,
        MaskImage,
        Filter,
        MixBlendMode,
        TextShadow,
        TransformOrigin,
        Translate,
        Rotate,
        Scale,
        BackfaceVisibility,
        TextWrapMode,
        WhiteSpaceCollapse,
        TextWrapStyle,
        TextOverflow,
        TextIndent,
        TextUnderlineOffset,
        TextDecorationThickness,
        TextUnderlinePosition,
        FontVariantNumeric,
        FontVariantCaps,
        FontVariantLigatures,
        FontVariantPosition,
        FontFeatureSettings,
        FontVariationSettings,
        FontWidth,
        FontOpticalSizing,
        FontKerning,
        TabSize,
        WordSpacing,
        Cursor,
        Stack,
        Hit,
        Runs,
        Direction,
    ];
    /// `core.text-field` drawn by the platform, and `appearance`.
    pub const TEXT_FIELD: &[StyleProp] = &[
        PaddingTop,
        PaddingRight,
        PaddingBottom,
        PaddingLeft,
        Color,
        BackgroundColor,
        Opacity,
        FontSize,
        FontWeight,
        TextAlign,
        AccentColor,
        Appearance,
        Transform,
        LineHeight,
        LetterSpacing,
        FontStyle,
        FontFamily,
        ColorScheme,
        Visibility,
        PointerEvents,
        OutlineWidth,
        OutlineStyle,
        OutlineColor,
        OutlineOffset,
        Filter,
        MixBlendMode,
        TextShadow,
        TransformOrigin,
        Translate,
        Rotate,
        Scale,
        BackfaceVisibility,
        FontVariantNumeric,
        FontVariantCaps,
        FontVariantLigatures,
        FontVariantPosition,
        FontFeatureSettings,
        FontVariationSettings,
        FontWidth,
        FontOpticalSizing,
        FontKerning,
        WordSpacing,
        Cursor,
        Stack,
        Hit,
        Placeholder,
        Direction,
    ];
    /// `core.image`: tint of template images, background, borders.
    pub const IMAGE: &[StyleProp] = &[
        PaddingTop,
        PaddingRight,
        PaddingBottom,
        PaddingLeft,
        OverflowX,
        Color,
        BackgroundColor,
        Opacity,
        BorderTopWidth,
        BorderRightWidth,
        BorderBottomWidth,
        BorderLeftWidth,
        BorderTopColor,
        BorderRightColor,
        BorderBottomColor,
        BorderLeftColor,
        BorderTopLeftRadius,
        BorderTopRightRadius,
        BorderBottomRightRadius,
        BorderBottomLeftRadius,
        Transform,
        BoxShadow,
        CornerShape,
        ColorScheme,
        OverflowY,
        Visibility,
        PointerEvents,
        BackgroundImage,
        BorderTopStyle,
        BorderRightStyle,
        BorderBottomStyle,
        BorderLeftStyle,
        OutlineWidth,
        OutlineStyle,
        OutlineColor,
        OutlineOffset,
        ClipPath,
        MaskImage,
        Filter,
        MixBlendMode,
        TransformOrigin,
        Translate,
        Rotate,
        Scale,
        BackfaceVisibility,
        ObjectFit,
        ObjectPosition,
        Cursor,
        Stack,
        Hit,
    ];
    /// `core.box`, `core.row`, `core.column`, `core.scroll`, `core.list`: a container that can
    /// be transformed and cast a shadow.
    pub const BOX: &[StyleProp] = &[
        OverflowX,
        BackgroundColor,
        Opacity,
        BorderTopWidth,
        BorderRightWidth,
        BorderBottomWidth,
        BorderLeftWidth,
        BorderTopColor,
        BorderRightColor,
        BorderBottomColor,
        BorderLeftColor,
        BorderTopLeftRadius,
        BorderTopRightRadius,
        BorderBottomRightRadius,
        BorderBottomLeftRadius,
        Transform,
        BoxShadow,
        CornerShape,
        ColorScheme,
        OverflowY,
        Visibility,
        PointerEvents,
        BackgroundImage,
        BorderTopStyle,
        BorderRightStyle,
        BorderBottomStyle,
        BorderLeftStyle,
        OutlineWidth,
        OutlineStyle,
        OutlineColor,
        OutlineOffset,
        ClipPath,
        MaskImage,
        Filter,
        BackdropFilter,
        MixBlendMode,
        TransformOrigin,
        Translate,
        Rotate,
        Scale,
        Perspective,
        PerspectiveOrigin,
        BackfaceVisibility,
        TransformStyle,
        Cursor,
        Stack,
        Hit,
    ];
    /// `core.scroll`, `core.list`: a box that scrolls, and its overscroll behaviour.
    pub const SCROLL: &[StyleProp] = &[
        OverflowX,
        BackgroundColor,
        Opacity,
        BorderTopWidth,
        BorderRightWidth,
        BorderBottomWidth,
        BorderLeftWidth,
        BorderTopColor,
        BorderRightColor,
        BorderBottomColor,
        BorderLeftColor,
        BorderTopLeftRadius,
        BorderTopRightRadius,
        BorderBottomRightRadius,
        BorderBottomLeftRadius,
        Transform,
        BoxShadow,
        CornerShape,
        ColorScheme,
        OverflowY,
        Visibility,
        PointerEvents,
        OverscrollBehaviorX,
        OverscrollBehaviorY,
        BackgroundImage,
        BorderTopStyle,
        BorderRightStyle,
        BorderBottomStyle,
        BorderLeftStyle,
        OutlineWidth,
        OutlineStyle,
        OutlineColor,
        OutlineOffset,
        ClipPath,
        MaskImage,
        Filter,
        BackdropFilter,
        MixBlendMode,
        TransformOrigin,
        Translate,
        Rotate,
        Scale,
        Perspective,
        PerspectiveOrigin,
        BackfaceVisibility,
        TransformStyle,
        Cursor,
        Stack,
        Hit,
        Direction,
    ];
    /// `core.text-field` with `appearance: none`: a box the author draws, with the field's
    /// text styles; input, caret, selection and the keyboard stay the platform's.
    pub const TEXT_FIELD_CUSTOM: &[StyleProp] = &[
        PaddingTop,
        PaddingRight,
        PaddingBottom,
        PaddingLeft,
        OverflowX,
        Color,
        BackgroundColor,
        Opacity,
        BorderTopWidth,
        BorderRightWidth,
        BorderBottomWidth,
        BorderLeftWidth,
        BorderTopColor,
        BorderRightColor,
        BorderBottomColor,
        BorderLeftColor,
        BorderTopLeftRadius,
        BorderTopRightRadius,
        BorderBottomRightRadius,
        BorderBottomLeftRadius,
        FontSize,
        FontWeight,
        TextAlign,
        AccentColor,
        Appearance,
        Transform,
        LineHeight,
        LetterSpacing,
        FontStyle,
        FontFamily,
        BoxShadow,
        CornerShape,
        ColorScheme,
        OverflowY,
        Visibility,
        PointerEvents,
        BackgroundImage,
        BorderTopStyle,
        BorderRightStyle,
        BorderBottomStyle,
        BorderLeftStyle,
        OutlineWidth,
        OutlineStyle,
        OutlineColor,
        OutlineOffset,
        ClipPath,
        MaskImage,
        Filter,
        BackdropFilter,
        MixBlendMode,
        TextShadow,
        TransformOrigin,
        Translate,
        Rotate,
        Scale,
        BackfaceVisibility,
        FontVariantNumeric,
        FontVariantCaps,
        FontVariantLigatures,
        FontVariantPosition,
        FontFeatureSettings,
        FontVariationSettings,
        FontWidth,
        FontOpticalSizing,
        FontKerning,
        WordSpacing,
        Cursor,
        Stack,
        Hit,
        Placeholder,
        Direction,
    ];
}

/// Catalog `core`, major 1.
#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fmt::Write as _;

    use super::*;

    const IDS: &[(&str, crate::ComponentId)] = &[
        ("SCREEN", component::SCREEN),
        ("BOX", component::BOX),
        ("ROW", component::ROW),
        ("COLUMN", component::COLUMN),
        ("SCROLL", component::SCROLL),
        ("LIST", component::LIST),
        ("TEXT", component::TEXT),
        ("IMAGE", component::IMAGE),
        ("ICON", component::ICON),
        ("BUTTON", component::BUTTON),
        ("TEXT_FIELD", component::TEXT_FIELD),
        ("TOGGLE", component::TOGGLE),
        ("PROGRESS", component::PROGRESS),
        ("DIVIDER", component::DIVIDER),
        ("SPACER", component::SPACER),
        ("TOOLBAR_ITEM", component::TOOLBAR_ITEM),
        ("SWIPE_ACTIONS", component::SWIPE_ACTIONS),
        ("SWIPE_ACTION", component::SWIPE_ACTION),
        ("HTML", component::HTML),
        ("SPAN", component::SPAN),
        ("SEGMENTED", component::SEGMENTED),
        ("SLIDER", component::SLIDER),
        ("STEPPER", component::STEPPER),
        ("PICKER", component::PICKER),
        ("DATE_PICKER", component::DATE_PICKER),
        ("OPTION", component::OPTION),
        ("PAN", component::PAN),
        ("PINCH", component::PINCH),
        ("ROTATE", component::ROTATE),
        ("TAP", component::TAP),
        ("LONG_PRESS", component::LONG_PRESS),
    ];

    const SETS: &[(&str, &[crate::StyleProp])] = &[
        ("TEXT", styles::TEXT),
        ("TEXT_FIELD", styles::TEXT_FIELD),
        ("IMAGE", styles::IMAGE),
        ("BOX", styles::BOX),
        ("SCROLL", styles::SCROLL),
        ("TEXT_FIELD_CUSTOM", styles::TEXT_FIELD_CUSTOM),
    ];

    #[test]
    fn ids_are_unique() {
        let mut ids = HashSet::new();
        for (name, id) in IDS {
            assert_eq!(id.catalog, 0, "{name}");
            assert!(ids.insert(*id), "duplicate component id {id:?}");
        }
    }

    #[test]
    fn style_sets_are_visual_and_sorted() {
        for (name, set) in SETS {
            assert!(set.iter().all(|s| s.reaches_host()), "{name}");
            assert!(
                set.windows(2).all(|w| w[0].code() < w[1].code()),
                "{name}: styles not sorted"
            );
        }
    }

    /// Every number of the catalog. A diff here in review means ids changed: numbers MUST NOT be
    /// reused or reassigned.
    #[test]
    fn id_table_snapshot() {
        let mut out = String::new();
        for (name, id) in IDS {
            writeln!(out, "component {:>2} {name}", id.index).unwrap();
        }
        for (name, set) in SETS {
            let styles: Vec<_> = set.iter().map(|s| s.name().unwrap()).collect();
            writeln!(out, "styles {name} {}", styles.join(" ")).unwrap();
        }
        for s in crate::StyleProp::ALL {
            let mut flags = String::new();
            if s.is_visual() {
                flags.push_str(" visual");
            }
            if s.kind() == crate::StyleKind::Paint {
                flags.push_str(" paint");
            }
            if s.host_layout() {
                flags.push_str(" host-layout");
            }
            if s.inherits() {
                flags.push_str(" inherits");
            }
            if s.affects_size() {
                flags.push_str(" affects-size");
            }
            if s.kind() == crate::StyleKind::Transition {
                flags.push_str(" transition");
            }
            if s.animatable() {
                flags.push_str(" animatable");
            }
            writeln!(out, "style {:>2} {}{flags}", s.code(), s.name().unwrap()).unwrap();
        }
        for r in crate::ColorRole::ALL {
            writeln!(out, "color-role {:>2} --{}", r.code(), r.name().unwrap()).unwrap();
        }
        for t in crate::TextStyle::ALL {
            writeln!(
                out,
                "text-style {:>2} --font-{}",
                t.code(),
                t.name().unwrap()
            )
            .unwrap();
        }
        for a in crate::TextAlign::ALL {
            writeln!(out, "text-align {} {}", a.code(), a.name().unwrap()).unwrap();
        }
        for v in crate::EnvVar::ALL {
            writeln!(out, "env {} {}", v.code(), v.name().unwrap()).unwrap();
        }
        insta::assert_snapshot!(out);
    }
}
