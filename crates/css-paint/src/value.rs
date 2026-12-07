//! The computed visual values a host receives: [`StyleValue`] and every type inside it. Lengths
//! are in pt; roles stay roles.

use std::sync::Arc;

pub use css_schema::{ChannelFn, ChannelOp, ColorModel};
use css_schema::{
    Color, ColorRole, ColorScheme, ColorSpace, Contrast, FontGeneric, HueMethod, Material,
    TextStyle,
};

/// The most items of a list a style value counts with a `u8` — shadows, transform functions,
/// layers, filters, numbers, tags, lengths.
pub const MAX_LIST: usize = 255;
/// A computed visual style value: lengths in pt, roles kept as roles.
#[derive(Clone, Debug, PartialEq)]
pub enum StyleValue {
    /// Reset to the platform default.
    Null,
    /// A length in pt, an opacity, or a numeric font weight.
    Number(f32),
    /// `line-clamp`; 0 is no limit.
    Int(i32),
    /// A keyword code: `TextAlign` for `text-align`.
    Keyword(u16),
    /// An sRGB color with straight alpha.
    Rgba {
        r: u8,
        g: u8,
        b: u8,
        a: u8,
    },
    ColorRole(ColorRole),
    /// "As this text style": `font-size` and `font-weight`.
    TextStyle(TextStyle),
    /// `transform`, lengths in pt (tag 7).
    Transform(TransformValue),
    /// A color for each appearance (tag 8, П1): the host picks the one of its
    /// current color scheme and contrast, as it resolves a role.
    ColorSet(ColorSet),
    /// A multiple of the view's own font size (tag 9): a `line-height` given as a number, a
    /// `letter-spacing` in `em` under a text style, whose size only the host knows.
    Em(f32),
    /// Two lengths in pt (tag 10): the horizontal and the vertical radius of a corner whose
    /// radii differ.
    Pair(f32, f32),
    /// `box-shadow` (tag 11): at most [`css_schema::Limits::MAX_SHADOWS`] shadows, the first
    /// on top; empty is `none`.
    Shadows(Arc<[Shadow]>),
    /// `font-family` (tag 12): at most [`css_schema::Limits::MAX_FAMILIES`] families; the host
    /// takes the first it has.
    Families(Arc<[Family]>),
    /// A color outside sRGB (tag 13): display-p3, gamma-encoded, 0–1, straight alpha.
    P3([f32; 4]),
    /// `color-mix()` a host evaluates (tag 14).
    Mix(Arc<ColorMix>),
    /// A relative color a host evaluates (tag 15).
    From(Arc<ColorFrom>),
    /// `background-image`, `mask-image` (tag 16): the layers, the first on top.
    Layers(Arc<[Layer]>),
    /// `transform`, `translate`, `rotate`, `scale` (tag 17): the functions in order;
    /// empty is the identity.
    Transform3(Arc<[Transform3Fn]>),
    /// Numbers in pt (tag 18): `transform-origin`, `perspective-origin`, `text-indent`.
    Numbers(Arc<[f32]>),
    /// `clip-path` (tag 19).
    Path(Arc<PathValue>),
    /// `font-feature-settings`, `font-variation-settings` (tag 20): OpenType tags, each
    /// four ASCII bytes, and their values.
    TagValues(Arc<[([u8; 4], f32)]>),
    /// Lengths a host resolves (tag 21): `object-position`.
    Lengths(Arc<[LengthValue]>),
    /// `filter`, `backdrop-filter` (tag 22).
    Filters(Arc<[Filter]>),
    /// A part's own styles (tag 23): `::placeholder` of a text field (style 194). Records as a
    /// node's (style codes in ascending order, each once), none nested; empty is none.
    Records(Arc<[(css_schema::StyleProp, StyleValue)]>),
    /// The styled runs of a text (tag 24, style 195): its nested texts, as ranges of its string.
    Runs(Arc<Runs>),
}

