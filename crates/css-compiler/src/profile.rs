//! Target runtime profiles for CSS compilation (`TargetProfile`).
//!
//! `TargetProfile::Nitro` (the default) targets NitroUI's full engine (Taffy + CssPaint).
//! `TargetProfile::RnLite` targets `@nucss/rn-lite` on stock React Native Fabric (Yoga layout,
//! RN `BaseViewProps` / `ParagraphProps`, without Taffy or `CssPaint`).
//! `TargetProfile::RnFull` targets `@nucss/rn` (full engine with Taffy + CssPaint).
//!
//! Both Fabric profiles validate syntax first, then warn and drop unsupported
//! values. Only features that work in Full should suggest upgrading from Lite.

use css_schema::background::Image;
use css_schema::filter::FilterFn;
use css_schema::{
    AnimationTimeline, Calc, Component, Dimension, Display, FontKerning, FontOpticalSizing,
    FontVariantPosition, LineStyle, ObjectFit, Overflow, Position, RangeEdge, Style, StyleProp,
    TextDecorationLine, TextDecorationStyle, TextWrapStyle, Thickness, TransitionTarget,
    WhiteSpaceCollapse,
};

use crate::compile::{Ctx, Decls, RawDecl, RawRule, Variants};
use crate::select::{self, Sel};

/// Target runtime profile for CSS compilation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TargetProfile {
    /// NitroUI full engine (Taffy layout + CssPaint). Default.
    #[default]
    Nitro,
    /// `@nucss/rn-lite`: stock React Native Fabric (Yoga layout, native props, no Taffy / CssPaint).
    RnLite,
    /// `@nucss/rn`: full React Native engine (Taffy layout + CssPaint).
    RnFull,
}

impl TargetProfile {
    pub(crate) fn is_rn(self) -> bool {
        matches!(self, Self::RnFull | Self::RnLite)
    }
}

const UPGRADE_HINT: &str = "this feature requires `@nucss/rn` (full profile)";

/// A diagnostic for an unsupported CSS property or value on Fabric.
pub(crate) struct RnRejection {
    pub message: String,
    pub help: Option<String>,
    /// True when the diagnostic should point at the declaration value rather than the property name.
    pub on_value: bool,
}

impl RnRejection {
    fn prop(message: impl Into<String>, help: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            help: Some(help.into()),
            on_value: false,
        }
    }

    fn value(message: impl Into<String>, help: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            help: Some(help.into()),
            on_value: true,
        }
    }
}

/// Full and Lite both render text with stock Fabric ParagraphProps.
fn unsupported_text(prop: StyleProp) -> bool {
    use StyleProp as P;
    matches!(prop,
        P::TextUnderlineOffset
        | P::TextDecorationThickness
        | P::TextUnderlinePosition
        | P::Hyphens
        | P::WordBreak
        | P::TextIndent
        | P::FontVariationSettings
        | P::FontFeatureSettings
        | P::FontWidth
        | P::FontOpticalSizing
        | P::FontKerning
        | P::FontVariantLigatures
        | P::FontVariantPosition
        | P::WhiteSpaceCollapse
        | P::TextWrapStyle
        | P::TabSize
        | P::WordSpacing
        | P::VerticalAlign
        | P::OverflowWrap
    )
}

/// Whether `prop` (normalized via `to_physical(false)`) is never supported in `TargetProfile::RnLite`,
/// returning the rejection reason and upgrade hint.
pub(crate) fn unsupported_longhand(prop: StyleProp) -> Option<(&'static str, &'static str)> {
    use StyleProp as P;
    let p = prop.to_physical(false);
    match p {
        // Grid & Order (requires Taffy / @nucss/rn)
        P::GridTemplateColumns
        | P::GridTemplateRows
        | P::GridTemplateAreas
        | P::GridAutoColumns
        | P::GridAutoRows
        | P::GridAutoFlow
        | P::GridColumnStart
        | P::GridColumnEnd
        | P::GridRowStart
        | P::GridRowEnd
        | P::JustifyItems
        | P::JustifySelf => Some((
            "CSS Grid layout is not supported by React Native's Yoga engine in `@nucss/rn-lite`",
            "use Flexbox (`display: flex`) or upgrade to `@nucss/rn` (full profile)",
        )),
        P::Order => Some((
            "`order` is not supported by React Native's Yoga engine in `@nucss/rn-lite`",
            "reorder elements in JSX or upgrade to `@nucss/rn` (full profile)",
        )),

        // Container Queries
        P::ContainerType | P::ContainerName => Some((
            "container queries are not supported in `@nucss/rn-lite`",
            "use `@media` queries or upgrade to `@nucss/rn` (full profile)",
        )),

        // Background layers, Masks, Clip-path (requires CssPaint / @nucss/rn)
        P::BackgroundImage
        | P::BackgroundSize
        | P::BackgroundPositionX
        | P::BackgroundPositionY
        | P::BackgroundRepeat
        | P::BackgroundOrigin
        | P::BackgroundClip
        | P::BackgroundBlendMode
        | P::BackgroundAttachment => Some((
            "background image layers are not supported in `@nucss/rn-lite`",
            "use `background-color` or an `<Image>`, or upgrade to `@nucss/rn` (full profile)",
        )),
        P::MaskImage
        | P::MaskMode
        | P::MaskRepeat
        | P::MaskPosition
        | P::MaskClip
        | P::MaskOrigin
        | P::MaskSize
        | P::MaskComposite => Some((
            "`mask-*` properties are not supported in `@nucss/rn-lite`",
            UPGRADE_HINT,
        )),
        P::ClipPath => Some((
            "`clip-path` is not supported in `@nucss/rn-lite`",
            "use `border-radius` / `overflow: hidden` or upgrade to `@nucss/rn` (full profile)",
        )),

        // Corner shape
        P::CornerShape => Some((
            "`corner-shape` is not supported in `@nucss/rn-lite`",
            UPGRADE_HINT,
        )),

        // Effects & 3D transforms absent from stock RN BaseViewProps
        P::BackdropFilter => Some((
            "`backdrop-filter` is not supported in `@nucss/rn-lite`",
            "use `<LiquidGlassView>` / `<BlurView>`, or upgrade to `@nucss/rn` (full profile)",
        )),
        P::TransformBox | P::TransformStyle | P::PerspectiveOrigin | P::Isolation => Some((
            "this transform/compositing property is not supported by React Native Fabric in `@nucss/rn-lite`",
            UPGRADE_HINT,
        )),

        P::ObjectPosition => Some((
            "`object-position` is not supported by React Native `<Image>` in `@nucss/rn-lite`",
            UPGRADE_HINT,
        )),

        // Scroll-driven timelines & view transitions
        P::AnimationRangeStart
        | P::AnimationRangeEnd
        | P::ScrollTimelineName
        | P::ScrollTimelineAxis
        | P::ViewTimelineName
        | P::ViewTimelineAxis
        | P::ViewTimelineInset
        | P::TimelineScope => Some((
            "scroll-driven animation timelines are not supported in `@nucss/rn-lite`",
            UPGRADE_HINT,
        )),
        P::ViewTransitionName => Some((
            "view transitions are not supported in `@nucss/rn-lite`",
            UPGRADE_HINT,
        )),

        // Scroll snapping, cursor, appearance
        P::Cursor => Some((
            "`cursor` is not supported in `@nucss/rn-lite`",
            UPGRADE_HINT,
        )),
        P::Appearance => Some((
            "`appearance` is not supported in `@nucss/rn-lite`",
            UPGRADE_HINT,
        )),
        P::OverscrollBehaviorX
        | P::OverscrollBehaviorY
        | P::ScrollSnapType
        | P::ScrollSnapAlign
        | P::ScrollSnapStop
        | P::ScrollPaddingTop
        | P::ScrollPaddingRight
        | P::ScrollPaddingBottom
        | P::ScrollPaddingLeft
        | P::ScrollMarginTop
        | P::ScrollMarginRight
        | P::ScrollMarginBottom
        | P::ScrollMarginLeft => Some((
            "scroll snap / overscroll CSS properties are not supported in `@nucss/rn-lite`",
            "configure `<ScrollView>` props directly or upgrade to `@nucss/rn` (full profile)",
        )),

        // Supported in RnLite (some have value-level checks in `check_style`):
        P::Display
        | P::Position
        | P::FlexDirection
        | P::FlexWrap
        | P::JustifyContent
        | P::AlignItems
        | P::AlignSelf
        | P::AlignContent
        | P::FlexGrow
        | P::FlexShrink
        | P::FlexBasis
        | P::RowGap
        | P::ColumnGap
        | P::Width
        | P::Height
        | P::MinWidth
        | P::MinHeight
        | P::MaxWidth
        | P::MaxHeight
        | P::AspectRatio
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
        | P::OverflowX
        | P::OverflowY
        | P::Direction
        | P::ZIndex
        | P::BoxSizing
        | P::Color
        | P::BackgroundColor
        | P::Opacity
        | P::BorderTopWidth
        | P::BorderRightWidth
        | P::BorderBottomWidth
        | P::BorderLeftWidth
        | P::BorderTopColor
        | P::BorderRightColor
        | P::BorderBottomColor
        | P::BorderLeftColor
        | P::BorderTopStyle
        | P::BorderRightStyle
        | P::BorderBottomStyle
        | P::BorderLeftStyle
        | P::BorderTopLeftRadius
        | P::BorderTopRightRadius
        | P::BorderBottomRightRadius
        | P::BorderBottomLeftRadius
        | P::OutlineWidth
        | P::OutlineStyle
        | P::OutlineColor
        | P::OutlineOffset
        | P::BoxShadow
        | P::Transform
        | P::Translate
        | P::Rotate
        | P::Scale
        | P::TransformOrigin
        | P::Perspective
        | P::BackfaceVisibility
        | P::Filter
        | P::MixBlendMode
        | P::PointerEvents
        | P::Visibility
        | P::ColorScheme
        | P::FontFamily
        | P::FontSize
        | P::FontWeight
        | P::FontStyle
        | P::LineHeight
        | P::LetterSpacing
        | P::TextAlign
        | P::TextTransform
        | P::TextDecorationLine
        | P::TextDecorationColor
        | P::TextDecorationStyle
        | P::FontVariantNumeric
        | P::FontVariantCaps
        | P::LineClamp
        | P::TextOverflow
        | P::TextWrapMode
        | P::TextShadow
        | P::UserSelect
        | P::AccentColor
        | P::ObjectFit
        | P::TransitionProperty
        | P::TransitionDuration
        | P::TransitionTimingFunction
        | P::TransitionDelay
        | P::TransitionBehavior
        | P::AnimationName
        | P::AnimationDuration
        | P::AnimationDelay
        | P::AnimationIterationCount
        | P::AnimationDirection
        | P::AnimationFillMode
        | P::AnimationPlayState
        | P::AnimationTimingFunction
        | P::AnimationTimeline
        | P::AnimationComposition
        | P::InterpolateSize
        | P::Frame
        | P::Stack
        | P::Hit
        | P::Placeholder
        | P::Runs
        // Logical properties were already mapped via `to_physical(false)` above, and `Unknown`
        // is never produced by the compiler.
        | P::PaddingInlineStart
        | P::PaddingInlineEnd
        | P::MarginInlineStart
        | P::MarginInlineEnd
        | P::InsetInlineStart
        | P::InsetInlineEnd
        | P::BorderInlineStartWidth
        | P::BorderInlineEndWidth
        | P::BorderInlineStartStyle
        | P::BorderInlineEndStyle
        | P::BorderInlineStartColor
        | P::BorderInlineEndColor
        | P::BorderStartStartRadius
        | P::BorderStartEndRadius
        | P::BorderEndStartRadius
        | P::BorderEndEndRadius
        | P::ScrollMarginInlineStart
        | P::ScrollMarginInlineEnd
        | P::ScrollPaddingInlineStart
        | P::ScrollPaddingInlineEnd
        | P::Unknown(_)
        | _ => None,
    }
}

