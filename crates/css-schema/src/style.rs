//! Typed styles: the CSS longhands of layout, which the core passes to Taffy, and of
//! visual properties, which reach the host through `SetStyle`.
//!
//! Each declaration is an [`Ext<Style>`](crate::Ext): a declaration with a property or value this
//! version doesn't know decodes as `Unknown` and is dropped, as an invalid declaration is in CSS.
//! Keyword enums carry numeric codes with an `Unknown(code)` catch-all; a declaration holding an
//! unknown keyword is dropped as well.
//!
//! Percentages hold the CSS number: `50%` is `Percent(50.0)`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::Ext;
use crate::depth::guarded;

code_enum! {
    /// `display`.
    pub enum Display: u8 {
        Block = 0 => "block",
        Flex = 1 => "flex",
        Grid = 2 => "grid",
        None = 3 => "none",
        /// A block container that establishes a new block formatting context (CSS Display 3
        /// §2.3): its children's margins don't collapse through it.
        FlowRoot = 4 => "flow-root",
        /// The inline-level boxes (CSS Display 3 §2.1): `inline` and `inline-block` are block
        /// containers inside, `inline-flex` a flex and `inline-grid` a grid container. As a flex
        /// or grid item, or out of flow, each is its block-level twin (§2.7, blockification).
        /// In a block container it is sized as an inline-level box is (shrink-to-fit, its own
        /// formatting context); nucss has no line boxes, so it stands on a line of its
        /// own (see css-values `layout_style`).
        Inline = 5 => "inline",
        InlineBlock = 6 => "inline-block",
        InlineFlex = 7 => "inline-flex",
        InlineGrid = 8 => "inline-grid",
        /// No box of its own (CSS Display 3 §2.5): its children are laid out as its parent's, and
        /// it draws nothing and takes no presses; selectors and inheritance still see it. On the
        /// root it is `block`, on an image or a text field `none`.
        Contents = 9 => "contents",
    }
}

impl Display {
    /// An inline-level box: `inline`, `inline-block`, `inline-flex`, `inline-grid`.
    pub const fn is_inline_level(self) -> bool {
        matches!(
            self,
            Display::Inline | Display::InlineBlock | Display::InlineFlex | Display::InlineGrid
        )
    }
}

code_enum! {
    /// `position`.
    pub enum Position: u8 {
        Relative = 0 => "relative",
        Absolute = 1 => "absolute",
        /// In flow like `relative`; its `top` pins it while its scroll container scrolls
        ///. The host pins it; the core never moves it.
        Sticky = 2 => "sticky",
        /// In flow; `top` … `left` and `z-index` don't apply, and it is no containing block of
        /// an absolute descendant. The initial value, as in CSS.
        Static = 3 => "static",
        /// Out of flow, positioned against the viewport (the layout root), unless an ancestor
        /// establishes the containing block of fixed boxes (`transform`, `filter`, …).
        Fixed = 4 => "fixed",
    }
}

code_enum! {
    /// `box-sizing`: what `width` and `height` size.
    pub enum BoxSizing: u8 {
        ContentBox = 0 => "content-box",
        BorderBox = 1 => "border-box",
    }
}

code_enum! {
    /// `flex-direction`.
    pub enum FlexDirection: u8 {
        Row = 0 => "row",
        Column = 1 => "column",
        RowReverse = 2 => "row-reverse",
        ColumnReverse = 3 => "column-reverse",
    }
}

code_enum! {
    /// `flex-wrap`.
    pub enum FlexWrap: u8 {
        NoWrap = 0 => "nowrap",
        Wrap = 1 => "wrap",
        WrapReverse = 2 => "wrap-reverse",
    }
}

code_enum! {
    /// `align-items` (and the values of `justify-items` and `justify-self`). `normal`, the
    /// initial value, is what the layout mode makes of it: `stretch` for a flex item.
    pub enum AlignItems: u8 {
        Start = 0 => "start",
        End = 1 => "end",
        FlexStart = 2 => "flex-start",
        FlexEnd = 3 => "flex-end",
        Center = 4 => "center",
        Baseline = 5 => "baseline",
        Stretch = 6 => "stretch",
        Normal = 7 => "normal",
        SelfStart = 9 => "self-start",
        SelfEnd = 10 => "self-end",
    }
}

code_enum! {
    /// `align-self`: [`AlignItems`]' values at the same codes, and `auto`, the initial value —
    /// the parent's `align-items`. A declaration written before `auto` existed is the
    /// same bytes; a core that doesn't know `auto` drops the declaration.
    pub enum AlignSelf: u8 {
        Start = 0 => "start",
        End = 1 => "end",
        FlexStart = 2 => "flex-start",
        FlexEnd = 3 => "flex-end",
        Center = 4 => "center",
        Baseline = 5 => "baseline",
        Stretch = 6 => "stretch",
        Normal = 7 => "normal",
        Auto = 8 => "auto",
        SelfStart = 9 => "self-start",
        SelfEnd = 10 => "self-end",
    }
}

code_enum! {
    /// `justify-content`, `align-content`.
    pub enum AlignContent: u8 {
        Start = 0 => "start",
        End = 1 => "end",
        FlexStart = 2 => "flex-start",
        FlexEnd = 3 => "flex-end",
        Center = 4 => "center",
        Stretch = 5 => "stretch",
        SpaceBetween = 6 => "space-between",
        SpaceEvenly = 7 => "space-evenly",
        SpaceAround = 8 => "space-around",
    }
}

code_enum! {
    /// `overflow`.
    pub enum Overflow: u8 {
        Visible = 0 => "visible",
        Hidden = 1 => "hidden",
        Clip = 2 => "clip",
        Scroll = 3 => "scroll",
    }
}

code_enum! {
    /// `grid-auto-flow`.
    pub enum GridAutoFlow: u8 {
        Row = 0 => "row",
        Column = 1 => "column",
        RowDense = 2 => "row dense",
        ColumnDense = 3 => "column dense",
    }
}

code_enum! {
    /// Length units. `fr` exists only in grid tracks ([`Track::Fr`]).
    pub enum LengthUnit: u8 {
        /// Logical points (iOS pt = Android dp = CSS px).
        Px = 0 => "px",
        /// Relative to the root font size.
        Rem = 1 => "rem",
        /// Relative to the current font size.
        Em = 2 => "em",
        /// The viewport units of the surface: `l*` (`vw`, `vh`) its size, `s*` its size
        /// without the safe area, `d*` without the safe area and the keyboard. `vi`/`vb` are
        /// `vw`/`vh` (horizontal text); `lv*` are `v*`.
        Vw = 3 => "vw",
        Vh = 4 => "vh",
        Vmin = 5 => "vmin",
        Vmax = 6 => "vmax",
        Svw = 7 => "svw",
        Svh = 8 => "svh",
        Svmin = 9 => "svmin",
        Svmax = 10 => "svmax",
        Dvw = 11 => "dvw",
        Dvh = 12 => "dvh",
        Dvmin = 13 => "dvmin",
        Dvmax = 14 => "dvmax",
        /// The container units: of the nearest size container's content box — `cqw`
        /// and `cqi` of an `inline-size` or `size` one, `cqh` and `cqb` of a `size` one —
        /// else of the small viewport.
        Cqw = 15 => "cqw",
        Cqh = 16 => "cqh",
        Cqmin = 17 => "cqmin",
        Cqmax = 18 => "cqmax",
    }
}

impl LengthUnit {
    /// Whether it is one of the viewport units.
    pub fn is_viewport(self) -> bool {
        (3..=14).contains(&self.code())
    }

    /// Whether it is one of the container units.
    pub fn is_container(self) -> bool {
        (15..=18).contains(&self.code())
    }
}

/// A length with a unit.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Length {
    #[serde(serialize_with = "crate::value::finite_f32")]
    pub value: f32,
    pub unit: LengthUnit,
}

impl Length {
    /// A length in logical points.
    pub const fn px(value: f32) -> Self {
        Length {
            value,
            unit: LengthUnit::Px,
        }
    }

    /// A length in root font sizes.
    pub const fn rem(value: f32) -> Self {
        Length {
            value,
            unit: LengthUnit::Rem,
        }
    }
}

/// `<length-percentage>`: padding, gaps.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum LengthPercentage {
    Length(Length),
    Percent(#[serde(serialize_with = "crate::value::finite_f32")] f32),
}

/// `<length-percentage> | auto`: sizes, margins, insets, `flex-basis`. For `max-width` and
/// `max-height`, `Auto` means `none`. Sizes and `flex-basis` also take the intrinsic size
/// keywords (CSS Sizing 3 §3.2, `stretch` from CSS Sizing 4); the compiler gives them nothing
/// else.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Dimension {
    Auto,
    Length(Length),
    Percent(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    /// `min-content`.
    MinContent,
    /// `max-content`.
    MaxContent,
    /// `fit-content`: the available space, clamped by the min- and max-content sizes.
    FitContent,
    /// `fit-content(<length-percentage>)`: the given size instead of the available space.
    FitContentOf(LengthPercentage),
    /// `stretch`: the containing block's size, less the box's margins.
    Stretch,
}

impl Dimension {
    /// Whether it is one of the intrinsic size keywords, or `stretch`.
    pub const fn is_sizing_keyword(self) -> bool {
        matches!(
            self,
            Dimension::MinContent
                | Dimension::MaxContent
                | Dimension::FitContent
                | Dimension::FitContentOf(_)
                | Dimension::Stretch
        )
    }
}

/// One grid track of `grid-template-columns` / `grid-template-rows`, `grid-auto-rows` /
/// `-columns`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Track {
    Length(Length),
    Percent(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Fr(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Auto,
    MinContent,
    MaxContent,
    /// `minmax(min, max)`; `min` is never `fr`.
    MinMax(Breadth, Breadth),
    /// `fit-content(<length-percentage>)`.
    FitContent(LengthPercentage),
    /// A `<length-percentage>` written as an expression: `calc(50% - 10px)`, `min()`, `max()`,
    /// `clamp()`. Its percentages are of the grid container's content box in the track's axis.
    Calc(Calc),
    /// `fit-content()` of an expression.
    FitContentCalc(Calc),
}

/// One side of `minmax()`: a track breadth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Breadth {
    Length(Length),
    Percent(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Fr(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Auto,
    MinContent,
    MaxContent,
    /// A `<length-percentage>` written as an expression, as [`Track::Calc`].
    Calc(Calc),
}

/// How often a `repeat()` repeats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatCount {
    Count(u16),
    /// `auto-fill`: as many as fit.
    AutoFill,
    /// `auto-fit`: as many as fit, empty ones collapsed.
    AutoFit,
}

/// One item of a track list: a track, or a `repeat()` of tracks with the names of its lines
/// (`names` empty, or one set per line of a repetition: `tracks.len() + 1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum GridComponent {
    Single(Track),
    Repeat {
        count: RepeatCount,
        tracks: Vec<Track>,
        names: Vec<Vec<String>>,
    },
}

/// `grid-template-columns` / `-rows` (CSS Grid 2 §7.2): its items and the names of the lines
/// between them — empty, or one set per line: `items.len() + 1`. `none` is no items.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GridTemplate {
    pub items: Vec<GridComponent>,
    pub names: Vec<Vec<String>>,
}

impl GridTemplate {
    /// A template of plain tracks, without names.
    pub fn tracks(tracks: impl IntoIterator<Item = Track>) -> Self {
        GridTemplate {
            items: tracks.into_iter().map(GridComponent::Single).collect(),
            names: Vec::new(),
        }
    }

    /// Every track it names, in `repeat()`s too.
    pub fn every_track(&self) -> impl Iterator<Item = &Track> {
        self.items.iter().flat_map(|c| match c {
            GridComponent::Single(t) => std::slice::from_ref(t).iter(),
            GridComponent::Repeat { tracks, .. } => tracks.iter(),
        })
    }
}

/// One end of a grid placement: `grid-row-start`, `-end`, `grid-column-start`, `-end`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridLine {
    Auto,
    /// A line number; negative counts from the end.
    Line(i16),
    /// `span n`.
    Span(u16),
    /// `<name> <n>?`: the `n`th line of that name (negative from the end); 0 is the name
    /// alone, which first means the edge of the area of that name.
    Named(String, i16),
    /// `span <name> <n>?`.
    NamedSpan(String, u16),
}

/// `grid-template-areas`, resolved at build time: the grid's size and each named area's
/// lines, 1-based, the end after the area (CSS Grid 2 §7.3).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridAreas {
    pub rows: u16,
    pub columns: u16,
    pub areas: Vec<GridArea>,
}

/// One named area of `grid-template-areas`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridArea {
    pub name: String,
    pub row_start: u16,
    pub row_end: u16,
    pub column_start: u16,
    pub column_end: u16,
}

code_enum! {
    /// `text-align`.
    pub enum TextAlign: u16 {
        Start = 0 => "start",
        End = 1 => "end",
        Left = 2 => "left",
        Right = 3 => "right",
        Center = 4 => "center",
        Justify = 5 => "justify",
    }
}

code_enum! {
    /// A color role variable of the platform stylesheet: `--label` is `Label`. The
    /// host maps it to a system color that follows dark mode and contrast.
    pub enum ColorRole: u16 {
        Label = 0 => "label",
        SecondaryLabel = 1 => "secondary-label",
        TertiaryLabel = 2 => "tertiary-label",
        QuaternaryLabel = 3 => "quaternary-label",
        Placeholder = 4 => "placeholder",
        Link = 5 => "link",
        Accent = 6 => "accent",
        Separator = 7 => "separator",
        Background = 8 => "background",
        SecondaryBackground = 9 => "secondary-background",
        TertiaryBackground = 10 => "tertiary-background",
        GroupedBackground = 11 => "grouped-background",
        SecondaryGroupedBackground = 12 => "secondary-grouped-background",
        Fill = 13 => "fill",
        SecondaryFill = 14 => "secondary-fill",
        SystemRed = 15 => "system-red",
        SystemOrange = 16 => "system-orange",
        SystemYellow = 17 => "system-yellow",
        SystemGreen = 18 => "system-green",
        SystemTeal = 19 => "system-teal",
        SystemBlue = 20 => "system-blue",
        SystemIndigo = 21 => "system-indigo",
        SystemPurple = 22 => "system-purple",
        SystemPink = 23 => "system-pink",
        SystemGray = 24 => "system-gray",
        /// Text and icons on `accent` (CSS's `AccentColorText`): iOS white, Material's `onPrimary`.
        OnAccent = 25 => "on-accent",
    }
}

code_enum! {
    /// A text style role variable of the platform stylesheet: `--font-body` is
    /// `Body`. The host maps it to a system text style that follows the user's text size.
    pub enum TextStyle: u16 {
        LargeTitle = 0 => "large-title",
        Title = 1 => "title",
        Title2 = 2 => "title2",
        Title3 = 3 => "title3",
        Headline = 4 => "headline",
        Subheadline = 5 => "subheadline",
        Body = 6 => "body",
        Callout = 7 => "callout",
        Footnote = 8 => "footnote",
        Caption = 9 => "caption",
        Caption2 = 10 => "caption2",
    }
}

code_enum! {
    /// `font-style`.
    pub enum FontStyle: u16 {
        Normal = 0 => "normal",
        Italic = 1 => "italic",
    }
}

/// `text-decoration-line`: a set of lines, as the bits of a `Keyword` style value. `none` is 0.
pub struct TextDecorationLine;

impl TextDecorationLine {
    pub const NONE: u16 = 0;
    pub const UNDERLINE: u16 = 1;
    pub const LINE_THROUGH: u16 = 2;
    /// `overline`: a host draws it over each line.
    pub const OVERLINE: u16 = 4;
    /// The bits this version draws.
    pub const KNOWN: u16 = Self::UNDERLINE | Self::LINE_THROUGH | Self::OVERLINE;
    /// `(bit, name)` of every line this version draws.
    pub const ALL: [(u16, &'static str); 3] = [
        (Self::UNDERLINE, "underline"),
        (Self::LINE_THROUGH, "line-through"),
        (Self::OVERLINE, "overline"),
    ];

    /// The CSS value of a set: `none`, `underline`, `underline line-through`; a bit this version
    /// doesn't know prints as `#<bit>`.
    pub fn text(bits: u16) -> String {
        if bits == 0 {
            return "none".to_owned();
        }
        let mut out = Vec::new();
        for b in 0..16 {
            let bit = 1u16 << b;
            if bits & bit == 0 {
                continue;
            }
            match Self::ALL.iter().find(|(k, _)| *k == bit) {
                Some((_, name)) => out.push((*name).to_owned()),
                None => out.push(format!("#{bit}")),
            }
        }
        out.join("+")
    }
}

code_enum! {
    /// `text-decoration-style`.
    pub enum TextDecorationStyle: u16 {
        Solid = 0 => "solid",
        Double = 1 => "double",
        Dotted = 2 => "dotted",
        Dashed = 3 => "dashed",
        Wavy = 4 => "wavy",
    }
}

code_enum! {
    /// `overflow-wrap`: whether a word that doesn't fit its line may break.
    pub enum OverflowWrap: u16 {
        Normal = 0 => "normal",
        BreakWord = 1 => "break-word",
        Anywhere = 2 => "anywhere",
    }
}

code_enum! {
    /// `word-break`.
    pub enum WordBreak: u16 {
        Normal = 0 => "normal",
        BreakAll = 1 => "break-all",
        KeepAll = 2 => "keep-all",
    }
}

code_enum! {
    /// `hyphens`. `manual` (the initial value) hyphenates only at soft hyphens in the text.
    pub enum Hyphens: u16 {
        None = 0 => "none",
        Manual = 1 => "manual",
        Auto = 2 => "auto",
    }
}

code_enum! {
    /// `text-transform`.
    pub enum TextTransform: u16 {
        None = 0 => "none",
        Uppercase = 1 => "uppercase",
        Lowercase = 2 => "lowercase",
        Capitalize = 3 => "capitalize",
    }
}

code_enum! {
    /// `corner-shape` (CSS Borders 4): the curve of a rounded corner.
    pub enum CornerShape: u16 {
        /// A circular or elliptical arc, as `border-radius` draws in a browser.
        Round = 0 => "round",
        /// The platform's continuous curve (iOS), with the same radii.
        Squircle = 1 => "squircle",
    }
}

code_enum! {
    /// A generic family of `font-family` (`Families`).
    pub enum FontGeneric: u8 {
        SystemUi = 0 => "system-ui",
        SansSerif = 1 => "sans-serif",
        Serif = 2 => "serif",
        Monospace = 3 => "monospace",
        UiRounded = 4 => "ui-rounded",
        UiSerif = 5 => "ui-serif",
        UiSansSerif = 6 => "ui-sans-serif",
        UiMonospace = 7 => "ui-monospace",
    }
}

/// One shadow of `box-shadow`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoxShadow {
    pub x: Length,
    pub y: Length,
    /// Not negative.
    pub blur: Length,
    pub spread: Length,
    /// `Color::Current` when the shadow names none.
    pub color: Color,
    pub inset: bool,
}

/// One family of `font-family`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FontFamilyName {
    /// A generic family: the platform's own font of that kind.
    Generic(FontGeneric),
    /// A family by name: a face of the app's `@font-face` rules, else a font of the platform.
    Named(String),
}

/// Limits of `box-shadow` and `font-family`.
pub struct Limits;

impl Limits {
    /// The most shadows one `box-shadow` or `text-shadow` may have: the wire's bound of a list
    ///.
    pub const MAX_SHADOWS: usize = 255;
    /// The most families one `font-family` may list.
    pub const MAX_FAMILIES: usize = 8;
}

/// A color: an sRGB color with straight alpha, a role variable, `currentcolor`,
/// a color outside sRGB, or an expression of colors only the core or the host can
/// compute.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Color {
    Rgba {
        r: u8,
        g: u8,
        b: u8,
        a: u8,
    },
    /// `var(--label)` and the other color roles.
    Role(ColorRole),
    /// `currentcolor`: the element's computed `color` (for `color` itself, the inherited
    /// one). The core resolves it; a host never gets it.
    Current,
    /// A color outside sRGB, mapped into display-p3 (CSS Color 4 §13): gamma-encoded channels
    /// and alpha, 0–65535 for 0–1.
    P3 {
        r: u16,
        g: u16,
        b: u16,
        a: u16,
    },
    /// `color-mix()` or a relative color of a role or `currentcolor`.
    Expr(#[serde(deserialize_with = "guarded")] crate::color::ExprRef),
}