/// The styled runs of a text ([`StyleValue::Runs`]).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Runs {
    /// [`Runs::TOUCHES`]: a run can be pressed, or a rule reads `:active` on one.
    pub flags: u8,
    /// Properties a run declares that a run doesn't take (a box's, a paragraph's): a debug build
    /// reports them. At most [`MAX_LIST`].
    pub dropped: Vec<css_schema::StyleProp>,
    /// The pieces of the string styled otherwise than the text itself, in string order, none
    /// overlapping. At most [`Runs::MAX_SPANS`].
    pub spans: Vec<RunSpan>,
}

impl Runs {
    /// The text takes touches for its runs.
    pub const TOUCHES: u8 = 1;
    /// The most spans a text sends.
    pub const MAX_SPANS: usize = u16::MAX as usize;
}

/// A piece of a text's string and the styles that differ there from the text's own.
#[derive(Clone, Debug, PartialEq)]
pub struct RunSpan {
    /// The piece, in UTF-16 units of the text's source string (before `text-transform`).
    pub start: u32,
    pub end: u32,
    /// As a node's records: style codes in ascending order, each once, none nested. `Null` is
    /// "as the label itself", over a style the text sets.
    pub styles: Vec<(css_schema::StyleProp, StyleValue)>,
}

impl StyleValue {
    /// A color as a style value: tags 4, 5, 13, 14 or 15.
    pub fn from_color(c: HostColor) -> Self {
        match c {
            HostColor::Rgba { r, g, b, a } => StyleValue::Rgba { r, g, b, a },
            HostColor::Role(r) => StyleValue::ColorRole(r),
            HostColor::P3(v) => StyleValue::P3(v),
            HostColor::Mix(m) => StyleValue::Mix(m),
            HostColor::From(f) => StyleValue::From(f),
        }
    }

    /// The color of a style value that is one (not a `ColorSet`).
    pub fn as_color(&self) -> Option<HostColor> {
        Some(match self {
            StyleValue::Rgba { r, g, b, a } => HostColor::Rgba {
                r: *r,
                g: *g,
                b: *b,
                a: *a,
            },
            StyleValue::ColorRole(r) => HostColor::Role(*r),
            StyleValue::P3(v) => HostColor::P3(*v),
            StyleValue::Mix(m) => HostColor::Mix(m.clone()),
            StyleValue::From(f) => HostColor::From(f.clone()),
            _ => return None,
        })
    }
}

/// One shadow of a computed `box-shadow` or `text-shadow`: lengths in pt.
#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    /// Drawn inside the padding edge instead of outside the border edge.
    pub inset: bool,
    pub color: ShadowColor,
}

/// The color of a shadow: one color, or a color per appearance, which the host picks as it
/// picks a `ColorSet` style.
pub type ShadowColor = ColorValue;

/// One family of a computed `font-family`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    /// A generic family: the platform's own font of that kind.
    Generic(FontGeneric),
    /// A family by the name CSS uses: a face the app registered (`@font-face`), else a font
    /// of the platform.
    Named(Arc<str>),
}

impl Family {
    /// Kind codes in the buffer.
    pub const GENERIC: u8 = 0;
    pub const NAMED: u8 = 1;
}

impl StyleValue {
    /// `box-shadow`, `text-shadow`; `None` if there are more shadows than a value may hold
    /// ([`MAX_LIST`]).
    pub fn shadows(shadows: &[Shadow]) -> Option<Self> {
        (shadows.len() <= MAX_LIST).then(|| StyleValue::Shadows(shadows.into()))
    }

    /// `font-family`; `None` if there are more families than a value may hold.
    pub fn families(families: &[Family]) -> Option<Self> {
        (families.len() <= css_schema::Limits::MAX_FAMILIES)
            .then(|| StyleValue::Families(families.into()))
    }
}

/// One function of a computed `transform`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TransformFn {
    /// `x`, `y` in pt.
    Translate(f32, f32),
    Scale(f32, f32),
    /// Degrees.
    Rotate(f32),
}

impl TransformFn {
    /// The op code in the buffer.
    pub const fn code(self) -> u8 {
        match self {
            TransformFn::Translate(..) => 0,
            TransformFn::Scale(..) => 1,
            TransformFn::Rotate(_) => 2,
        }
    }