/// Checks whether a `Style` contains any container-relative length unit (`cqw`/`cqh`/`cqmin`/`cqmax`).
fn has_container_unit(style: &Style) -> bool {
    let mut found = false;
    style.lengths(&mut |l| {
        if l.unit.is_container() {
            found = true;
        }
    });
    found
}

/// Evaluate only absolute lengths. Check each intermediate result so that min/max cannot
/// hide an overflowing product or a dependency on a percentage basis, font or viewport.
fn static_length_px(calc: &Calc) -> Option<f32> {
    let px = match calc {
        Calc::Length(l) if l.unit == css_schema::LengthUnit::Px => l.value,
        Calc::Length(_) | Calc::Env { .. } | Calc::Percent(_) => return None,
        Calc::Scale(term, factor) => static_length_px(term)? * factor,
        Calc::Sum(terms) => terms.iter().map(static_length_px).sum::<Option<f32>>()?,
        Calc::Min(terms) | Calc::Max(terms) => {
            let combine = if matches!(calc, Calc::Min(_)) { f32::min } else { f32::max };
            let (first, rest) = terms.split_first()?;
            rest.iter().try_fold(static_length_px(first)?, |acc, term| {
                Some(combine(acc, static_length_px(term)?))
            })?
        }
    };
    px.is_finite().then_some(px)
}

fn multiple_text_shadows(style: &Style) -> bool {
    match style {
        Style::Shadows(StyleProp::TextShadow, list) => list.len() > 1,
        Style::Pending { prop: StyleProp::TextShadow, value, .. } =>
            value.contains(&css_schema::Component::Comma),
        _ => false,
    }
}

fn web_only_display(value: &str) -> RnRejection {
    RnRejection::value(
        format!("`display: {value}` is web-only in `@nucss/rn-lite`: on iOS and Android a view is always a flex container"),
        "to show a view hidden with `hidden`, use `flex` (for example `hidden md:flex`); the web keeps this value",
    )
}

/// Check shared Fabric limits before the Yoga-only ones. A silent drop is an
/// initial value with no effect on the target.
fn check_style(profile: TargetProfile, style: &Style) -> Result<bool, RnRejection> {
    let prop = style.prop();
    if unsupported_text(prop) {
        let help = match prop {
            StyleProp::Hyphens => "use explicit line breaks or soft hyphens in the text",
            StyleProp::FontVariationSettings | StyleProp::FontFeatureSettings =>
                "select a linked font face with `font-family` and `font-weight`",
            _ => "use standard React Native Text styles or a custom text component",
        };
        return Err(RnRejection::prop(
            format!("`{}` is dropped: React Native's ParagraphProps cannot apply it", prop.name().unwrap_or("?")),
            help,
        ));
    }
    match style {
        Style::InterpolateSize(true) => return Err(RnRejection::value(
            "`interpolate-size: allow-keywords` is not supported on React Native",
            "transition between two numeric sizes instead",
        )),
        Style::InterpolateSize(false) => return Ok(false),
        _ if multiple_text_shadows(style) => return Err(RnRejection::value(
            "multiple `text-shadow` layers are dropped: React Native supports one text shadow",
            "use a single `text-shadow`",
        )),
        Style::TextDecorationLine(bits) if bits & TextDecorationLine::OVERLINE != 0 =>
            return Err(RnRejection::value(
                "`text-decoration-line: overline` is not supported on React Native",
                "use `none`, `underline` or `line-through`",
            )),
        Style::TextDecorationStyle(TextDecorationStyle::Wavy) => return Err(RnRejection::value(
            "`text-decoration-style: wavy` is not supported on React Native",
            "use `solid`, `double`, `dotted` or `dashed`",
        )),
        _ => {}
    }
    if profile == TargetProfile::RnFull {
        return Ok(true);
    }
    // `background-image: none` is a no-op (e.g. Tailwind `bg-none`); drop silently with 0 warnings.
    if let Style::BackgroundImage(layers) = style
        && layers.len() == 1
        && matches!(layers[0], Image::None)
    {
        return Ok(false);
    }

    if let Some((why, help)) = unsupported_longhand(prop) {
        // A deferred image may resolve to a gradient or a bundled asset.
        // Switching to Full only addresses the former.
        let help = match style {
            Style::Pending { prop: StyleProp::BackgroundImage | StyleProp::MaskImage, .. } =>
                "use `@nucss/rn` for gradients. Metro cannot bundle CSS image URLs. For images, use `<Image>` with `require()`",
            _ => help,
        };
        return Err(RnRejection::prop(
            format!("`{}` is dropped in `@nucss/rn-lite`: {why}", prop.name().unwrap_or("?")),
            help,
        ));
    }

    // Container query units (`cqw`, `cqh`, `cqi`, `cqb`, `cqmin`, `cqmax`) anywhere in a length.
    if has_container_unit(style) {
        return Err(RnRejection::value(
            format!(
                "`{}` uses container query units (`cq*`), which are not supported in `@nucss/rn-lite`",
                prop.name().unwrap_or("?")
            ),
            "use viewport units (`vw`/`vh`) or percentages, or upgrade to `@nucss/rn` (full profile)",
        ));
    }

    match style {
        Style::Display(d) => match d {
            Display::Flex | Display::None | Display::Contents => Ok(true),
            Display::Grid | Display::InlineGrid => Err(RnRejection::value(
                format!(
                    "`display: {}` is not supported by React Native's Yoga engine in `@nucss/rn-lite`",
                    d.name().unwrap_or("grid")
                ),
                "Yoga supports `flex`, `none` and `contents`; use `display: flex` or upgrade to `@nucss/rn` (full profile)",
            )),
            Display::Block
            | Display::FlowRoot
            | Display::Inline
            | Display::InlineBlock
            | Display::InlineFlex => Err(web_only_display(d.name().unwrap_or("?"))),
            _ => Err(RnRejection::value(
                "`display` value is not supported in `@nucss/rn-lite`",
                "Yoga supports `flex`, `none` and `contents`; upgrade to `@nucss/rn` (full profile)",
            )),
        },

        Style::Position(Position::Fixed) => Err(RnRejection::value(
            "`position: fixed` is not supported by React Native's Yoga engine in `@nucss/rn-lite`",
            "use `position: absolute` or upgrade to `@nucss/rn` (full profile)",
        )),
        Style::Position(Position::Sticky) => Err(RnRejection::value(
            "`position: sticky` is not supported in `@nucss/rn-lite`",
            "use `<ScrollView stickyHeaderIndices>` or upgrade to `@nucss/rn` (full profile)",
        )),

        Style::Overflow(Overflow::Clip) | Style::OverflowY(Overflow::Clip) => {
            Err(RnRejection::value(
                "`overflow: clip` is not supported by React Native Fabric in `@nucss/rn-lite`",
                "use `overflow: hidden` or upgrade to `@nucss/rn` (full profile)",
            ))
        }

        // Intrinsic sizing keywords & `stretch` in Yoga dimensions
        Style::Width(d)
        | Style::Height(d)
        | Style::MinWidth(d)
        | Style::MinHeight(d)
        | Style::MaxWidth(d)
        | Style::MaxHeight(d)
        | Style::FlexBasis(d)
        | Style::MarginTop(d)
        | Style::MarginRight(d)
        | Style::MarginBottom(d)
        | Style::MarginLeft(d)
        | Style::Top(d)
        | Style::Right(d)
        | Style::Bottom(d)
        | Style::Left(d)
        | Style::LogicalDimension(_, d)
            if d.is_sizing_keyword() =>
        {
            let kw = match d {
                Dimension::MinContent => "min-content",
                Dimension::MaxContent => "max-content",
                Dimension::FitContent => "fit-content",
                Dimension::FitContentOf(_) => "fit-content()",
                Dimension::Stretch => "stretch",
                _ => "?",
            };
            Err(RnRejection::value(
                format!(
                    "`{}: {kw}` is not supported by React Native's Yoga engine in `@nucss/rn-lite`",
                    prop.name().unwrap_or("?")
                ),
                UPGRADE_HINT,
            ))
        }

        Style::FitContentCalc(p, _) => Err(RnRejection::value(
            format!(
                "`{}: fit-content(...)` is not supported by React Native's Yoga engine in `@nucss/rn-lite`",
                p.name().unwrap_or("?")
            ),
            UPGRADE_HINT,
        )),

        Style::CalcSize(p, ..) => Err(RnRejection::value(
            format!(
                "`{}: calc-size(...)` is not supported in `@nucss/rn-lite`",
                p.name().unwrap_or("?")
            ),
            UPGRADE_HINT,
        )),

        // Mixed percentage + length / min / max calc on Yoga layout props cannot be represented as a single YGValue.
        Style::Calc(p, calc) => {
            let phys = p.to_physical(false);
            if Calc::PROPS.contains(&phys)
                && calc.has_percent()
                && !matches!(calc, Calc::Percent(_))
            {
                return Err(RnRejection::value(
                    format!(
                        "`{}` mixes `%` with lengths in `calc()`/`min()`/`max()`, which React Native's Yoga engine cannot evaluate in `@nucss/rn-lite`",
                        p.name().unwrap_or("?")
                    ),
                    UPGRADE_HINT,
                ));
            }
            Ok(true)
        }

        // Border & outline styles absent from RN BaseViewProps
        Style::BorderTopStyle(k)
        | Style::BorderRightStyle(k)
        | Style::BorderBottomStyle(k)
        | Style::BorderLeftStyle(k)
        | Style::LogicalLineStyle(_, k)
        | Style::OutlineStyle(k)
            if matches!(
                k,
                LineStyle::Double
                    | LineStyle::Groove
                    | LineStyle::Ridge
                    | LineStyle::Inset
                    | LineStyle::Outset
                    | LineStyle::Auto
            ) =>
        {
            Err(RnRejection::value(
                format!(
                    "`{}: {}` is not supported by React Native Fabric in `@nucss/rn-lite`",
                    prop.name().unwrap_or("?"),
                    k.name().unwrap_or("?")
                ),
                "React Native supports `solid`, `dotted`, `dashed` and `none`; upgrade to `@nucss/rn` (full profile)",
            ))
        }

        // Fabric accepts one radius per corner. Two expressions can yield the same length.
        Style::Radius(p, h, v) if h != v => Err(RnRejection::value(
            format!(
                "elliptical `{}` (different horizontal and vertical radii) is not supported in `@nucss/rn-lite`",
                p.name().unwrap_or("?")
            ),
            "use a single radius length or percentage, or upgrade to `@nucss/rn` (full profile)",
        )),
        Style::RadiusCalc(_, h, v)
            if static_length_px(h).is_some_and(|px| {
                (0.0..=crate::value::CALC_MAX).contains(&px) && static_length_px(v) == Some(px)
            }) => Ok(true),
        Style::RadiusCalc(p, ..) => Err(RnRejection::value(
            format!(
                "`calc()` in `{}` is not supported in `@nucss/rn-lite`",
                p.name().unwrap_or("?")
            ),
            UPGRADE_HINT,
        )),

        // Inset box-shadows
        Style::BoxShadow(list) if list.iter().any(|s| s.inset) => Err(RnRejection::value(
            "`box-shadow: inset ...` is not supported by React Native Fabric in `@nucss/rn-lite`",
            "use outer shadows only or upgrade to `@nucss/rn` (full profile)",
        )),
        Style::Shadows(StyleProp::BoxShadow, list) if list.iter().any(|s| s.inset) => {
            Err(RnRejection::value(
                "`box-shadow: inset ...` is not supported by React Native Fabric in `@nucss/rn-lite`",
                "use outer shadows only or upgrade to `@nucss/rn` (full profile)",
            ))
        }

        // Filter `-nuc-material(...)`
        Style::Filters(StyleProp::Filter, list)
            if list.iter().any(|f| matches!(f, FilterFn::Material(..))) =>
        {
            Err(RnRejection::value(
                "`filter: -nuc-material(...)` is not supported in `@nucss/rn-lite`",
                "use `<LiquidGlassView>` / `<BlurView>`, or upgrade to `@nucss/rn` (full profile)",
            ))
        }

        // `object-fit: scale-down` (synced with rn-engine Wave 1)
        Style::ObjectFit(ObjectFit::ScaleDown) => Err(RnRejection::value(
            "`object-fit: scale-down` is not supported in `@nucss/rn-lite`",
            "use `cover`, `contain`, `fill` or `none`, or upgrade to `@nucss/rn` (full profile)",
        )),

        // Scroll/view animation timelines
        Style::AnimationTimeline(list)
            if list.iter().any(|t| *t != AnimationTimeline::Auto) =>
        {
            Err(RnRejection::value(
                "scroll/view `animation-timeline` is not supported in `@nucss/rn-lite`",
                UPGRADE_HINT,
            ))
        }

        // `-nuc-frame` transition target
        Style::TransitionProperty(targets)
            if targets.contains(&TransitionTarget::Prop(StyleProp::Frame)) =>
        {
            Err(RnRejection::value(
                "`-nuc-frame` is not a valid transition target in `@nucss/rn-lite`",
                "transition layout properties directly (e.g. `transition: width 300ms`)",
            ))
        }

        _ => Ok(true),
    }
}

