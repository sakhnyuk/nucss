//! Backgrounds and masks (CSS Backgrounds 3, CSS Images 3/4, CSS Masking 1): the declared layers and their longhands. The core resolves their geometry after layout
//! into the `Layers` the host draws.

use serde::{Deserialize, Serialize};

use crate::{Color, ColorSpace, HueMethod, Length, LengthPercentage};

/// What one layer of `background-image` or `mask-image` is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Image {
    /// `none`: the layer draws nothing (it still takes its place in the lists).
    None,
    /// `url()`: the file, relative to the crate's manifest once compiled (as written in a
    /// reactive value); the core finds it in `StyleSheet::images`.
    Url(String),
    /// `image-set()`: candidates and their resolutions (`2x` is 2); the core takes the one for
    /// the display's scale.
    Set(Vec<(String, f32)>),
    Gradient(Box<Gradient>),
}

/// A gradient: its kind, its stops, how it interpolates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    pub kind: GradientKind,
    pub repeating: bool,
    /// The interpolation space: the written `in`, else Oklab — sRGB when every stop is a color
    /// of the legacy syntax (CSS Color 4 §12.1).
    pub space: ColorSpace,
    pub hue: HueMethod,
    pub stops: Vec<StopItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum GradientKind {
    Linear(LinearDir),
    Radial {
        circle: bool,
        size: RadialSize,
        at: Position,
    },
    Conic {
        /// Degrees clockwise from up.
        from: f32,
        at: Position,
    },
}

/// The direction of a linear gradient.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum LinearDir {
    /// Degrees clockwise from up: `to bottom` is 180.
    Angle(f32),
    /// `to <corner>`: `x` 1 right, -1 left; `y` 1 bottom, -1 top (the angle depends on the box).
    Corner { x: i8, y: i8 },
}

/// The ending shape's size of a radial gradient.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum RadialSize {
    ClosestSide,
    FarthestSide,
    ClosestCorner,
    FarthestCorner,
    /// A circle's radius.
    Circle(Length),
    /// An ellipse's radii, percentages of the box.
    Ellipse(LengthPercentage, LengthPercentage),
}

/// A position: `left 10px top 20%`, `center`, `75% 50%`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub x: PositionAxis,
    pub y: PositionAxis,
}

impl Position {
    pub const CENTER: Position = Position {
        x: PositionAxis::CENTER,
        y: PositionAxis::CENTER,
    };
    pub const START: Position = Position {
        x: PositionAxis::START,
        y: PositionAxis::START,
    };
}

/// One axis of a position: an offset from its start edge, or from its end (`right 10px`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PositionAxis {
    pub from_end: bool,
    pub offset: LengthPercentage,
}

impl PositionAxis {
    pub const START: PositionAxis = PositionAxis {
        from_end: false,
        offset: LengthPercentage::Percent(0.0),
    };
    pub const CENTER: PositionAxis = PositionAxis {
        from_end: false,
        offset: LengthPercentage::Percent(50.0),
    };
}

/// One item of a gradient's stop list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum StopItem {
    /// A color stop; `at` is none, or a position (a two-position stop is two stops).
    Color { color: Color, at: Option<StopPos> },
    /// A color hint: where the two colors around it are half-way.
    Hint(StopPos),
}

/// A stop's position: along the gradient line (linear), the ray (radial), the turn (conic).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum StopPos {
    Percent(f32),
    Length(Length),
    /// Degrees (conic).
    Angle(f32),
}

/// One item of `background-size` / `mask-size`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum BgSize {
    Cover,
    Contain,
    /// Width and height, each a length, a percentage of the positioning area, or `auto`.
    Explicit(crate::Dimension, crate::Dimension),
}

impl BgSize {
    pub const AUTO: BgSize = BgSize::Explicit(crate::Dimension::Auto, crate::Dimension::Auto);
}

code_enum! {
    /// One axis of `background-repeat` / `mask-repeat`.
    pub enum BgRepeat: u8 {
        Repeat = 0 => "repeat",
        Space = 1 => "space",
        Round = 2 => "round",
        NoRepeat = 3 => "no-repeat",
    }
}

code_enum! {
    /// `background-origin`, `background-clip`, the masks' too.
    pub enum BgBox: u8 {
        BorderBox = 0 => "border-box",
        PaddingBox = 1 => "padding-box",
        ContentBox = 2 => "content-box",
        /// `background-clip: text`: the glyphs of a text.
        Text = 3 => "text",
        /// A mask's `no-clip`.
        NoClip = 4 => "no-clip",
    }
}

code_enum! {
    /// `background-attachment`. A native view has no viewport its background stays fixed to:
    /// `fixed` is drawn as `scroll` (iOS Safari does the same), `Differs`.
    pub enum BgAttachment: u8 {
        Scroll = 0 => "scroll",
        Fixed = 1 => "fixed",
        Local = 2 => "local",
    }
}

code_enum! {
    /// `mask-mode`.
    pub enum MaskMode: u8 {
        MatchSource = 0 => "match-source",
        Alpha = 1 => "alpha",
        Luminance = 2 => "luminance",
    }
}

code_enum! {
    /// `mask-composite`.
    pub enum MaskComposite: u8 {
        Add = 0 => "add",
        Subtract = 1 => "subtract",
        Intersect = 2 => "intersect",
        Exclude = 3 => "exclude",
    }
}

/// An image file of the stylesheet: what its `url()` names, the resolution it is drawn
/// at, and its intrinsic size in pt (its pixels over `scale`), read when it is compiled. Its
/// index in `StyleSheet::images` is its index in the app's image table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageInfo {
    pub path: String,
    /// The `x` of its `image-set()` candidate; 1 for a plain `url()`.
    pub scale: f32,
    pub width: f32,
    pub height: f32,
    /// Width over height when the file has a ratio and no size (an SVG with only a `viewBox`):
    /// `width` and `height` are 0 then (CSS Images 3 §5.3). 0 for none.
    pub ratio: f32,
}

impl Image {
    /// The files the layer names and their resolutions.
    pub fn files(&self) -> Vec<(&str, f32)> {
        match self {
            Image::Url(p) => vec![(p.as_str(), 1.0)],
            Image::Set(c) => c.iter().map(|(p, x)| (p.as_str(), *x)).collect(),
            _ => Vec::new(),
        }
    }

    /// The same, to resolve the files against the stylesheet's directory.
    pub fn files_mut(&mut self) -> Vec<&mut String> {
        match self {
            Image::Url(p) => vec![p],
            Image::Set(c) => c.iter_mut().map(|(p, _)| p).collect(),
            _ => Vec::new(),
        }
    }
}

impl Gradient {
    /// The most stops of one gradient.
    pub const MAX_STOPS: usize = 1024;

    pub fn is_known(&self) -> bool {
        let fin = |v: f32| v.is_finite();
        let pos = |p: &StopPos| match p {
            StopPos::Percent(v) | StopPos::Angle(v) => fin(*v),
            StopPos::Length(l) => l.unit.is_known() && fin(l.value),
        };
        let kind = match &self.kind {
            GradientKind::Linear(LinearDir::Angle(a)) => fin(*a),
            GradientKind::Linear(LinearDir::Corner { .. }) => true,
            GradientKind::Radial { .. } => true,
            GradientKind::Conic { from, .. } => fin(*from),
        };
        kind && self.space.is_known()
            && self.stops.len() >= 2
            && self.stops.len() <= Self::MAX_STOPS
            && self.stops.iter().all(|s| match s {
                StopItem::Color { color, at } => color.is_known() && at.as_ref().is_none_or(pos),
                StopItem::Hint(p) => pos(p),
            })
    }
}