    /// `(a, b)` in the buffer.
    pub const fn args(self) -> (f32, f32) {
        match self {
            TransformFn::Translate(x, y) | TransformFn::Scale(x, y) => (x, y),
            TransformFn::Rotate(a) => (a, 0.0),
        }
    }

    /// From the buffer; `None` for an op this version doesn't know.
    pub const fn from_parts(op: u8, a: f32, b: f32) -> Option<Self> {
        match op {
            0 => Some(TransformFn::Translate(a, b)),
            1 => Some(TransformFn::Scale(a, b)),
            2 => Some(TransformFn::Rotate(a)),
            _ => None,
        }
    }
}

/// A computed `transform`: up to [`css_schema::Transform::MAX_OPS`] functions in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransformValue {
    len: u8,
    ops: [TransformFn; css_schema::Transform::MAX_OPS],
}

impl TransformValue {
    /// The functions; `None` if there are more than [`css_schema::Transform::MAX_OPS`].
    pub fn new(fns: &[TransformFn]) -> Option<Self> {
        let mut ops = [TransformFn::Scale(1.0, 1.0); css_schema::Transform::MAX_OPS];
        if fns.len() > ops.len() {
            return None;
        }
        ops[..fns.len()].copy_from_slice(fns);
        Some(TransformValue {
            len: u8::try_from(fns.len()).ok()?,
            ops,
        })
    }

    /// The functions in order.
    pub fn ops(&self) -> &[TransformFn] {
        &self.ops[..usize::from(self.len)]
    }
}

/// The appearances a [`ColorSet`] distinguishes: two schemes × three contrasts.
pub const APPEARANCES: usize = 6;

/// A color per appearance: index `scheme × 3 + contrast` (light 0, dark 1; no-preference 0,
/// more 1, less 2). nucss computes in one appearance and never builds one; the type stays
/// so that every tag of the wire round-trips. An entry is any color but another set. Shared: a style value
/// stays small (a set of six colors inline made every `StyleValue` 144 bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct ColorSet(pub Arc<[HostColor; APPEARANCES]>);

/// The "any" code of a [`ColorSet`] entry's scheme or contrast.
pub const ANY: u8 = 255;

impl ColorSet {
    /// The index of an appearance.
    pub const fn index(scheme: ColorScheme, contrast: Contrast) -> usize {
        let s = match scheme {
            ColorScheme::Dark => 1,
            _ => 0,
        };
        let c = match contrast {
            Contrast::More => 1,
            Contrast::Less => 2,
            _ => 0,
        };
        s * 3 + c
    }

    /// A set of colors, one per appearance.
    pub fn new(colors: [HostColor; APPEARANCES]) -> Self {
        ColorSet(Arc::new(colors))
    }

    /// A set of computed colors (sRGB or roles).
    pub fn of(colors: [Color; APPEARANCES]) -> Self {
        ColorSet::new(colors.map(HostColor::from))
    }

    /// The color under an appearance.
    pub fn get(&self, scheme: ColorScheme, contrast: Contrast) -> HostColor {
        self.0[Self::index(scheme, contrast)].clone()
    }

    /// Visits the canonical entries `(scheme, contrast, color)` in buffer order without cloning:
    /// the default `(ANY, ANY)`; then `dark` alone when only the scheme matters, `more` / `less`
    /// alone when only the contrast does, otherwise each exact appearance that differs from the
    /// default.
    pub fn for_each_entry(&self, mut f: impl FnMut(u8, u8, &HostColor)) {
        let v = &self.0;
        let d = &v[0];
        f(ANY, ANY, d);
        let by_scheme = (0..APPEARANCES).all(|i| v[i] == v[i - i % 3]);
        let by_contrast = (0..APPEARANCES).all(|i| v[i] == v[i % 3]);
        if by_scheme {
            if v[3] != *d {
                f(1, ANY, &v[3]);
            }
        } else if by_contrast {
            for c in 1..3u8 {
                if v[usize::from(c)] != *d {
                    f(ANY, c, &v[usize::from(c)]);
                }
            }
        } else {
            for (i, color) in v.iter().enumerate().skip(1) {
                if color != d {
                    let i = u8::try_from(i).unwrap_or(0);
                    f(i / 3, i % 3, color);
                }
            }
        }
    }