impl Color {
    /// An opaque sRGB color.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color::Rgba { r, g, b, a: 255 }
    }

    /// Whether every code in the color is known.
    pub fn is_known(&self) -> bool {
        self.is_known_at(1)
    }

    /// The same, for a color `depth` expressions deep.
    pub fn is_known_at(&self, depth: usize) -> bool {
        match self {
            Color::Rgba { .. } | Color::Current | Color::P3 { .. } => true,
            Color::Role(r) => r.is_known(),
            Color::Expr(e) => e.is_known(depth),
        }
    }

    /// A display-p3 color from channels 0–1.
    pub fn p3(r: f32, g: f32, b: f32, a: f32) -> Self {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as u16;
        Color::P3 {
            r: q(r),
            g: q(g),
            b: q(b),
            a: q(a),
        }
    }
}

/// `font-size`: a length, or the size of a text style (`var(--font-body)`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FontSize {
    Length(Length),
    Role(TextStyle),
}

/// `line-height`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum LineHeight {
    /// The line height of the font; for a text style, the platform's own.
    Normal,
    /// A multiple of the element's font size: `1.4`.
    Number(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Length(Length),
    /// A percentage of the element's font size: `150%` is `Percent(150.0)`.
    Percent(#[serde(serialize_with = "crate::value::finite_f32")] f32),
}

/// `font-weight`: a number from 1 to 1000, the weight of a text style (`var(--font-body)`), or
/// one relative to the parent's (CSS Fonts 4 §2.2), which the cascade computes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FontWeight {
    Number(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Role(TextStyle),
    /// `bolder`.
    Bolder,
    /// `lighter`.
    Lighter,
}

code_enum! {
    /// A style property, by its CSS longhand name. Used to order declarations, as the style id
    /// of the painters' value buffer and in transition and animation property lists. Codes 0–37 are layout properties and 38–63 visual and
    /// transition ones; what a later code is, [`StyleProp::kind`] says.
    pub enum StyleProp: u16 {
        Display = 0 => "display",
        Position = 1 => "position",
        FlexDirection = 2 => "flex-direction",
        FlexWrap = 3 => "flex-wrap",
        JustifyContent = 4 => "justify-content",
        AlignItems = 5 => "align-items",
        AlignSelf = 6 => "align-self",
        AlignContent = 7 => "align-content",
        FlexGrow = 8 => "flex-grow",
        FlexShrink = 9 => "flex-shrink",
        FlexBasis = 10 => "flex-basis",
        RowGap = 11 => "row-gap",
        ColumnGap = 12 => "column-gap",
        Width = 13 => "width",
        Height = 14 => "height",
        MinWidth = 15 => "min-width",
        MinHeight = 16 => "min-height",
        MaxWidth = 17 => "max-width",
        MaxHeight = 18 => "max-height",
        AspectRatio = 19 => "aspect-ratio",
        PaddingTop = 20 => "padding-top",
        PaddingRight = 21 => "padding-right",
        PaddingBottom = 22 => "padding-bottom",
        PaddingLeft = 23 => "padding-left",
        MarginTop = 24 => "margin-top",
        MarginRight = 25 => "margin-right",
        MarginBottom = 26 => "margin-bottom",
        MarginLeft = 27 => "margin-left",
        Top = 28 => "top",
        Right = 29 => "right",
        Bottom = 30 => "bottom",
        Left = 31 => "left",
        /// `overflow-x`: the clipping of the x axis; `overflow` is the shorthand of it and
        /// `overflow-y`.
        OverflowX = 32 => "overflow-x",
        GridTemplateColumns = 33 => "grid-template-columns",
        GridTemplateRows = 34 => "grid-template-rows",
        GridColumnStart = 35 => "grid-column-start",
        GridRowStart = 36 => "grid-row-start",
        GridAutoFlow = 37 => "grid-auto-flow",
        Color = 38 => "color",
        BackgroundColor = 39 => "background-color",
        Opacity = 40 => "opacity",
        BorderTopWidth = 41 => "border-top-width",
        BorderRightWidth = 42 => "border-right-width",
        BorderBottomWidth = 43 => "border-bottom-width",
        BorderLeftWidth = 44 => "border-left-width",
        BorderTopColor = 45 => "border-top-color",
        BorderRightColor = 46 => "border-right-color",
        BorderBottomColor = 47 => "border-bottom-color",
        BorderLeftColor = 48 => "border-left-color",
        BorderTopLeftRadius = 49 => "border-top-left-radius",
        BorderTopRightRadius = 50 => "border-top-right-radius",
        BorderBottomRightRadius = 51 => "border-bottom-right-radius",
        BorderBottomLeftRadius = 52 => "border-bottom-left-radius",
        FontSize = 53 => "font-size",
        FontWeight = 54 => "font-weight",
        TextAlign = 55 => "text-align",
        LineClamp = 56 => "line-clamp",
        /// The accent of native controls (CSS `accent-color`): a button's tint, a toggle's on
        /// tint, a field's caret. Inherits; `auto` is no declaration.
        AccentColor = 57 => "accent-color",
        /// `auto` (the platform draws the control) or `none` (the author does).
        Appearance = 58 => "appearance",
        /// `translate()`, `scale()`, `rotate()` around the view's center; not layout.
        Transform = 59 => "transform",
        TransitionProperty = 60 => "transition-property",
        TransitionDuration = 61 => "transition-duration",
        TransitionTimingFunction = 62 => "transition-timing-function",
        TransitionDelay = 63 => "transition-delay",
        /// `auto` or an integer: the core orders a parent's views by it; never
        /// in a mutation.
        ZIndex = 64 => "z-index",
        /// Layout: what `width` and `height` size.
        BoxSizing = 65 => "box-sizing",
        /// `normal`, a multiple of the font size, or a length.
        LineHeight = 66 => "line-height",
        LetterSpacing = 67 => "letter-spacing",
        FontStyle = 68 => "font-style",
        /// A list of families, the first one the platform has wins.
        FontFamily = 69 => "font-family",
        TextDecorationLine = 70 => "text-decoration-line",
        TextDecorationColor = 71 => "text-decoration-color",
        TextDecorationStyle = 72 => "text-decoration-style",
        OverflowWrap = 73 => "overflow-wrap",
        WordBreak = 74 => "word-break",
        Hyphens = 75 => "hyphens",
        BoxShadow = 76 => "box-shadow",
        CornerShape = 77 => "corner-shape",
        TextTransform = 78 => "text-transform",
        /// `normal | light | dark | light dark | only …` (CSS Color Adjust), inherited. A host
        /// gets the used scheme (`ColorScheme` codes) on a view whose used scheme differs from
        /// its parent view's.
        ColorScheme = 79 => "color-scheme",
        /// `container-type`: an input of the core alone, as `z-index` is.
        ContainerType = 80 => "container-type",
        /// `container-name`.
        ContainerName = 81 => "container-name",
        // The styles a host gets.
        /// `overflow-y`.
        OverflowY = 82 => "overflow-y",
        /// `visible | hidden | collapse`, inherited; a host gets the used value.
        Visibility = 83 => "visibility",
        /// `auto | none`, inherited.
        PointerEvents = 84 => "pointer-events",
        /// `auto | text | none | all`; a text gets the used value.
        UserSelect = 85 => "user-select",
        OverscrollBehaviorX = 86 => "overscroll-behavior-x",
        OverscrollBehaviorY = 87 => "overscroll-behavior-y",
        /// The layers of `background-image`, their geometry resolved after layout.
        BackgroundImage = 88 => "background-image",
        BorderTopStyle = 89 => "border-top-style",
        BorderRightStyle = 90 => "border-right-style",
        BorderBottomStyle = 91 => "border-bottom-style",
        BorderLeftStyle = 92 => "border-left-style",
        OutlineWidth = 93 => "outline-width",
        OutlineStyle = 94 => "outline-style",
        OutlineColor = 95 => "outline-color",
        OutlineOffset = 96 => "outline-offset",
        /// A path in the view's coordinates.
        ClipPath = 97 => "clip-path",
        MaskImage = 98 => "mask-image",
        Filter = 99 => "filter",
        BackdropFilter = 100 => "backdrop-filter",
        MixBlendMode = 101 => "mix-blend-mode",
        /// `auto | isolate`: an input of the core alone; every view is an isolated group.
        Isolation = 102 => "isolation",
        TextShadow = 103 => "text-shadow",
        TransformOrigin = 104 => "transform-origin",
        Translate = 105 => "translate",
        Rotate = 106 => "rotate",
        Scale = 107 => "scale",
        Perspective = 108 => "perspective",
        PerspectiveOrigin = 109 => "perspective-origin",
        BackfaceVisibility = 110 => "backface-visibility",
        TransformStyle = 111 => "transform-style",
        ObjectFit = 112 => "object-fit",
        ObjectPosition = 113 => "object-position",
        TextWrapMode = 114 => "text-wrap-mode",
        /// A host gets it only for `break-spaces`: the core has processed the text.
        WhiteSpaceCollapse = 115 => "white-space-collapse",
        TextWrapStyle = 116 => "text-wrap-style",
        TextOverflow = 117 => "text-overflow",
        TextIndent = 118 => "text-indent",
        TextUnderlineOffset = 119 => "text-underline-offset",
        TextDecorationThickness = 120 => "text-decoration-thickness",
        TextUnderlinePosition = 121 => "text-underline-position",
        FontVariantNumeric = 122 => "font-variant-numeric",
        FontVariantCaps = 123 => "font-variant-caps",
        FontVariantLigatures = 124 => "font-variant-ligatures",
        FontVariantPosition = 125 => "font-variant-position",
        FontFeatureSettings = 126 => "font-feature-settings",
        FontVariationSettings = 127 => "font-variation-settings",
        /// `font-stretch` is its alias.
        FontWidth = 128 => "font-width",
        FontOpticalSizing = 129 => "font-optical-sizing",
        FontKerning = 130 => "font-kerning",
        TabSize = 131 => "tab-size",
        WordSpacing = 132 => "word-spacing",
        /// On the runs of a text only (`SetRuns`).
        VerticalAlign = 133 => "vertical-align",
        Cursor = 134 => "cursor",
        // Inputs of the core alone: never in a mutation.
        GridColumnEnd = 135 => "grid-column-end",
        GridRowEnd = 136 => "grid-row-end",
        GridTemplateAreas = 137 => "grid-template-areas",
        GridAutoRows = 138 => "grid-auto-rows",
        GridAutoColumns = 139 => "grid-auto-columns",
        JustifyItems = 140 => "justify-items",
        JustifySelf = 141 => "justify-self",
        /// The order of a flex or grid item among its siblings: the layout's, and paint's.
        Order = 142 => "order",
        // The background's longhands: inputs of the layers the core resolves after
        // layout (`background-image`, 88); never in a mutation.
        BackgroundSize = 143 => "background-size",
        BackgroundPositionX = 144 => "background-position-x",
        BackgroundPositionY = 145 => "background-position-y",
        BackgroundRepeat = 146 => "background-repeat",
        BackgroundOrigin = 147 => "background-origin",
        BackgroundClip = 148 => "background-clip",
        BackgroundBlendMode = 149 => "background-blend-mode",
        BackgroundAttachment = 150 => "background-attachment",
        /// The reference box of `transform` and `transform-origin`: an input of the
        /// core, never in a mutation.
        TransformBox = 151 => "transform-box",
        // Scroll snapping: inputs of the snap points the core computes after layout,
        // never in a mutation.
        ScrollSnapType = 152 => "scroll-snap-type",
        ScrollSnapAlign = 153 => "scroll-snap-align",
        ScrollSnapStop = 154 => "scroll-snap-stop",
        ScrollPaddingTop = 155 => "scroll-padding-top",
        ScrollPaddingRight = 156 => "scroll-padding-right",
        ScrollPaddingBottom = 157 => "scroll-padding-bottom",
        ScrollPaddingLeft = 158 => "scroll-padding-left",
        ScrollMarginTop = 159 => "scroll-margin-top",
        ScrollMarginRight = 160 => "scroll-margin-right",
        ScrollMarginBottom = 161 => "scroll-margin-bottom",
        ScrollMarginLeft = 162 => "scroll-margin-left",
        // The `mask-*` longhands: inputs of the core, which resolves `mask-image`'s
        // layers with them, as the background's.
        MaskMode = 163 => "mask-mode",
        MaskRepeat = 164 => "mask-repeat",
        MaskPosition = 165 => "mask-position",
        MaskClip = 166 => "mask-clip",
        MaskOrigin = 167 => "mask-origin",
        MaskSize = 168 => "mask-size",
        MaskComposite = 169 => "mask-composite",
        /// The view's frame as a transition target: only in
        /// `transition-property` and as the style of `SetTransition`, never in `SetStyle`.
        Frame = 170 => "-nuc-frame",
        // Keyframe animations, timelines and shared elements:
        // inputs of `SetAnimations`, `Timeline` and `NavZoom`, never in a mutation themselves.
        AnimationName = 171 => "animation-name",
        AnimationDuration = 172 => "animation-duration",
        AnimationDelay = 173 => "animation-delay",
        AnimationIterationCount = 174 => "animation-iteration-count",
        AnimationDirection = 175 => "animation-direction",
        AnimationFillMode = 176 => "animation-fill-mode",
        AnimationPlayState = 177 => "animation-play-state",
        AnimationTimingFunction = 178 => "animation-timing-function",
        AnimationTimeline = 179 => "animation-timeline",
        AnimationRangeStart = 180 => "animation-range-start",
        AnimationRangeEnd = 181 => "animation-range-end",
        ScrollTimelineName = 182 => "scroll-timeline-name",
        ScrollTimelineAxis = 183 => "scroll-timeline-axis",
        ViewTimelineName = 184 => "view-timeline-name",
        ViewTimelineAxis = 185 => "view-timeline-axis",
        ViewTimelineInset = 186 => "view-timeline-inset",
        TimelineScope = 187 => "timeline-scope",
        ViewTransitionName = 188 => "view-transition-name",
        // Motion longhands. Appended last, as every later addition must be: a compiled
        // stylesheet holds these codes.
        TransitionBehavior = 189 => "transition-behavior",
        AnimationComposition = 190 => "animation-composition",
        /// The engine's, never declared: a view's place among its parent's views, where the
        /// parent's children don't paint in tree order (CSS's stacking order of one level:
        /// negative `z-index`, in flow, positioned, positive `z-index`). An `Int`, negative:
        /// `-count` is the bottom view, `-1` the top one; `Null` is tree order.
        Stack = 191 => "-nuc-stack",
        /// The engine's, never declared: how a view takes presses. An `Int` of bits: 1 — the
        /// view itself is no target (`pointer-events: none`, `visibility: hidden`, `display:
        /// contents`), its descendants may be; 2 — no descendant is one either. `Null` is a
        /// target.
        Hit = 192 => "-nuc-hit",
        /// `interpolate-size` (CSS Values 5): whether a size keyword interpolates with a length.
        /// Inherited.
        InterpolateSize = 193 => "interpolate-size",
        /// The engine's, never declared: the styles of a text field's `::placeholder`, a
        /// `Records` value (the part's own records, as a node's). `Null` is none.
        Placeholder = 194 => "-nuc-placeholder",
        /// The engine's, never declared: the styled runs of a text (nested texts), a `Runs` value: ranges of the
        /// text's string with the styles that differ from the text's own. `Null` is none.
        Runs = 195 => "-nuc-runs",
        /// `direction` (CSS Writing Modes 3): `ltr` or `rtl`, inherited.
        Direction = 196 => "direction",
        // Flow-relative inline longhands (CSS Logical Properties 1): resolved to their physical
        // `Left` / `Right` counterparts by the node's computed `direction` in the cascade.
        PaddingInlineStart = 197 => "padding-inline-start",
        PaddingInlineEnd = 198 => "padding-inline-end",
        MarginInlineStart = 199 => "margin-inline-start",
        MarginInlineEnd = 200 => "margin-inline-end",
        InsetInlineStart = 201 => "inset-inline-start",
        InsetInlineEnd = 202 => "inset-inline-end",
        BorderInlineStartWidth = 203 => "border-inline-start-width",
        BorderInlineEndWidth = 204 => "border-inline-end-width",
        BorderInlineStartStyle = 205 => "border-inline-start-style",
        BorderInlineEndStyle = 206 => "border-inline-end-style",
        BorderInlineStartColor = 207 => "border-inline-start-color",
        BorderInlineEndColor = 208 => "border-inline-end-color",
        BorderStartStartRadius = 209 => "border-start-start-radius",
        BorderStartEndRadius = 210 => "border-start-end-radius",
        BorderEndStartRadius = 211 => "border-end-start-radius",
        BorderEndEndRadius = 212 => "border-end-end-radius",
        ScrollMarginInlineStart = 213 => "scroll-margin-inline-start",
        ScrollMarginInlineEnd = 214 => "scroll-margin-inline-end",
        ScrollPaddingInlineStart = 215 => "scroll-padding-inline-start",
        ScrollPaddingInlineEnd = 216 => "scroll-padding-inline-end",
    }
}

/// What a style property is to the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StyleKind {
    /// An input of layout; never in a mutation.
    Layout,
    /// Reaches the host through `SetStyle`.
    Visual,
    /// Computed with the visual styles as an input of one that reaches the host — the
    /// background's longhands of its `Layers` — and never in a mutation itself.
    Paint,
    /// A `transition-*` longhand: the core sends the result as `SetTransition`, never as
    /// `SetStyle`.
    Transition,
    /// An input of motion: the `animation-*` longhands, the timelines, `view-transition-name`
    /// and `-nuc-frame`. The engine plays what it computes from them (`css-motion`); none
    /// reaches a host as a style.
    Motion,
    /// A code this version doesn't know.
    Unknown,
}

impl StyleProp {
    /// The first visual property code: visual properties reach the host through `SetStyle`.
    pub const FIRST_VISUAL: u16 = 38;

    /// What the property is to the core.
    pub const fn kind(self) -> StyleKind {
        match self {
            StyleProp::Unknown(_) => StyleKind::Unknown,
            StyleProp::TransitionProperty
            | StyleProp::TransitionDuration
            | StyleProp::TransitionTimingFunction
            | StyleProp::TransitionDelay
            | StyleProp::TransitionBehavior
            | StyleProp::InterpolateSize => StyleKind::Transition,
            StyleProp::Frame
            | StyleProp::AnimationComposition
            | StyleProp::AnimationName
            | StyleProp::AnimationDuration
            | StyleProp::AnimationDelay
            | StyleProp::AnimationIterationCount
            | StyleProp::AnimationDirection
            | StyleProp::AnimationFillMode
            | StyleProp::AnimationPlayState
            | StyleProp::AnimationTimingFunction
            | StyleProp::AnimationTimeline
            | StyleProp::AnimationRangeStart
            | StyleProp::AnimationRangeEnd
            | StyleProp::ScrollTimelineName
            | StyleProp::ScrollTimelineAxis
            | StyleProp::ViewTimelineName
            | StyleProp::ViewTimelineAxis
            | StyleProp::ViewTimelineInset
            | StyleProp::TimelineScope
            | StyleProp::ViewTransitionName => StyleKind::Motion,
            // Inputs of the core alone: the order of a parent's views, and layout.
            StyleProp::ZIndex
            | StyleProp::BoxSizing
            | StyleProp::ContainerType
            | StyleProp::ContainerName
            | StyleProp::GridColumnEnd
            | StyleProp::GridRowEnd
            | StyleProp::GridTemplateAreas
            | StyleProp::GridAutoRows
            | StyleProp::GridAutoColumns
            | StyleProp::JustifyItems
            | StyleProp::JustifySelf
            | StyleProp::Order
            | StyleProp::OverflowY
            | StyleProp::ScrollSnapType
            | StyleProp::ScrollSnapAlign
            | StyleProp::ScrollSnapStop
            | StyleProp::ScrollPaddingTop
            | StyleProp::ScrollPaddingRight
            | StyleProp::ScrollPaddingBottom
            | StyleProp::ScrollPaddingLeft
            | StyleProp::ScrollMarginTop
            | StyleProp::ScrollMarginRight
            | StyleProp::ScrollMarginBottom
            | StyleProp::ScrollMarginLeft
            | StyleProp::PaddingInlineStart
            | StyleProp::PaddingInlineEnd
            | StyleProp::MarginInlineStart
            | StyleProp::MarginInlineEnd
            | StyleProp::InsetInlineStart
            | StyleProp::InsetInlineEnd
            | StyleProp::ScrollMarginInlineStart
            | StyleProp::ScrollMarginInlineEnd
            | StyleProp::ScrollPaddingInlineStart
            | StyleProp::ScrollPaddingInlineEnd => StyleKind::Layout,
            StyleProp::BackgroundSize
            | StyleProp::BackgroundPositionX
            | StyleProp::BackgroundPositionY
            | StyleProp::BackgroundRepeat
            | StyleProp::BackgroundOrigin
            | StyleProp::BackgroundClip
            | StyleProp::BackgroundBlendMode
            | StyleProp::BackgroundAttachment
            | StyleProp::TransformBox
            // Every view is an isolated group: `isolate` only flattens `preserve-3d`.
            | StyleProp::Isolation
            | StyleProp::MaskMode
            | StyleProp::MaskRepeat
            | StyleProp::MaskPosition
            | StyleProp::MaskClip
            | StyleProp::MaskOrigin
            | StyleProp::MaskSize
            | StyleProp::MaskComposite => StyleKind::Paint,
            p if p.code() >= Self::FIRST_VISUAL => StyleKind::Visual,
            _ => StyleKind::Layout,
        }
    }