/// Suppress unsupported longhands generated by an otherwise supported
/// shorthand. This includes CSS-wide resets, even when an unresolved var()
/// turned the shorthand into unset. Explicit longhands still get diagnosed.
fn is_shorthand_initial_default(decl_name: &str, style: &Style) -> bool {
    use StyleProp as P;
    let implicit = match style {
        Style::Pending { prop, .. } | Style::Wide(prop, _) => Some(*prop),
        _ => None,
    };
    if decl_name.eq_ignore_ascii_case("text-decoration")
        || decl_name.eq_ignore_ascii_case("-webkit-text-decoration")
    {
        return matches!(style, Style::TextDecorationThickness(Thickness::Auto))
            || implicit == Some(P::TextDecorationThickness);
    }
    if decl_name.eq_ignore_ascii_case("white-space") {
        return matches!(style, Style::WhiteSpaceCollapse(WhiteSpaceCollapse::Collapse))
            || implicit == Some(P::WhiteSpaceCollapse);
    }
    if decl_name.eq_ignore_ascii_case("text-wrap") {
        return matches!(style, Style::TextWrapStyle(TextWrapStyle::Auto))
            || implicit == Some(P::TextWrapStyle);
    }
    if decl_name.eq_ignore_ascii_case("font") || decl_name.eq_ignore_ascii_case("font-variant") {
        return matches!(
            style,
            Style::FontVariantLigatures(0)
                | Style::FontVariantPosition(FontVariantPosition::Normal)
                | Style::FontKerning(FontKerning::Auto)
                | Style::FontOpticalSizing(FontOpticalSizing::Auto)
        ) || matches!(style, Style::FontWidth(w) if (*w - 100.0).abs() < f32::EPSILON)
            || matches!(
                implicit,
                Some(P::FontVariantLigatures | P::FontVariantPosition | P::FontWidth
                    | P::FontKerning | P::FontOpticalSizing)
            );
    }
    if decl_name.eq_ignore_ascii_case("animation") {
        return matches!(
            style,
            Style::AnimationRangeStart(v) | Style::AnimationRangeEnd(v)
                if v.iter().all(|e| *e == RangeEdge::Normal)
        ) || matches!(implicit, Some(P::AnimationRangeStart | P::AnimationRangeEnd));
    }
    false
}

fn asset_function(token: &Component) -> bool {
    matches!(token, Component::Function(f, _) if f == "url" || f.ends_with("image-set"))
}

fn needs_asset(style: &Style) -> bool {
    match style {
        Style::BackgroundImage(layers) | Style::MaskImage(layers) =>
            layers.iter().any(|l| matches!(l, Image::Url(_) | Image::Set(_))),
        Style::Pending { prop: StyleProp::BackgroundImage | StyleProp::MaskImage, value, .. } =>
            value.iter().any(asset_function),
        _ => false,
    }
}

/// Fabric has a single Boolean selectable prop. Preserve selection and
/// tell the author which additional CSS guarantee the host cannot make.
fn selection_limit(style: &Style) -> Option<&'static str> {
    match style {
        Style::UserSelect(css_schema::UserSelect::All) => Some(
            "`user-select: all` enables selection on React Native but cannot enforce selecting the entire text",
        ),
        Style::UserSelect(css_schema::UserSelect::Contain) => Some(
            "`user-select: contain` enables selection on React Native but cannot enforce selection boundaries",
        ),
        _ => None,
    }
}

const SELECTION_HELP: &str = "use `user-select: text` for ordinary text selection";

/// Only a top-level substitution can supply a decoration line, style or thickness.
/// For colors, keep the surrounding function and its known arguments intact so
/// the grammar can reject a bad space, duplicate color or out-of-range share.
#[derive(Clone, Copy)]
enum FallbackSlot {
    Value,
    Decoration { fixed: bool },
    Color,
    ColorArgs { in_gradient: bool },
    ColorList,
    Gradient,
}

/// A channel or stop may still have its own fallback in the diagnostic copy.
/// Platform roles are colors even when the optional share precedes them.
fn unknown_color_arg(token: &Component) -> bool {
    use Component::*;
    matches!(token, Function(f, args) if f == "var"
        && matches!(args.first().and_then(|a| a.first()), Some(Ident(n)) if !crate::compile::is_role(n)))
}

/// Keep the paths to the first comma-separated fallbacks in this group.
/// A var() can forward another list, but other functions own their commas.
/// Leave each list's contents intact for the next pass.
fn retain_color_lists(args: &mut [Vec<Component>]) -> bool {
    let mut found = false;
    for token in args.iter_mut().flatten() {
        if let Component::Function(f, fields) = token
            && f == "var" && fields.len() > 1
        {
            if fields.len() > 2 || retain_color_lists(&mut fields[1..]) {
                found = true;
            } else {
                fields.truncate(1);
            }
        }
    }
    found
}

/// Keep relative channel expressions intact for the channel grammar, including
/// its own function names, arities and parentheses. Only operands are unknown.
fn relative_operands(tokens: &mut [Component], xyz: &mut bool) -> bool {
    use Component::*;
    let mut deferred = false;
    for token in tokens {
        if unknown_color_arg(token) {
            *token = Ident("none".into());
            deferred = true;
        } else if let Function(_, args) = token {
            for arg in args {
                deferred |= relative_operands(arg, xyz);
            }
        } else if let Ident(word) = token {
            *xyz |= ["x", "y", "z"].iter().any(|axis| word.eq_ignore_ascii_case(axis));
        }
    }
    deferred
}

/// Fill holes in the diagnostic copy only after splitting expanded arguments.
/// A nested fallback can supply one channel, several channels or even commas.
/// Keep known fields for the ordinary grammar to validate.
fn fill_color_slots(name: &str, args: &mut [Vec<Component>]) {
    use Component::*;
    let single = args.len() == 1;
    let has_space = name == "color-mix" && args.len() == 3;
    for (i, arg) in args.iter_mut().enumerate() {
        let color = || Ident("currentcolor".into());
        if name == "color-mix" {
            if has_space && i == 0 {
                let space = if arg.len() == 4 { "lch" } else { "srgb" };
                for (token, word) in arg.iter_mut().zip(["in", space, "shorter", "hue"]) {
                    if unknown_color_arg(token) {
                        *token = Ident(word.into());
                    }
                }
            } else {
                // Each input has one color and at most one percentage, in either order.
                let mut needs_color = arg.iter().all(|t| matches!(t, Percent(_)) || unknown_color_arg(t));
                for token in arg.iter_mut().filter(|t| unknown_color_arg(t)) {
                    *token = if needs_color { color() } else { Percent(50.0) };
                    needs_color = false;
                }
            }
            continue;
        }

        let relative = matches!(arg.first(), Some(Ident(s)) if s == "from");
        let offset = if relative { 2 } else { 0 };
        let first = offset + usize::from(name == "color");
        let end = arg.iter().position(|t| *t == Slash).unwrap_or(arg.len());
        if single && end < first + 3
            && arg.get(first..end).is_some_and(|ts| ts.iter().any(unknown_color_arg))
        {
            // A bare variable may contain several channels, as in rgb(var(--rgb)).
            arg.splice(end..end, std::iter::repeat_n(Ident("none".into()), first + 3 - end));
        }
        if relative && arg.len() > first {
            let mut xyz = false;
            let deferred = relative_operands(&mut arg[first..], &mut xyz);
            if name == "color" && xyz && unknown_color_arg(&arg[offset]) {
                arg[offset] = Ident("xyz".into());
            }
            // Validate an explicit origin, then defer evaluation. Otherwise a
            // missing operand in a divisor could reject a valid channel program.
            if deferred && !unknown_color_arg(&arg[1])
                && crate::value::color(&crate::grammar::from_wire(&arg[1..2])[0]).is_ok()
            {
                arg[1] = color();
            }
        }
        for (index, token) in arg.iter_mut().enumerate() {
            if !unknown_color_arg(token) {
                if !relative && index >= first
                    && matches!(token, Function(_, args) if args.iter().any(|a| Component::reads_var(a)))
                    && let Some(channel) = crate::value::deferred::channel(token)
                {
                    *token = channel;
                }
                continue;
            }
            *token = if relative && index == 1 {
                color()
            } else if name == "color" && index == offset {
                Ident("srgb".into())
            } else {
                Ident("none".into())
            };
        }
    }
}