    /// The canonical entries `(scheme, contrast, color)` of the buffer and of the text form
    ///: the default (any, any); then `dark` alone when only the scheme matters,
    /// `more` / `less` alone when only the contrast does, otherwise each exact appearance that
    /// differs from the default.
    pub fn entries(&self) -> Vec<(u8, u8, HostColor)> {
        let mut out = Vec::with_capacity(APPEARANCES);
        self.for_each_entry(|s, c, color| out.push((s, c, color.clone())));
        out
    }

    /// The colors given by entries in order, the last match winning; `None` when the first
    /// entry is not (any, any). An entry with a code this version doesn't know matches nothing.
    pub fn from_entries(entries: &[(u8, u8, HostColor)]) -> Option<Self> {
        let (s0, c0, d) = entries.first()?;
        if (*s0, *c0) != (ANY, ANY) {
            return None;
        }
        let mut v: [HostColor; APPEARANCES] = std::array::from_fn(|_| d.clone());
        for (s, c, color) in &entries[1..] {
            let (s, c) = (*s, *c);
            for (i, slot) in v.iter_mut().enumerate() {
                let (is, ic) = (i / 3, i % 3);
                let sm = s == ANY || usize::from(s) == is;
                let cm = c == ANY || usize::from(c) == ic;
                if sm && cm && (s == ANY || s <= 1) && (c == ANY || c <= 2) {
                    *slot = color.clone();
                }
            }
        }
        Some(ColorSet::new(v))
    }

    /// The one color, if every appearance has it.
    pub fn uniform(&self) -> Option<HostColor> {
        let d = &self.0[0];
        self.0.iter().all(|c| c == d).then(|| d.clone())
    }
}

/// The deepest a color expression nests (`Mix` and `From` inside each other): a reader skips
/// a deeper one.
pub const MAX_COLOR_DEPTH: usize = 8;

/// A color a host resolves: an sRGB color, a role, a display-p3 color, or an
/// expression over colors a host evaluates whenever it resolves the roles in it.
#[derive(Clone, Debug, PartialEq)]
pub enum HostColor {
    /// sRGB, straight alpha (tag 4).
    Rgba { r: u8, g: u8, b: u8, a: u8 },
    /// A role variable (tag 5).
    Role(ColorRole),
    /// A color outside sRGB (tag 13): display-p3, gamma-encoded, 0–1, straight alpha.
    P3([f32; 4]),
    /// `color-mix()` (tag 14).
    Mix(Arc<ColorMix>),
    /// A relative color (tag 15).
    From(Arc<ColorFrom>),
}

impl HostColor {
    /// How deep its expressions nest: 1 for a plain color.
    pub fn depth(&self) -> usize {
        match self {
            HostColor::Mix(m) => 1 + m.a.depth().max(m.b.depth()),
            HostColor::From(f) => 1 + f.origin.depth(),
            _ => 1,
        }
    }
}

impl From<css_schema::Color> for HostColor {
    /// A computed color: `currentcolor` is resolved by the core before it gets here, and is
    /// black if it ever does.
    fn from(c: css_schema::Color) -> Self {
        match c {
            css_schema::Color::Rgba { r, g, b, a } => HostColor::Rgba { r, g, b, a },
            css_schema::Color::Role(r) => HostColor::Role(r),
            _ => HostColor::Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
        }
    }
}

/// `color-mix(in <space> <hue>, a, b)` after CSS's normalization of the shares (CSS Color 5
/// §2.1): `b`'s share of the mix, 0–1, and the alpha multiplier the shares give when they add
/// up to less than 100%. The host mixes premultiplied, in `space`.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorMix {
    pub space: ColorSpace,
    pub hue: HueMethod,
    pub share: f32,
    pub alpha: f32,
    pub a: HostColor,
    pub b: HostColor,
}