    /// Whether the property is visual (computed with the node's visual styles and sent through
    /// `SetStyle`) rather than a layout input.
    pub const fn is_visual(self) -> bool {
        matches!(self.kind(), StyleKind::Visual | StyleKind::Paint)
    }

    /// Whether it is a layout property whose used value also reaches the host: the padding of a component that draws its own content, and `overflow`.
    pub const fn host_layout(self) -> bool {
        matches!(
            self,
            StyleProp::PaddingTop
                | StyleProp::PaddingRight
                | StyleProp::PaddingBottom
                | StyleProp::PaddingLeft
                | StyleProp::OverflowX
                | StyleProp::OverflowY
        )
    }

    /// Whether a host may get it in `SetStyle`.
    /// The style a property reaches the host in: a background longhand is part of the
    /// `background-image` layers, every other property is its own. A component takes the
    /// property when it takes that style.
    pub const fn host_style(self) -> StyleProp {
        match self {
            StyleProp::TransformBox => StyleProp::Transform,
            StyleProp::Isolation => StyleProp::Isolation,
            StyleProp::MaskMode
            | StyleProp::MaskRepeat
            | StyleProp::MaskPosition
            | StyleProp::MaskClip
            | StyleProp::MaskOrigin
            | StyleProp::MaskSize
            | StyleProp::MaskComposite => StyleProp::MaskImage,
            _ if matches!(self.kind(), StyleKind::Paint) => StyleProp::BackgroundImage,
            _ => self,
        }
    }

    pub const fn reaches_host(self) -> bool {
        matches!(self.kind(), StyleKind::Visual) || self.host_layout()
    }

    /// Whether the property inherits (text properties and `accent-color` do). The
    /// `text-decoration-*` longhands inherit here, where a browser propagates a decoration to
    /// the text of descendants.
    pub const fn inherits(self) -> bool {
        matches!(
            self,
            StyleProp::Color
                | StyleProp::FontSize
                | StyleProp::FontWeight
                | StyleProp::TextAlign
                | StyleProp::AccentColor
                | StyleProp::LineHeight
                | StyleProp::LetterSpacing
                | StyleProp::FontStyle
                | StyleProp::FontFamily
                | StyleProp::TextDecorationLine
                | StyleProp::TextDecorationColor
                | StyleProp::TextDecorationStyle
                | StyleProp::TextDecorationThickness
                | StyleProp::OverflowWrap
                | StyleProp::WordBreak
                | StyleProp::Hyphens
                | StyleProp::TextTransform
                | StyleProp::ColorScheme
                | StyleProp::Visibility
                | StyleProp::PointerEvents
                | StyleProp::TextShadow
                | StyleProp::TextWrapMode
                | StyleProp::WhiteSpaceCollapse
                | StyleProp::TextWrapStyle
                | StyleProp::TextIndent
                | StyleProp::TextUnderlineOffset
                | StyleProp::TextUnderlinePosition
                | StyleProp::FontVariantNumeric
                | StyleProp::FontVariantCaps
                | StyleProp::FontVariantLigatures
                | StyleProp::FontVariantPosition
                | StyleProp::FontFeatureSettings
                | StyleProp::FontVariationSettings
                | StyleProp::FontWidth
                | StyleProp::FontOpticalSizing
                | StyleProp::FontKerning
                | StyleProp::TabSize
                | StyleProp::WordSpacing
                | StyleProp::Cursor
                | StyleProp::InterpolateSize
                | StyleProp::Direction
        )
    }

    /// Whether its computed value depends on the size of the node's boxes: the core computes
    /// it again after layout — the radii and the background's layers.
    pub const fn follows_frame(self) -> bool {
        self.is_radius()
            || matches!(
                self.host_style(),
                StyleProp::BackgroundImage
                    | StyleProp::MaskImage
                    | StyleProp::ClipPath
                    | StyleProp::Transform
                    | StyleProp::Translate
                    | StyleProp::TransformOrigin
                    | StyleProp::PerspectiveOrigin
                    | StyleProp::TransformStyle
                    | StyleProp::TextIndent
            )
    }

    /// Whether layout reads it: a layout property, and a border's width and style (a side
    /// whose style is `none` takes no space) — visual too.
    pub const fn read_by_layout(self) -> bool {
        !self.is_visual()
            || matches!(
                self,
                StyleProp::BorderTopWidth
                    | StyleProp::BorderRightWidth
                    | StyleProp::BorderBottomWidth
                    | StyleProp::BorderLeftWidth
                    | StyleProp::BorderTopStyle
                    | StyleProp::BorderRightStyle
                    | StyleProp::BorderBottomStyle
                    | StyleProp::BorderLeftStyle
                    | StyleProp::BorderInlineStartWidth
                    | StyleProp::BorderInlineEndWidth
                    | StyleProp::BorderInlineStartStyle
                    | StyleProp::BorderInlineEndStyle
                    | StyleProp::Direction
            )
    }

    /// Whether it takes the intrinsic size keywords and `stretch` (CSS Sizing 3 §3.2, CSS
    /// Sizing 4): the sizes, the smallest and largest sizes, `flex-basis`.
    pub const fn takes_sizing_keywords(self) -> bool {
        matches!(
            self,
            StyleProp::Width
                | StyleProp::Height
                | StyleProp::MinWidth
                | StyleProp::MinHeight
                | StyleProp::MaxWidth
                | StyleProp::MaxHeight
                | StyleProp::FlexBasis
        )
    }

    /// Whether it is one of the `border-*-radius` longhands (physical or logical).
    pub const fn is_radius(self) -> bool {
        matches!(
            self,
            StyleProp::BorderTopLeftRadius
                | StyleProp::BorderTopRightRadius
                | StyleProp::BorderBottomRightRadius
                | StyleProp::BorderBottomLeftRadius
                | StyleProp::BorderStartStartRadius
                | StyleProp::BorderStartEndRadius
                | StyleProp::BorderEndStartRadius
                | StyleProp::BorderEndEndRadius
        )
    }

    /// Whether the property takes a color.
    pub const fn takes_color(self) -> bool {
        matches!(
            self,
            StyleProp::Color
                | StyleProp::BackgroundColor
                | StyleProp::BorderTopColor
                | StyleProp::BorderRightColor
                | StyleProp::BorderBottomColor
                | StyleProp::BorderLeftColor
                | StyleProp::BorderInlineStartColor
                | StyleProp::BorderInlineEndColor
                | StyleProp::AccentColor
                | StyleProp::TextDecorationColor
                | StyleProp::OutlineColor
        )
    }

    /// Whether a transition can animate it: opacity, transform, colors, radii and
    /// shadows.
    pub const fn animatable(self) -> bool {
        self.takes_color()
            || self.is_radius()
            || matches!(
                self,
                StyleProp::Opacity
                    | StyleProp::Transform
                    | StyleProp::BoxShadow
                    | StyleProp::OutlineWidth
                    | StyleProp::OutlineOffset
                    | StyleProp::TextShadow
                    | StyleProp::ClipPath
                    | StyleProp::TransformOrigin
                    | StyleProp::Translate
                    | StyleProp::Rotate
                    | StyleProp::Scale
                    | StyleProp::Perspective
                    | StyleProp::PerspectiveOrigin
                    | StyleProp::Filter
                    | StyleProp::BackdropFilter
            )
    }

    /// Whether this property is flow-relative along the inline axis and resolves to a physical
    /// `Left` / `Right` longhand according to the element's computed `direction`.
    pub const fn is_logical(self) -> bool {
        matches!(
            self,
            StyleProp::PaddingInlineStart
                | StyleProp::PaddingInlineEnd
                | StyleProp::MarginInlineStart
                | StyleProp::MarginInlineEnd
                | StyleProp::InsetInlineStart
                | StyleProp::InsetInlineEnd
                | StyleProp::BorderInlineStartWidth
                | StyleProp::BorderInlineEndWidth
                | StyleProp::BorderInlineStartStyle
                | StyleProp::BorderInlineEndStyle
                | StyleProp::BorderInlineStartColor
                | StyleProp::BorderInlineEndColor
                | StyleProp::BorderStartStartRadius
                | StyleProp::BorderStartEndRadius
                | StyleProp::BorderEndStartRadius
                | StyleProp::BorderEndEndRadius
                | StyleProp::ScrollMarginInlineStart
                | StyleProp::ScrollMarginInlineEnd
                | StyleProp::ScrollPaddingInlineStart
                | StyleProp::ScrollPaddingInlineEnd
        )
    }

    /// The physical longhand corresponding to `self` under `rtl` (`true` for `direction: rtl`).
    /// Non-logical properties are returned unchanged.
    pub const fn to_physical(self, rtl: bool) -> StyleProp {
        use StyleProp as P;
        match (self, rtl) {
            (P::PaddingInlineStart, false) | (P::PaddingInlineEnd, true) => P::PaddingLeft,
            (P::PaddingInlineStart, true) | (P::PaddingInlineEnd, false) => P::PaddingRight,
            (P::MarginInlineStart, false) | (P::MarginInlineEnd, true) => P::MarginLeft,
            (P::MarginInlineStart, true) | (P::MarginInlineEnd, false) => P::MarginRight,
            (P::InsetInlineStart, false) | (P::InsetInlineEnd, true) => P::Left,
            (P::InsetInlineStart, true) | (P::InsetInlineEnd, false) => P::Right,
            (P::BorderInlineStartWidth, false) | (P::BorderInlineEndWidth, true) => {
                P::BorderLeftWidth
            }
            (P::BorderInlineStartWidth, true) | (P::BorderInlineEndWidth, false) => {
                P::BorderRightWidth
            }
            (P::BorderInlineStartStyle, false) | (P::BorderInlineEndStyle, true) => {
                P::BorderLeftStyle
            }
            (P::BorderInlineStartStyle, true) | (P::BorderInlineEndStyle, false) => {
                P::BorderRightStyle
            }
            (P::BorderInlineStartColor, false) | (P::BorderInlineEndColor, true) => {
                P::BorderLeftColor
            }
            (P::BorderInlineStartColor, true) | (P::BorderInlineEndColor, false) => {
                P::BorderRightColor
            }
            (P::BorderStartStartRadius, false) | (P::BorderStartEndRadius, true) => {
                P::BorderTopLeftRadius
            }
            (P::BorderStartStartRadius, true) | (P::BorderStartEndRadius, false) => {
                P::BorderTopRightRadius
            }
            (P::BorderEndStartRadius, false) | (P::BorderEndEndRadius, true) => {
                P::BorderBottomLeftRadius
            }
            (P::BorderEndStartRadius, true) | (P::BorderEndEndRadius, false) => {
                P::BorderBottomRightRadius
            }
            (P::ScrollMarginInlineStart, false) | (P::ScrollMarginInlineEnd, true) => {
                P::ScrollMarginLeft
            }
            (P::ScrollMarginInlineStart, true) | (P::ScrollMarginInlineEnd, false) => {
                P::ScrollMarginRight
            }
            (P::ScrollPaddingInlineStart, false) | (P::ScrollPaddingInlineEnd, true) => {
                P::ScrollPaddingLeft
            }
            (P::ScrollPaddingInlineStart, true) | (P::ScrollPaddingInlineEnd, false) => {
                P::ScrollPaddingRight
            }
            (p, _) => p,
        }
    }

    /// Whether the property changes a component's intrinsic size: part of the measurement
    /// request and its cache key.
    pub const fn affects_size(self) -> bool {
        // `appearance`: a control the author draws has no native padding.
        matches!(
            self,
            StyleProp::FontSize
                | StyleProp::FontWeight
                | StyleProp::LineClamp
                | StyleProp::Appearance
                | StyleProp::LineHeight
                | StyleProp::LetterSpacing
                | StyleProp::FontStyle
                | StyleProp::FontFamily
                | StyleProp::OverflowWrap
                | StyleProp::WordBreak
                | StyleProp::Hyphens
                | StyleProp::TextTransform
                | StyleProp::TextWrapMode
                | StyleProp::WhiteSpaceCollapse
                | StyleProp::TextWrapStyle
                | StyleProp::TextIndent
                | StyleProp::FontVariantNumeric
                | StyleProp::FontVariantCaps
                | StyleProp::FontVariantLigatures
                | StyleProp::FontVariantPosition
                | StyleProp::FontFeatureSettings
                | StyleProp::FontVariationSettings
                | StyleProp::FontWidth
                | StyleProp::FontOpticalSizing
                | StyleProp::FontKerning
                | StyleProp::TabSize
                | StyleProp::WordSpacing
                | StyleProp::VerticalAlign
                | StyleProp::Direction
        )
    }
}

/// The lengths of a declaration, by reference (`visit_lengths!(d, f,)`) or mutably
/// (`visit_lengths!(d, f, mut)`).
macro_rules! visit_lengths {
    ($self:ident, $f:ident, $($m:tt)?) => {{
        fn calc(c: &$($m)? Calc, f: &mut dyn FnMut(&$($m)? Length)) {
            match c {
                Calc::Length(l) => f(l),
                Calc::Env { fallback, .. } => {
                    if let Some(c) = fallback {
                        calc(c, f);
                    }
                }
                Calc::Sum(cs) | Calc::Min(cs) | Calc::Max(cs) => {
                    for c in cs {
                        calc(c, f);
                    }
                }
                Calc::Scale(c, _) => calc(c, f),
                Calc::Percent(_) => {}
            }
        }
        fn lp(v: &$($m)? LengthPercentage, f: &mut dyn FnMut(&$($m)? Length)) {
            if let LengthPercentage::Length(l) = v {
                f(l);
            }
        }
        fn dim(v: &$($m)? Dimension, f: &mut dyn FnMut(&$($m)? Length)) {
            match v {
                Dimension::Length(l) | Dimension::FitContentOf(LengthPercentage::Length(l)) => f(l),
                _ => {}
            }
        }
        fn breadth(b: &$($m)? Breadth, f: &mut dyn FnMut(&$($m)? Length)) {
            match b {
                Breadth::Length(l) => f(l),
                Breadth::Calc(c) => calc(c, f),
                _ => {}
            }
        }
        fn track(t: &$($m)? Track, f: &mut dyn FnMut(&$($m)? Length)) {
            match t {
                Track::Length(l) => f(l),
                Track::MinMax(a, b) => {
                    breadth(a, f);
                    breadth(b, f);
                }
                Track::FitContent(v) => lp(v, f),
                Track::Calc(c) | Track::FitContentCalc(c) => calc(c, f),
                _ => {}
            }
        }
        let f = $f;
        match $self {
            Style::FlexBasis(v)
            | Style::Width(v)
            | Style::Height(v)
            | Style::MinWidth(v)
            | Style::MinHeight(v)
            | Style::MaxWidth(v)
            | Style::MaxHeight(v)
            | Style::MarginTop(v)
            | Style::MarginRight(v)
            | Style::MarginBottom(v)
            | Style::MarginLeft(v)
            | Style::Top(v)
            | Style::Right(v)
            | Style::Bottom(v)
            | Style::Left(v)
            | Style::LogicalDimension(_, v) => dim(v, f),
            Style::RowGap(v)
            | Style::ColumnGap(v)
            | Style::PaddingTop(v)
            | Style::PaddingRight(v)
            | Style::PaddingBottom(v)
            | Style::PaddingLeft(v)
            | Style::LogicalLengthPercentage(_, v) => lp(v, f),
            Style::Radius(_, a, b) => {
                lp(a, f);
                lp(b, f);
            }
            Style::GridTemplateColumns(t) | Style::GridTemplateRows(t) => {
                for c in & $($m)? t.items {
                    match c {
                        GridComponent::Single(tr) => track(tr, f),
                        GridComponent::Repeat { tracks, .. } => {
                            for tr in tracks {
                                track(tr, f);
                            }
                        }
                    }
                }
            }
            Style::GridAutoRows(ts) | Style::GridAutoColumns(ts) => {
                for tr in ts {
                    track(tr, f);
                }
            }
            Style::BorderTopWidth(l)
            | Style::BorderRightWidth(l)
            | Style::BorderBottomWidth(l)
            | Style::BorderLeftWidth(l)
            | Style::BorderTopLeftRadius(l)
            | Style::BorderTopRightRadius(l)
            | Style::BorderBottomRightRadius(l)
            | Style::BorderBottomLeftRadius(l)
            | Style::LogicalLength(_, l) => f(l),
            Style::FontSize(FontSize::Length(l)) | Style::LineHeight(LineHeight::Length(l)) => {
                f(l);
            }
            Style::LetterSpacing(Some(l)) => f(l),
            Style::Calc(_, c)
            | Style::TextIndentCalc(c, ..)
            | Style::FitContentCalc(_, c)
            | Style::CalcSize(_, _, _, c) => {
                calc(c, f)
            }
            Style::AnimationRangeStart(edges) | Style::AnimationRangeEnd(edges) => {
                for e in edges {
                    match e {
                        crate::RangeEdge::Offset(o) | crate::RangeEdge::Named(_, Some(o)) => {
                            lp(o, f)
                        }
                        _ => {}
                    }
                }
            }
            Style::ViewTimelineInset(insets) => {
                for (a, b) in insets {
                    for side in [a, b].into_iter().flatten() {
                        lp(side, f);
                    }
                }
            }
            Style::Transform(ops) => {
                for op in ops {
                    if let TransformOp::Translate(x, y) = op {
                        f(x);
                        f(y);
                    }
                }
            }
            Style::BoxShadow(list) => {
                for b in list {
                    f(& $($m)? b.x);
                    f(& $($m)? b.y);
                    f(& $($m)? b.blur);
                    f(& $($m)? b.spread);
                }
            }
            Style::BackgroundImage(layers) | Style::MaskImage(layers) => {
                use crate::background::{GradientKind, Image, RadialSize, StopItem, StopPos};
                for l in layers {
                    let Image::Gradient(g) = l else { continue };
                    match & $($m)? g.kind {
                        GradientKind::Radial { size, at, .. } => {
                            match size {
                                RadialSize::Circle(l) => f(l),
                                RadialSize::Ellipse(a, b) => {
                                    lp(a, f);
                                    lp(b, f);
                                }
                                _ => {}
                            }
                            lp(& $($m)? at.x.offset, f);
                            lp(& $($m)? at.y.offset, f);
                        }
                        GradientKind::Conic { at, .. } => {
                            lp(& $($m)? at.x.offset, f);
                            lp(& $($m)? at.y.offset, f);
                        }
                        GradientKind::Linear(_) => {}
                    }
                    for s in & $($m)? g.stops {
                        match s {
                            StopItem::Color { at: Some(StopPos::Length(l)), .. }
                            | StopItem::Hint(StopPos::Length(l)) => f(l),
                            _ => {}
                        }
                    }
                }
            }
            Style::BackgroundSize(v) | Style::MaskSize(v) => {
                for s in v {
                    if let crate::background::BgSize::Explicit(a, b) = s {
                        dim(a, f);
                        dim(b, f);
                    }
                }
            }
            Style::MaskPosition(v) => {
                for at in v {
                    lp(& $($m)? at.x.offset, f);
                    lp(& $($m)? at.y.offset, f);
                }
            }
            Style::Filters(_, fns) => {
                for x in fns {
                    match x {
                        crate::filter::FilterFn::Blur(l) => f(l),
                        crate::filter::FilterFn::DropShadow { x, y, blur, .. } => {
                            f(x);
                            f(y);
                            f(blur);
                        }
                        _ => {}
                    }
                }
            }
            Style::BackgroundPositionX(v) | Style::BackgroundPositionY(v) => {
                for a in v {
                    lp(& $($m)? a.offset, f);
                }
            }
            Style::RadiusCalc(_, h, v) => {
                calc(h, f);
                calc(v, f);
            }
            Style::Shadows(_, list) => {
                for s in list {
                    calc(& $($m)? s.x, f);
                    calc(& $($m)? s.y, f);
                    calc(& $($m)? s.blur, f);
                    calc(& $($m)? s.spread, f);
                }
            }
            Style::Transforms(_, fns) => {
                for t in fns {
                    match t {
                        TransformFn::Translate(x, y, z) => {
                            calc(x, f);
                            calc(y, f);
                            calc(z, f);
                        }
                        TransformFn::Perspective(Some(d)) => calc(d, f),
                        _ => {}
                    }
                }
            }
            Style::TransformOrigin(at, z) => {
                lp(& $($m)? at.x.offset, f);
                lp(& $($m)? at.y.offset, f);
                f(z);
            }
            Style::PerspectiveOrigin(at) => {
                lp(& $($m)? at.x.offset, f);
                lp(& $($m)? at.y.offset, f);
            }
            Style::Perspective(Some(l)) => f(l),
            Style::ScrollPadding(_, Some(v)) => lp(v, f),
            Style::ScrollMargin(_, l) => f(l),
            Style::ObjectPosition(at) => {
                lp(& $($m)? at.x.offset, f);
                lp(& $($m)? at.y.offset, f);
            }
            Style::TextIndent(v, ..)
            | Style::TextUnderlineOffset(Some(v))
            | Style::TextDecorationThickness(Thickness::Length(v)) => lp(v, f),
            Style::TabSize(TabSize::Length(l)) | Style::WordSpacing(Some(l)) => f(l),
            Style::VerticalAlign(VAlign::Shift(v)) => lp(v, f),
            Style::ClipPath(Some(c)) => {
                use crate::shape::{Shape, ShapeRadius};
                let radius = |r: & $($m)? ShapeRadius, f: &mut dyn FnMut(& $($m)? Length)| {
                    if let ShapeRadius::Length(v) = r {
                        lp(v, f);
                    }
                };
                match & $($m)? c.shape {
                    Some(Shape::Inset { edges, round }) => {
                        for e in edges {
                            calc(e, f);
                        }
                        for (h, v) in round {
                            lp(h, f);
                            lp(v, f);
                        }
                    }
                    Some(Shape::Circle { r, at }) => {
                        radius(r, f);
                        lp(& $($m)? at.x.offset, f);
                        lp(& $($m)? at.y.offset, f);
                    }
                    Some(Shape::Ellipse { rx, ry, at }) => {
                        radius(rx, f);
                        radius(ry, f);
                        lp(& $($m)? at.x.offset, f);
                        lp(& $($m)? at.y.offset, f);
                    }
                    Some(Shape::Polygon { points, .. }) => {
                        for (x, y) in points {
                            lp(x, f);
                            lp(y, f);
                        }
                    }
                    _ => {}
                }
            }
            Style::OutlineWidth(l) | Style::OutlineOffset(l) => f(l),
            _ => {}
        }
    }};
}

