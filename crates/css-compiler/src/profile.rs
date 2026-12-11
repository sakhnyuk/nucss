//! Target runtime profiles for CSS compilation (`TargetProfile`).
//!
//! `TargetProfile::Nitro` (the default) targets NitroUI's full engine (Taffy + CssPaint).
//! `TargetProfile::RnLite` targets `@nucss/rn-lite` on stock React Native Fabric (Yoga layout,
//! RN `BaseViewProps` / `ParagraphProps`, without Taffy or `CssPaint`).
//! `TargetProfile::RnFull` is reserved for `@nucss/rn` (full engine with Taffy + CssPaint).
//!
//! In `TargetProfile::RnLite`, syntax and grammar validation still run first so invalid CSS
//! remains a `CssError`. Valid CSS that stock React Native Fabric cannot apply emits a clear
//! `CssWarning` pointing to `@nucss/rn` (full profile) and is dropped from the compiled
//! `StyleSheet`.

use css_schema::background::{BgAttachment, BgBox, BgRepeat, BgSize, Image, PositionAxis};
use css_schema::filter::FilterFn;
use css_schema::{
    AnimationTimeline, Calc, Color, Dimension, Display, FontKerning, FontOpticalSizing,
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

const UPGRADE_HINT: &str = "this feature requires `@nucss/rn` (full profile)";

/// A profile diagnostic for an unsupported CSS property or value in `TargetProfile::RnLite`.
pub(crate) struct RnLiteRejection {
    pub message: String,
    pub help: Option<String>,
    /// True when the diagnostic should point at the declaration value rather than the property name.
    pub on_value: bool,
}

impl RnLiteRejection {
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

        // Advanced typography & object-position absent from RN ParagraphProps / ImageProps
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
        | P::OverflowWrap => Some((
            "this typography property is not supported by React Native's `ParagraphProps` in `@nucss/rn-lite`",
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

/// Checks whether a single `Style` is rejected in `TargetProfile::RnLite`.
///
/// Returns `Ok(true)` to keep the style, `Ok(false)` to drop it silently (e.g. `background-image: none`
/// or `interpolate-size: numeric-only`), or `Err(RnLiteRejection)` to warn and drop it.
fn check_style(style: &Style) -> Result<bool, RnLiteRejection> {
    // `background-image: none` is a no-op (e.g. Tailwind `bg-none`); drop silently with 0 warnings.
    if let Style::BackgroundImage(layers) = style
        && layers.len() == 1
        && matches!(layers[0], Image::None)
    {
        return Ok(false);
    }

    // `Style::Pending` (contains `var()` or `light-dark()`): only reject when the longhand itself
    // is unsupported in RnLite.
    if let Style::Pending { prop, .. } = style {
        if let Some((why, help)) = unsupported_longhand(*prop) {
            return Err(RnLiteRejection::prop(
                format!("`{}` is dropped in `@nucss/rn-lite`: {why}", prop.name().unwrap_or("?")),
                help,
            ));
        }
        return Ok(true);
    }

    // `Style::Wide` (`inherit`/`initial`/`unset`/`revert`/`revert-layer`): only reject if the
    // longhand itself is unsupported.
    if let Style::Wide(prop, _) = style {
        if let Some((why, help)) = unsupported_longhand(*prop) {
            return Err(RnLiteRejection::prop(
                format!("`{}` is dropped in `@nucss/rn-lite`: {why}", prop.name().unwrap_or("?")),
                help,
            ));
        }
        return Ok(true);
    }

    let prop = style.prop();
    if let Some((why, help)) = unsupported_longhand(prop) {
        return Err(RnLiteRejection::prop(
            format!("`{}` is dropped in `@nucss/rn-lite`: {why}", prop.name().unwrap_or("?")),
            help,
        ));
    }

    // Container query units (`cqw`, `cqh`, `cqi`, `cqb`, `cqmin`, `cqmax`) anywhere in a length.
    if has_container_unit(style) {
        return Err(RnLiteRejection::value(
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
            Display::Grid | Display::InlineGrid => Err(RnLiteRejection::value(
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
            | Display::InlineFlex => Err(RnLiteRejection::value(
                // Web-only by design: `@nucss/rn-lite` lays out with Yoga, where every view is a flex container.
                // Flow layout (block and inline boxes) is for a separate library, not this one.
                format!(
                    "`display: {}` is web-only in `@nucss/rn-lite`: on iOS and Android a view is always a flex container",
                    d.name().unwrap_or("?")
                ),
                "to show a view hidden with `hidden`, use `flex` (for example `hidden md:flex`); the web keeps this value",
            )),
            _ => Err(RnLiteRejection::value(
                "`display` value is not supported in `@nucss/rn-lite`",
                "Yoga supports `flex`, `none` and `contents`; upgrade to `@nucss/rn` (full profile)",
            )),
        },

        Style::Position(Position::Fixed) => Err(RnLiteRejection::value(
            "`position: fixed` is not supported by React Native's Yoga engine in `@nucss/rn-lite`",
            "use `position: absolute` or upgrade to `@nucss/rn` (full profile)",
        )),
        Style::Position(Position::Sticky) => Err(RnLiteRejection::value(
            "`position: sticky` is not supported in `@nucss/rn-lite`",
            "use `<ScrollView stickyHeaderIndices>` or upgrade to `@nucss/rn` (full profile)",
        )),

        Style::Overflow(Overflow::Clip) | Style::OverflowY(Overflow::Clip) => {
            Err(RnLiteRejection::value(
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
            Err(RnLiteRejection::value(
                format!(
                    "`{}: {kw}` is not supported by React Native's Yoga engine in `@nucss/rn-lite`",
                    prop.name().unwrap_or("?")
                ),
                UPGRADE_HINT,
            ))
        }

        Style::FitContentCalc(p, _) => Err(RnLiteRejection::value(
            format!(
                "`{}: fit-content(...)` is not supported by React Native's Yoga engine in `@nucss/rn-lite`",
                p.name().unwrap_or("?")
            ),
            UPGRADE_HINT,
        )),

        Style::CalcSize(p, ..) => Err(RnLiteRejection::value(
            format!(
                "`{}: calc-size(...)` is not supported in `@nucss/rn-lite`",
                p.name().unwrap_or("?")
            ),
            UPGRADE_HINT,
        )),

        Style::InterpolateSize(true) => Err(RnLiteRejection::value(
            "`interpolate-size: allow-keywords` is not supported in `@nucss/rn-lite`",
            UPGRADE_HINT,
        )),
        Style::InterpolateSize(false) => Ok(false),

        // Mixed percentage + length / min / max calc on Yoga layout props cannot be represented as a single YGValue.
        Style::Calc(p, calc) => {
            let phys = p.to_physical(false);
            if Calc::PROPS.contains(&phys)
                && calc.has_percent()
                && !matches!(calc, Calc::Percent(_))
            {
                return Err(RnLiteRejection::value(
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
            Err(RnLiteRejection::value(
                format!(
                    "`{}: {}` is not supported by React Native Fabric in `@nucss/rn-lite`",
                    prop.name().unwrap_or("?"),
                    k.name().unwrap_or("?")
                ),
                "React Native supports `solid`, `dotted`, `dashed` and `none`; upgrade to `@nucss/rn` (full profile)",
            ))
        }

        // Elliptical border-radius (`h != v`) and `RadiusCalc`
        Style::Radius(p, h, v) if h != v => Err(RnLiteRejection::value(
            format!(
                "elliptical `{}` (different horizontal and vertical radii) is not supported in `@nucss/rn-lite`",
                p.name().unwrap_or("?")
            ),
            "use a single radius length or percentage, or upgrade to `@nucss/rn` (full profile)",
        )),
        Style::RadiusCalc(p, ..) => Err(RnLiteRejection::value(
            format!(
                "`calc()` in `{}` is not supported in `@nucss/rn-lite`",
                p.name().unwrap_or("?")
            ),
            UPGRADE_HINT,
        )),

        // Inset box-shadows
        Style::BoxShadow(list) if list.iter().any(|s| s.inset) => Err(RnLiteRejection::value(
            "`box-shadow: inset ...` is not supported by React Native Fabric in `@nucss/rn-lite`",
            "use outer shadows only or upgrade to `@nucss/rn` (full profile)",
        )),
        Style::Shadows(StyleProp::BoxShadow, list) if list.iter().any(|s| s.inset) => {
            Err(RnLiteRejection::value(
                "`box-shadow: inset ...` is not supported by React Native Fabric in `@nucss/rn-lite`",
                "use outer shadows only or upgrade to `@nucss/rn` (full profile)",
            ))
        }

        // Multiple text-shadows (RN ParagraphProps supports a single textShadow)
        Style::Shadows(StyleProp::TextShadow, list) if list.len() > 1 => {
            Err(RnLiteRejection::value(
                "multiple `text-shadow` layers are not supported by React Native's `ParagraphProps` in `@nucss/rn-lite`",
                "use a single `text-shadow` or upgrade to `@nucss/rn` (full profile)",
            ))
        }

        // Filter `-nuc-material(...)`
        Style::Filters(StyleProp::Filter, list)
            if list.iter().any(|f| matches!(f, FilterFn::Material(..))) =>
        {
            Err(RnLiteRejection::value(
                "`filter: -nuc-material(...)` is not supported in `@nucss/rn-lite`",
                "use `<LiquidGlassView>` / `<BlurView>`, or upgrade to `@nucss/rn` (full profile)",
            ))
        }

        // Text decoration overline / wavy
        Style::TextDecorationLine(bits) if bits & TextDecorationLine::OVERLINE != 0 => {
            Err(RnLiteRejection::value(
                "`text-decoration-line: overline` is not supported by React Native's `ParagraphProps` in `@nucss/rn-lite`",
                "React Native supports `none`, `underline` and `line-through`; upgrade to `@nucss/rn` (full profile)",
            ))
        }
        Style::TextDecorationStyle(TextDecorationStyle::Wavy) => Err(RnLiteRejection::value(
            "`text-decoration-style: wavy` is not supported by React Native's `ParagraphProps` in `@nucss/rn-lite`",
            "React Native supports `solid`, `double`, `dotted` and `dashed`; upgrade to `@nucss/rn` (full profile)",
        )),

        // `object-fit: scale-down` (synced with rn-engine Wave 1)
        Style::ObjectFit(ObjectFit::ScaleDown) => Err(RnLiteRejection::value(
            "`object-fit: scale-down` is not supported in `@nucss/rn-lite`",
            "use `cover`, `contain`, `fill` or `none`, or upgrade to `@nucss/rn` (full profile)",
        )),

        // Scroll/view animation timelines
        Style::AnimationTimeline(list)
            if list.iter().any(|t| *t != AnimationTimeline::Auto) =>
        {
            Err(RnLiteRejection::value(
                "scroll/view `animation-timeline` is not supported in `@nucss/rn-lite`",
                UPGRADE_HINT,
            ))
        }

        // `-nuc-frame` transition target
        Style::TransitionProperty(targets)
            if targets.contains(&TransitionTarget::Prop(StyleProp::Frame)) =>
        {
            Err(RnLiteRejection::value(
                "`-nuc-frame` is not a valid transition target in `@nucss/rn-lite`",
                "transition layout properties directly (e.g. `transition: width 300ms`)",
            ))
        }

        _ => Ok(true),
    }
}

/// Returns `true` when `style` is an initial/reset value produced by a shorthand whose primary
/// longhands ARE supported in `TargetProfile::RnLite` (`text-decoration`, `white-space`,
/// `text-wrap`, `font`, `font-variant`, `animation`). Dropping these silently prevents false
/// warnings on standard CSS like `white-space: nowrap`, `text-decoration: underline`, or
/// `animation: spin 1s linear infinite`.
fn is_shorthand_initial_default(decl_name: &str, style: &Style) -> bool {
    if decl_name.eq_ignore_ascii_case("text-decoration") {
        return matches!(style, Style::TextDecorationThickness(Thickness::Auto))
            || matches!(style, Style::Pending { prop: StyleProp::TextDecorationThickness, .. });
    }
    if decl_name.eq_ignore_ascii_case("white-space") {
        return matches!(style, Style::WhiteSpaceCollapse(WhiteSpaceCollapse::Collapse))
            || matches!(style, Style::Pending { prop: StyleProp::WhiteSpaceCollapse, .. });
    }
    if decl_name.eq_ignore_ascii_case("text-wrap") {
        return matches!(style, Style::TextWrapStyle(TextWrapStyle::Auto))
            || matches!(style, Style::Pending { prop: StyleProp::TextWrapStyle, .. });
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
                style,
                Style::Pending {
                    prop: StyleProp::FontVariantLigatures
                        | StyleProp::FontVariantPosition
                        | StyleProp::FontWidth
                        | StyleProp::FontKerning
                        | StyleProp::FontOpticalSizing,
                    ..
                }
            );
    }
    if decl_name.eq_ignore_ascii_case("animation") {
        return matches!(
            style,
            Style::AnimationRangeStart(v) if v.iter().all(|e| *e == RangeEdge::Normal)
        ) || matches!(
            style,
            Style::AnimationRangeEnd(v) if v.iter().all(|e| *e == RangeEdge::Normal)
        ) || matches!(
            style,
            Style::Pending {
                prop: StyleProp::AnimationRangeStart | StyleProp::AnimationRangeEnd,
                ..
            }
        );
    }
    false
}

/// Checks whether a `background` shorthand layer longhand is at its CSS initial single-layer value.
fn is_default_bg_layer_style(style: &Style) -> bool {
    match style {
        Style::BackgroundImage(v) => v.len() == 1 && matches!(v[0], Image::None),
        Style::BackgroundPositionX(v) => v.len() == 1 && v[0] == PositionAxis::START,
        Style::BackgroundPositionY(v) => v.len() == 1 && v[0] == PositionAxis::START,
        Style::BackgroundSize(v) => v.len() == 1 && v[0] == BgSize::AUTO,
        Style::BackgroundRepeat(v) => {
            v.len() == 1 && v[0] == (BgRepeat::Repeat, BgRepeat::Repeat)
        }
        Style::BackgroundAttachment(v) => v.len() == 1 && v[0] == BgAttachment::Scroll,
        Style::BackgroundOrigin(v) => v.len() == 1 && v[0] == BgBox::PaddingBox,
        Style::BackgroundClip(v) => v.len() == 1 && v[0] == BgBox::BorderBox,
        Style::Pending { prop, .. } | Style::Wide(prop, _) => *prop != StyleProp::BackgroundColor,
        _ => false,
    }
}

/// Whether a `background` shorthand raw value text contains an image/gradient function
/// (used when `var()` leaves the shorthand as `Style::Pending`).
fn value_has_bg_image_fn(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.contains("gradient(") || lower.contains("url(") || lower.contains("image-set(")
}

/// Filters one declaration's variants for `TargetProfile::RnLite`, emitting at most one warning
/// per distinct rejection on that declaration and dropping rejected styles in place.
///
/// Returns `true` if any styles remain.
pub(crate) fn filter_rn_lite_decl(
    ctx: &mut Ctx<'_>,
    file: usize,
    d: &RawDecl<'_>,
    variants: &mut Variants,
) -> bool {
    let is_bg_shorthand = d.name.eq_ignore_ascii_case("background");
    let mut warned_bg = false;
    let mut warned_prop = false;

    for (_, styles) in variants.iter_mut() {
        if is_bg_shorthand {
            let has_pending_image = value_has_bg_image_fn(&d.value)
                && styles
                    .iter()
                    .any(|st| matches!(st, Style::Pending { .. }));
            let has_non_default_layer = has_pending_image
                || styles.iter().any(|st| {
                    st.prop() != StyleProp::BackgroundColor && !is_default_bg_layer_style(st)
                });
            if has_non_default_layer {
                if !warned_bg {
                    warned_bg = true;
                    ctx.warn(
                        file,
                        d.value_at,
                        d.value.len().max(1),
                        "`background` image/layer values are dropped in `@nucss/rn-lite`: background image layers are not supported in `@nucss/rn-lite`"
                            .to_owned(),
                        Some(
                            "use `background-color` or an `<Image>`, or upgrade to `@nucss/rn` (full profile)"
                                .to_owned(),
                        ),
                    );
                }
                // Preserve an explicit fallback `background-color` (non-transparent default),
                // drop all background image/layer longhands.
                styles.retain(|st| match st {
                    Style::BackgroundColor(Color::Rgba {
                        r: 0,
                        g: 0,
                        b: 0,
                        a: 0,
                    }) => false,
                    Style::BackgroundColor(_) => true,
                    Style::Wide(StyleProp::BackgroundColor, _) => true,
                    Style::Pending {
                        prop: StyleProp::BackgroundColor,
                        ..
                    } => !has_pending_image,
                    _ => false,
                });
            } else {
                // `background: #ff0000` / `background: none` / `background: var(--bg)`:
                // keep `BackgroundColor` and silently drop the default background layer resets.
                styles.retain(|st| st.prop() == StyleProp::BackgroundColor);
            }
            continue;
        }

        let mut kept = Vec::with_capacity(styles.len());
        for st in styles.drain(..) {
            if is_shorthand_initial_default(&d.name, &st) {
                continue;
            }
            match check_style(&st) {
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
        filter_rn_lite_decl(ctx, r.file, d, variants)
    });
}

/// Evaluates whether a `@supports (prop: value)` declaration is supported in `TargetProfile::RnLite`.
pub(crate) fn supports_rn_lite_styles(prop_name: &str, styles: &[Style]) -> bool {
    if prop_name.eq_ignore_ascii_case("background") {
        // `background` is supported for color values only; reject non-default image/layer syntax.
        return !styles.iter().any(|st| {
            st.prop() != StyleProp::BackgroundColor && !is_default_bg_layer_style(st)
        });
    }
    styles.iter().all(|st| {
        is_shorthand_initial_default(prop_name, st) || check_style(st).is_ok()
    })
}

/// Evaluates whether `@supports (prop: var(--x))` is supported in `TargetProfile::RnLite`.
pub(crate) fn supports_rn_lite_prop(longhands: &[StyleProp]) -> bool {
    !longhands.is_empty() && longhands.iter().any(|p| unsupported_longhand(*p).is_none())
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
            assert!(
                out.warnings
                    .iter()
                    .any(|w| w.message.contains(needle)
                        && w.help.as_deref().is_some_and(|h| h.contains("@nucss/rn"))),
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
                    && w.help.as_deref().is_some_and(|h| h.contains("@nucss/rn"))),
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
            assert_eq!(
                x_decls, 0,
                "expected pending background image to be dropped for `{css}`, got: {:?}",
                out.sheet.rules
            );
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
            .is_some_and(|h| h.contains("@nucss/rn")));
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
        assert!(!filter_rn_lite_decl(&mut ctx, 0, &decl, &mut variants));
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