/// A relative color whose origin only a host knows (`rgb(from var(--accent) r g b / 50%)`):
/// the function, the origin, and a program per channel — the three of the model, then alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorFrom {
    pub model: ColorModel,
    pub origin: HostColor,
    pub channels: [Vec<ChannelOp>; 4],
}

/// The most instructions of one channel program (the `len` is a `u8`).
pub const MAX_CHANNEL_OPS: usize = 255;

/// A color where a value may take a color per appearance: in a style, a shadow, a stop, a
/// filter (tags 4, 5, 8, 13, 14, 15).
#[derive(Clone, Debug, PartialEq)]
pub enum ColorValue {
    Color(HostColor),
    Set(ColorSet),
}

impl ColorValue {
    /// The value as a style value.
    pub fn to_style(&self) -> StyleValue {
        match self {
            ColorValue::Color(c) => StyleValue::from_color(c.clone()),
            ColorValue::Set(s) => StyleValue::ColorSet(s.clone()),
        }
    }
}

/// What a layer of `background-image` or `mask-image` draws (`Layers`).
#[derive(Clone, Debug, PartialEq)]
pub enum LayerImage {
    /// The gradient line from `(x1, y1)` to `(x2, y2)` in the tile.
    Linear { x1: f32, y1: f32, x2: f32, y2: f32 },
    /// The ending ellipse: its center and radii in the tile.
    Radial { cx: f32, cy: f32, rx: f32, ry: f32 },
    /// The center in the tile and the start angle, degrees clockwise from up.
    Conic { cx: f32, cy: f32, from: f32 },
    /// An image of the stylesheet's table (by its index).
    Image { index: u32 },
    /// A kind this version doesn't know (only from a reader: a record with it is skipped).
    Unknown(u8),
}

impl LayerImage {
    pub const LINEAR: u8 = 0;
    pub const RADIAL: u8 = 1;
    pub const CONIC: u8 = 2;
    pub const IMAGE: u8 = 3;
    /// Bit 7 of the kind: a `repeating-*` gradient.
    pub const REPEATING: u8 = 0x80;

    /// The kind code, without the repeating bit.
    pub const fn kind(&self) -> u8 {
        match self {
            LayerImage::Linear { .. } => Self::LINEAR,
            LayerImage::Radial { .. } => Self::RADIAL,
            LayerImage::Conic { .. } => Self::CONIC,
            LayerImage::Image { .. } => Self::IMAGE,
            LayerImage::Unknown(k) => *k,
        }
    }
}

/// One stop of a resolved gradient: its position on the gradient line (0 its start, 1 its
/// end; outside for a stop beyond them) and its color.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub position: f32,
    pub color: ColorValue,
}

/// One layer, resolved by the core after layout: the tile it repeats in the view's border box,
/// how, where it is clipped, how it blends and — for a mask — how it counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub image: LayerImage,
    /// A `repeating-*` gradient: the stops repeat along the line.
    pub repeating: bool,
    /// `x y w h` in pt, in the border box: the first tile.
    pub tile: [f32; 4],
    /// The space between tiles (`background-repeat: space`).
    pub spacing: [f32; 2],
    /// Per axis: `repeat` 0, `no-repeat` 1.
    pub repeat: [u8; 2],
    /// `border-box` 0, `padding-box` 1, `content-box` 2, `text` 3.
    pub clip: u8,
    /// A [`css_schema::BlendMode`] code.
    pub blend: u8,
    /// Masks: `alpha` 0, `luminance` 1.
    pub mode: u8,
    /// Masks: `add` 0, `subtract` 1, `intersect` 2, `exclude` 3.
    pub composite: u8,
    /// A gradient's interpolation space and hue method, and its stops; empty for an image.
    pub space: ColorSpace,
    pub hue: HueMethod,
    pub stops: Vec<Stop>,
}