/// One layout declaration: a CSS longhand and its value.
///
/// Shorthands (`gap`, `padding`, `margin`, `inset`, `flex`) are expanded at build time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Style {
    Display(Display),
    Position(Position),
    FlexDirection(FlexDirection),
    FlexWrap(FlexWrap),
    JustifyContent(AlignContent),
    AlignItems(AlignItems),
    AlignSelf(AlignSelf),
    AlignContent(AlignContent),
    FlexGrow(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    FlexShrink(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    FlexBasis(Dimension),
    RowGap(LengthPercentage),
    ColumnGap(LengthPercentage),
    Width(Dimension),
    Height(Dimension),
    MinWidth(Dimension),
    MinHeight(Dimension),
    MaxWidth(Dimension),
    MaxHeight(Dimension),
    AspectRatio(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    PaddingTop(LengthPercentage),
    PaddingRight(LengthPercentage),
    PaddingBottom(LengthPercentage),
    PaddingLeft(LengthPercentage),
    MarginTop(Dimension),
    MarginRight(Dimension),
    MarginBottom(Dimension),
    MarginLeft(Dimension),
    Top(Dimension),
    Right(Dimension),
    Bottom(Dimension),
    Left(Dimension),
    Overflow(Overflow),
    GridTemplateColumns(GridTemplate),
    GridTemplateRows(GridTemplate),
    GridColumnStart(GridLine),
    GridRowStart(GridLine),
    GridAutoFlow(GridAutoFlow),
    Color(Color),
    BackgroundColor(Color),
    /// From 0 to 1.
    Opacity(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    BorderTopWidth(Length),
    BorderRightWidth(Length),
    BorderBottomWidth(Length),
    BorderLeftWidth(Length),
    BorderTopColor(Color),
    BorderRightColor(Color),
    BorderBottomColor(Color),
    BorderLeftColor(Color),
    BorderTopLeftRadius(Length),
    BorderTopRightRadius(Length),
    BorderBottomRightRadius(Length),
    BorderBottomLeftRadius(Length),
    FontSize(FontSize),
    FontWeight(FontWeight),
    TextAlign(TextAlign),
    /// The maximum number of lines; 0 is `none`.
    LineClamp(u32),
    /// A length property set by an expression: `env()`, `calc()`, `min()`, `max()`.
    /// `prop` MUST be one of [`Calc::PROPS`] or [`Calc::TEXT_PROPS`]; otherwise the declaration
    /// is unknown.
    Calc(StyleProp, Calc),
    /// `accent-color`; `auto` is no declaration.
    AccentColor(Color),
    Appearance(Appearance),
    /// `transform`: the functions in order; empty is `none`. At most
    /// [`Transform::MAX_OPS`] functions.
    Transform(Vec<TransformOp>),
    /// `transition-property`; empty is `none`.
    TransitionProperty(Vec<TransitionTarget>),
    /// `transition-duration`, in ms.
    TransitionDuration(Vec<f32>),
    TransitionTimingFunction(Vec<Easing>),
    /// `transition-delay`, in ms; may be negative.
    TransitionDelay(Vec<f32>),
    /// `z-index`: an integer, or `None` for `auto`.
    ZIndex(Option<i32>),
    /// A corner's radius with a percentage or two radii: the horizontal one — a
    /// percentage of the box's width — and the vertical one, of its height. `prop` MUST be one
    /// of the four `border-*-radius` longhands; otherwise the declaration is unknown. A radius
    /// that is one length stays a `Border*Radius` declaration.
    Radius(StyleProp, LengthPercentage, LengthPercentage),
    /// `corner-shape`: the curve of every rounded corner.
    CornerShape(CornerShape),
    LineHeight(LineHeight),
    /// `letter-spacing`: a length added after each character; `None` is `normal`.
    LetterSpacing(Option<Length>),
    FontStyle(FontStyle),
    /// `text-decoration-line`: a set of [`TextDecorationLine`] bits; 0 is `none`.
    TextDecorationLine(u16),
    TextDecorationColor(Color),
    TextDecorationStyle(TextDecorationStyle),
    OverflowWrap(OverflowWrap),
    WordBreak(WordBreak),
    Hyphens(Hyphens),
    TextTransform(TextTransform),
    /// `font-family`: one to [`Limits::MAX_FAMILIES`] families; the first the platform has
    /// is used.
    FontFamily(Vec<FontFamilyName>),
    /// `box-shadow`: at most [`Limits::MAX_SHADOWS`] shadows, the first on top; empty is
    /// `none`.
    BoxShadow(Vec<BoxShadow>),
    /// `box-sizing`: whether `width` and `height` size the border box (the platform
    /// stylesheet's value) or the content box.
    BoxSizing(BoxSizing),
    /// A CSS-wide keyword for a longhand: `inherit`, `initial`, `unset`,
    /// `revert`, `revert-layer`.
    Wide(StyleProp, CssWide),
    /// A longhand whose value reads a custom property: `from` is the
    /// property the author wrote — the longhand itself, or the shorthand it is part of — and
    /// `value` its components. The core substitutes the `var()`s and builds `from` with the value
    /// grammar, then takes `prop`'s longhand; a value that doesn't fit is invalid at
    /// computed-value time: `prop` is `unset`.
    Pending {
        prop: StyleProp,
        from: String,
        value: Vec<crate::Component>,
    },
    /// `color-scheme` (CSS Color Adjust): the schemes a subtree allows. The core gives
    /// the host the used scheme where it differs from the parent view's.
    ColorScheme(SchemeAllow),
    /// `container-type`.
    ContainerType(ContainerType),
    /// `container-name`: the names, none for `none`.
    ContainerName(Vec<String>),
    GridColumnEnd(GridLine),
    GridRowEnd(GridLine),
    /// `grid-template-areas`; `None` is `none`.
    GridTemplateAreas(Option<GridAreas>),
    GridAutoRows(Vec<Track>),
    GridAutoColumns(Vec<Track>),
    /// `justify-items`; `None` is `normal` (`legacy` is `normal`).
    JustifyItems(Option<AlignItems>),
    /// `justify-self`; `None` is `auto`.
    JustifySelf(Option<AlignItems>),
    Order(i32),
    /// `background-image`: the layers, the first on top; `none` is one `Image::None`.
    BackgroundImage(Vec<crate::background::Image>),
    BackgroundSize(Vec<crate::background::BgSize>),
    BackgroundPositionX(Vec<crate::background::PositionAxis>),
    BackgroundPositionY(Vec<crate::background::PositionAxis>),
    /// Each layer's `x` and `y` repetition.
    BackgroundRepeat(Vec<(crate::background::BgRepeat, crate::background::BgRepeat)>),
    BackgroundOrigin(Vec<crate::background::BgBox>),
    BackgroundClip(Vec<crate::background::BgBox>),
    BackgroundBlendMode(Vec<crate::BlendMode>),
    BackgroundAttachment(Vec<crate::background::BgAttachment>),
    /// `border-*-style`: a side whose style is `none` or `hidden` — `none` is the
    /// initial value — has a computed width of 0.
    BorderTopStyle(crate::LineStyle),
    BorderRightStyle(crate::LineStyle),
    BorderBottomStyle(crate::LineStyle),
    BorderLeftStyle(crate::LineStyle),
    /// `outline-*`: drawn outside the border edge, taking no space. A color of `None`
    /// is `auto`.
    OutlineWidth(Length),
    OutlineStyle(crate::LineStyle),
    OutlineColor(Option<Color>),
    OutlineOffset(Length),
    /// A corner's radii where one is a `calc()`, `min()`, `max()` or `clamp()`: the
    /// horizontal one of the box's width, the vertical one of its height; the core resolves them
    /// with the frame. `prop` as for [`Style::Radius`].
    RadiusCalc(StyleProp, Calc, Calc),
    /// `box-shadow` with an expression among its lengths, and every `text-shadow`:
    /// `prop` is one of the two.
    Shadows(StyleProp, Vec<crate::shape::ShadowDecl>),
    /// `clip-path`; `None` is `none`.
    ClipPath(Option<crate::shape::ClipPath>),
    /// `transform` of any function of CSS Transforms 1 and 2, and the individual `translate`,
    /// `rotate`, `scale`: `prop` is one of the four; empty is `none`.
    Transforms(StyleProp, Vec<TransformFn>),
    /// `transform-origin`: a point of the reference box and a depth.
    TransformOrigin(crate::background::Position, Length),
    TransformBox(TransformBox),
    /// `perspective`; `None` is `none`.
    Perspective(Option<Length>),
    PerspectiveOrigin(crate::background::Position),
    BackfaceVisibility(crate::BackfaceVisibility),
    TransformStyle(crate::TransformStyle),
    /// `overflow-y`; [`Style::Overflow`] is `overflow-x`.
    OverflowY(Overflow),
    /// `visibility`, `pointer-events`, `cursor` (inherited), `overscroll-behavior-x/-y`.
    Visibility(crate::Visibility),
    PointerEvents(crate::PointerEvents),
    Cursor(crate::Cursor),
    OverscrollBehaviorX(crate::OverscrollBehavior),
    OverscrollBehaviorY(crate::OverscrollBehavior),
    /// `scroll-snap-type`: `None` is `none`.
    ScrollSnapType(Option<SnapType>),
    /// `scroll-snap-align`: the block axis (y), then the inline one (x).
    ScrollSnapAlign(SnapAlign, SnapAlign),
    /// `scroll-snap-stop: always`.
    ScrollSnapStop(bool),
    /// A `scroll-padding-*` longhand (`prop`); `None` is `auto`.
    ScrollPadding(StyleProp, Option<LengthPercentage>),
    /// A `scroll-margin-*` longhand (`prop`).
    ScrollMargin(StyleProp, Length),
    /// `object-fit` and `object-position` of an image or an icon.
    ObjectFit(crate::ObjectFit),
    ObjectPosition(crate::background::Position),
    /// `white-space-collapse` and `text-wrap-mode`, the longhands of `white-space`.
    WhiteSpaceCollapse(crate::WhiteSpaceCollapse),
    TextWrapMode(crate::TextWrapMode),
    /// `text-wrap-style`, `text-overflow`.
    TextWrapStyle(crate::TextWrapStyle),
    TextOverflow(crate::TextOverflow),
    /// `text-indent`: the indent, `hanging`, `each-line`.
    TextIndent(LengthPercentage, bool, bool),
    /// `text-underline-offset`; `None` is `auto`, a percentage is of `1em`.
    TextUnderlineOffset(Option<LengthPercentage>),
    TextDecorationThickness(Thickness),
    TextUnderlinePosition(crate::TextUnderlinePosition),
    /// `tab-size`: a number of spaces or a length.
    TabSize(TabSize),
    /// `word-spacing`; `None` is `normal`.
    WordSpacing(Option<Length>),
    /// `user-select`.
    UserSelect(crate::UserSelect),
    /// The font properties of CSS Fonts 4: `font-variant-numeric` and
    /// `-ligatures` as sets of bits (0 is `normal`), the settings as tags and values.
    FontVariantNumeric(u16),
    FontVariantCaps(crate::FontVariantCaps),
    FontVariantLigatures(u16),
    FontVariantPosition(crate::FontVariantPosition),
    FontFeatureSettings(Vec<([u8; 4], f32)>),
    FontVariationSettings(Vec<([u8; 4], f32)>),
    /// `font-width` (`font-stretch`): a percentage, 100 `normal`.
    FontWidth(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    FontOpticalSizing(crate::FontOpticalSizing),
    FontKerning(crate::FontKerning),
    /// `vertical-align` of a span: a keyword, or a length or a percentage of the
    /// span's `line-height` up from the baseline.
    VerticalAlign(VAlign),
    /// `filter` and `backdrop-filter`: `prop` is one of the two; empty is `none`.
    Filters(StyleProp, Vec<crate::filter::FilterFn>),
    MixBlendMode(crate::BlendMode),
    /// `isolation: isolate`; `false` is `auto`.
    Isolation(bool),
    /// The mask's layers and their longhands, as the background's.
    MaskImage(Vec<crate::background::Image>),
    MaskMode(Vec<crate::background::MaskMode>),
    MaskRepeat(Vec<(crate::background::BgRepeat, crate::background::BgRepeat)>),
    MaskPosition(Vec<crate::background::Position>),
    /// `no-clip` is [`crate::background::BgBox::NoClip`].
    MaskClip(Vec<crate::background::BgBox>),
    MaskOrigin(Vec<crate::background::BgBox>),
    MaskSize(Vec<crate::background::BgSize>),
    MaskComposite(Vec<crate::background::MaskComposite>),
    /// `text-indent` by an expression: the indent, `hanging`, `each-line`. An
    /// indent that is one length or percentage stays a [`Style::TextIndent`].
    TextIndentCalc(Calc, bool, bool),
    // Appended, so a compiled stylesheet's earlier variants keep their indices.
    /// `animation-name`: `None` is `none`.
    AnimationName(Vec<Option<String>>),
    /// `animation-duration`, in ms (`auto` is 0).
    AnimationDuration(Vec<f32>),
    /// `animation-delay`, in ms; may be negative.
    AnimationDelay(Vec<f32>),
    /// `animation-iteration-count`: a number ≥ 0, or −1 for `infinite`.
    AnimationIterationCount(Vec<f32>),
    AnimationDirection(Vec<crate::motion::AnimationDirection>),
    AnimationFillMode(Vec<crate::motion::FillMode>),
    AnimationPlayState(Vec<crate::motion::PlayState>),
    AnimationTimingFunction(Vec<Easing>),
    AnimationTimeline(Vec<crate::motion::AnimationTimeline>),
    AnimationRangeStart(Vec<crate::motion::RangeEdge>),
    AnimationRangeEnd(Vec<crate::motion::RangeEdge>),
    /// `scroll-timeline-name`: `None` is `none`.
    ScrollTimelineName(Vec<Option<String>>),
    ScrollTimelineAxis(Vec<crate::motion::TimelineAxis>),
    /// `view-timeline-name`: `None` is `none`.
    ViewTimelineName(Vec<Option<String>>),
    ViewTimelineAxis(Vec<crate::motion::TimelineAxis>),
    /// `view-timeline-inset`: the start and end insets of each timeline.
    ViewTimelineInset(Vec<(crate::motion::Inset, crate::motion::Inset)>),
    TimelineScope(crate::motion::TimelineScope),
    /// `view-transition-name`: `None` is `none`.
    ViewTransitionName(Option<String>),
    /// `transition-behavior` (CSS Transitions 2 §2.2): `true` is `allow-discrete`. Appended
    /// last with `AnimationComposition`: the variant order is the compiled stylesheet's.
    TransitionBehavior(Vec<bool>),
    /// `animation-composition` (CSS Animations 2 §4.9).
    AnimationComposition(Vec<crate::motion::Composition>),
    /// `fit-content(<calc-sum>)` of a size, a smallest or largest size, or a flex basis (CSS
    /// Sizing 3 §3.2): [`Dimension::FitContentOf`] of an expression, whose percentages are of
    /// the containing block in the property's axis. Appended: the variant order is the compiled
    /// stylesheet's.
    FitContentCalc(StyleProp, Calc),
    /// `interpolate-size` (CSS Values 5): `true` is `allow-keywords`. Appended: the variant
    /// order is the compiled stylesheet's.
    InterpolateSize(bool),
    /// `calc-size(<basis>, <expression>)` of a size (CSS Values 5) in the linear form the
    /// expression takes here: the basis's size × `scale` + `plus` (whose percentages are of the
    /// containing block in the property's axis). `calc-size(auto, size + 10px)` is
    /// `(Auto, 1, 10px)`. Appended.
    CalcSize(
        StyleProp,
        SizeBasis,
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
        Calc,
    ),
    /// `direction` (CSS Writing Modes 3): `ltr` or `rtl`. Appended.
    Direction(crate::Direction),
    /// Flow-relative `<length-percentage>` (`padding-inline-start/end`). Appended.
    LogicalLengthPercentage(StyleProp, LengthPercentage),
    /// Flow-relative `<dimension>` (`margin-inline-start/end`, `inset-inline-start/end`). Appended.
    LogicalDimension(StyleProp, Dimension),
    /// Flow-relative `<length>` (`border-inline-*-width`, `border-*-*-radius` single length). Appended.
    LogicalLength(StyleProp, Length),
    /// Flow-relative `<line-style>` (`border-inline-*-style`). Appended.
    LogicalLineStyle(StyleProp, crate::LineStyle),
    /// Flow-relative `<color>` (`border-inline-*-color`). Appended.
    LogicalColor(StyleProp, Color),
}

code_enum! {
    /// The basis of a `calc-size()`: a size keyword whose size `size` stands for.
    pub enum SizeBasis: u8 {
        Auto = 0 => "auto",
        MinContent = 1 => "min-content",
        MaxContent = 2 => "max-content",
        FitContent = 3 => "fit-content",
        Stretch = 4 => "stretch",
    }
}

/// A value of `vertical-align` (CSS Inline 3's shorthand as CSS 2 has it).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum VAlign {
    Keyword(crate::VerticalAlign),
    Shift(LengthPercentage),
}

/// `text-decoration-thickness`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Thickness {
    Auto,
    FromFont,
    /// A percentage is of `1em`.
    Length(LengthPercentage),
}

/// `tab-size`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum TabSize {
    Spaces(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Length(Length),
}

/// `scroll-snap-type` other than `none`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SnapType {
    pub x: bool,
    pub y: bool,
    pub mandatory: bool,
}

code_enum! {
    /// One axis of `scroll-snap-align`.
    pub enum SnapAlign: u8 {
        None = 0 => "none",
        Start = 1 => "start",
        End = 2 => "end",
        Center = 3 => "center",
    }
}

/// One function of `transform` (CSS Transforms 1 and 2); lengths may be percentages of
/// the reference box (`translate`'s x and y) and expressions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TransformFn {
    Translate(Calc, Calc, Calc),
    Scale(
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
    ),
    /// The axis and the angle in degrees.
    Rotate(f32, f32, f32, f32),
    /// Degrees.
    Skew(f32, f32),
    /// `perspective()`; `None` is `none`.
    Perspective(Option<Calc>),
    Matrix([f32; 6]),
    Matrix3d([f32; 16]),
}