/// Take one consistent scheme and one set of fallbacks without enumerating
/// combinations. A comma in a fallback also separates arguments in its parent.
#[derive(Default)]
struct Fallback {
    dark: bool,
    saw_scheme: bool,
    used_fallback: bool,
}

impl Fallback {
    fn arguments(&mut self, args: &[Vec<Component>], pos: FallbackSlot) -> Option<Vec<Vec<Component>>> {
        let mut expanded = Vec::with_capacity(args.len());
        for arg in args {
            let mut tokens = Vec::new();
            self.expand(arg, pos, &mut tokens)?;
            let mut part = Vec::new();
            for token in tokens {
                if token == Component::Comma {
                    expanded.push(std::mem::take(&mut part));
                } else {
                    part.push(token);
                }
            }
            expanded.push(part);
        }
        Some(expanded)
    }

    /// Check one color at a time, after selecting the scheme and resolving
    /// nested colors. A fallback can add separators, several tokens or none.
    /// Try these changes together, never a product of per-variable choices.
    fn gradient_color(&mut self, name: &str, args: Vec<Vec<Component>>) -> Component {
        let color = |mut parts: Vec<Vec<Component>>| {
            fill_color_slots(name, &mut parts);
            Component::Function(name.into(), parts)
        };
        let valid = |c: &Component| {
            let wire = crate::grammar::from_wire(std::slice::from_ref(c));
            crate::value::color(&wire[0]).is_ok()
        };
        let open = color(args.clone());
        if valid(&open) {
            return open;
        }

        // An optional alpha or interpolation method may come from a
        // fallback while a supplied channel ignores its own bad fallback.
        let mut shape = args.clone();
        let (mut scalar, mut sequence) = (false, false);
        for token in shape.iter_mut().flatten() {
            if let Component::Function(f, fields) = token
                && f == "var" && fields.len() > 1
            {
                if fields.len() == 2 && fields[1].len() == 1 {
                    scalar = true;
                    fields.truncate(1);
                } else {
                    sequence = true;
                }
            }
        }
        let pos = FallbackSlot::ColorArgs { in_gradient: false };
        if scalar && sequence && let Some(parts) = self.arguments(&shape, pos) {
            let candidate = color(parts);
            if valid(&candidate) {
                return candidate;
            }
        }
        // Open one group of lists at a time. A channel with its own comma
        // fallback may already fit, so try the outer list before opening it.
        // Each pass adds an argument. Only legacy channel syntax takes
        // up to four arguments, and color-mix takes at most three.
        let limit = if name == "color-mix" { 3 } else { 4 };
        let mut parts = args.clone();
        while parts.len() < limit && retain_color_lists(&mut parts)
            && let Some(next) = self.arguments(&parts, FallbackSlot::ColorList)
            && next.len() > parts.len()
        {
            let candidate = color(next.clone());
            if valid(&candidate) {
                return candidate;
            }
            parts = next;
        }
        // Failure to expand an optional fallback must not skip validation
        // of fixed arguments or later layers in the enclosing declaration.
        self.arguments(&args, pos).map(color).unwrap_or(open)
    }

    fn expand(
        &mut self,
        value: &[Component],
        pos: FallbackSlot,
        out: &mut Vec<Component>,
    ) -> Option<()> {
        for token in value {
            match token {
                Component::Function(f, args) if f == "var" => {
                    let [name, rest @ ..] = args.as_slice() else { return None };
                    let [Component::Ident(name)] = name.as_slice() else { return None };
                    if crate::compile::is_role(name) {
                        out.push(Component::Function(f.clone(), vec![args[0].clone()]));
                    } else if name == "--" && matches!(pos, FallbackSlot::ColorArgs { .. } | FallbackSlot::ColorList) {
                        // The reserved name cannot supply a channel. Keep the invalid
                        // reference in the diagnostic copy for the color grammar.
                        out.push(Component::Function(f.clone(), Vec::new()));
                    } else if !name.starts_with("--") {
                        return None;
                    } else if rest.is_empty() || matches!(pos, FallbackSlot::Gradient
                        | FallbackSlot::ColorArgs { in_gradient: true }
                        | FallbackSlot::Decoration { fixed: true })
                    {
                        match pos {
                            FallbackSlot::Value => return None,
                            FallbackSlot::Decoration { .. } => {}
                            FallbackSlot::Color => out.push(Component::Ident("currentcolor".into())),
                            FallbackSlot::ColorArgs { .. } | FallbackSlot::ColorList | FallbackSlot::Gradient =>
                                out.push(token.clone()),
                        }
                    } else {
                        // A fallback inside a color cannot introduce a layer,
                        // shadow or decoration. Preserve the outer condition.
                        self.used_fallback |= matches!(
                            pos, FallbackSlot::Value | FallbackSlot::Decoration { .. }
                        );
                        let inner = match pos {
                            FallbackSlot::ColorList if rest.len() > 1 => FallbackSlot::ColorArgs { in_gradient: true },
                            _ => pos,
                        };
                        for (i, arg) in rest.iter().enumerate() {
                            if i > 0 {
                                out.push(Component::Comma);
                            }
                            self.expand(arg, inner, out)?;
                        }
                    }
                }
                Component::Function(f, args) if f == "light-dark" => {
                    let [light, night] = args.as_slice() else { return None };
                    self.saw_scheme = true;
                    let branch = match pos {
                        FallbackSlot::Gradient | FallbackSlot::ColorArgs { in_gradient: true } => pos,
                        _ => FallbackSlot::Color,
                    };
                    self.expand(if self.dark { night } else { light }, branch, out)?;
                }
                Component::Function(f, args) if matches!(pos, FallbackSlot::Gradient)
                    && crate::value::is_calc(f) && args.iter().any(|a| Component::reads_var(a)) => {
                    // A position expression stays inside one stop.
                    out.push(Component::Number(0.));
                }
                Component::Function(f, args) if matches!(pos, FallbackSlot::Decoration { .. })
                    && crate::value::is_calc(f) && args.iter().any(|a| Component::reads_var(a)) => {
                    // An invalid expression never reaches the Fabric filter.
                    if !crate::value::deferred::thickness(token) {
                        return None;
                    }
                    out.push(Component::Ident("from-font".into()));
                }
                Component::Function(f, args) => {
                    let inner = if matches!(pos, FallbackSlot::ColorList) {
                        FallbackSlot::ColorArgs { in_gradient: true }
                    } else if matches!(pos, FallbackSlot::ColorArgs { .. }) {
                        pos
                    } else if is_gradient(f) {
                        FallbackSlot::Gradient
                    } else if crate::value::is_color_function(f) {
                        // Neither a stop nor its channels can supply the adjacent
                        // image. An unused channel fallback cannot invalidate it.
                        FallbackSlot::ColorArgs { in_gradient: matches!(pos, FallbackSlot::Gradient) }
                    } else {
                        FallbackSlot::Value
                    };
                    let mut expanded = self.arguments(args, inner)?;
                    if matches!(inner, FallbackSlot::Gradient) {
                        fill_gradient_slots(&mut expanded);
                    } else if crate::value::is_color_function(f) {
                        if matches!(inner, FallbackSlot::ColorArgs { in_gradient: true })
                            && expanded.iter().any(|arg| Component::reads_var(arg))
                        {
                            out.push(self.gradient_color(f, expanded));
                            continue;
                        }
                        fill_color_slots(f, &mut expanded);
                    }
                    out.push(Component::Function(f.clone(), expanded));
                }
                other => out.push(other.clone()),
            }
        }
        Some(())
    }
}

/// Parse the whole candidate so that a shorthand, including its fixed
/// components, is checked with the same grammar as at substitution time.
fn fallback_warning(
    profile: TargetProfile,
    name: &str,
    styles: &[Style],
    assets_only: bool,
) -> Option<RnRejection> {
    let Some(Style::Pending { from, value, .. }) = styles.first() else { return None };
    let from = match from.as_str() {
        "-webkit-text-decoration" => "text-decoration",
        other => other,
    };
    if !matches!(from, "background" | "mask" | "background-image" | "mask-image"
        | "interpolate-size" | "text-shadow" | "user-select"
        | "text-decoration" | "text-decoration-line" | "text-decoration-style")
    {
        return None;
    }
    // Lite already reports a property it drops in its entirety.
    if profile == TargetProfile::RnLite
        && styles.iter().all(|s| unsupported_longhand(s.prop()).is_some())
    {
        return None;
    }
    let decoration = matches!(from, "text-decoration" | "text-decoration-line" | "text-decoration-style");
    // Try fixed decoration components before expanding any top-level fallback.
    // A fallback inside a color never makes an explicit wavy or overline conditional.
    let positions: &[FallbackSlot] = if decoration {
        &[FallbackSlot::Decoration { fixed: true }, FallbackSlot::Decoration { fixed: false }]
    } else {
        &[FallbackSlot::Value]
    };
    // A color fallback cannot make an explicit layer component conditional.
    let fixed_layer = !assets_only && profile == TargetProfile::RnLite && from == "background"
        && value.iter().any(unknown_color_arg) && has_fixed_layer(value);
    let mut expanded = false;
    for &pos in positions {
        for dark in [false, true] {
            let mut candidate = Fallback { dark, ..Default::default() };
            let mut tokens = Vec::new();
            let complete = candidate.expand(value, pos, &mut tokens).is_some();
            expanded |= complete;
            if complete && !tokens.is_empty()
                && let Ok(built) = crate::grammar::declaration(from, &crate::grammar::from_wire(&tokens))
                && (!assets_only || built.iter().any(needs_asset))
                && let Some(mut reason) = fallback_limit(profile, from, &built)
            {
                // A var() may contain the entire list, or just a stop in a
                // neighboring gradient. Only the image's own origin matters.
                let conditional = if built.iter().any(needs_asset) {
                    let mut selected = Vec::new();
                    select_layer_scheme(&mut candidate, value, &mut selected)?;
                    !selected.iter().any(|t| asset_function(t))
                } else {
                    candidate.used_fallback && !fixed_layer
                };
                reason.message = match pos {
                    FallbackSlot::Decoration { fixed: true } => reason.message,
                    _ if conditional =>
                        format!("if the `var()` fallback for `{}` is used, {}", name, reason.message),
                    _ => format!("`{}`: {}", name, reason.message),
                };
                return Some(reason);
            }
            if !candidate.saw_scheme {
                break;
            }
        }
    }
    // Only fall back to a partial parse if there was no complete candidate.
    // A rejected complete shorthand (e.g. two colors) has no layer to drop.
    (fixed_layer && !expanded).then(|| RnRejection::value(format!("`{name}`: {LITE_LAYER}"), LITE_LAYER_HELP))
}