impl Layer {
    pub const REPEAT: u8 = 0;
    pub const NO_REPEAT: u8 = 1;
    pub const CLIP_BORDER: u8 = 0;
    pub const CLIP_PADDING: u8 = 1;
    pub const CLIP_CONTENT: u8 = 2;
    pub const CLIP_TEXT: u8 = 3;
}

/// One function of a computed 3D transform (`Transform3`): lengths in pt,
/// angles in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transform3Fn {
    Translate(f32, f32, f32),
    Scale(f32, f32, f32),
    /// The axis `x y z` and the angle.
    Rotate(f32, f32, f32, f32),
    Skew(f32, f32),
    /// The distance; 0 is `none`.
    Perspective(f32),
    /// `matrix(a, b, c, d, e, f)`.
    Matrix([f32; 6]),
    /// Column-major, as CSS writes `matrix3d()`.
    Matrix3d([f32; 16]),
}

impl Transform3Fn {
    /// The op code in the buffer.
    pub const fn code(&self) -> u8 {
        match self {
            Transform3Fn::Translate(..) => 0,
            Transform3Fn::Scale(..) => 1,
            Transform3Fn::Rotate(..) => 2,
            Transform3Fn::Skew(..) => 3,
            Transform3Fn::Perspective(_) => 4,
            Transform3Fn::Matrix(_) => 5,
            Transform3Fn::Matrix3d(_) => 6,
        }
    }

    /// How many `f32` arguments an op takes; `None` for an op this version doesn't know.
    pub const fn arity(code: u8) -> Option<usize> {
        Some(match code {
            0 | 1 => 3,
            2 => 4,
            3 => 2,
            4 => 1,
            5 => 6,
            6 => 16,
            _ => return None,
        })
    }

    /// The arguments in order.
    pub fn args(&self) -> Vec<f32> {
        match *self {
            Transform3Fn::Translate(x, y, z) | Transform3Fn::Scale(x, y, z) => vec![x, y, z],
            Transform3Fn::Rotate(x, y, z, a) => vec![x, y, z, a],
            Transform3Fn::Skew(x, y) => vec![x, y],
            Transform3Fn::Perspective(d) => vec![d],
            Transform3Fn::Matrix(m) => m.to_vec(),
            Transform3Fn::Matrix3d(m) => m.to_vec(),
        }
    }

    /// Writes the arguments as little-endian `f32` bytes into `out` without allocating.
    pub fn write_args(&self, out: &mut Vec<u8>) {
        let mut put = |v: f32| out.extend_from_slice(&v.to_le_bytes());
        match *self {
            Transform3Fn::Translate(x, y, z) | Transform3Fn::Scale(x, y, z) => {
                put(x);
                put(y);
                put(z);
            }
            Transform3Fn::Rotate(x, y, z, a) => {
                put(x);
                put(y);
                put(z);
                put(a);
            }
            Transform3Fn::Skew(x, y) => {
                put(x);
                put(y);
            }
            Transform3Fn::Perspective(d) => put(d),
            Transform3Fn::Matrix(m) => {
                for v in m {
                    put(v);
                }
            }
            Transform3Fn::Matrix3d(m) => {
                for v in m {
                    put(v);
                }
            }
        }
    }

    /// From the buffer: `args` has the op's arity.
    pub fn from_parts(code: u8, a: &[f32]) -> Option<Self> {
        if Some(a.len()) != Self::arity(code) {
            return None;
        }
        Some(match code {
            0 => Transform3Fn::Translate(a[0], a[1], a[2]),
            1 => Transform3Fn::Scale(a[0], a[1], a[2]),
            2 => Transform3Fn::Rotate(a[0], a[1], a[2], a[3]),
            3 => Transform3Fn::Skew(a[0], a[1]),
            4 => Transform3Fn::Perspective(a[0]),
            5 => Transform3Fn::Matrix(a.try_into().ok()?),
            _ => Transform3Fn::Matrix3d(a.try_into().ok()?),
        })
    }
}

/// One command of a path in the view's coordinates, pt (`Path`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCmd {
    Move(f32, f32),
    Line(f32, f32),
    /// Two control points, then the end.
    Cubic([f32; 6]),
    Close,
}