impl TransformFn {
    pub fn is_known(&self) -> bool {
        let fin = |v: &[f32]| v.iter().all(|x| x.is_finite());
        match self {
            TransformFn::Translate(x, y, z) => x.is_known() && y.is_known() && z.is_known(),
            TransformFn::Scale(x, y, z) => fin(&[*x, *y, *z]),
            TransformFn::Rotate(x, y, z, a) => fin(&[*x, *y, *z, *a]),
            TransformFn::Skew(x, y) => fin(&[*x, *y]),
            TransformFn::Perspective(d) => d.as_ref().is_none_or(Calc::is_known),
            TransformFn::Matrix(m) => fin(m),
            TransformFn::Matrix3d(m) => fin(m),
        }
    }
}

code_enum! {
    /// `transform-box`: the SVG boxes are the border box.
    pub enum TransformBox: u8 {
        BorderBox = 0 => "border-box",
        ContentBox = 1 => "content-box",
    }
}

code_enum! {
    /// `container-type` (CSS Containment 3): what a container's queries may read of it, and
    /// which of its sizes don't depend on its children.
    pub enum ContainerType: u8 {
        /// A style container only.
        Normal = 0 => "normal",
        /// Both sizes: its width and height ignore its children.
        Size = 1 => "size",
        /// Its width: its width ignores its children.
        InlineSize = 2 => "inline-size",
    }
}

code_enum! {
    /// The computed value of `color-scheme`: the schemes an element allows. `only` is dropped
    /// (a native app has no forced colors), `dark light` is `light dark`.
    pub enum SchemeAllow: u8 {
        /// `normal`: the element doesn't opt in to dark — light.
        Normal = 0 => "normal",
        Light = 1 => "light",
        Dark = 2 => "dark",
        /// Both: the used scheme is the preference.
        LightDark = 3 => "light dark",
    }
}

impl SchemeAllow {
    /// The scheme it forces, or `None` when it follows the preference.
    pub fn forced(self) -> Option<crate::ColorScheme> {
        match self {
            SchemeAllow::Dark => Some(crate::ColorScheme::Dark),
            SchemeAllow::LightDark => None,
            _ => Some(crate::ColorScheme::Light),
        }
    }

    /// The used scheme under the preference `pref`.
    pub fn used(self, pref: crate::ColorScheme) -> crate::ColorScheme {
        self.forced().unwrap_or(pref)
    }

    /// What a view is told (style 79): the scheme it forces, or `follow`, whatever the
    /// preference is now.
    pub fn view(self) -> crate::ViewScheme {
        match self.forced() {
            Some(crate::ColorScheme::Dark) => crate::ViewScheme::Dark,
            Some(_) => crate::ViewScheme::Light,
            None => crate::ViewScheme::Follow,
        }
    }
}

code_enum! {
    /// The CSS-wide keywords (CSS Cascade 5 §7.3).
    pub enum CssWide: u8 {
        Initial = 0 => "initial",
        Inherit = 1 => "inherit",
        Unset = 2 => "unset",
        Revert = 3 => "revert",
        RevertLayer = 4 => "revert-layer",
    }
}

code_enum! {
    /// `appearance`: who draws a native control.
    pub enum Appearance: u16 {
        /// The platform draws it; the component takes only the styles it can honor.
        Auto = 0 => "auto",
        /// The author draws it from styles (only `core.button` so far).
        None = 1 => "none",
    }
}

/// One function of `transform`, applied around the view's center.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum TransformOp {
    /// `translate(x, y)`, `translateX()`, `translateY()`.
    Translate(Length, Length),
    /// `scale(x, y)`, `scaleX()`, `scaleY()`.
    Scale(
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
    ),
    /// `rotate()`, in degrees.
    Rotate(#[serde(serialize_with = "crate::value::finite_f32")] f32),
}

/// Limits of `transform`.
pub struct Transform;

impl Transform {
    /// The most functions one `transform` may have.
    pub const MAX_OPS: usize = 4;
}

/// An item of `transition-property`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TransitionTarget {
    /// `all`: every animatable style the component receives.
    All,
    /// A longhand; `display` is showing and hiding (`allow-discrete`).
    Prop(StyleProp),
}

/// An easing function: of `transition-timing-function`,
/// `animation-timing-function` and a keyframe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Easing {
    Ease,
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    CubicBezier(
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
    ),
    /// `steps(<count>, <position>)`; `step-start` is `Steps(1, JumpStart)`, `step-end`
    /// `Steps(1, JumpEnd)`.
    Steps(u16, StepPosition),
    /// `-nuc-spring(<bounce>)`: a spring whose perceptual duration is the animation's,
    /// the bounce from −1 to 1.
    Spring(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    /// `linear(…)` with its points (CSS Easing 2): inputs non-decreasing from 0 to 1,
    /// at most [`Easing::MAX_POINTS`].
    Points(Arc<[LinearPoint]>),
}

/// The position of `steps()` (CSS Easing 1), with stable codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StepPosition {
    JumpStart,
    JumpEnd,
    JumpNone,
    JumpBoth,
    /// A code this version doesn't know: read as `jump-end`.
    Unknown(u8),
}

impl StepPosition {
    pub const fn code(self) -> u8 {
        match self {
            StepPosition::JumpStart => 0,
            StepPosition::JumpEnd => 1,
            StepPosition::JumpNone => 2,
            StepPosition::JumpBoth => 3,
            StepPosition::Unknown(c) => c,
        }
    }

    pub const fn from_code(c: u8) -> Self {
        match c {
            0 => StepPosition::JumpStart,
            1 => StepPosition::JumpEnd,
            2 => StepPosition::JumpNone,
            3 => StepPosition::JumpBoth,
            c => StepPosition::Unknown(c),
        }
    }

    /// The CSS keyword; `None` for an unknown code.
    pub const fn name(self) -> Option<&'static str> {
        match self {
            StepPosition::JumpStart => Some("jump-start"),
            StepPosition::JumpEnd => Some("jump-end"),
            StepPosition::JumpNone => Some("jump-none"),
            StepPosition::JumpBoth => Some("jump-both"),
            StepPosition::Unknown(_) => None,
        }
    }
}

/// A point of `linear()`: the output at an input, both as fractions (`linear(0, 0.25 75%, 1)`
/// has the point `0.25` at `0.75`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinearPoint {
    #[serde(serialize_with = "crate::value::finite_f32")]
    pub input: f32,
    #[serde(serialize_with = "crate::value::finite_f32")]
    pub output: f32,
}

impl Easing {
    /// The most points of one `linear()`.
    pub const MAX_POINTS: usize = 64;

    /// The code of `SetTransition` and of an `Easing` value.
    pub const fn code(&self) -> u8 {
        match self {
            Easing::Ease => 0,
            Easing::Linear => 1,
            Easing::EaseIn => 2,
            Easing::EaseOut => 3,
            Easing::EaseInOut => 4,
            Easing::CubicBezier(..) => 5,
            Easing::Steps(..) => 6,
            Easing::Spring(_) => 7,
            Easing::Points(_) => 8,
        }
    }

    /// The CSS keyword; `None` for a function.
    pub const fn name(&self) -> Option<&'static str> {
        match self {
            Easing::Ease => Some("ease"),
            Easing::Linear => Some("linear"),
            Easing::EaseIn => Some("ease-in"),
            Easing::EaseOut => Some("ease-out"),
            Easing::EaseInOut => Some("ease-in-out"),
            Easing::CubicBezier(..) | Easing::Steps(..) | Easing::Spring(_) | Easing::Points(_) => {
                None
            }
        }
    }

    /// Whether the easing is well-formed: finite numbers, at least one step (two with
    /// `jump-none`), a bounce from −1 to 1, 2 to [`Self::MAX_POINTS`] points whose inputs don't
    /// decrease within 0 … 1.
    pub fn is_valid(&self) -> bool {
        let fin = |x: f32| x.is_finite();
        match self {
            Easing::CubicBezier(a, b, c, d) => [a, b, c, d].iter().all(|x| fin(**x)),
            Easing::Steps(n, p) => match p {
                StepPosition::JumpNone => *n >= 2,
                StepPosition::Unknown(_) => false,
                _ => *n >= 1,
            },
            Easing::Spring(b) => fin(*b) && (-1.0..=1.0).contains(b),
            Easing::Points(ps) => {
                (2..=Self::MAX_POINTS).contains(&ps.len())
                    && ps
                        .iter()
                        .all(|p| fin(p.input) && fin(p.output) && (0.0..=1.0).contains(&p.input))
                    && ps.windows(2).all(|w| w[0].input <= w[1].input)
            }
            _ => true,
        }
    }
}

impl Style {
    /// `font: var(--font-<style>)`: the text style's size and weight.
    pub const fn font(style: TextStyle) -> [Style; 2] {
        [
            Style::FontSize(FontSize::Role(style)),
            Style::FontWeight(FontWeight::Role(style)),
        ]
    }

    /// `border-radius` with one value: all four corners.
    pub const fn border_radius(radius: Length) -> [Style; 4] {
        [
            Style::BorderTopLeftRadius(radius),
            Style::BorderTopRightRadius(radius),
            Style::BorderBottomRightRadius(radius),
            Style::BorderBottomLeftRadius(radius),
        ]
    }

    /// `border-style` with one value: all four sides.
    pub const fn border_style(style: crate::LineStyle) -> [Style; 4] {
        [
            Style::BorderTopStyle(style),
            Style::BorderRightStyle(style),
            Style::BorderBottomStyle(style),
            Style::BorderLeftStyle(style),
        ]
    }

    /// `border-width` with one value: all four sides.
    pub const fn border_width(width: Length) -> [Style; 4] {
        [
            Style::BorderTopWidth(width),
            Style::BorderRightWidth(width),
            Style::BorderBottomWidth(width),
            Style::BorderLeftWidth(width),
        ]
    }

    /// The property this declaration sets.
    pub fn prop(&self) -> StyleProp {
        match self {
            Style::Display(_) => StyleProp::Display,
            Style::Position(_) => StyleProp::Position,
            Style::FlexDirection(_) => StyleProp::FlexDirection,
            Style::FlexWrap(_) => StyleProp::FlexWrap,
            Style::JustifyContent(_) => StyleProp::JustifyContent,
            Style::AlignItems(_) => StyleProp::AlignItems,
            Style::AlignSelf(_) => StyleProp::AlignSelf,
            Style::AlignContent(_) => StyleProp::AlignContent,
            Style::FlexGrow(_) => StyleProp::FlexGrow,
            Style::FlexShrink(_) => StyleProp::FlexShrink,
            Style::FlexBasis(_) => StyleProp::FlexBasis,
            Style::RowGap(_) => StyleProp::RowGap,
            Style::ColumnGap(_) => StyleProp::ColumnGap,
            Style::Width(_) => StyleProp::Width,
            Style::Height(_) => StyleProp::Height,
            Style::MinWidth(_) => StyleProp::MinWidth,
            Style::MinHeight(_) => StyleProp::MinHeight,
            Style::MaxWidth(_) => StyleProp::MaxWidth,
            Style::MaxHeight(_) => StyleProp::MaxHeight,
            Style::AspectRatio(_) => StyleProp::AspectRatio,
            Style::PaddingTop(_) => StyleProp::PaddingTop,
            Style::PaddingRight(_) => StyleProp::PaddingRight,
            Style::PaddingBottom(_) => StyleProp::PaddingBottom,
            Style::PaddingLeft(_) => StyleProp::PaddingLeft,
            Style::MarginTop(_) => StyleProp::MarginTop,
            Style::MarginRight(_) => StyleProp::MarginRight,
            Style::MarginBottom(_) => StyleProp::MarginBottom,
            Style::MarginLeft(_) => StyleProp::MarginLeft,
            Style::Top(_) => StyleProp::Top,
            Style::Right(_) => StyleProp::Right,
            Style::Bottom(_) => StyleProp::Bottom,
            Style::Left(_) => StyleProp::Left,
            Style::Overflow(_) => StyleProp::OverflowX,
            Style::GridTemplateColumns(_) => StyleProp::GridTemplateColumns,
            Style::GridTemplateRows(_) => StyleProp::GridTemplateRows,
            Style::GridColumnStart(_) => StyleProp::GridColumnStart,
            Style::GridRowStart(_) => StyleProp::GridRowStart,
            Style::GridColumnEnd(_) => StyleProp::GridColumnEnd,
            Style::GridRowEnd(_) => StyleProp::GridRowEnd,
            Style::GridTemplateAreas(_) => StyleProp::GridTemplateAreas,
            Style::GridAutoRows(_) => StyleProp::GridAutoRows,
            Style::GridAutoColumns(_) => StyleProp::GridAutoColumns,
            Style::JustifyItems(_) => StyleProp::JustifyItems,
            Style::JustifySelf(_) => StyleProp::JustifySelf,
            Style::Order(_) => StyleProp::Order,
            Style::BackgroundImage(_) => StyleProp::BackgroundImage,
            Style::BackgroundSize(_) => StyleProp::BackgroundSize,
            Style::BackgroundPositionX(_) => StyleProp::BackgroundPositionX,
            Style::BackgroundPositionY(_) => StyleProp::BackgroundPositionY,
            Style::BackgroundRepeat(_) => StyleProp::BackgroundRepeat,
            Style::BackgroundOrigin(_) => StyleProp::BackgroundOrigin,
            Style::BackgroundClip(_) => StyleProp::BackgroundClip,
            Style::BackgroundBlendMode(_) => StyleProp::BackgroundBlendMode,
            Style::BackgroundAttachment(_) => StyleProp::BackgroundAttachment,
            Style::RadiusCalc(p, ..) => *p,
            Style::Shadows(p, _) => *p,
            Style::ClipPath(_) => StyleProp::ClipPath,
            Style::Transforms(p, _) => *p,
            Style::TransformOrigin(..) => StyleProp::TransformOrigin,
            Style::TransformBox(_) => StyleProp::TransformBox,
            Style::Perspective(_) => StyleProp::Perspective,
            Style::PerspectiveOrigin(_) => StyleProp::PerspectiveOrigin,
            Style::BackfaceVisibility(_) => StyleProp::BackfaceVisibility,
            Style::TransformStyle(_) => StyleProp::TransformStyle,
            Style::OverflowY(_) => StyleProp::OverflowY,
            Style::Visibility(_) => StyleProp::Visibility,
            Style::PointerEvents(_) => StyleProp::PointerEvents,
            Style::Cursor(_) => StyleProp::Cursor,
            Style::OverscrollBehaviorX(_) => StyleProp::OverscrollBehaviorX,
            Style::OverscrollBehaviorY(_) => StyleProp::OverscrollBehaviorY,
            Style::ScrollSnapType(_) => StyleProp::ScrollSnapType,
            Style::ScrollSnapAlign(..) => StyleProp::ScrollSnapAlign,
            Style::ScrollSnapStop(_) => StyleProp::ScrollSnapStop,
            Style::ScrollPadding(p, _) | Style::ScrollMargin(p, _) => *p,
            Style::ObjectFit(_) => StyleProp::ObjectFit,
            Style::ObjectPosition(_) => StyleProp::ObjectPosition,
            Style::WhiteSpaceCollapse(_) => StyleProp::WhiteSpaceCollapse,
            Style::TextWrapMode(_) => StyleProp::TextWrapMode,
            Style::TextWrapStyle(_) => StyleProp::TextWrapStyle,
            Style::TextOverflow(_) => StyleProp::TextOverflow,
            Style::TextIndent(..) | Style::TextIndentCalc(..) => StyleProp::TextIndent,
            Style::TextUnderlineOffset(_) => StyleProp::TextUnderlineOffset,
            Style::TextDecorationThickness(_) => StyleProp::TextDecorationThickness,
            Style::TextUnderlinePosition(_) => StyleProp::TextUnderlinePosition,
            Style::TabSize(_) => StyleProp::TabSize,
            Style::WordSpacing(_) => StyleProp::WordSpacing,
            Style::UserSelect(_) => StyleProp::UserSelect,
            Style::FontVariantNumeric(_) => StyleProp::FontVariantNumeric,
            Style::FontVariantCaps(_) => StyleProp::FontVariantCaps,
            Style::FontVariantLigatures(_) => StyleProp::FontVariantLigatures,
            Style::FontVariantPosition(_) => StyleProp::FontVariantPosition,
            Style::FontFeatureSettings(_) => StyleProp::FontFeatureSettings,
            Style::FontVariationSettings(_) => StyleProp::FontVariationSettings,
            Style::FontWidth(_) => StyleProp::FontWidth,
            Style::FontOpticalSizing(_) => StyleProp::FontOpticalSizing,
            Style::FontKerning(_) => StyleProp::FontKerning,
            Style::VerticalAlign(_) => StyleProp::VerticalAlign,
            Style::Filters(p, _) => *p,
            Style::MixBlendMode(_) => StyleProp::MixBlendMode,
            Style::Isolation(_) => StyleProp::Isolation,
            Style::MaskImage(_) => StyleProp::MaskImage,
            Style::MaskMode(_) => StyleProp::MaskMode,
            Style::MaskRepeat(_) => StyleProp::MaskRepeat,
            Style::MaskPosition(_) => StyleProp::MaskPosition,
            Style::MaskClip(_) => StyleProp::MaskClip,
            Style::MaskOrigin(_) => StyleProp::MaskOrigin,
            Style::MaskSize(_) => StyleProp::MaskSize,
            Style::MaskComposite(_) => StyleProp::MaskComposite,
            Style::BorderTopStyle(_) => StyleProp::BorderTopStyle,
            Style::BorderRightStyle(_) => StyleProp::BorderRightStyle,
            Style::BorderBottomStyle(_) => StyleProp::BorderBottomStyle,
            Style::BorderLeftStyle(_) => StyleProp::BorderLeftStyle,
            Style::OutlineWidth(_) => StyleProp::OutlineWidth,
            Style::OutlineStyle(_) => StyleProp::OutlineStyle,
            Style::OutlineColor(_) => StyleProp::OutlineColor,
            Style::OutlineOffset(_) => StyleProp::OutlineOffset,
            Style::GridAutoFlow(_) => StyleProp::GridAutoFlow,
            Style::Color(_) => StyleProp::Color,
            Style::BackgroundColor(_) => StyleProp::BackgroundColor,
            Style::Opacity(_) => StyleProp::Opacity,
            Style::BorderTopWidth(_) => StyleProp::BorderTopWidth,
            Style::BorderRightWidth(_) => StyleProp::BorderRightWidth,
            Style::BorderBottomWidth(_) => StyleProp::BorderBottomWidth,
            Style::BorderLeftWidth(_) => StyleProp::BorderLeftWidth,
            Style::BorderTopColor(_) => StyleProp::BorderTopColor,
            Style::BorderRightColor(_) => StyleProp::BorderRightColor,
            Style::BorderBottomColor(_) => StyleProp::BorderBottomColor,
            Style::BorderLeftColor(_) => StyleProp::BorderLeftColor,
            Style::BorderTopLeftRadius(_) => StyleProp::BorderTopLeftRadius,
            Style::BorderTopRightRadius(_) => StyleProp::BorderTopRightRadius,
            Style::BorderBottomRightRadius(_) => StyleProp::BorderBottomRightRadius,
            Style::BorderBottomLeftRadius(_) => StyleProp::BorderBottomLeftRadius,
            Style::FontSize(_) => StyleProp::FontSize,
            Style::FontWeight(_) => StyleProp::FontWeight,
            Style::TextAlign(_) => StyleProp::TextAlign,
            Style::LineClamp(_) => StyleProp::LineClamp,
            Style::Calc(p, _) | Style::FitContentCalc(p, _) | Style::CalcSize(p, ..) => *p,
            Style::InterpolateSize(_) => StyleProp::InterpolateSize,
            Style::AccentColor(_) => StyleProp::AccentColor,
            Style::Appearance(_) => StyleProp::Appearance,
            Style::Transform(_) => StyleProp::Transform,
            Style::TransitionProperty(_) => StyleProp::TransitionProperty,
            Style::TransitionDuration(_) => StyleProp::TransitionDuration,
            Style::TransitionTimingFunction(_) => StyleProp::TransitionTimingFunction,
            Style::TransitionDelay(_) => StyleProp::TransitionDelay,
            Style::ZIndex(_) => StyleProp::ZIndex,
            Style::Radius(p, ..) => *p,
            Style::CornerShape(_) => StyleProp::CornerShape,
            Style::LineHeight(_) => StyleProp::LineHeight,
            Style::LetterSpacing(_) => StyleProp::LetterSpacing,
            Style::FontStyle(_) => StyleProp::FontStyle,
            Style::TextDecorationLine(_) => StyleProp::TextDecorationLine,
            Style::TextDecorationColor(_) => StyleProp::TextDecorationColor,
            Style::TextDecorationStyle(_) => StyleProp::TextDecorationStyle,
            Style::OverflowWrap(_) => StyleProp::OverflowWrap,
            Style::WordBreak(_) => StyleProp::WordBreak,
            Style::Hyphens(_) => StyleProp::Hyphens,
            Style::TextTransform(_) => StyleProp::TextTransform,
            Style::FontFamily(_) => StyleProp::FontFamily,
            Style::BoxShadow(_) => StyleProp::BoxShadow,
            Style::BoxSizing(_) => StyleProp::BoxSizing,
            Style::Wide(p, _) | Style::Pending { prop: p, .. } => *p,
            Style::ColorScheme(_) => StyleProp::ColorScheme,
            Style::ContainerType(_) => StyleProp::ContainerType,
            Style::ContainerName(_) => StyleProp::ContainerName,
            Style::AnimationName(_) => StyleProp::AnimationName,
            Style::AnimationDuration(_) => StyleProp::AnimationDuration,
            Style::AnimationDelay(_) => StyleProp::AnimationDelay,
            Style::AnimationIterationCount(_) => StyleProp::AnimationIterationCount,
            Style::AnimationDirection(_) => StyleProp::AnimationDirection,
            Style::AnimationFillMode(_) => StyleProp::AnimationFillMode,
            Style::AnimationPlayState(_) => StyleProp::AnimationPlayState,
            Style::AnimationTimingFunction(_) => StyleProp::AnimationTimingFunction,
            Style::AnimationTimeline(_) => StyleProp::AnimationTimeline,
            Style::AnimationRangeStart(_) => StyleProp::AnimationRangeStart,
            Style::AnimationRangeEnd(_) => StyleProp::AnimationRangeEnd,
            Style::ScrollTimelineName(_) => StyleProp::ScrollTimelineName,
            Style::ScrollTimelineAxis(_) => StyleProp::ScrollTimelineAxis,
            Style::ViewTimelineName(_) => StyleProp::ViewTimelineName,
            Style::ViewTimelineAxis(_) => StyleProp::ViewTimelineAxis,
            Style::ViewTimelineInset(_) => StyleProp::ViewTimelineInset,
            Style::TimelineScope(_) => StyleProp::TimelineScope,
            Style::ViewTransitionName(_) => StyleProp::ViewTransitionName,
            Style::TransitionBehavior(_) => StyleProp::TransitionBehavior,
            Style::AnimationComposition(_) => StyleProp::AnimationComposition,
            Style::Direction(_) => StyleProp::Direction,
            Style::LogicalLengthPercentage(p, _)
            | Style::LogicalDimension(p, _)
            | Style::LogicalLength(p, _)
            | Style::LogicalLineStyle(p, _)
            | Style::LogicalColor(p, _) => *p,
        }
    }