/// A position has at most four components. When a variable between offsets
/// stands for an axis, removing it can make the remaining position invalid.
/// Restore one missing axis only at an actual gap. Prefer the initial position
/// when a single coordinate can be completed without implying center.
fn complete_position(parts: &mut Vec<Component>, gaps: &[usize]) {
    use crate::grammar::{background::position, from_wire};
    use css_schema::background::Position;
    if parts.is_empty() || parts.len() >= 4 || gaps.is_empty() {
        return;
    }
    let parsed = position(&from_wire(parts));
    if parsed.is_ok() && parts.len() > 1 {
        return;
    }
    for &gap in gaps {
        for axis in ["left", "top"] {
            parts.insert(gap, Component::Ident(axis.into()));
            if let Ok(p) = position(&from_wire(parts))
                && (parsed.is_err() || p == Position::START)
            {
                return;
            }
            parts.remove(gap);
        }
    }
}

/// Keep the boundaries of the fixed components. A variable can occupy a
/// whole layer, a required position before '/' or a required size after it.
/// Initial values fill those slots for validation only, never for output.
fn fixed_background_layer(layer: &[Component], fixed: &mut Vec<Component>) {
    use Component::*;
    if layer.is_empty() {
        return; // The grammar must reject an empty layer.
    }
    let start = fixed.len();
    let mut gaps = Vec::new();
    let mut boxes = Vec::new();
    let mut pos = None;
    let mut slash = None;
    for t in layer {
        let i = fixed.len();
        if unknown_color_arg(t) {
            if gaps.last() != Some(&i) {
                gaps.push(i);
            }
            continue;
        }
        let word = match t {
            Ident(s) => s.to_ascii_lowercase(),
            _ => String::new(),
        };
        if *t == Slash {
            slash = Some(i);
        } else if matches!(
            word.as_str(),
            "border-box" | "padding-box" | "content-box" | "text"
        ) {
            boxes.push((i, word));
        } else if slash.is_none()
            && (matches!(t, Dimension(..) | Percent(_) | Number(_))
                || matches!(word.as_str(), "left" | "top" | "right" | "bottom" | "center"))
        {
            let range = pos.get_or_insert(i..i);
            if range.end == i {
                range.end += 1;
            }
        }
        fixed.push(t.clone());
    }
    if gaps.is_empty() {
        return;
    }
    if fixed.len() == start {
        fixed.push(Ident("none".into()));
        return;
    }
    let size = |t: &Component| {
        matches!(t, Dimension(..) | Percent(_) | Number(_))
            || matches!(t, Ident(s) if matches!(s.to_ascii_lowercase().as_str(), "cover" | "contain" | "auto"))
    };
    // A box can only occupy a gap between whole shorthand groups. Check
    // the original gap indices before filling a missing axis or size.
    let group = if let Some(i) = slash {
        let sizes = fixed[i + 1..].iter().take(2).take_while(|t| size(t)).count();
        pos.as_ref().map_or(i, |p| p.start)..i + 1 + sizes
    } else {
        pos.clone().unwrap_or_default()
    };
    let repeat = |t: &Component| matches!(t, Ident(s)
        if css_schema::background::BgRepeat::from_name(&s.to_ascii_lowercase()).is_some());
    let can_fit_box = |&g: &usize| {
        !(group.start < g && g < group.end
            || g > start && g < fixed.len() && repeat(&fixed[g - 1]) && repeat(&fixed[g]))
    };
    let complement = match boxes.as_slice() {
        [(i, word)] if word == "border-box" && gaps.iter().filter(|g| *g <= i).any(can_fit_box) =>
            Some("padding-box"),
        [(i, word)] if word == "padding-box" && gaps.iter().filter(|g| *g > i).any(can_fit_box) =>
            Some("border-box"),
        _ => None,
    };
    if let Some(i) = slash {
        if gaps.contains(&(i + 1)) && !fixed.get(i + 1).is_some_and(size) {
            fixed.insert(i + 1, Ident("auto".into()));
        }
        if pos.is_none() && gaps.contains(&i) {
            fixed.splice(i..i, [Ident("left".into()), Ident("top".into())]);
        }
    }
    if let Some(range) = pos
        && range.len() < 4
    {
        let mut parts = fixed[range.clone()].to_vec();
        let slots: Vec<_> = gaps
            .iter()
            .filter(|&&i| range.start <= i && i <= range.end)
            .map(|&i| i - range.start)
            .collect();
        complete_position(&mut parts, &slots);
        fixed.splice(range, parts);
    }
    if let Some(word) = complement {
        let index = if word == "padding-box" { start } else { fixed.len() };
        fixed.insert(index, Ident(word.into()));
    }
}

fn has_fixed_layer(value: &[Component]) -> bool {
    let mut fixed = Vec::with_capacity(value.len());
    for (i, layer) in value.split(|t| *t == Component::Comma).enumerate() {
        if i > 0 {
            fixed.push(Component::Comma);
        }
        fixed_background_layer(layer, &mut fixed);
    }
    for dark in [false, true] {
        let mut candidate = Fallback {
            dark,
            ..Default::default()
        };
        let mut tokens = Vec::new();
        if candidate
            .expand(&fixed, FallbackSlot::Value, &mut tokens)
            .is_some()
            && let Ok(built) = crate::grammar::declaration("background", &crate::grammar::from_wire(&tokens))
            && built.iter().any(lite_background_layer)
        {
            return true;
        }
        if !candidate.saw_scheme {
            break;
        }
    }
    false
}

const LITE_LAYER: &str = "background layers are unsupported in `@nucss/rn-lite`";
const LITE_LAYER_HELP: &str = "use a background color or an <Image>";

fn fallback_limit(profile: TargetProfile, from: &str, built: &[Style]) -> Option<RnRejection> {
    if matches!(from, "text-decoration" | "text-decoration-line" | "text-decoration-style") {
        return built.iter()
            .filter(|style| !is_shorthand_initial_default(from, style))
            .find_map(|style| check_style(profile, style).err());
    }
    let (message, help) = if let Some(reason) = built.iter().find_map(selection_limit) {
        (reason, SELECTION_HELP)
    } else if built.iter().any(needs_asset) {
        ("Metro cannot bundle image URLs", "use a background color or a React Native <Image> with require()")
    } else if profile == TargetProfile::RnLite && from == "background"
        && built.iter().any(lite_background_layer)
    {
        (LITE_LAYER, LITE_LAYER_HELP)
    } else if built.iter().any(multiple_text_shadows) {
        ("React Native supports one text shadow", "use a single `text-shadow` in the fallback")
    } else if matches!(built, [Style::InterpolateSize(true)]) {
        ("React Native cannot interpolate keyword sizes", "transition between two numeric sizes instead")
    } else {
        return None;
    };
    Some(RnRejection::value(message, help))
}

fn lite_background_layer(style: &Style) -> bool {
    match style {
        Style::Pending { prop: StyleProp::BackgroundImage, value, .. } =>
            value.iter().any(|v| matches!(v, css_schema::Component::Function(f, _) if f.ends_with("gradient"))),
        _ => style.prop() != StyleProp::BackgroundColor && !crate::grammar::is_default_bg_layer_style(style),
    }
}

/// Like css-vars substitution, splice the selected branch into the layer.
/// Only ordinary functions preserve their outer slot. A scheme branch may
/// contribute an image, a color, a length or even a top-level variable.
fn select_layer_scheme<'a>(
    candidate: &mut Fallback,
    layer: &'a [Component],
    selected: &mut Vec<&'a Component>,
) -> Option<()> {
    for token in layer {
        if let Component::Function(f, args) = token && f == "light-dark" {
            let [light, dark] = args.as_slice() else { return None };
            candidate.saw_scheme = true;
            let branch = if candidate.dark { dark } else { light };
            select_layer_scheme(candidate, branch, selected)?;
        } else {
            selected.push(token);
        }
    }
    Some(())
}

fn is_gradient(name: &str) -> bool {
    matches!(name, "linear-gradient" | "radial-gradient" | "conic-gradient"
        | "repeating-linear-gradient" | "repeating-radial-gradient" | "repeating-conic-gradient")
}

/// A variable can insert commas, but cannot separate adjacent fixed tokens.
/// Keep fixed color runs in the selected scheme for the ordinary stop grammar.
/// An open argument can stand for a stop list, even after a gradient head.
fn fill_gradient_slots(args: &mut Vec<Vec<Component>>) {
    if !args.iter().flatten().any(unknown_color_arg) {
        return;
    }
    let stop = || vec![Component::Ident("currentcolor".into())];
    let mut projected = Vec::with_capacity(args.len());
    let mut open_last = false;
    for arg in args.drain(..) {
        open_last = arg.iter().any(unknown_color_arg);
        if !open_last {
            projected.push(arg);
            continue;
        }
        let start = projected.len();
        for run in arg.split(unknown_color_arg).filter(|run| !run.is_empty()) {
            // A color function cannot be a gradient head, even when its
            // arguments are invalid. Keep it for the enclosing grammar.
            if run.iter().any(|t| matches!(t, Component::Function(f, _) if crate::value::is_color_function(f)))
                || crate::grammar::has_background_color(&crate::grammar::from_wire(run))
            {
                projected.push(run.to_vec());
            } else if start != 0 || (run.len() > 2 && run.iter().all(|t|
                matches!(t, Component::Percent(_) | Component::Number(_) | Component::Dimension(..))))
            {
                // A gap can supply a color, but cannot split adjacent positions.
                // Even an open gradient head cannot take three adjacent offsets.
                let mut filled = stop();
                filled.extend_from_slice(run);
                projected.push(filled);
            }
        }
        if projected.len() == start {
            projected.push(stop());
        }
    }
    if open_last && projected.len() <= 2 {
        projected.push(stop());
    }
    *args = projected;
}

#[derive(Clone, Copy, PartialEq)]
enum LayerCheck {
    Invalid,
    Possible,
    Asset,
}