impl PathCmd {
    /// The command code in the buffer.
    pub const fn code(&self) -> u8 {
        match self {
            PathCmd::Move(..) => 0,
            PathCmd::Line(..) => 1,
            PathCmd::Cubic(_) => 2,
            PathCmd::Close => 3,
        }
    }

    /// How many `f32`s a command takes; `None` for one this version doesn't know.
    pub const fn arity(code: u8) -> Option<usize> {
        Some(match code {
            0 | 1 => 2,
            2 => 6,
            3 => 0,
            _ => return None,
        })
    }
}

/// A computed `clip-path`.
#[derive(Clone, Debug, PartialEq)]
pub struct PathValue {
    /// `nonzero` (false) or `evenodd` (true).
    pub even_odd: bool,
    pub commands: Vec<PathCmd>,
}

impl PathValue {
    /// The most commands of one path.
    pub const MAX_COMMANDS: usize = 4096;
}

/// A length a host resolves, for a percentage only it can resolve (`object-position` of an
/// image it loaded): pt or a percentage (`Lengths`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LengthValue {
    Pt(f32),
    Percent(f32),
}

impl LengthValue {
    pub const PT: u8 = 0;
    pub const PERCENT: u8 = 1;
}

/// One function of a computed `filter` or `backdrop-filter` (`Filters`): lengths in pt, amounts as CSS's numbers (`grayscale(50%)` is 0.5), angles in
/// degrees.
#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
    Blur(f32),
    Brightness(f32),
    Contrast(f32),
    DropShadow {
        x: f32,
        y: f32,
        blur: f32,
        color: ColorValue,
    },
    Grayscale(f32),
    HueRotate(f32),
    Invert(f32),
    Opacity(f32),
    Saturate(f32),
    Sepia(f32),
    /// `-nuc-material(<name>[, <tint>])`: a material of the platform behind the view.
    Material {
        material: Material,
        tint: Option<ColorValue>,
    },
}

impl Filter {
    /// The op code in the buffer.
    pub const fn code(&self) -> u8 {
        match self {
            Filter::Blur(_) => 0,
            Filter::Brightness(_) => 1,
            Filter::Contrast(_) => 2,
            Filter::DropShadow { .. } => 3,
            Filter::Grayscale(_) => 4,
            Filter::HueRotate(_) => 5,
            Filter::Invert(_) => 6,
            Filter::Opacity(_) => 7,
            Filter::Saturate(_) => 8,
            Filter::Sepia(_) => 9,
            Filter::Material { .. } => 10,
        }
    }

    /// The CSS name of an op code.
    pub const fn name(code: u8) -> Option<&'static str> {
        Some(match code {
            0 => "blur",
            1 => "brightness",
            2 => "contrast",
            3 => "drop-shadow",
            4 => "grayscale",
            5 => "hue-rotate",
            6 => "invert",
            7 => "opacity",
            8 => "saturate",
            9 => "sepia",
            10 => "-nuc-material",
            _ => return None,
        })
    }

    /// The amount of a one-number function, from its code.
    pub fn amount(code: u8, v: f32) -> Option<Self> {
        Some(match code {
            0 => Filter::Blur(v),
            1 => Filter::Brightness(v),
            2 => Filter::Contrast(v),
            4 => Filter::Grayscale(v),
            5 => Filter::HueRotate(v),
            6 => Filter::Invert(v),
            7 => Filter::Opacity(v),
            8 => Filter::Saturate(v),
            9 => Filter::Sepia(v),
            _ => return None,
        })
    }

    /// The amount of a one-number function.
    pub const fn number(&self) -> Option<f32> {
        match *self {
            Filter::Blur(v)
            | Filter::Brightness(v)
            | Filter::Contrast(v)
            | Filter::Grayscale(v)
            | Filter::HueRotate(v)
            | Filter::Invert(v)
            | Filter::Opacity(v)
            | Filter::Saturate(v)
            | Filter::Sepia(v) => Some(v),
            _ => None,
        }
    }
}