    /// Whether this declaration refers to any flow-relative inline property that depends on
    /// computed `direction`.
    pub fn has_logical(&self) -> bool {
        self.prop().is_logical()
            || matches!(
                self,
                Style::TransitionProperty(ts)
                    if ts.iter().any(|t| matches!(t, TransitionTarget::Prop(p) if p.is_logical()))
            )
    }

    /// Rewrites any flow-relative inline property in this declaration to its physical counterpart
    /// for `rtl` (`true` when computed `direction: rtl`). Non-logical declarations are unchanged.
    pub fn resolve_logical(self, rtl: bool) -> Self {
        use StyleProp as P;
        match self {
            Style::LogicalLengthPercentage(p, v) => match p.to_physical(rtl) {
                P::PaddingLeft => Style::PaddingLeft(v),
                P::PaddingRight => Style::PaddingRight(v),
                _ => Style::LogicalLengthPercentage(p, v),
            },
            Style::LogicalDimension(p, v) => match p.to_physical(rtl) {
                P::MarginLeft => Style::MarginLeft(v),
                P::MarginRight => Style::MarginRight(v),
                P::Left => Style::Left(v),
                P::Right => Style::Right(v),
                _ => Style::LogicalDimension(p, v),
            },
            Style::LogicalLength(p, l) => match p.to_physical(rtl) {
                P::BorderLeftWidth => Style::BorderLeftWidth(l),
                P::BorderRightWidth => Style::BorderRightWidth(l),
                P::BorderTopLeftRadius => Style::BorderTopLeftRadius(l),
                P::BorderTopRightRadius => Style::BorderTopRightRadius(l),
                P::BorderBottomLeftRadius => Style::BorderBottomLeftRadius(l),
                P::BorderBottomRightRadius => Style::BorderBottomRightRadius(l),
                _ => Style::LogicalLength(p, l),
            },
            Style::LogicalLineStyle(p, k) => match p.to_physical(rtl) {
                P::BorderLeftStyle => Style::BorderLeftStyle(k),
                P::BorderRightStyle => Style::BorderRightStyle(k),
                _ => Style::LogicalLineStyle(p, k),
            },
            Style::LogicalColor(p, c) => match p.to_physical(rtl) {
                P::BorderLeftColor => Style::BorderLeftColor(c),
                P::BorderRightColor => Style::BorderRightColor(c),
                _ => Style::LogicalColor(p, c),
            },
            Style::Calc(p, c) => Style::Calc(p.to_physical(rtl), c),
            Style::Radius(p, h, v) => Style::Radius(p.to_physical(rtl), h, v),
            Style::RadiusCalc(p, h, v) => Style::RadiusCalc(p.to_physical(rtl), h, v),
            Style::ScrollPadding(p, v) => Style::ScrollPadding(p.to_physical(rtl), v),
            Style::ScrollMargin(p, l) => Style::ScrollMargin(p.to_physical(rtl), l),
            Style::Wide(p, w) => Style::Wide(p.to_physical(rtl), w),
            Style::Pending { prop, from, value } => Style::Pending {
                prop: prop.to_physical(rtl),
                from,
                value,
            },
            Style::TransitionProperty(mut ts) => {
                for t in &mut ts {
                    if let TransitionTarget::Prop(p) = t {
                        *p = p.to_physical(rtl);
                    }
                }
                Style::TransitionProperty(ts)
            }
            other => other,
        }
    }

    /// Every length of the declaration, for the core to resolve one kind of unit before the
    /// others.
    pub fn lengths_mut(&mut self, f: &mut dyn FnMut(&mut Length)) {
        visit_lengths!(self, f, mut);
    }

    /// Every length of the declaration.
    pub fn lengths(&self, f: &mut dyn FnMut(&Length)) {
        visit_lengths!(self, f,);
    }

    /// Whether every keyword in this declaration is known. A declaration with an unknown keyword
    /// MUST be dropped, like an unknown declaration.
    pub fn is_known(&self) -> bool {
        // A number that isn't finite is not a value: the declaration is unknown.
        let fin = |v: f32| v.is_finite();
        let unit = |l: &Length| l.unit.is_known() && fin(l.value);
        let lp = |v: &LengthPercentage| match v {
            LengthPercentage::Length(l) => unit(l),
            LengthPercentage::Percent(p) => fin(*p),
        };
        // A `<length-percentage> | auto`; the sizing keywords only where `size` says so.
        let any_dim = |v: &Dimension, size: bool| match v {
            Dimension::Length(l) => unit(l),
            Dimension::Percent(p) => fin(*p),
            Dimension::Auto => true,
            Dimension::FitContentOf(v) => size && lp(v),
            k => size && k.is_sizing_keyword(),
        };
        let dim = |v: &Dimension| any_dim(v, false);
        let breadth = |b: &Breadth| match b {
            Breadth::Length(l) => unit(l),
            Breadth::Percent(v) | Breadth::Fr(v) => fin(*v),
            Breadth::Calc(c) => c.is_known(),
            _ => true,
        };
        let track = |t: &Track| match t {
            Track::Length(l) => unit(l),
            Track::Percent(v) | Track::Fr(v) => fin(*v),
            Track::MinMax(a, b) => breadth(a) && breadth(b) && !matches!(a, Breadth::Fr(_)),
            Track::FitContent(v) => lp(v),
            Track::Calc(c) | Track::FitContentCalc(c) => c.is_known(),
            _ => true,
        };
        let tracks = |ts: &[Track]| ts.len() <= 1024 && ts.iter().all(track);
        let name = |n: &String| !n.is_empty() && n.len() <= 64;
        let names = |ns: &[Vec<String>], items: usize| {
            (ns.is_empty() || ns.len() == items + 1)
                && ns.iter().all(|set| set.len() <= 16 && set.iter().all(name))
        };
        let template = |t: &GridTemplate| {
            t.items.len() <= 1024
                && names(&t.names, t.items.len())
                && t.items.iter().all(|c| match c {
                    GridComponent::Single(tr) => track(tr),
                    GridComponent::Repeat {
                        count,
                        tracks: ts,
                        names: ns,
                    } => {
                        !ts.is_empty()
                            && tracks(ts)
                            && names(ns, ts.len())
                            && !matches!(count, RepeatCount::Count(0))
                    }
                })
        };
        let line = |l: &GridLine| match l {
            GridLine::Named(n, _) | GridLine::NamedSpan(n, _) => name(n),
            GridLine::Line(0) | GridLine::Span(0) => false,
            _ => true,
        };
        match self {
            // Its value is the grammar's to judge once substituted.
            Style::Pending { prop, from, .. } => prop.is_known() && !from.is_empty(),
            Style::Wide(p, k) => p.is_known() && k.is_known(),
            Style::ColorScheme(k) => k.is_known(),
            Style::ContainerType(k) => k.is_known(),
            Style::ContainerName(names) => names.len() <= 16 && names.iter().all(|n| n.len() <= 64),
            Style::Display(k) => k.is_known(),
            Style::Position(k) => k.is_known(),
            Style::FlexDirection(k) => k.is_known(),
            Style::FlexWrap(k) => k.is_known(),
            Style::BoxSizing(k) => k.is_known(),
            Style::JustifyContent(k) | Style::AlignContent(k) => k.is_known(),
            Style::AlignItems(k) => k.is_known(),
            Style::AlignSelf(k) => k.is_known(),
            Style::Overflow(k) => k.is_known(),
            Style::GridAutoFlow(k) => k.is_known(),
            Style::FlexGrow(v) | Style::FlexShrink(v) | Style::AspectRatio(v) => fin(*v),
            Style::GridColumnStart(l)
            | Style::GridRowStart(l)
            | Style::GridColumnEnd(l)
            | Style::GridRowEnd(l) => line(l),
            Style::GridTemplateAreas(a) => a.as_ref().is_none_or(|a| {
                a.areas.len() <= 1024
                    && a.areas.iter().all(|r| {
                        name(&r.name)
                            && r.row_start >= 1
                            && r.row_start < r.row_end
                            && r.row_end <= a.rows + 1
                            && r.column_start >= 1
                            && r.column_start < r.column_end
                            && r.column_end <= a.columns + 1
                    })
            }),
            Style::GridAutoRows(ts) | Style::GridAutoColumns(ts) => tracks(ts),
            Style::JustifyItems(k) | Style::JustifySelf(k) => k.is_none_or(|k| k.is_known()),
            Style::Order(_) => true,
            Style::BackgroundImage(layers) | Style::MaskImage(layers) => {
                !layers.is_empty()
                    && layers.len() <= 255
                    && layers.iter().all(|l| match l {
                        crate::background::Image::Gradient(g) => g.is_known(),
                        crate::background::Image::Set(c) => {
                            !c.is_empty()
                                && c.len() <= 16
                                && c.iter()
                                    .all(|(p, x)| !p.is_empty() && x.is_finite() && *x > 0.0)
                        }
                        crate::background::Image::Url(p) => !p.is_empty(),
                        crate::background::Image::None => true,
                    })
            }
            Style::BackgroundSize(v) | Style::MaskSize(v) => {
                !v.is_empty()
                    && v.iter().all(|s| match s {
                        crate::background::BgSize::Explicit(a, b) => dim(a) && dim(b),
                        _ => true,
                    })
            }
            Style::BackgroundPositionX(v) | Style::BackgroundPositionY(v) => {
                !v.is_empty() && v.iter().all(|a| lp(&a.offset))
            }
            Style::BackgroundRepeat(v) => {
                !v.is_empty() && v.iter().all(|(x, y)| x.is_known() && y.is_known())
            }
            Style::BackgroundOrigin(v) | Style::BackgroundClip(v) => {
                !v.is_empty() && v.iter().all(|b| b.is_known())
            }
            Style::BackgroundBlendMode(v) => !v.is_empty() && v.iter().all(|b| b.is_known()),
            Style::MaskPosition(v) => {
                !v.is_empty() && v.iter().all(|at| lp(&at.x.offset) && lp(&at.y.offset))
            }
            Style::MaskRepeat(v) => {
                !v.is_empty() && v.iter().all(|(x, y)| x.is_known() && y.is_known())
            }
            Style::MaskOrigin(v) | Style::MaskClip(v) => {
                !v.is_empty() && v.iter().all(|b| b.is_known())
            }
            Style::MaskMode(v) => !v.is_empty() && v.iter().all(|b| b.is_known()),
            Style::MaskComposite(v) => !v.is_empty() && v.iter().all(|b| b.is_known()),
            Style::Filters(p, fns) => {
                matches!(p, StyleProp::Filter | StyleProp::BackdropFilter)
                    && fns.len() <= 255
                    && fns.iter().all(crate::filter::FilterFn::is_known)
            }
            Style::MixBlendMode(b) => b.is_known(),
            Style::Isolation(_) => true,
            Style::BackgroundAttachment(v) => !v.is_empty() && v.iter().all(|b| b.is_known()),
            Style::RowGap(v)
            | Style::ColumnGap(v)
            | Style::PaddingTop(v)
            | Style::PaddingRight(v)
            | Style::PaddingBottom(v)
            | Style::PaddingLeft(v) => lp(v),
            Style::FlexBasis(v)
            | Style::Width(v)
            | Style::Height(v)
            | Style::MinWidth(v)
            | Style::MinHeight(v)
            | Style::MaxWidth(v)
            | Style::MaxHeight(v) => any_dim(v, true),
            Style::MarginTop(v)
            | Style::MarginRight(v)
            | Style::MarginBottom(v)
            | Style::MarginLeft(v)
            | Style::Top(v)
            | Style::Right(v)
            | Style::Bottom(v)
            | Style::Left(v) => dim(v),
            Style::GridTemplateColumns(t) | Style::GridTemplateRows(t) => template(t),
            Style::Opacity(v) => fin(*v),
            Style::LineClamp(_) => true,
            Style::Color(c)
            | Style::BackgroundColor(c)
            | Style::BorderTopColor(c)
            | Style::BorderRightColor(c)
            | Style::BorderBottomColor(c)
            | Style::BorderLeftColor(c) => c.is_known(),
            Style::BorderTopWidth(l)
            | Style::BorderRightWidth(l)
            | Style::BorderBottomWidth(l)
            | Style::BorderLeftWidth(l)
            | Style::BorderTopLeftRadius(l)
            | Style::BorderTopRightRadius(l)
            | Style::BorderBottomRightRadius(l)
            | Style::BorderBottomLeftRadius(l) => unit(l),
            Style::FontSize(FontSize::Length(l)) => unit(l),
            Style::FontSize(FontSize::Role(r)) | Style::FontWeight(FontWeight::Role(r)) => {
                r.is_known()
            }
            Style::FontWeight(FontWeight::Number(v)) => fin(*v),
            Style::FontWeight(FontWeight::Bolder | FontWeight::Lighter) => true,
            Style::TextAlign(k) => k.is_known(),
            Style::Calc(p, c) => {
                (Calc::PROPS.contains(p) || Calc::TEXT_PROPS.contains(p) && !c.reads_env())
                    && c.is_known()
            }
            Style::FitContentCalc(p, c) => p.takes_sizing_keywords() && c.is_known(),
            Style::InterpolateSize(_) => true,
            Style::CalcSize(p, basis, k, c) => {
                matches!(p, StyleProp::Width | StyleProp::Height) && basis.is_known() && k.is_finite() && c.is_known()
            }
            Style::AccentColor(c) => c.is_known(),
            Style::Appearance(k) => k.is_known(),
            Style::Transform(ops) => {
                ops.len() <= Transform::MAX_OPS
                    && ops.iter().all(|op| match op {
                        TransformOp::Translate(x, y) => unit(x) && unit(y),
                        TransformOp::Scale(x, y) => fin(*x) && fin(*y),
                        TransformOp::Rotate(a) => fin(*a),
                    })
            }
            Style::TransitionProperty(ts) => ts.iter().all(|t| match t {
                TransitionTarget::All => true,
                TransitionTarget::Prop(p) => p.is_known(),
            }),
            Style::TransitionDuration(v) | Style::TransitionDelay(v) => v.iter().all(|x| fin(*x)),
            Style::TransitionTimingFunction(v) => v.iter().all(Easing::is_valid),
            Style::ZIndex(_) => true,
            Style::Radius(p, h, v) => p.is_radius() && lp(h) && lp(v),
            Style::RadiusCalc(p, h, v) => p.is_radius() && h.is_known() && v.is_known(),
            Style::Shadows(p, list) => {
                let text = *p == StyleProp::TextShadow;
                (text || *p == StyleProp::BoxShadow)
                    && list.len() <= Limits::MAX_SHADOWS
                    && list.iter().all(|s| {
                        s.x.is_known()
                            && s.y.is_known()
                            && s.blur.is_known()
                            && s.spread.is_known()
                            && s.color.is_known()
                            && !(text && s.inset)
                    })
            }
            Style::ClipPath(c) => c.as_ref().is_none_or(crate::shape::ClipPath::is_known),
            Style::Transforms(p, fns) => {
                let one = matches!(
                    p,
                    StyleProp::Translate | StyleProp::Rotate | StyleProp::Scale
                );
                (one || *p == StyleProp::Transform)
                    && fns.len() <= if one { 1 } else { 255 }
                    && fns.iter().all(TransformFn::is_known)
            }
            Style::TransformOrigin(at, z) => lp(&at.x.offset) && lp(&at.y.offset) && unit(z),
            Style::PerspectiveOrigin(at) => lp(&at.x.offset) && lp(&at.y.offset),
            Style::TransformBox(k) => k.is_known(),
            Style::Perspective(d) => d.as_ref().is_none_or(|l| unit(l) && l.value >= 0.0),
            Style::BackfaceVisibility(k) => k.is_known(),
            Style::TransformStyle(k) => k.is_known(),
            Style::OverflowY(k) => k.is_known(),
            Style::Visibility(k) => k.is_known(),
            Style::PointerEvents(k) => k.is_known(),
            Style::Cursor(k) => k.is_known(),
            Style::OverscrollBehaviorX(k) | Style::OverscrollBehaviorY(k) => k.is_known(),
            Style::ScrollSnapType(t) => t.is_none_or(|t| t.x || t.y),
            Style::ScrollSnapAlign(a, b) => a.is_known() && b.is_known(),
            Style::ScrollSnapStop(_) => true,
            Style::ObjectFit(k) => k.is_known(),
            Style::WhiteSpaceCollapse(k) => k.is_known(),
            Style::TextWrapMode(k) => k.is_known(),
            Style::TextWrapStyle(k) => k.is_known(),
            Style::TextOverflow(k) => k.is_known(),
            Style::TextIndent(v, ..) => lp(v),
            Style::TextIndentCalc(c, ..) => !c.reads_env() && c.is_known(),
            Style::AnimationName(names)
            | Style::ScrollTimelineName(names)
            | Style::ViewTimelineName(names) => names.iter().flatten().all(|n| !n.is_empty()),
            Style::AnimationDuration(v) | Style::AnimationDelay(v) => v.iter().all(|x| fin(*x)),
            Style::AnimationIterationCount(v) => {
                v.iter().all(|x| fin(*x) && (*x >= 0.0 || *x == -1.0))
            }
            Style::AnimationDirection(v) => v.iter().all(|k| k.is_known()),
            Style::AnimationFillMode(v) => v.iter().all(|k| k.is_known()),
            Style::AnimationPlayState(v) => v.iter().all(|k| k.is_known()),
            Style::AnimationTimingFunction(v) => v.iter().all(Easing::is_valid),
            Style::AnimationTimeline(v) => v.iter().all(|t| match t {
                crate::AnimationTimeline::Named(n) => crate::motion::is_dashed(n),
                crate::AnimationTimeline::ScrollProgress(s, a) => s.is_known() && a.is_known(),
                crate::AnimationTimeline::ViewProgress(a, i, j) => {
                    a.is_known() && i.as_ref().is_none_or(lp) && j.as_ref().is_none_or(lp)
                }
                _ => true,
            }),
            Style::AnimationRangeStart(v) | Style::AnimationRangeEnd(v) => {
                v.iter().all(|e| match e {
                    crate::RangeEdge::Normal => true,
                    crate::RangeEdge::Offset(o) => lp(o),
                    crate::RangeEdge::Named(n, o) => n.is_known() && o.as_ref().is_none_or(lp),
                })
            }
            Style::ScrollTimelineAxis(v) | Style::ViewTimelineAxis(v) => {
                v.iter().all(|a| a.is_known())
            }
            Style::ViewTimelineInset(v) => v
                .iter()
                .all(|(a, b)| a.as_ref().is_none_or(lp) && b.as_ref().is_none_or(lp)),
            Style::TimelineScope(s) => match s {
                crate::TimelineScope::Names(n) => n.iter().all(|n| crate::motion::is_dashed(n)),
                _ => true,
            },
            Style::ViewTransitionName(n) => n.as_ref().is_none_or(|n| !n.is_empty()),
            Style::TransitionBehavior(_) => true,
            Style::AnimationComposition(v) => v.iter().all(|k| k.is_known()),
            Style::TextUnderlineOffset(v) => v.as_ref().is_none_or(lp),
            Style::TextDecorationThickness(t) => match t {
                Thickness::Length(v) => lp(v),
                _ => true,
            },
            Style::TextUnderlinePosition(k) => k.is_known(),
            Style::TabSize(t) => match t {
                TabSize::Spaces(n) => fin(*n) && *n >= 0.0,
                TabSize::Length(l) => unit(l) && l.value >= 0.0,
            },
            Style::WordSpacing(l) => l.as_ref().is_none_or(unit),
            Style::UserSelect(k) => k.is_known(),
            Style::FontVariantNumeric(bits) => {
                bits & !crate::FontVariantNumeric::ALL
                    .iter()
                    .fold(0, |a, (b, _)| a | b)
                    == 0
            }
            Style::FontVariantLigatures(bits) => {
                bits & !crate::FontVariantLigatures::ALL
                    .iter()
                    .fold(0, |a, (b, _)| a | b)
                    == 0
            }
            Style::FontVariantCaps(k) => k.is_known(),
            Style::FontVariantPosition(k) => k.is_known(),
            Style::FontFeatureSettings(tags) | Style::FontVariationSettings(tags) => {
                tags.len() <= 255
                    && tags
                        .iter()
                        .all(|(t, v)| t.iter().all(|c| (0x20..0x7f).contains(c)) && fin(*v))
            }
            Style::FontWidth(p) => fin(*p) && *p > 0.0,
            Style::FontOpticalSizing(k) => k.is_known(),
            Style::FontKerning(k) => k.is_known(),
            Style::VerticalAlign(VAlign::Keyword(k)) => k.is_known(),
            Style::VerticalAlign(VAlign::Shift(v)) => lp(v),
            // The host resolves a percentage against the room the picture leaves: an offset is
            // from the start edge (`Lengths`).
            Style::ObjectPosition(at) => {
                lp(&at.x.offset)
                    && lp(&at.y.offset)
                    && (!at.x.from_end || matches!(at.x.offset, LengthPercentage::Percent(_)))
                    && (!at.y.from_end || matches!(at.y.offset, LengthPercentage::Percent(_)))
            }
            Style::ScrollPadding(p, v) => {
                matches!(
                    p,
                    StyleProp::ScrollPaddingTop
                        | StyleProp::ScrollPaddingRight
                        | StyleProp::ScrollPaddingBottom
                        | StyleProp::ScrollPaddingLeft
                        | StyleProp::ScrollPaddingInlineStart
                        | StyleProp::ScrollPaddingInlineEnd
                ) && v.as_ref().is_none_or(lp)
            }
            Style::ScrollMargin(p, l) => {
                matches!(
                    p,
                    StyleProp::ScrollMarginTop
                        | StyleProp::ScrollMarginRight
                        | StyleProp::ScrollMarginBottom
                        | StyleProp::ScrollMarginLeft
                        | StyleProp::ScrollMarginInlineStart
                        | StyleProp::ScrollMarginInlineEnd
                ) && unit(l)
            }
            Style::BorderTopStyle(k)
            | Style::BorderRightStyle(k)
            | Style::BorderBottomStyle(k)
            | Style::BorderLeftStyle(k) => k.is_known() && *k != crate::LineStyle::Auto,
            Style::OutlineStyle(k) => k.is_known() && *k != crate::LineStyle::Hidden,
            Style::OutlineWidth(l) => unit(l) && l.value >= 0.0,
            Style::OutlineOffset(l) => unit(l),
            Style::OutlineColor(c) => c.as_ref().is_none_or(Color::is_known),
            Style::CornerShape(k) => k.is_known(),
            Style::LineHeight(LineHeight::Normal) => true,
            Style::LineHeight(LineHeight::Number(v) | LineHeight::Percent(v)) => fin(*v),
            Style::LineHeight(LineHeight::Length(l)) => unit(l),
            Style::LetterSpacing(l) => l.as_ref().is_none_or(unit),
            Style::FontStyle(k) => k.is_known(),
            // A line this version doesn't draw makes the declaration unknown.
            Style::TextDecorationLine(bits) => bits & !TextDecorationLine::KNOWN == 0,
            Style::TextDecorationColor(c) => c.is_known(),
            Style::TextDecorationStyle(k) => k.is_known(),
            Style::OverflowWrap(k) => k.is_known(),
            Style::WordBreak(k) => k.is_known(),
            Style::Hyphens(k) => k.is_known(),
            Style::TextTransform(k) => k.is_known(),
            Style::FontFamily(names) => {
                !names.is_empty()
                    && names.len() <= Limits::MAX_FAMILIES
                    && names.iter().all(|n| match n {
                        FontFamilyName::Generic(g) => g.is_known(),
                        FontFamilyName::Named(name) => !name.is_empty(),
                    })
            }
            Style::BoxShadow(shadows) => {
                shadows.len() <= Limits::MAX_SHADOWS
                    && shadows.iter().all(|s| {
                        unit(&s.x)
                            && unit(&s.y)
                            && unit(&s.blur)
                            && unit(&s.spread)
                            && s.color.is_known()
                    })
            }
            Style::Direction(k) => k.is_known(),
            Style::LogicalLengthPercentage(p, v) => {
                matches!(
                    p,
                    StyleProp::PaddingInlineStart | StyleProp::PaddingInlineEnd
                ) && lp(v)
            }
            Style::LogicalDimension(p, v) => {
                matches!(
                    p,
                    StyleProp::MarginInlineStart
                        | StyleProp::MarginInlineEnd
                        | StyleProp::InsetInlineStart
                        | StyleProp::InsetInlineEnd
                ) && dim(v)
            }
            Style::LogicalLength(p, l) => {
                (matches!(
                    p,
                    StyleProp::BorderInlineStartWidth | StyleProp::BorderInlineEndWidth
                ) || (p.is_logical() && p.is_radius()))
                    && unit(l)
            }
            Style::LogicalLineStyle(p, k) => {
                matches!(
                    p,
                    StyleProp::BorderInlineStartStyle | StyleProp::BorderInlineEndStyle
                ) && k.is_known()
                    && *k != crate::LineStyle::Auto
            }
            Style::LogicalColor(p, c) => {
                matches!(
                    p,
                    StyleProp::BorderInlineStartColor | StyleProp::BorderInlineEndColor
                ) && c.is_known()
            }
        }
    }
}