/// A top-level var() may supply an entire layer. Substitution inside
/// a color, image or calculation preserves one component of that kind.
/// Use neutral values only in the diagnostic copy, leaving the grammar
/// to check offsets, duplicate components and the last-layer color rule.
fn check_fixed_layers(from: &str, value: &[Component]) -> LayerCheck {
    use Component::{Comma, Function, Ident, Number};
    let mut result = LayerCheck::Invalid;
    let layers = value.split(|c| *c == Comma);
    let mut selected = Vec::new();
    'scheme: for dark in [false, true] {
        let mut candidate = Fallback { dark, ..Default::default() };
        let mut tokens = Vec::with_capacity(value.len());
        let mut asset = false;
        let mut layers = layers.clone().peekable();
        while let Some(layer) = layers.next() {
            if layer.is_empty() {
                return LayerCheck::Invalid;
            }
            if !tokens.is_empty() {
                tokens.push(Comma);
            }
            selected.clear();
            if select_layer_scheme(&mut candidate, layer, &mut selected).is_none() || selected.is_empty() {
                continue 'scheme;
            }
            asset |= selected.iter().any(|t| asset_function(t));
            let open = selected.iter().any(|t| unknown_color_arg(t));
            if open && from == "text-shadow" {
                // The gap can separate two independently colored shadows.
                tokens.extend([Number(0.), Number(0.)]);
                continue;
            }
            let start = tokens.len();
            let mut color = false;
            let mut gap = false;
            for &token in &selected {
                if open {
                    // A gap can separate images by a comma, but no expansion
                    // can move a color past a fixed comma or allow two colors
                    // in a background. Keep images for the ordinary parser.
                    if unknown_color_arg(token) {
                        gap = true;
                        continue;
                    }
                    let is_color = match token {
                        Function(f, _) if crate::value::is_color_function(f) => true,
                        Ident(_) | Component::Hash(_) => crate::grammar::has_background_color(
                            &crate::grammar::from_wire(std::slice::from_ref(token))),
                        _ => false,
                    };
                    if is_color {
                        if color || from != "background" || layers.peek().is_some() {
                            continue 'scheme;
                        }
                        color = true;
                        continue;
                    }
                    if !asset_function(token) && !matches!(token, Function(f, _) if is_gradient(f)) {
                        continue;
                    }
                    if gap && tokens.len() > start {
                        tokens.push(Comma);
                    }
                    gap = false;
                }
                if let Function(f, args) = token
                    && args.iter().any(|arg| Component::reads_var(arg))
                {
                    if crate::value::is_color_function(f) {
                        tokens.push(Ident("currentcolor".into()));
                        continue;
                    }
                    if matches!(f.as_str(), "image-set" | "-webkit-image-set") {
                        tokens.push(Ident("none".into()));
                        continue;
                    }
                    if crate::value::is_calc(f) {
                        tokens.push(Number(0.));
                        continue;
                    }
                }
                let part = std::slice::from_ref(token);
                if candidate.expand(part, FallbackSlot::Value, &mut tokens).is_none() {
                    // A closed component can only fail expansion on a malformed
                    // light-dark(). Allow the other scheme to succeed.
                    if Component::reads_var(part) {
                        result = LayerCheck::Possible;
                        continue 'scheme;
                    }
                    continue 'scheme;
                }
            }
            if open && tokens.len() == start {
                tokens.push(Ident("none".into()));
            }
        }
        let parsed = crate::grammar::declaration(from, &crate::grammar::from_wire(&tokens));
        if parsed.is_ok() || parsed.is_err_and(|problem| problem.unsupported()) {
            if asset {
                return LayerCheck::Asset;
            }
            result = LayerCheck::Possible;
        }
        if !candidate.saw_scheme {
            break;
        }
    }
    result
}