code_enum! {
    /// An environment variable of `env()`: the surface's insets in pt.
    pub enum EnvVar: u16 {
        SafeAreaInsetTop = 0 => "safe-area-inset-top",
        SafeAreaInsetRight = 1 => "safe-area-inset-right",
        SafeAreaInsetBottom = 2 => "safe-area-inset-bottom",
        SafeAreaInsetLeft = 3 => "safe-area-inset-left",
        KeyboardInsetTop = 4 => "keyboard-inset-top",
        KeyboardInsetRight = 5 => "keyboard-inset-right",
        KeyboardInsetBottom = 6 => "keyboard-inset-bottom",
        KeyboardInsetLeft = 7 => "keyboard-inset-left",
        KeyboardInsetWidth = 8 => "keyboard-inset-width",
        KeyboardInsetHeight = 9 => "keyboard-inset-height",
    }
}

/// A length expression: CSS `env()`, `calc()`, `min()`, `max()` (and `clamp()`, built as
/// `max(min, min(value, max))`) over lengths and percentages.
/// Closed: it travels inside a style declaration's envelope, which an old client drops whole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Calc {
    Length(Length),
    /// `env(var, fallback)`: an unknown variable uses the fallback, else 0.
    Env {
        var: EnvVar,
        #[serde(deserialize_with = "guarded")]
        fallback: Option<Box<Calc>>,
    },
    /// `a + b + …`; empty is 0.
    Sum(#[serde(deserialize_with = "guarded")] Vec<Calc>),
    /// `a * k`; `a - b` is `a + b * -1`.
    Scale(
        #[serde(deserialize_with = "guarded")] Box<Calc>,
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
    ),
    /// `min(a, b, …)`; MUST NOT be empty.
    Min(#[serde(deserialize_with = "guarded")] Vec<Calc>),
    /// `max(a, b, …)`; MUST NOT be empty.
    Max(#[serde(deserialize_with = "guarded")] Vec<Calc>),
    /// A percentage, `50.0` for `50%`: of what a percentage of the property is of.
    Percent(#[serde(serialize_with = "crate::value::finite_f32")] f32),
}

impl Calc {
    /// The properties a [`Style::Calc`] may set: every `<length-percentage>` and `<dimension>`
    /// layout property.
    pub const PROPS: &'static [StyleProp] = &[
        StyleProp::FlexBasis,
        StyleProp::RowGap,
        StyleProp::ColumnGap,
        StyleProp::Width,
        StyleProp::Height,
        StyleProp::MinWidth,
        StyleProp::MinHeight,
        StyleProp::MaxWidth,
        StyleProp::MaxHeight,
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
        StyleProp::PaddingInlineStart,
        StyleProp::PaddingInlineEnd,
        StyleProp::MarginInlineStart,
        StyleProp::MarginInlineEnd,
        StyleProp::InsetInlineStart,
        StyleProp::InsetInlineEnd,
    ];

    /// The text lengths a [`Style::Calc`] may set: the core computes them to
    /// points with the node's font size, so they read no `env()`. A percentage is of what the
    /// property's own is of — the parent's font size for `font-size`, the element's for
    /// `line-height`, `text-underline-offset` and `text-decoration-thickness`, the content box's
    /// width for `text-indent`; `letter-spacing` and `word-spacing` take none.
    pub const TEXT_PROPS: &'static [StyleProp] = &[
        StyleProp::FontSize,
        StyleProp::LineHeight,
        StyleProp::LetterSpacing,
        StyleProp::WordSpacing,
        StyleProp::TextIndent,
        StyleProp::TextUnderlineOffset,
        StyleProp::TextDecorationThickness,
    ];

    /// Whether the expression reads an `env()` variable.
    pub fn reads_env(&self) -> bool {
        let mut any = false;
        self.visit_env(&mut |_| any = true);
        any
    }

    /// `<value>px`.
    pub const fn px(value: f32) -> Calc {
        Calc::Length(Length::px(value))
    }

    /// `env(var)`.
    pub const fn env(var: EnvVar) -> Calc {
        Calc::Env {
            var,
            fallback: None,
        }
    }

    /// `env(var, fallback)`.
    pub fn env_or(var: EnvVar, fallback: Calc) -> Calc {
        Calc::Env {
            var,
            fallback: Some(Box::new(fallback)),
        }
    }

    /// `calc(a + b + …)`.
    pub fn sum(terms: impl IntoIterator<Item = Calc>) -> Calc {
        Calc::Sum(terms.into_iter().collect())
    }

    /// `calc(self * k)`.
    pub fn scale(self, k: f32) -> Calc {
        Calc::Scale(Box::new(self), k)
    }

    /// `min(…)`.
    pub fn min(terms: impl IntoIterator<Item = Calc>) -> Calc {
        Calc::Min(terms.into_iter().collect())
    }

    /// `max(…)`.
    pub fn max(terms: impl IntoIterator<Item = Calc>) -> Calc {
        Calc::Max(terms.into_iter().collect())
    }

    /// `clamp(lo, value, hi)` = `max(lo, min(value, hi))`.
    pub fn clamp(lo: Calc, value: Calc, hi: Calc) -> Calc {
        Calc::max([lo, Calc::min([value, hi])])
    }

    /// Whether every unit is known and no `min()` / `max()` is empty. An unknown `env()` variable
    /// doesn't make it unknown: it has a defined value (the fallback, else 0).
    pub fn is_known(&self) -> bool {
        match self {
            Calc::Length(l) => l.unit.is_known() && l.value.is_finite(),
            Calc::Env { fallback, .. } => fallback.as_deref().is_none_or(Calc::is_known),
            Calc::Sum(ts) => ts.iter().all(Calc::is_known),
            Calc::Scale(c, k) => k.is_finite() && c.is_known(),
            Calc::Min(ts) | Calc::Max(ts) => !ts.is_empty() && ts.iter().all(Calc::is_known),
            Calc::Percent(p) => p.is_finite(),
        }
    }

    /// Whether a percentage is anywhere in it.
    pub fn has_percent(&self) -> bool {
        match self {
            Calc::Length(_) => false,
            Calc::Env { fallback, .. } => fallback.as_deref().is_some_and(Calc::has_percent),
            Calc::Sum(ts) | Calc::Min(ts) | Calc::Max(ts) => ts.iter().any(Calc::has_percent),
            Calc::Scale(c, _) => c.has_percent(),
            Calc::Percent(_) => true,
        }
    }

    /// Evaluates with `len` resolving a length to pt and `env` giving a variable's value (`None`
    /// for one it doesn't know). A percentage counts as 0: see [`Calc::eval_of`].
    pub fn eval(&self, len: &impl Fn(Length) -> f32, env: &impl Fn(EnvVar) -> Option<f32>) -> f32 {
        self.eval_of(0.0, len, env)
    }

    /// Evaluates as [`Calc::eval`] does, a percentage being of `basis`.
    pub fn eval_of(
        &self,
        basis: f32,
        len: &impl Fn(Length) -> f32,
        env: &impl Fn(EnvVar) -> Option<f32>,
    ) -> f32 {
        match self {
            Calc::Length(l) => len(*l),
            Calc::Env { var, fallback } => env(*var)
                .or_else(|| fallback.as_deref().map(|f| f.eval_of(basis, len, env)))
                .unwrap_or(0.0),
            Calc::Sum(ts) => ts.iter().map(|t| t.eval_of(basis, len, env)).sum(),
            Calc::Scale(c, k) => c.eval_of(basis, len, env) * k,
            Calc::Min(ts) => ts
                .iter()
                .map(|t| t.eval_of(basis, len, env))
                .reduce(f32::min)
                .unwrap_or(0.0),
            Calc::Max(ts) => ts
                .iter()
                .map(|t| t.eval_of(basis, len, env))
                .reduce(f32::max)
                .unwrap_or(0.0),
            Calc::Percent(p) => basis * p / 100.0,
        }
    }

    /// Calls `f` with every `env()` variable it reads, fallbacks included.
    pub fn visit_env(&self, f: &mut impl FnMut(EnvVar)) {
        match self {
            Calc::Length(_) | Calc::Percent(_) => {}
            Calc::Env { var, fallback } => {
                f(*var);
                if let Some(fb) = fallback {
                    fb.visit_env(f);
                }
            }
            Calc::Sum(ts) | Calc::Min(ts) | Calc::Max(ts) => {
                for t in ts {
                    t.visit_env(f);
                }
            }
            Calc::Scale(c, _) => c.visit_env(f),
        }
    }
}

/// A declaration as it appears on the wire: unknown ones decode as `Ext::Unknown`.
pub type StyleDecl = Ext<Style>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_codes_round_trip() {
        for d in Display::ALL {
            assert_eq!(Display::from_code(d.code()), *d);
        }
        assert_eq!(Display::from_code(200), Display::Unknown(200));
        assert_eq!(Display::from_name("flex"), Some(Display::Flex));
        assert_eq!(Display::Unknown(9).name(), None);
    }

    /// `align-self` took a type of its own for `auto`: every value it shares with
    /// `align-items` keeps its code, so an existing declaration is the same bytes, and a core
    /// that predates `auto` reads it as unknown and drops the declaration.
    #[test]
    fn align_self_keeps_the_codes_of_align_items() {
        for a in AlignItems::ALL {
            let s = AlignSelf::from_name(a.name().unwrap()).unwrap();
            assert_eq!(s.code(), a.code(), "{a:?}");
            assert_eq!(
                postcard::to_allocvec(&Style::AlignSelf(s)).unwrap(),
                postcard::to_allocvec(&Style::AlignItems(*a))
                    .map(|mut b| {
                        // The variant index: `AlignSelf` follows `AlignItems`.
                        b[0] += 1;
                        b
                    })
                    .unwrap()
            );
        }
        let old = postcard::to_allocvec(&Style::AlignSelf(AlignSelf::Auto)).unwrap();
        assert_eq!(
            postcard::from_bytes::<AlignItems>(&old[1..]).unwrap(),
            AlignItems::Unknown(8)
        );
        assert!(!Style::AlignSelf(AlignSelf::Unknown(9)).is_known());
    }

    #[test]
    fn unknown_keyword_survives_both_forms() {
        let bin = postcard::to_allocvec(&Display::Unknown(77)).unwrap();
        assert_eq!(
            postcard::from_bytes::<Display>(&bin).unwrap(),
            Display::Unknown(77)
        );
        assert_eq!(serde_json::to_string(&Display::Flex).unwrap(), "\"flex\"");
        assert_eq!(serde_json::to_string(&Display::Unknown(77)).unwrap(), "77");
        assert_eq!(
            serde_json::from_str::<Display>("77").unwrap(),
            Display::Unknown(77)
        );
        assert!(serde_json::from_str::<Display>("\"table-cell\"").is_err());
    }

    #[test]
    fn style_prop_matches_variant_order() {
        // `Style` variant order and `StyleProp` codes are kept in step so the list is readable.
        let samples = [
            Style::Display(Display::Flex),
            Style::Width(Dimension::Auto),
            Style::GridAutoFlow(GridAutoFlow::Row),
        ];
        assert_eq!(samples[0].prop(), StyleProp::Display);
        assert_eq!(samples[1].prop(), StyleProp::Width);
        assert_eq!(samples[2].prop(), StyleProp::GridAutoFlow);
    }

    #[test]
    fn visual_props_metadata() {
        let visual: Vec<_> = StyleProp::ALL.iter().filter(|p| p.is_visual()).collect();
        // 36 up to `color-scheme`; 52 of codes 82–134 (without the
        // core's `isolation` and `overflow-y`, layout like `overflow-x`); the background's 8
        // longhands (143–150), `transform-box` (151), `isolation` and the mask's 7 longhands
        // (163–169), visual but never sent; the engine's `-nuc-stack` and `-nuc-hit` (191, 192)
        // and `-nuc-placeholder` (194), `-nuc-runs` (195); `direction` (196) and the 10
        // visual flow-relative border/radius longhands (203–212).
        assert_eq!(visual.len(), 119);
        assert!(StyleProp::Stack.reaches_host() && !StyleProp::Stack.inherits());
        assert!(StyleProp::Hit.reaches_host() && !StyleProp::Hit.animatable());
        assert!(StyleProp::Placeholder.reaches_host() && !StyleProp::Placeholder.inherits());
        assert!(StyleProp::Runs.reaches_host() && !StyleProp::Runs.inherits() && !StyleProp::Runs.animatable());
        assert!(StyleProp::InterpolateSize.inherits() && !StyleProp::InterpolateSize.is_visual());
        assert_eq!(StyleProp::OverflowY.kind(), StyleKind::Layout);
        assert!(StyleProp::BackgroundSize.is_visual() && !StyleProp::BackgroundSize.reaches_host());
        assert_eq!(
            StyleProp::BackgroundClip.host_style(),
            StyleProp::BackgroundImage
        );
        assert_eq!(StyleProp::Isolation.kind(), StyleKind::Paint);
        assert!(!StyleProp::Isolation.reaches_host() && !StyleProp::MaskSize.reaches_host());
        assert_eq!(StyleProp::MaskClip.host_style(), StyleProp::MaskImage);
        assert!(StyleProp::OverflowY.host_layout() && StyleProp::Visibility.inherits());
        assert!(StyleProp::FontVariantNumeric.affects_size());
        // CSS interpolates filter lists; a blend mode is discrete.
        assert!(StyleProp::Filter.animatable() && !StyleProp::MixBlendMode.animatable());
        assert!(StyleProp::ColorScheme.inherits() && !StyleProp::ColorScheme.affects_size());
        assert_eq!(StyleProp::ZIndex.kind(), StyleKind::Layout);
        assert_eq!(StyleProp::BoxSizing.kind(), StyleKind::Layout);
        assert!(StyleProp::PaddingTop.reaches_host() && !StyleProp::PaddingTop.is_visual());
        assert!(StyleProp::OverflowX.host_layout() && !StyleProp::Width.reaches_host());
        assert!(StyleProp::LineHeight.inherits() && StyleProp::LineHeight.affects_size());
        assert!(StyleProp::BoxShadow.animatable() && !StyleProp::BoxShadow.inherits());
        assert_eq!(TextDecorationLine::text(3), "underline+line-through");
        assert_eq!(TextDecorationLine::text(0), "none");
        assert_eq!(TextDecorationLine::text(9), "underline+#8");
        assert_eq!(TextDecorationLine::text(5), "underline+overline");
        assert_eq!(StyleProp::TransitionDelay.kind(), StyleKind::Transition);
        assert!(!StyleProp::TransitionProperty.is_visual());
        assert!(StyleProp::AccentColor.inherits() && StyleProp::AccentColor.takes_color());
        assert!(visual.iter().all(|p| p.code() >= StyleProp::FIRST_VISUAL));
        assert!(!StyleProp::Width.is_visual());
        assert!(!StyleProp::Unknown(500).is_visual());
        assert!(StyleProp::Color.inherits() && !StyleProp::BackgroundColor.inherits());
        assert!(StyleProp::LineClamp.affects_size() && !StyleProp::Color.affects_size());
        let samples = [
            Style::Color(Color::Role(ColorRole::Label)),
            Style::LineClamp(2),
            Style::BorderBottomLeftRadius(Length::px(4.0)),
        ];
        assert_eq!(samples[0].prop(), StyleProp::Color);
        assert_eq!(samples[1].prop(), StyleProp::LineClamp);
        assert_eq!(samples[2].prop(), StyleProp::BorderBottomLeftRadius);
        let [size, weight] = Style::font(TextStyle::Headline);
        assert_eq!(size, Style::FontSize(FontSize::Role(TextStyle::Headline)));
        assert_eq!(weight.prop(), StyleProp::FontWeight);
    }

    #[test]
    fn unknown_role_marks_declaration_unknown() {
        assert!(Style::Color(Color::rgb(1, 2, 3)).is_known());
        assert!(!Style::Color(Color::Role(ColorRole::Unknown(900))).is_known());
        assert!(!Style::FontSize(FontSize::Role(TextStyle::Unknown(77))).is_known());
        assert!(!Style::TextAlign(TextAlign::Unknown(9)).is_known());
        assert!(Style::FontWeight(FontWeight::Number(600.0)).is_known());
    }

    #[test]
    fn appended_variants_keep_earlier_encodings() {
        // Variants are appended, so the postcard encoding of every earlier declaration stays the
        // same.
        let bin = postcard::to_allocvec(&Style::GridAutoFlow(GridAutoFlow::Row)).unwrap();
        assert_eq!(bin, [37, 0]);
        let bin = postcard::to_allocvec(&Style::LineClamp(3)).unwrap();
        assert_eq!(bin, [56, 3]);
    }

    #[test]
    fn calc_evaluates_and_checks() {
        let len = |l: Length| l.value * if l.unit == LengthUnit::Rem { 16.0 } else { 1.0 };
        let env = |v: EnvVar| match v {
            EnvVar::SafeAreaInsetBottom => Some(34.0),
            EnvVar::KeyboardInsetHeight => Some(336.0),
            EnvVar::Unknown(_) => None,
            _ => Some(0.0),
        };
        let bottom = Calc::max([
            Calc::env(EnvVar::SafeAreaInsetBottom),
            Calc::env(EnvVar::KeyboardInsetHeight),
        ]);
        assert_eq!(bottom.eval(&len, &env), 336.0);
        let padded = Calc::sum([
            Calc::env(EnvVar::SafeAreaInsetBottom),
            Calc::Length(Length::rem(1.0)),
            Calc::px(4.0).scale(-1.0),
        ]);
        assert_eq!(padded.eval(&len, &env), 34.0 + 16.0 - 4.0);
        let clamp = Calc::clamp(
            Calc::px(10.0),
            Calc::env(EnvVar::SafeAreaInsetBottom),
            Calc::px(20.0),
        );
        assert_eq!(clamp.eval(&len, &env), 20.0);
        let unknown = Calc::env_or(EnvVar::Unknown(99), Calc::px(7.0));
        assert_eq!(unknown.eval(&len, &env), 7.0);
        // A percentage is of a basis; without one it counts as 0.
        let half = Calc::sum([Calc::Percent(50.0), Calc::px(20.0).scale(-1.0)]);
        assert!(half.has_percent() && half.is_known() && !padded.has_percent());
        assert_eq!(half.eval_of(300.0, &len, &env), 130.0);
        assert_eq!(half.eval(&len, &env), -20.0);
        assert!(Calc::env_or(EnvVar::Unknown(99), Calc::Percent(10.0)).has_percent());
        assert!(!Calc::Percent(f32::NAN).is_known());
        assert_eq!(Calc::env(EnvVar::Unknown(99)).eval(&len, &env), 0.0);
        let mut seen = Vec::new();
        padded.visit_env(&mut |v| seen.push(v));
        assert_eq!(seen, [EnvVar::SafeAreaInsetBottom]);

        assert!(Style::Calc(StyleProp::PaddingTop, bottom.clone()).is_known());
        assert_eq!(
            Style::Calc(StyleProp::PaddingTop, bottom.clone()).prop(),
            StyleProp::PaddingTop
        );
        assert!(!Style::Calc(StyleProp::Color, bottom).is_known());
        assert!(!Style::Calc(StyleProp::Width, Calc::max([])).is_known());
        let bin = postcard::to_allocvec(&Style::Calc(
            StyleProp::Top,
            Calc::env(EnvVar::SafeAreaInsetTop),
        ))
        .unwrap();
        assert_eq!(bin[0], 57, "appended after LineClamp");
        let bin = postcard::to_allocvec(&Style::TransitionDelay(vec![])).unwrap();
        assert_eq!(bin, [64, 0], "S6 styles appended after Calc");
        let bin = postcard::to_allocvec(&Style::ZIndex(None)).unwrap();
        assert_eq!(bin, [65, 0], "S7 styles appended after the transitions");
        assert_eq!(Style::ZIndex(Some(-2)).prop(), StyleProp::ZIndex);
        let sizing = Style::BoxSizing(BoxSizing::ContentBox);
        assert!(sizing.is_known() && sizing.prop() == StyleProp::BoxSizing);
        assert!(!Style::BoxSizing(BoxSizing::Unknown(7)).is_known());
        let half = LengthPercentage::Percent(50.0);
        let r = Style::Radius(StyleProp::BorderTopLeftRadius, half, half);
        assert_eq!(r.prop(), StyleProp::BorderTopLeftRadius);
        assert!(r.is_known());
        assert!(!Style::Radius(StyleProp::Width, half, half).is_known());
        assert!(StyleProp::BorderBottomLeftRadius.is_radius() && !StyleProp::Width.is_radius());
        let bin = postcard::to_allocvec(&Style::LineHeight(LineHeight::Normal)).unwrap();
        assert_eq!(
            bin,
            [68, 0],
            "after z-index, the radius pair and corner-shape"
        );
        assert!(Style::TextDecorationLine(3).is_known());
        let shadow = BoxShadow {
            x: Length::px(0.0),
            y: Length::px(2.0),
            blur: Length::px(8.0),
            spread: Length::px(0.0),
            color: Color::Current,
            inset: false,
        };
        assert!(Style::BoxShadow(vec![shadow.clone(); Limits::MAX_SHADOWS]).is_known());
        assert!(!Style::BoxShadow(vec![shadow; Limits::MAX_SHADOWS + 1]).is_known());
        assert!(Style::BoxShadow(vec![]).is_known());
        assert!(Color::Current.is_known());
        let inter = FontFamilyName::Named("Inter".into());
        assert!(Style::FontFamily(vec![inter.clone()]).is_known());
        assert!(!Style::FontFamily(vec![]).is_known());
        assert!(!Style::FontFamily(vec![inter; Limits::MAX_FAMILIES + 1]).is_known());
        assert!(
            !Style::FontFamily(vec![FontFamilyName::Generic(FontGeneric::Unknown(99))]).is_known()
        );
        // `overline` is drawn; bit 8 is still unknown.
        assert!(Style::TextDecorationLine(TextDecorationLine::OVERLINE).is_known());
        assert!(!Style::TextDecorationLine(8).is_known());
        assert_eq!(
            Style::TextTransform(TextTransform::Uppercase).prop(),
            StyleProp::TextTransform
        );
    }

    #[test]
    fn calc_decoding_is_depth_guarded() {
        // `Scale` (variant 3) nested far beyond the limit, around `Length(0px)`.
        let mut bytes = vec![3u8; 100_000];
        bytes.extend([0, 0, 0, 0, 0, 0]);
        crate::depth::reset();
        assert!(postcard::from_bytes::<Calc>(&bytes).is_err());
        assert!(crate::depth::overflowed());
    }

    #[test]
    fn color_expr_decoding_is_depth_guarded() {
        // `Color::Expr` (4) -> `ColorExpr::Mix` (0), `Srgb` (0), `Shorter` (0), repeated 10,000
        // times around `Color::Current` (2), `pa: None` (0), `b: Current` (2), `pb: None` (0).
        let mut bytes = [4u8, 0, 0, 0].repeat(10_000);
        bytes.extend([2, 0, 2, 0]);
        crate::depth::reset();
        assert!(postcard::from_bytes::<Color>(&bytes).is_err());
        assert!(crate::depth::overflowed());
        // The depth counter unwinds: a normal color expression decodes cleanly afterwards.
        crate::depth::reset();
        let normal = Color::Expr(Box::new(crate::ColorExpr::Mix {
            space: crate::ColorSpace::Srgb,
            hue: crate::HueMethod::Shorter,
            a: Color::Current,
            pa: None,
            b: Color::rgb(255, 0, 0),
            pb: None,
        }));
        let encoded = postcard::to_allocvec(&normal).unwrap();
        assert_eq!(postcard::from_bytes::<Color>(&encoded).unwrap(), normal);
        assert!(!crate::depth::overflowed());
    }

    #[test]
    fn unknown_keyword_marks_declaration_unknown() {
        assert!(Style::Display(Display::Flex).is_known());
        assert!(!Style::Display(Display::Unknown(50)).is_known());
        let odd = Length {
            value: 1.0,
            unit: LengthUnit::Unknown(9),
        };
        assert!(!Style::Width(Dimension::Length(odd)).is_known());
        assert!(
            !Style::GridTemplateRows(GridTemplate::tracks([Track::Fr(1.0), Track::Length(odd)]))
                .is_known()
        );
        assert!(Style::Width(Dimension::Length(Length::px(3.0))).is_known());
    }

    #[test]
    fn direction_and_logical_properties_resolve() {
        use StyleProp as P;
        assert_eq!(crate::Direction::Ltr.code(), 0);
        assert_eq!(crate::Direction::Rtl.code(), 1);
        assert_eq!(crate::Direction::from_name("ltr"), Some(crate::Direction::Ltr));
        assert_eq!(crate::Direction::from_name("rtl"), Some(crate::Direction::Rtl));
        assert!(Style::Direction(crate::Direction::Rtl).is_known());
        assert!(!Style::Direction(crate::Direction::Unknown(9)).is_known());
        assert!(P::Direction.inherits() && P::Direction.read_by_layout() && P::Direction.affects_size());

        let pairs: &[(P, P, P)] = &[
            (P::PaddingInlineStart, P::PaddingLeft, P::PaddingRight),
            (P::PaddingInlineEnd, P::PaddingRight, P::PaddingLeft),
            (P::MarginInlineStart, P::MarginLeft, P::MarginRight),
            (P::MarginInlineEnd, P::MarginRight, P::MarginLeft),
            (P::InsetInlineStart, P::Left, P::Right),
            (P::InsetInlineEnd, P::Right, P::Left),
            (P::BorderInlineStartWidth, P::BorderLeftWidth, P::BorderRightWidth),
            (P::BorderInlineEndWidth, P::BorderRightWidth, P::BorderLeftWidth),
            (P::BorderInlineStartStyle, P::BorderLeftStyle, P::BorderRightStyle),
            (P::BorderInlineEndStyle, P::BorderRightStyle, P::BorderLeftStyle),
            (P::BorderInlineStartColor, P::BorderLeftColor, P::BorderRightColor),
            (P::BorderInlineEndColor, P::BorderRightColor, P::BorderLeftColor),
            (P::BorderStartStartRadius, P::BorderTopLeftRadius, P::BorderTopRightRadius),
            (P::BorderStartEndRadius, P::BorderTopRightRadius, P::BorderTopLeftRadius),
            (P::BorderEndStartRadius, P::BorderBottomLeftRadius, P::BorderBottomRightRadius),
            (P::BorderEndEndRadius, P::BorderBottomRightRadius, P::BorderBottomLeftRadius),
            (P::ScrollMarginInlineStart, P::ScrollMarginLeft, P::ScrollMarginRight),
            (P::ScrollMarginInlineEnd, P::ScrollMarginRight, P::ScrollMarginLeft),
            (P::ScrollPaddingInlineStart, P::ScrollPaddingLeft, P::ScrollPaddingRight),
            (P::ScrollPaddingInlineEnd, P::ScrollPaddingRight, P::ScrollPaddingLeft),
        ];
        assert_eq!(
            P::ALL.iter().filter(|p| p.is_logical()).count(),
            pairs.len()
        );
        for &(logical, ltr, rtl) in pairs {
            assert!(logical.is_logical(), "{logical:?}");
            assert!(!ltr.is_logical() && !rtl.is_logical());
            assert_eq!(logical.to_physical(false), ltr, "{logical:?} ltr");
            assert_eq!(logical.to_physical(true), rtl, "{logical:?} rtl");
        }

        // `resolve_logical` covers concrete logical variants and polymorphic variants.
        let lp = LengthPercentage::Length(Length::px(12.0));
        assert_eq!(
            Style::LogicalLengthPercentage(P::PaddingInlineStart, lp).resolve_logical(true),
            Style::PaddingRight(lp)
        );
        assert_eq!(
            Style::LogicalDimension(P::InsetInlineEnd, Dimension::Length(Length::px(4.0)))
                .resolve_logical(true),
            Style::Left(Dimension::Length(Length::px(4.0)))
        );
        assert_eq!(
            Style::LogicalLength(P::BorderStartStartRadius, Length::px(8.0)).resolve_logical(true),
            Style::BorderTopRightRadius(Length::px(8.0))
        );
        assert_eq!(
            Style::LogicalLineStyle(P::BorderInlineStartStyle, crate::LineStyle::Solid)
                .resolve_logical(true),
            Style::BorderRightStyle(crate::LineStyle::Solid)
        );
        assert_eq!(
            Style::LogicalColor(P::BorderInlineEndColor, Color::rgb(1, 2, 3)).resolve_logical(true),
            Style::BorderLeftColor(Color::rgb(1, 2, 3))
        );
        assert_eq!(
            Style::Calc(P::PaddingInlineStart, Calc::px(6.0)).resolve_logical(true),
            Style::Calc(P::PaddingRight, Calc::px(6.0))
        );
        assert_eq!(
            Style::Radius(P::BorderEndEndRadius, lp, lp).resolve_logical(true),
            Style::Radius(P::BorderBottomLeftRadius, lp, lp)
        );
        assert_eq!(
            Style::Wide(P::MarginInlineStart, CssWide::Initial).resolve_logical(true),
            Style::Wide(P::MarginRight, CssWide::Initial)
        );
        assert_eq!(
            Style::Pending {
                prop: P::PaddingInlineStart,
                from: "padding-inline-start".into(),
                value: vec![],
            }
            .resolve_logical(true),
            Style::Pending {
                prop: P::PaddingRight,
                from: "padding-inline-start".into(),
                value: vec![],
            }
        );
        let tp = Style::TransitionProperty(vec![
            TransitionTarget::Prop(P::PaddingInlineStart),
            TransitionTarget::All,
        ]);
        assert!(tp.has_logical());
        assert_eq!(
            tp.resolve_logical(true),
            Style::TransitionProperty(vec![
                TransitionTarget::Prop(P::PaddingRight),
                TransitionTarget::All,
            ])
        );
    }
}