/// Filter one declaration after grammar validation, without disturbing other
/// declarations in the rule or the cascade order of the remaining longhands.
pub(crate) fn filter_rn_decl(
    ctx: &mut Ctx<'_>,
    file: usize,
    d: &RawDecl<'_>,
    siblings: &[RawDecl<'_>],
    variants: &mut Variants,
) -> bool {
    let profile = ctx.profile;
    // The shared grammar lowers -webkit-box to block. Yoga needs only the
    // clamp itself, and an unrelated block declaration must still warn.
    if profile == TargetProfile::RnLite && d.name.eq_ignore_ascii_case("display")
        && crate::value::tokens(d.value).is_ok_and(|ts| matches!(ts.as_slice(),
            [t] if t.ident().is_some_and(|v| v.eq_ignore_ascii_case("-webkit-box"))))
    {
        if !siblings.iter().any(|other| other.name.eq_ignore_ascii_case("-webkit-line-clamp")) {
            let reason = web_only_display("-webkit-box");
            ctx.warn(file, d.value_at, d.value.len(), reason.message, reason.help);
        }
        return false;
    }
    let background = d.name.eq_ignore_ascii_case("background");
    let mut warned_prop = false;

    for (_, styles) in variants.iter_mut() {
        let mut asset = styles.iter().any(needs_asset);
        let lite_background = profile == TargetProfile::RnLite && background;
        let gradient = lite_background && styles.iter().any(lite_background_layer);
        let shadows = styles.iter().any(|st| matches!(st, Style::Pending { .. }) && multiple_text_shadows(st));
        // A single image can also have a different source in each scheme.
        // Only the multiple-shadow check requires a layer separator.
        if let Some(Style::Pending { from, value, .. }) = styles.first()
            && (asset || gradient || shadows || (matches!(from.as_str(),
                "background" | "background-image" | "mask" | "mask-image")
                && value.iter().any(|t| matches!(t, Component::Function(f, _) if f == "light-dark"))))
        {
            match check_fixed_layers(from, value) {
                LayerCheck::Asset => asset = true,
                LayerCheck::Invalid if asset || gradient || shadows => {
                    // Preserve computed-value invalidation, including a pending shadow.
                    if !shadows && profile == TargetProfile::RnLite {
                        styles.retain(|st| st.prop() == StyleProp::BackgroundColor);
                    }
                    continue;
                }
                _ => {}
            }
        }
        let fixed_layer = asset || gradient;
        if shadows {
            ctx.warn(file, d.value_at, d.value.len().max(1),
                "multiple `text-shadow` layers are dropped: React Native supports one text shadow".into(),
                Some("use a single `text-shadow`".into()));
            continue;
        }
        // An image URL in another layer still cannot be bundled in Full.
        // Prefer that warning over suggesting Full for a fixed Lite gradient.
        let fallback = if asset { None } else { fallback_warning(profile, &d.name, styles, fixed_layer) };
        if let Some(reason) = fallback {
            ctx.warn(file, d.value_at, d.value.len().max(1), reason.message, reason.help);
        } else if fixed_layer {
            let (message, help) = if asset {
                (format!("`{}` image layers are dropped: Metro does not bundle CSS image URLs", d.name),
                 "use a React Native <Image> with require() or a background color")
            } else {
                ("`background` image layers are dropped in `@nucss/rn-lite`".into(),
                 "use `background-color`, an <Image>, or `@nucss/rn` for gradients")
            };
            ctx.warn(file, d.value_at, d.value.len().max(1), message, Some(help.into()));
        }
        if asset || lite_background {
            if fixed_layer {
                // Keep the pending color until substitution. A valid but
                // unsupported layer preserves the previous color, whereas
                // an invalid substitution must still unset it.
                if styles.iter().any(|st| matches!(st, Style::Pending { .. })) {
                    if profile == TargetProfile::RnLite {
                        styles.retain(|st| st.prop() == StyleProp::BackgroundColor);
                    }
                    continue;
                }
                let color = background && crate::value::tokens(d.value)
                    .is_ok_and(|ts| crate::grammar::has_background_color(&ts));
                if !color {
                    styles.clear();
                    continue;
                }
            }
            styles.retain(|st| st.prop() == StyleProp::BackgroundColor);
            continue;
        }

        let mut kept = Vec::with_capacity(styles.len());
        for st in styles.drain(..) {
            // Preserve an authored reset. css-vars otherwise removes the initial
            // value of a non-inherited property, restoring native props instead.
            let st = match st {
                Style::Wide(StyleProp::UserSelect, css_schema::CssWide::Initial | css_schema::CssWide::Unset)
                    => Style::UserSelect(css_schema::UserSelect::Auto),
                other => other,
            };
            if let Some(reason) = selection_limit(&st) {
                ctx.warn(file, d.value_at, d.value.len().max(1), reason.into(), Some(SELECTION_HELP.into()));
            }
            if (profile == TargetProfile::RnLite || unsupported_text(st.prop()))
                && is_shorthand_initial_default(&d.name, &st)
            {
                continue;
            }
            match check_style(profile, &st) {
                Ok(true) => kept.push(st),
                Ok(false) => {}
                Err(rej) => {
                    if !warned_prop {
                        warned_prop = true;
                        let (at, len) = if rej.on_value {
                            (d.value_at, d.value.len().max(1))
                        } else {
                            (d.name_at, d.name.len().max(1))
                        };
                        ctx.warn(file, at, len, rej.message, rej.help);
                    }
                }
            }
        }
        *styles = kept;
    }

    variants.retain(|(_, styles)| !styles.is_empty());
    !variants.is_empty()
}

/// Filters all declarations of a rule for `TargetProfile::RnLite` and reports rule-level warnings
/// (exit-style, `content`, unsupported pseudo-elements).
pub(crate) fn filter_rn_lite_rule(
    ctx: &mut Ctx<'_>,
    r: &RawRule<'_>,
    sels: &[Sel],
    p: &mut Decls,
) {
    // Rules inside `@container` were already warned when reading `@container`; drop them here.
    if !r.containers.is_empty() {
        p.items.clear();
        return;
    }

    let live: Vec<&Sel> = sels
        .iter()
        .filter(|s| !select::never_matches(&s.selector))
        .collect();
    let Some(first) = live.first() else {
        return;
    };
    let (at, len) = r.span(first);
    if r.exit {
        ctx.warn(
            r.file,
            at,
            len,
            "this rule in `@-nuc-exit-style` has no effect: `@nucss/rn-lite` has no exit of a removed element (hide it with a `display` transition)".into(),
            None,
        );
        p.items.clear();
        return;
    }

    for s in &live {
        if let Some(part) = select::part_of(&s.selector)
            && part != css_schema::StylePart::Placeholder
        {
            let (at, len) = r.span(s);
            ctx.warn(
                r.file,
                at,
                len,
                format!(
                    "`::{}` isn't drawn in `@nucss/rn-lite`: this selector has no effect",
                    part.name().unwrap_or("?")
                ),
                Some(UPGRADE_HINT.into()),
            );
        }
    }
    if live.iter().all(|s| {
        select::part_of(&s.selector).is_some_and(|p| p != css_schema::StylePart::Placeholder)
    }) {
        p.items.clear();
        return;
    }

    for d in &r.decls {
        if d.name.eq_ignore_ascii_case("content") {
            ctx.warn(
                r.file,
                d.name_at,
                d.name.len(),
                "`content` has no effect: `@nucss/rn-lite` doesn't render generated content".into(),
                Some("add an element before or after it: a `<Text>` or a `<View>`".into()),
            );
        }
        if d.name.eq_ignore_ascii_case("-webkit-box-orient")
            && !d.value.trim().eq_ignore_ascii_case("vertical")
        {
            ctx.warn(
                r.file,
                d.value_at,
                d.value.len().max(1),
                format!(
                    "`-webkit-box-orient: {}` has no effect: this property is read only as part of a line clamp (`vertical`)",
                    d.value.trim()
                ),
                None,
            );
        }
    }

    p.items.retain_mut(|(i, variants)| {
        let d = &r.decls[*i];
        filter_rn_decl(ctx, r.file, d, &r.decls, variants)
    });
}

/// Feature queries must use the same limits as filtering, but emit no warnings.
pub(crate) fn supports_styles(profile: TargetProfile, prop_name: &str, styles: &[Style]) -> bool {
    if styles.iter().any(needs_asset) {
        return false;
    }
    if profile == TargetProfile::RnLite && prop_name.eq_ignore_ascii_case("background") {
        return !styles.iter().any(lite_background_layer);
    }
    styles.iter().all(|st| {
        is_shorthand_initial_default(prop_name, st) || check_style(profile, st).is_ok()
    })
}

pub(crate) fn supports_prop(profile: TargetProfile, longhands: &[StyleProp]) -> bool {
    longhands.iter().any(|p| !unsupported_text(*p)
        && (profile == TargetProfile::RnFull || unsupported_longhand(*p).is_none()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compile, compile_for};
    use css_schema::MediaQuery;

    #[test]
    fn rn_lite_drops_block_like_display_as_web_only() {
        // `@nucss/rn-lite` is Yoga only: a native view is always a flex container, so these values are dropped on
        // iOS and Android, and the warning says how to show a view hidden with `hidden`.
        for value in ["block", "flow-root", "inline", "inline-block", "inline-flex"] {
            let css = format!(".hidden {{ display: none; }} .md\\:{value} {{ display: {value}; }}");
            let out = compile_for(&[("app.css", css.as_str())], TargetProfile::RnLite).unwrap();
            let warning = out
                .warnings
                .iter()
                .find(|w| w.message.contains(&format!("`display: {value}`")))
                .unwrap_or_else(|| panic!("no warning for `display: {value}`: {:?}", out.warnings));
            assert!(warning.message.contains("web-only in `@nucss/rn-lite`"), "{:?}", warning.message);
            assert!(
                warning.help.as_deref().is_some_and(|h| h.contains("hidden md:flex")),
                "{:?}",
                warning.help
            );
            let kept = out
                .sheet
                .rules
                .iter()
                .flat_map(|r| r.decls.iter())
                .filter(|d| matches!(d.known(), Some(Style::Display(v)) if v.name() == Some(value)))
                .count();
            assert_eq!(kept, 0, "`display: {value}` was kept: {:?}", out.sheet.rules);
        }
    }

    #[test]
    fn rn_lite_warns_and_drops_unsupported_features() {
        let cases = [
            (".a { display: grid; }", "display: grid"),
            (".a { display: inline-grid; }", "display: inline-grid"),
            (".a { grid-template-columns: 1fr 1fr; }", "grid-template-columns"),
            (".a { mask-image: linear-gradient(red, blue); }", "mask-image"),
            (".a { background-image: linear-gradient(red, blue); }", "background-image"),
            (".a { background-image: radial-gradient(red, blue); }", "background-image"),
            (".a { background-image: conic-gradient(red, blue); }", "background-image"),
            (".a { background-image: url(\"./a.png\"); }", "background-image"),
            (".a { box-shadow: inset 0 2px 4px black; }", "inset"),
            (".a { container-type: inline-size; }", "container-type"),
            (".a { container-name: card; }", "container-name"),
            (".a { interpolate-size: allow-keywords; }", "interpolate-size"),
            (".a { text-underline-offset: 4px; }", "text-underline-offset"),
            (".a { text-decoration-thickness: 2px; }", "text-decoration-thickness"),
            (".a { hyphens: auto; }", "hyphens"),
            (".a { word-break: break-all; }", "word-break"),
            (".a { text-indent: 12px; }", "text-indent"),
            (".a { font-variation-settings: \"wght\" 500; }", "font-variation-settings"),
            (".a { text-shadow: 1px 1px 2px red, 2px 2px 4px blue; }", "text-shadow"),
            (".a { object-fit: scale-down; }", "scale-down"),
            (".a { backdrop-filter: blur(8px); }", "backdrop-filter"),
            (".a { clip-path: inset(4px); }", "clip-path"),
            (".a { width: 50cqw; }", "container query units"),
            (".a { width: calc(50% - 16px); }", "mixes `%`"),
            (".a { border-style: double; }", "double"),
            (".a { outline-style: double; }", "double"),
            (".a { outline-style: groove; }", "groove"),
            (".a { outline-style: ridge; }", "ridge"),
            (".a { outline-style: inset; }", "inset"),
            (".a { outline-style: outset; }", "outset"),
            (".a { outline-style: auto; }", "auto"),
            (".a { border-top-left-radius: 10px 20px; }", "elliptical"),
            (".a { position: fixed; }", "position: fixed"),
            (".a { overflow: clip; }", "overflow: clip"),
        ];

        for (css, needle) in cases {
            let out = compile_for(&[("app.css", css)], TargetProfile::RnLite)
                .unwrap_or_else(|e| panic!("expected warning, got error for `{css}`: {e:?}"));
            assert!(
                !out.warnings.is_empty(),
                "expected RnLite warning for `{css}`, got none"
            );
            let hint = match needle {
                "text-underline-offset" | "text-decoration-thickness" | "word-break" | "text-indent" => "React Native Text",
                "interpolate-size" => "numeric",
                "hyphens" => "line breaks",
                "font-variation-settings" => "font-weight",
                "text-shadow" => "single",
                "background-image" if css.contains("url(") => "<Image>",
                _ => "@nucss/rn",
            };
            assert!(
                out.warnings
                    .iter()
                    .any(|w| w.message.contains(needle)
                        && w.help.as_deref().is_some_and(|h| h.contains(hint))),
                "unexpected warning for `{css}`: {:?}",
                out.warnings
            );
            let total_decls: usize = out.sheet.rules.iter().map(|r| r.decls.len()).sum();
            assert_eq!(
                total_decls, 0,
                "expected declaration to be dropped for `{css}`, got rules: {:?}",
                out.sheet.rules
            );
        }
    }

    #[test]
    fn rn_lite_drops_container_rules_with_warning_but_validates_syntax() {
        let out = compile_for(
            &[(
                "app.css",
                "@container (min-width: 400px) { .card { padding: 16px; } }",
            )],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert!(!out.warnings.is_empty());
        assert!(out.warnings[0].message.contains("@container"));
        assert!(out.warnings[0]
            .help
            .as_deref()
            .is_some_and(|h| h.contains("@nucss/rn")));
        assert!(out.sheet.rules.is_empty());
        assert!(out.sheet.containers.is_empty());

        // Malformed `@container` remains a CssError.
        let err = compile_for(
            &[("app.css", "@container (bad ???) { .a { color: red; } }")],
            TargetProfile::RnLite,
        )
        .unwrap_err();
        assert!(!err.is_empty());

        // Invalid declaration inside `@container` remains a CssError.
        let err = compile_for(
            &[("app.css", "@container (min-width: 400px) { .a { colr: red; } }")],
            TargetProfile::RnLite,
        )
        .unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn rn_lite_invalid_css_remains_error() {
        for css in [".a { colr: red; }", ".a { display: gridd; }"] {
            assert!(
                compile_for(&[("app.css", css)], TargetProfile::RnLite).is_err(),
                "expected CssError for `{css}`"
            );
        }
    }

    #[test]
    fn rn_lite_background_shorthand_preserves_color_without_false_warnings() {
        // Plain color shorthand: 0 warnings, BackgroundColor kept, layer longhands dropped.
        let out = compile_for(
            &[("app.css", ".a { background: #ff0000; }")],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert!(out.warnings.is_empty(), "warnings: {:?}", out.warnings);
        assert_eq!(out.sheet.rules.len(), 1);
        assert_eq!(out.sheet.rules[0].decls.len(), 1);
        assert_eq!(
            out.sheet.rules[0].decls[0].known().map(Style::prop),
            Some(StyleProp::BackgroundColor)
        );

        // Gradient + fallback color: 1 warning, fallback BackgroundColor preserved, gradient dropped.
        let out = compile_for(
            &[(
                "app.css",
                ".a { background: linear-gradient(red, blue) #112233; }",
            )],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert_eq!(out.warnings.len(), 1, "warnings: {:?}", out.warnings);
        assert_eq!(out.sheet.rules.len(), 1);
        assert_eq!(out.sheet.rules[0].decls.len(), 1);
        assert_eq!(
            out.sheet.rules[0].decls[0].known().map(Style::prop),
            Some(StyleProp::BackgroundColor)
        );

        // Gradient without fallback color: 1 warning, everything dropped.
        let out = compile_for(
            &[("app.css", ".a { background: linear-gradient(red, blue); }")],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert_eq!(out.warnings.len(), 1, "warnings: {:?}", out.warnings);
        assert!(out.sheet.rules.is_empty());
    }

    #[test]
    fn rn_lite_supported_properties_produce_zero_warnings() {
        let css = "
            :root { --spacing: 4px; --accent: #0a84ff; }
            @keyframes fade { from { opacity: 0; } to { opacity: 1; } }
            .ok {
                display: flex;
                position: relative;
                padding: calc(var(--spacing) * 4);
                padding-inline-start: 12px;
                margin-inline-end: 8px;
                direction: rtl;
                background: #ff0000;
                background-image: none;
                border-radius: 12px;
                border-start-start-radius: 8px;
                box-shadow: 0 2px 8px rgba(0, 0, 0, 0.2), 0 4px 16px rgba(0, 0, 0, 0.1);
                outline: 2px solid #0a84ff;
                outline-offset: 2px;
                perspective: 800px;
                mix-blend-mode: multiply;
                visibility: visible;
                text-overflow: ellipsis;
                text-wrap-mode: nowrap;
                white-space: nowrap;
                text-decoration: underline;
                text-shadow: 0 1px 2px rgba(0, 0, 0, 0.3);
                object-fit: cover;
                filter: blur(4px) brightness(1.1);
                transition: opacity 200ms ease-out;
                animation: fade 300ms ease-in;
            }
            .none { display: none; }
            .contents { display: contents; }
            .img1 { object-fit: contain; }
            .img2 { object-fit: fill; }
            .img3 { object-fit: none; }
        ";
        let out = compile_for(&[("app.css", css)], TargetProfile::RnLite).unwrap();
        assert!(
            out.warnings.is_empty(),
            "unexpected RnLite warnings: {:?}",
            out.warnings
        );
        assert!(!out.sheet.rules.is_empty());
        assert_eq!(out.sheet.keyframes.len(), 1);
    }

    #[test]
    fn calculated_radii_follow_the_profile_and_supports() {
        for (value, lite) in [
            ("calc(infinity * 1px)", true),
            ("calc(3px + 2px) / 5px", true),
            ("calc(0px) min(2px, 4px) max(3px, 1px) clamp(1px, 6px, 8px)", true),
            ("calc(1px - 2px)", false),
            ("calc(50%)", false),
            ("calc(50% - 2px)", false),
            ("min(2px, 4vw)", false),
            ("calc(1rem + 2px)", false),
            ("calc(2px * 4) / 5px", false),
            ("calc(1e30px * 1e20)", false),
        ] {
            let css = format!(
                ".a {{ border-radius: {value} }} @supports (border-radius: {value}) {{ .b {{ opacity: 0.5 }} }}"
            );
            for profile in [TargetProfile::RnLite, TargetProfile::RnFull, TargetProfile::Nitro] {
                let out = compile_for(&[("app.css", &css)], profile).unwrap();
                let accepted = lite || profile != TargetProfile::RnLite;
                let corners = out.sheet.rules.iter().flat_map(|rule| &rule.decls)
                    .filter(|decl| matches!(decl.known(), Some(Style::RadiusCalc(..))))
                    .count();
                assert_eq!(corners, if accepted { 4 } else { 0 }, "{profile:?} {value}");
                assert_eq!(out.warnings.is_empty(), accepted, "{profile:?} {value}");
                assert_eq!(matches!(out.sheet.media[0], MediaQuery::Supports(_)), accepted, "{profile:?} {value}");
            }
        }
    }

    #[test]
    fn lite_rejects_non_finite_radius_math_even_inside_min() {
        for factor in [f32::INFINITY, f32::NAN, f32::MAX] {
            let calc = Calc::min([Calc::px(4.0), Calc::px(2.0).scale(factor)]);
            let corner = Style::RadiusCalc(StyleProp::BorderTopLeftRadius, calc.clone(), calc);
            assert!(check_style(TargetProfile::RnLite, &corner).is_err());
        }
    }

    #[test]
    fn supports_respects_target_profile() {
        let css = "@supports (display: grid) { .a { color: red; } }";
        let nitro = compile(&[("app.css", css)]).unwrap();
        assert_eq!(nitro.sheet.media.len(), 1);
        assert!(matches!(nitro.sheet.media[0], MediaQuery::Supports(_)));

        let rn_lite = compile_for(&[("app.css", css)], TargetProfile::RnLite).unwrap();
        assert_eq!(rn_lite.sheet.media.len(), 1);
        assert_eq!(rn_lite.sheet.media[0], MediaQuery::Any(Vec::new()));

        let css_flex = "@supports (display: flex) { .a { color: red; } }";
        let rn_lite_flex = compile_for(&[("app.css", css_flex)], TargetProfile::RnLite).unwrap();
        assert!(matches!(rn_lite_flex.sheet.media[0], MediaQuery::Supports(_)));
    }

    #[test]
    fn logical_properties_follow_physical_classification() {
        assert!(unsupported_longhand(StyleProp::PaddingInlineStart).is_none());
        assert!(unsupported_longhand(StyleProp::ScrollPaddingInlineStart).is_some());
        assert!(unsupported_longhand(StyleProp::ScrollMarginInlineEnd).is_some());
    }

    #[test]
    fn rn_lite_pending_background_images_warn_and_drop() {
        let cases = [
            ":root { --a: red; --b: blue; } .x { background: linear-gradient(var(--a), var(--b)); }",
            ":root { --bg: #ff0000; } .x { background: url(\"./a.png\") var(--bg); }",
            ":root { --bg: red; } .x { background: image-set(url(\"./a.png\") 1x) var(--bg); }",
        ];
        for css in cases {
            let out = compile_for(&[("app.css", css)], TargetProfile::RnLite).unwrap();
            assert!(
                out.warnings.iter().any(|w| w.message.contains("background")
                    && w.help.as_deref().is_some_and(|h| h.contains("<Image>"))),
                "expected RnLite background warning for `{css}`, got: {:?}",
                out.warnings
            );
            let x_decls: usize = out
                .sheet
                .rules
                .iter()
                .filter(|r| !r.decls.is_empty())
                .map(|r| r.decls.len())
                .sum();
            assert_eq!(x_decls, 1, "{css}: {:?}", out.sheet.rules);
            for rule in &out.sheet.rules {
                for decl in &rule.decls {
                    assert!(matches!(decl.known(), Some(Style::Pending {
                        prop: StyleProp::BackgroundColor, ..
                    })));
                }
            }
        }

        // Plain `background: var(--bg)` remains allowed with 0 warnings.
        let ok = compile_for(
            &[("app.css", ":root { --bg: #ff0000; } .x { background: var(--bg); }")],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert!(ok.warnings.is_empty(), "warnings: {:?}", ok.warnings);
        assert!(ok.sheet.rules.iter().any(|r| r.decls.len() == 1));
    }

    #[test]
    fn rn_lite_unsupported_pseudo_elements_skipped_in_mixed_and_custom_rules() {
        // Mixed selector list: `.a::selection` warns and is skipped; `.b` is emitted cleanly.
        let mixed = compile_for(
            &[("app.css", ".a::selection, .b { color: red; }")],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert_eq!(mixed.warnings.len(), 1, "warnings: {:?}", mixed.warnings);
        assert!(mixed.warnings[0].message.contains("::selection"));
        assert_eq!(mixed.sheet.rules.len(), 1);
        assert!(select::part_of(&mixed.sheet.rules[0].selector).is_none());

        // Custom-property-only rule on `::selection`: warns and emits 0 rules.
        let custom = compile_for(
            &[("app.css", ".a::selection { --x: 1; }")],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert_eq!(custom.warnings.len(), 1, "warnings: {:?}", custom.warnings);
        assert!(custom.sheet.rules.is_empty(), "rules: {:?}", custom.sheet.rules);

        // Component + `::selection` (e.g. `Box::selection`): warns instead of throwing NitroUI error.
        let boxed = compile_for(
            &[("app.css", "Box::selection { color: red; }")],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert_eq!(boxed.warnings.len(), 1, "warnings: {:?}", boxed.warnings);
        assert!(boxed.sheet.rules.is_empty());
    }

    #[test]
    fn rn_lite_placeholder_only_allows_color() {
        // `color` on `::placeholder` succeeds with 0 warnings.
        let ok = compile_for(
            &[("app.css", ".inp::placeholder { color: #888888; }")],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert!(ok.warnings.is_empty(), "warnings: {:?}", ok.warnings);
        assert_eq!(ok.sheet.rules.len(), 1);
        assert_eq!(ok.sheet.rules[0].decls.len(), 1);

        // Non-color properties on `::placeholder` warn and are dropped while `color` is kept.
        let mixed = compile_for(
            &[(
                "app.css",
                ".inp::placeholder { color: #888888; font-size: 14px; opacity: 0.5; text-transform: uppercase; }",
            )],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert_eq!(mixed.warnings.len(), 1, "warnings: {:?}", mixed.warnings);
        assert!(mixed.warnings[0].message.contains("::placeholder"));
        assert!(mixed.warnings[0]
            .help
            .as_deref()
            .is_some_and(|h| h.contains("placeholderTextColor") && !h.contains("upgrade")));
        assert_eq!(mixed.sheet.rules.len(), 1);
        assert_eq!(mixed.sheet.rules[0].decls.len(), 1);
        assert_eq!(
            mixed.sheet.rules[0].decls[0].known().map(Style::prop),
            Some(StyleProp::Color)
        );

        // Only unsupported properties on `::placeholder`: warns and emits 0 rules.
        let dropped = compile_for(
            &[("app.css", ".inp::placeholder { font-weight: 700; opacity: 0.6; }")],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert_eq!(dropped.warnings.len(), 1, "warnings: {:?}", dropped.warnings);
        assert!(dropped.sheet.rules.is_empty(), "rules: {:?}", dropped.sheet.rules);
    }

    #[test]
    fn rn_lite_deduplicates_variant_warnings_and_skips_nitro_image_warnings() {
        // m1: multiple variants of the same declaration emit at most 1 warning.
        let src = ".a { outline-style: double; }";
        let names = ["app.css"];
        let texts = [src];
        let mut ctx = Ctx::for_test(&names, &texts, TargetProfile::RnLite);
        let decl = RawDecl {
            name: "outline-style".into(),
            name_at: 5,
            value: "double",
            value_at: 20,
            important: false,
        };
        let mut variants = vec![
            (Vec::new(), vec![Style::OutlineStyle(LineStyle::Double)]),
            (Vec::new(), vec![Style::OutlineStyle(LineStyle::Double)]),
        ];
        assert!(!filter_rn_decl(&mut ctx, 0, &decl, &[], &mut variants));
        assert_eq!(ctx.warnings_len(), 1);

        // m2: dropped `background-image: url(...)` must not emit NitroUI bundler/remote warnings.
        for css in [
            ".a { background-image: url(\"./photo.bmp\"); }",
            ".a { background-image: url(\"https://example.com/a.png\"); }",
        ] {
            let out = compile_for(&[("app.css", css)], TargetProfile::RnLite).unwrap();
            assert_eq!(out.warnings.len(), 1, "warnings for `{css}`: {:?}", out.warnings);
            assert!(out.warnings[0].message.contains("background-image"));
            assert!(!out.warnings[0].message.contains("NitroUI"));
            assert!(out.images.is_empty(), "images: {:?}", out.images);
        }
    }

    #[test]
    fn rn_lite_unlocks_checked_and_invalid_selectors_and_supports() {
        let css = r#"
            .a:checked { background-color: #2563eb; }
            .b:invalid { border-color: #dc2626; }
            .c:not(:checked) { opacity: 0.5; }
            .row:has(:checked) { padding-left: 12px; }
            .group:checked .child { color: #ffffff; }
            .peer:invalid ~ .hint { color: #ef4444; }
        "#;
        let rn = compile_for(&[("app.css", css)], TargetProfile::RnLite).unwrap();
        assert!(rn.warnings.is_empty(), "unexpected warnings: {:?}", rn.warnings);
        assert_eq!(rn.sheet.rules.len(), 6);
        assert_eq!(rn.sheet.rules[0].selector.subject.states, css_schema::State::CHECKED);
        assert_eq!(rn.sheet.rules[1].selector.subject.states, css_schema::State::INVALID);

        let nitro = compile_for(&[("app.css", ".a:checked { color: red; } .b:invalid { color: blue; }")], TargetProfile::Nitro).unwrap();
        assert_eq!(nitro.warnings.len(), 2, "warnings: {:?}", nitro.warnings);
        assert!(nitro.warnings[0].message.contains("`:checked` selects nothing here"));
        assert!(nitro.warnings[1].message.contains("`:invalid` selects nothing here"));
        assert!(nitro.sheet.rules.iter().all(|r| select::never_matches(&r.selector)));
        assert!(nitro.sheet.rules.iter().all(|r| r.selector.subject.states == 0));

        for sel in [":checked", ":invalid", "div", "::before"] {
            let q = format!("@supports selector({sel}) {{ .x {{ color: red; }} }}");
            for profile in [TargetProfile::RnLite, TargetProfile::Nitro] {
                let out = compile_for(&[("app.css", q.as_str())], profile).unwrap();
                assert!(out.warnings.is_empty(), "{profile:?} {sel}: {:?}", out.warnings);
                // `@supports selector(...)` checks CSS selector syntax (matching Chrome), so valid
                // selectors compile as unconditionally active rules even if they match nothing.
                assert!(out.sheet.media.is_empty(), "{profile:?} {sel}: {:?}", out.sheet.media);
                assert_eq!(out.sheet.rules.len(), 1);
                assert_eq!(out.sheet.rules[0].media, None);
            }
        }

        // `not selector(div)` must stay false in both profiles (never activating fallback rules).
        for profile in [TargetProfile::RnLite, TargetProfile::Nitro] {
            let neg = compile_for(
                &[("app.css", "@supports not selector(div) { .x { color: red; } }")],
                profile,
            )
            .unwrap();
            assert!(neg.warnings.is_empty(), "{profile:?}: {:?}", neg.warnings);
            assert_eq!(neg.sheet.rules.len(), 1);
            assert_eq!(neg.sheet.rules[0].media, Some(0));
            assert_eq!(
                neg.sheet.media,
                vec![MediaQuery::Not(Box::new(MediaQuery::All(Vec::new())))]
            );
        }

        // Invalid syntax `:checked()` in RnLite evaluates `selector(...)` to false.
        let bad_args = compile_for(
            &[("app.css", "@supports selector(:checked()) { .x { color: red; } }")],
            TargetProfile::RnLite,
        )
        .unwrap();
        assert_eq!(bad_args.sheet.media, vec![MediaQuery::Any(Vec::new())]);
        assert_eq!(bad_args.sheet.rules[0].media, Some(0));
    }
}
