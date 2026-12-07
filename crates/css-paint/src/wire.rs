//! The wire encoding of style values and of a node's style changes.
//!
//! # The changes buffer ([`encode`])
//!
//! A sequence of records with no header, count or padding, all integers and floats
//! little-endian, nothing aligned:
//!
//! ```text
//! changes = record*
//! record  = style:u16 value:StyleValue
//! ```
//!
//! `style` is the `css_schema::StyleProp` code. `value` is one style value ([`write_style_value`],
//! below): a tag `u8` and its payload, which the hosts' readers (`WireValues.swift`,
//! `WireValues.kt`) read. Records are in
//! ascending `style` order, each style at most once; `Null` (tag 0) resets the style to the
//! platform default. The buffer ends after the last record: a reader reads records until no
//! bytes are left. A value has no length prefix, so an unknown tag can't be skipped: the engine
//! and the host are built together, and a reader stops at one.

use std::fmt;
use std::sync::Arc;

use css_schema::{ColorRole, ColorSpace, FontGeneric, HueMethod, Material, StyleProp, TextStyle};

use crate::value::{
    APPEARANCES, ChannelFn, ChannelOp, ColorFrom, ColorMix, ColorModel, ColorSet, ColorValue,
    Family, Filter, HostColor, Layer, LayerImage, LengthValue, MAX_CHANNEL_OPS, MAX_COLOR_DEPTH,
    MAX_LIST, PathCmd, PathValue, Shadow, Stop, StyleValue, Transform3Fn, TransformFn,
    TransformValue,
};

/// Tags of [`StyleValue`]s in the buffer.
pub mod style_tag {
    pub const NULL: u8 = 0;
    pub const NUMBER: u8 = 1;
    pub const INT: u8 = 2;
    pub const KEYWORD: u8 = 3;
    pub const RGBA: u8 = 4;
    pub const COLOR_ROLE: u8 = 5;
    pub const TEXT_STYLE: u8 = 6;
    pub const TRANSFORM: u8 = 7;
    pub const COLOR_SET: u8 = 8;
    pub const EM: u8 = 9;
    pub const PAIR: u8 = 10;
    pub const SHADOWS: u8 = 11;
    pub const FAMILIES: u8 = 12;
    pub const P3: u8 = 13;
    pub const MIX: u8 = 14;
    pub const FROM: u8 = 15;
    pub const LAYERS: u8 = 16;
    pub const TRANSFORM3: u8 = 17;
    pub const NUMBERS: u8 = 18;
    pub const PATH: u8 = 19;
    pub const TAG_VALUES: u8 = 20;
    pub const LENGTHS: u8 = 21;
    pub const FILTERS: u8 = 22;
    pub const RECORDS: u8 = 23;
    pub const RUNS: u8 = 24;
    /// `(tag, name)` of every tag, in order.
    pub const ALL: [(u8, &str); 25] = [
        (NULL, "null"),
        (NUMBER, "number"),
        (INT, "int"),
        (KEYWORD, "keyword"),
        (RGBA, "rgba"),
        (COLOR_ROLE, "color-role"),
        (TEXT_STYLE, "text-style"),
        (TRANSFORM, "transform"),
        (COLOR_SET, "color-set"),
        (EM, "em"),
        (PAIR, "pair"),
        (SHADOWS, "shadows"),
        (FAMILIES, "families"),
        (P3, "p3"),
        (MIX, "mix"),
        (FROM, "from"),
        (LAYERS, "layers"),
        (TRANSFORM3, "transform3"),
        (NUMBERS, "numbers"),
        (PATH, "path"),
        (TAG_VALUES, "tag-values"),
        (LENGTHS, "lengths"),
        (FILTERS, "filters"),
        (RECORDS, "records"),
        (RUNS, "runs"),
    ];
}

/// Why a buffer was rejected. `offset` is where the problem was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferError {
    BadMagic,
    UnsupportedVersion(u16),
    ReservedFlags(u16),
    Truncated {
        offset: usize,
    },
    LengthMismatch {
        offset: usize,
    },
    CountMismatch {
        offset: usize,
    },
    RecordTooShort {
        offset: usize,
    },
    InvalidUtf8 {
        offset: usize,
    },
    InvalidBool {
        offset: usize,
    },
    TooDeep {
        offset: usize,
    },
    /// An unknown value tag where nothing bounds the value (a measurement request or an event
    /// payload); inside a record an unknown tag skips the record instead.
    UnknownTag {
        offset: usize,
    },
}

impl BufferError {
    /// The error class, as golden vectors name it (`BadMagic`, …).
    pub fn class(self) -> &'static str {
        match self {
            BufferError::BadMagic => "BadMagic",
            BufferError::UnsupportedVersion(_) => "UnsupportedVersion",
            BufferError::ReservedFlags(_) => "ReservedFlags",
            BufferError::Truncated { .. } => "Truncated",
            BufferError::LengthMismatch { .. } => "LengthMismatch",
            BufferError::CountMismatch { .. } => "CountMismatch",
            BufferError::RecordTooShort { .. } => "RecordTooShort",
            BufferError::InvalidUtf8 { .. } => "InvalidUtf8",
            BufferError::InvalidBool { .. } => "InvalidBool",
            BufferError::TooDeep { .. } => "TooDeep",
            BufferError::UnknownTag { .. } => "UnknownTag",
        }
    }
}

impl fmt::Display for BufferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for BufferError {}

fn len_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn put_u8(out: &mut Vec<u8>, v: u8) {
    out.push(v);
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    put_u32(out, len_u32(s.len()));
    out.extend_from_slice(s.as_bytes());
}

/// A color (tags 4, 5, 13, 14, 15).
fn write_color(out: &mut Vec<u8>, color: &HostColor) {
    match color {
        &HostColor::Rgba { r, g, b, a } => {
            put_u8(out, style_tag::RGBA);
            out.extend_from_slice(&[r, g, b, a]);
        }
        HostColor::Role(role) => {
            put_u8(out, style_tag::COLOR_ROLE);
            put_u16(out, role.code());
        }
        HostColor::P3(v) => {
            put_u8(out, style_tag::P3);
            for c in v {
                put_f32(out, *c);
            }
        }
        HostColor::Mix(m) => {
            put_u8(out, style_tag::MIX);
            put_u8(out, m.space.code());
            put_u8(out, m.hue.code());
            put_f32(out, m.share);
            put_f32(out, m.alpha);
            write_color(out, &m.a);
            write_color(out, &m.b);
        }
        HostColor::From(f) => {
            put_u8(out, style_tag::FROM);
            put_u8(out, f.model.code());
            write_color(out, &f.origin);
            for program in &f.channels {
                put_u8(out, u8::try_from(program.len()).unwrap_or(u8::MAX));
                for op in program.iter().take(MAX_CHANNEL_OPS) {
                    match *op {
                        ChannelOp::Channel(i) => {
                            put_u8(out, 0);
                            put_u8(out, i);
                        }
                        ChannelOp::Number(v) => {
                            put_u8(out, 1);
                            put_f32(out, v.0);
                        }
                        ChannelOp::Apply(f) => put_u8(out, f.code()),
                    }
                }
            }
        }
    }
}

/// A color or a color per appearance (tags 4, 5, 8, 13, 14, 15).
fn write_color_value(out: &mut Vec<u8>, color: &ColorValue) {
    match color {
        ColorValue::Color(c) => write_color(out, c),
        ColorValue::Set(set) => write_color_set(out, set),
    }
}

fn write_color_set(out: &mut Vec<u8>, set: &ColorSet) {
    put_u8(out, style_tag::COLOR_SET);
    let count_at = out.len();
    put_u8(out, 0);
    let mut count = 0u8;
    set.for_each_entry(|scheme, contrast, color| {
        count += 1;
        put_u8(out, scheme);
        put_u8(out, contrast);
        write_color(out, color);
    });
    out[count_at] = count;
}

/// A `u8` count of a list, the list cut at [`MAX_LIST`].
///
/// `text-indent` expressions are bounded when computed; the cut remains so any other
/// caller-built expression or list longer than `MAX_LIST` stays within the wire's `u8` count.
fn put_count(out: &mut Vec<u8>, n: usize) -> usize {
    let n = n.min(MAX_LIST);
    put_u8(out, u8::try_from(n).unwrap_or(u8::MAX));
    n
}

fn write_layer(out: &mut Vec<u8>, l: &Layer) {
    let repeating = if l.repeating {
        LayerImage::REPEATING
    } else {
        0
    };
    put_u8(out, l.image.kind() | repeating);
    for v in l.tile.iter().chain(&l.spacing) {
        put_f32(out, *v);
    }
    for v in [
        l.repeat[0],
        l.repeat[1],
        l.clip,
        l.blend,
        l.mode,
        l.composite,
    ] {
        put_u8(out, v);
    }
    match l.image {
        LayerImage::Linear { x1, y1, x2, y2 } => [x1, y1, x2, y2].map(|v| put_f32(out, v)).len(),
        LayerImage::Radial { cx, cy, rx, ry } => [cx, cy, rx, ry].map(|v| put_f32(out, v)).len(),
        LayerImage::Conic { cx, cy, from } => [cx, cy, from].map(|v| put_f32(out, v)).len(),
        LayerImage::Image { index } => {
            put_u32(out, index);
            return;
        }
        LayerImage::Unknown(_) => return,
    };
    put_u8(out, l.space.code());
    put_u8(out, l.hue.code());
    put_u16(out, u16::try_from(l.stops.len()).unwrap_or(u16::MAX));
    for stop in l.stops.iter().take(usize::from(u16::MAX)) {
        put_f32(out, stop.position);
        write_color_value(out, &stop.color);
    }
}

fn write_filter(out: &mut Vec<u8>, f: &Filter) {
    put_u8(out, f.code());
    match f {
        Filter::DropShadow { x, y, blur, color } => {
            for v in [*x, *y, *blur] {
                put_f32(out, v);
            }
            write_color_value(out, color);
        }
        Filter::Material { material, tint } => {
            put_u8(out, material.code());
            put_u8(out, u8::from(tint.is_some()));
            if let Some(t) = tint {
                write_color_value(out, t);
            }
        }
        f => put_f32(out, f.number().unwrap_or(0.0)),
    }
}

/// Appends a style value in the buffer encoding.
pub fn write_style_value(out: &mut Vec<u8>, v: &StyleValue) {
    match v {
        StyleValue::Null => put_u8(out, style_tag::NULL),
        StyleValue::Number(n) => {
            put_u8(out, style_tag::NUMBER);
            put_f32(out, *n);
        }
        StyleValue::Int(i) => {
            put_u8(out, style_tag::INT);
            out.extend_from_slice(&i.to_le_bytes());
        }
        StyleValue::Keyword(k) => {
            put_u8(out, style_tag::KEYWORD);
            put_u16(out, *k);
        }
        &StyleValue::Rgba { r, g, b, a } => write_color(out, &HostColor::Rgba { r, g, b, a }),
        StyleValue::ColorRole(r) => write_color(out, &HostColor::Role(*r)),
        StyleValue::P3(v) => write_color(out, &HostColor::P3(*v)),
        StyleValue::Mix(m) => write_color(out, &HostColor::Mix(m.clone())),
        StyleValue::From(f) => write_color(out, &HostColor::From(f.clone())),
        StyleValue::Layers(layers) => {
            put_u8(out, style_tag::LAYERS);
            let n = put_count(out, layers.len());
            for l in &layers[..n] {
                write_layer(out, l);
            }
        }
        StyleValue::Transform3(fns) => {
            put_u8(out, style_tag::TRANSFORM3);
            let n = put_count(out, fns.len());
            for f in &fns[..n] {
                put_u8(out, f.code());
                f.write_args(out);
            }
        }
        StyleValue::Numbers(vs) => {
            debug_assert!(
                !(vs.len() > MAX_LIST && vs.get(3) == Some(&2.0)),
                "text-indent expression exceeds MAX_LIST ({})",
                vs.len()
            );
            put_u8(out, style_tag::NUMBERS);
            let n = put_count(out, vs.len());
            for v in &vs[..n] {
                put_f32(out, *v);
            }
        }
        StyleValue::Path(path) => {
            put_u8(out, style_tag::PATH);
            put_u8(out, u8::from(path.even_odd));
            let n = path.commands.len().min(PathValue::MAX_COMMANDS);
            put_u16(out, u16::try_from(n).unwrap_or(u16::MAX));
            for cmd in &path.commands[..n] {
                put_u8(out, cmd.code());
                let args: &[f32] = match cmd {
                    PathCmd::Move(x, y) | PathCmd::Line(x, y) => &[*x, *y],
                    PathCmd::Cubic(c) => c,
                    PathCmd::Close => &[],
                };
                for a in args {
                    put_f32(out, *a);
                }
            }
        }
        StyleValue::TagValues(tags) => {
            put_u8(out, style_tag::TAG_VALUES);
            let n = put_count(out, tags.len());
            for (tag, v) in &tags[..n] {
                out.extend_from_slice(tag);
                put_f32(out, *v);
            }
        }
        StyleValue::Lengths(ls) => {
            put_u8(out, style_tag::LENGTHS);
            let n = put_count(out, ls.len());
            for l in &ls[..n] {
                let (k, v) = match *l {
                    LengthValue::Pt(v) => (LengthValue::PT, v),
                    LengthValue::Percent(v) => (LengthValue::PERCENT, v),
                };
                put_u8(out, k);
                put_f32(out, v);
            }
        }
        StyleValue::Filters(fs) => {
            put_u8(out, style_tag::FILTERS);
            let n = put_count(out, fs.len());
            for f in &fs[..n] {
                write_filter(out, f);
            }
        }
        StyleValue::Records(rs) => {
            put_u8(out, style_tag::RECORDS);
            // A record inside a part is never a part's: a nested one is left out.
            let is_flat = |(_, v): &&(StyleProp, StyleValue)| {
                !matches!(v, StyleValue::Records(_) | StyleValue::Runs(_))
            };
            let n = put_count(out, rs.iter().filter(is_flat).count());
            for (p, v) in rs.iter().filter(is_flat).take(n) {
                put_u16(out, p.code());
                write_style_value(out, v);
            }
        }
        StyleValue::Runs(runs) => {
            // flags:u8 dropped:u8 (style:u16)* spans:u16 (start:u32 end:u32 styles:u8 record*)*
            put_u8(out, style_tag::RUNS);
            put_u8(out, runs.flags);
            let n = put_count(out, runs.dropped.len());
            for p in &runs.dropped[..n] {
                put_u16(out, p.code());
            }
            let n = runs.spans.len().min(crate::value::Runs::MAX_SPANS);
            put_u16(out, u16::try_from(n).unwrap_or(u16::MAX));
            for span in &runs.spans[..n] {
                put_u32(out, span.start);
                put_u32(out, span.end);
                // A run's record is never a part's or a list of runs: such a one is left out.
                let is_flat = |(_, v): &&(StyleProp, StyleValue)| {
                    !matches!(v, StyleValue::Records(_) | StyleValue::Runs(_))
                };
                let n = put_count(out, span.styles.iter().filter(is_flat).count());
                for (p, v) in span.styles.iter().filter(is_flat).take(n) {
                    put_u16(out, p.code());
                    write_style_value(out, v);
                }
            }
        }
        StyleValue::TextStyle(t) => {
            put_u8(out, style_tag::TEXT_STYLE);
            put_u16(out, t.code());
        }
        StyleValue::Transform(t) => {
            put_u8(out, style_tag::TRANSFORM);
            put_u8(out, u8::try_from(t.ops().len()).unwrap_or(0));
            for f in t.ops() {
                let (a, b) = f.args();
                put_u8(out, f.code());
                put_f32(out, a);
                put_f32(out, b);
            }
        }
        StyleValue::ColorSet(set) => write_color_set(out, set),
        StyleValue::Em(k) => {
            put_u8(out, style_tag::EM);
            put_f32(out, *k);
        }
        StyleValue::Pair(a, b) => {
            put_u8(out, style_tag::PAIR);
            put_f32(out, *a);
            put_f32(out, *b);
        }
        StyleValue::Shadows(shadows) => {
            put_u8(out, style_tag::SHADOWS);
            let n = put_count(out, shadows.len());
            for s in &shadows[..n] {
                for l in [s.x, s.y, s.blur, s.spread] {
                    put_f32(out, l);
                }
                put_u8(out, u8::from(s.inset));
                write_color_value(out, &s.color);
            }
        }
        StyleValue::Families(families) => {
            put_u8(out, style_tag::FAMILIES);
            let n = families.len().min(css_schema::Limits::MAX_FAMILIES);
            put_u8(out, u8::try_from(n).unwrap_or(u8::MAX));
            for f in &families[..n] {
                match f {
                    Family::Generic(g) => {
                        put_u8(out, Family::GENERIC);
                        put_u8(out, g.code());
                    }
                    Family::Named(name) => {
                        put_u8(out, Family::NAMED);
                        put_str(out, name);
                    }
                }
            }
        }
    }
}

/// A bounds-checked cursor over a byte slice. `base` is the slice's offset in the whole buffer,
/// for error offsets.
#[derive(Clone, Copy, Debug)]
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
    base: usize,
}

/// What running out of bytes means at the current level.
#[derive(Clone, Copy)]
enum Short {
    RecordTooShort,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8], base: usize) -> Self {
        Cursor {
            bytes,
            pos: 0,
            base,
        }
    }

    fn offset(&self) -> usize {
        self.base + self.pos
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }

    fn short(&self, kind: Short) -> BufferError {
        let offset = self.offset();
        match kind {
            Short::RecordTooShort => BufferError::RecordTooShort { offset },
        }
    }

    fn take(&mut self, n: usize, kind: Short) -> Result<&'a [u8], BufferError> {
        if self.remaining() < n {
            return Err(self.short(kind));
        }
        let s = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn array<const N: usize>(&mut self, kind: Short) -> Result<[u8; N], BufferError> {
        let s = self.take(N, kind)?;
        let mut a = [0u8; N];
        a.copy_from_slice(s);
        Ok(a)
    }

    fn u8(&mut self, kind: Short) -> Result<u8, BufferError> {
        Ok(self.array::<1>(kind)?[0])
    }

    fn u16(&mut self, kind: Short) -> Result<u16, BufferError> {
        Ok(u16::from_le_bytes(self.array(kind)?))
    }

    fn u32(&mut self, kind: Short) -> Result<u32, BufferError> {
        Ok(u32::from_le_bytes(self.array(kind)?))
    }

    fn f32(&mut self, kind: Short) -> Result<f32, BufferError> {
        Ok(f32::from_le_bytes(self.array(kind)?))
    }

    fn str(&mut self, kind: Short) -> Result<&'a str, BufferError> {
        let len = usize::try_from(self.u32(kind)?).unwrap_or(usize::MAX);
        let at = self.offset();
        let bytes = self.take(len, kind)?;
        std::str::from_utf8(bytes).map_err(|_| BufferError::InvalidUtf8 { offset: at })
    }
}

/// Problems a value can have inside a record: corruption, or a tag this version doesn't know.
enum ValueProblem {
    Corrupt(BufferError),
    UnknownTag,
}

impl From<BufferError> for ValueProblem {
    fn from(e: BufferError) -> Self {
        ValueProblem::Corrupt(e)
    }
}

fn read_style_value(c: &mut Cursor<'_>, short: Short) -> Result<StyleValue, ValueProblem> {
    Ok(match c.u8(short)? {
        style_tag::NULL => StyleValue::Null,
        style_tag::NUMBER => StyleValue::Number(c.f32(short)?),
        style_tag::INT => StyleValue::Int(i32::from_le_bytes(c.array(short)?)),
        style_tag::KEYWORD => StyleValue::Keyword(c.u16(short)?),
        style_tag::RGBA => {
            let [r, g, b, a] = c.array(short)?;
            StyleValue::Rgba { r, g, b, a }
        }
        style_tag::COLOR_ROLE => StyleValue::ColorRole(ColorRole::from_code(c.u16(short)?)),
        style_tag::TEXT_STYLE => StyleValue::TextStyle(TextStyle::from_code(c.u16(short)?)),
        style_tag::TRANSFORM => {
            // A count above the limit, or an op this version doesn't know, skips the record.
            let count = usize::from(c.u8(short)?);
            if count * 9 > c.remaining() {
                return Err(ValueProblem::Corrupt(c.short(short)));
            }
            let mut ops = [TransformFn::Scale(1.0, 1.0); css_schema::Transform::MAX_OPS];
            let mut known = count <= ops.len();
            for i in 0..count {
                let op = c.u8(short)?;
                let (a, b) = (c.f32(short)?, c.f32(short)?);
                match (ops.get_mut(i), TransformFn::from_parts(op, a, b)) {
                    (Some(slot), Some(f)) => *slot = f,
                    _ => known = false,
                }
            }
            if !known {
                return Err(ValueProblem::UnknownTag);
            }
            StyleValue::Transform(
                TransformValue::new(&ops[..count]).ok_or(ValueProblem::UnknownTag)?,
            )
        }
        style_tag::COLOR_SET => StyleValue::ColorSet(read_color_set(c, short)?),
        style_tag::EM => StyleValue::Em(c.f32(short)?),
        style_tag::PAIR => StyleValue::Pair(c.f32(short)?, c.f32(short)?),
        style_tag::SHADOWS => {
            // A shadow takes at least 20 bytes: four lengths, `inset`, a tag and a role code.
            // More shadows than a value may hold, or a color tag this version doesn't know,
            // skip the record.
            let count = usize::from(c.u8(short)?);
            if count * 20 > c.remaining() {
                return Err(ValueProblem::Corrupt(c.short(short)));
            }
            let mut shadows = Vec::with_capacity(count);
            for _ in 0..count {
                let [x, y, blur, spread] =
                    [c.f32(short)?, c.f32(short)?, c.f32(short)?, c.f32(short)?];
                let inset = read_bool(c, short)?;
                let color = read_color_value(c, short)?;
                shadows.push(Shadow {
                    x,
                    y,
                    blur,
                    spread,
                    inset,
                    color,
                });
            }
            StyleValue::Shadows(shadows.into())
        }
        style_tag::FAMILIES => {
            // A family takes at least 2 bytes: its kind and a generic code. More families than
            // a value may hold, or a kind this version doesn't know, skip the record.
            let count = usize::from(c.u8(short)?);
            if count * 2 > c.remaining() {
                return Err(ValueProblem::Corrupt(c.short(short)));
            }
            let mut families = Vec::new();
            for i in 0..count {
                let family = match c.u8(short)? {
                    Family::GENERIC => Family::Generic(FontGeneric::from_code(c.u8(short)?)),
                    Family::NAMED => Family::Named(c.str(short)?.into()),
                    _ => return Err(ValueProblem::UnknownTag),
                };
                if i < css_schema::Limits::MAX_FAMILIES {
                    families.push(family);
                }
            }
            if count > css_schema::Limits::MAX_FAMILIES {
                return Err(ValueProblem::UnknownTag);
            }
            StyleValue::Families(families.into())
        }
        tag @ (style_tag::P3 | style_tag::MIX | style_tag::FROM) => {
            StyleValue::from_color(read_color_after(c, short, tag, 1)?)
        }
        style_tag::LAYERS => {
            // A layer takes at least 35 bytes: its kind, tile, spacing, six codes and an index.
            let count = read_u8_count(c, short, 35)?;
            let mut layers = Vec::with_capacity(count);
            for _ in 0..count {
                layers.push(read_layer(c, short)?);
            }
            StyleValue::Layers(layers.into())
        }
        style_tag::TRANSFORM3 => {
            // A function takes at least 5 bytes; an op this version doesn't know skips the
            // record.
            let count = read_u8_count(c, short, 5)?;
            let mut fns = Vec::with_capacity(count);
            for _ in 0..count {
                let op = c.u8(short)?;
                let n = Transform3Fn::arity(op).ok_or(ValueProblem::UnknownTag)?;
                let mut args = [0f32; 16];
                for a in &mut args[..n] {
                    *a = c.f32(short)?;
                }
                fns.push(Transform3Fn::from_parts(op, &args[..n]).ok_or(ValueProblem::UnknownTag)?);
            }
            StyleValue::Transform3(fns.into())
        }
        style_tag::NUMBERS => {
            let count = read_u8_count(c, short, 4)?;
            let mut vs = Vec::with_capacity(count);
            for _ in 0..count {
                vs.push(c.f32(short)?);
            }
            StyleValue::Numbers(vs.into())
        }
        style_tag::PATH => {
            let even_odd = match c.u8(short)? {
                0 => false,
                1 => true,
                _ => return Err(ValueProblem::UnknownTag),
            };
            let count = usize::from(c.u16(short)?);
            if count > c.remaining() {
                return Err(ValueProblem::Corrupt(c.short(short)));
            }
            if count > PathValue::MAX_COMMANDS {
                return Err(ValueProblem::UnknownTag);
            }
            let mut commands = Vec::with_capacity(count);
            for _ in 0..count {
                let code = c.u8(short)?;
                let n = PathCmd::arity(code).ok_or(ValueProblem::UnknownTag)?;
                let mut a = [0f32; 6];
                for v in &mut a[..n] {
                    *v = c.f32(short)?;
                }
                commands.push(match code {
                    0 => PathCmd::Move(a[0], a[1]),
                    1 => PathCmd::Line(a[0], a[1]),
                    2 => PathCmd::Cubic(a),
                    _ => PathCmd::Close,
                });
            }
            StyleValue::Path(Arc::new(PathValue { even_odd, commands }))
        }
        style_tag::TAG_VALUES => {
            let count = read_u8_count(c, short, 8)?;
            let mut tags = Vec::with_capacity(count);
            for _ in 0..count {
                let tag: [u8; 4] = c.array(short)?;
                tags.push((tag, c.f32(short)?));
            }
            StyleValue::TagValues(tags.into())
        }
        style_tag::LENGTHS => {
            let count = read_u8_count(c, short, 5)?;
            let mut ls = Vec::with_capacity(count);
            for _ in 0..count {
                let kind = c.u8(short)?;
                let v = c.f32(short)?;
                ls.push(match kind {
                    LengthValue::PT => LengthValue::Pt(v),
                    LengthValue::PERCENT => LengthValue::Percent(v),
                    _ => return Err(ValueProblem::UnknownTag),
                });
            }
            StyleValue::Lengths(ls.into())
        }
        style_tag::FILTERS => {
            // A function takes at least 3 bytes: an op and a material with no tint.
            let count = read_u8_count(c, short, 3)?;
            let mut fs = Vec::with_capacity(count);
            for _ in 0..count {
                fs.push(read_filter(c, short)?);
            }
            StyleValue::Filters(fs.into())
        }
        style_tag::RECORDS => {
            // A record takes at least 3 bytes: a style code and a tag.
            let count = read_u8_count(c, short, 3)?;
            let mut rs = Vec::with_capacity(count);
            for _ in 0..count {
                let style = StyleProp::from_code(c.u16(short)?);
                let value = read_style_value(c, short)?;
                if matches!(value, StyleValue::Records(_) | StyleValue::Runs(_)) {
                    return Err(ValueProblem::UnknownTag);
                }
                rs.push((style, value));
            }
            StyleValue::Records(rs.into())
        }
        style_tag::RUNS => {
            let flags = c.u8(short)?;
            let count = read_u8_count(c, short, 2)?;
            let mut dropped = Vec::with_capacity(count);
            for _ in 0..count {
                dropped.push(StyleProp::from_code(c.u16(short)?));
            }
            // A span takes at least 9 bytes: its range and a count.
            let count = usize::from(c.u16(short)?);
            if count * 9 > c.remaining() {
                return Err(ValueProblem::Corrupt(c.short(short)));
            }
            let mut spans = Vec::with_capacity(count);
            for _ in 0..count {
                let start = c.u32(short)?;
                let end = c.u32(short)?;
                let n = read_u8_count(c, short, 3)?;
                let mut styles = Vec::with_capacity(n);
                for _ in 0..n {
                    let style = StyleProp::from_code(c.u16(short)?);
                    let value = read_style_value(c, short)?;
                    if matches!(value, StyleValue::Records(_) | StyleValue::Runs(_)) {
                        return Err(ValueProblem::UnknownTag);
                    }
                    styles.push((style, value));
                }
                spans.push(crate::value::RunSpan { start, end, styles });
            }
            StyleValue::Runs(Arc::new(crate::value::Runs { flags, dropped, spans }))
        }
        _ => return Err(ValueProblem::UnknownTag),
    })
}

/// A `u8` count of items of at least `min` bytes each, checked against the bytes left.
fn read_u8_count(c: &mut Cursor<'_>, short: Short, min: usize) -> Result<usize, ValueProblem> {
    let count = usize::from(c.u8(short)?);
    if count * min > c.remaining() {
        return Err(ValueProblem::Corrupt(c.short(short)));
    }
    Ok(count)
}

/// A color (tags 4, 5, 13, 14, 15) whose tag was read; `depth` 1 is the outermost. Another tag,
/// or an expression deeper than [`MAX_COLOR_DEPTH`], skips the record.
fn read_color_after(
    c: &mut Cursor<'_>,
    short: Short,
    tag: u8,
    depth: usize,
) -> Result<HostColor, ValueProblem> {
    Ok(match tag {
        style_tag::RGBA => {
            let [r, g, b, a] = c.array(short)?;
            HostColor::Rgba { r, g, b, a }
        }
        style_tag::COLOR_ROLE => HostColor::Role(ColorRole::from_code(c.u16(short)?)),
        style_tag::P3 => {
            HostColor::P3([c.f32(short)?, c.f32(short)?, c.f32(short)?, c.f32(short)?])
        }
        style_tag::MIX | style_tag::FROM if depth >= MAX_COLOR_DEPTH => {
            return Err(ValueProblem::UnknownTag);
        }
        style_tag::MIX => {
            let space = ColorSpace::from_code(c.u8(short)?);
            let hue = HueMethod::from_code(c.u8(short)?);
            let share = c.f32(short)?;
            let alpha = c.f32(short)?;
            let a = read_color(c, short, depth + 1)?;
            let b = read_color(c, short, depth + 1)?;
            HostColor::Mix(Arc::new(ColorMix {
                space,
                hue,
                share,
                alpha,
                a,
                b,
            }))
        }
        style_tag::FROM => {
            let model = ColorModel::from_code(c.u8(short)?);
            if !model.is_known() {
                return Err(ValueProblem::UnknownTag);
            }
            let origin = read_color(c, short, depth + 1)?;
            let mut channels: [Vec<ChannelOp>; 4] = Default::default();
            for program in &mut channels {
                let len = read_u8_count(c, short, 1)?;
                for _ in 0..len {
                    program.push(match c.u8(short)? {
                        0 => {
                            let i = c.u8(short)?;
                            if i >= 4 {
                                return Err(ValueProblem::UnknownTag);
                            }
                            ChannelOp::Channel(i)
                        }
                        1 => ChannelOp::Number(css_schema::Num(c.f32(short)?)),
                        code => ChannelOp::Apply(
                            ChannelFn::from_code(code).ok_or(ValueProblem::UnknownTag)?,
                        ),
                    });
                }
            }
            HostColor::From(Arc::new(ColorFrom {
                model,
                origin,
                channels,
            }))
        }
        _ => return Err(ValueProblem::UnknownTag),
    })
}

/// A color: tags 4, 5, 13, 14, 15.
fn read_color(c: &mut Cursor<'_>, short: Short, depth: usize) -> Result<HostColor, ValueProblem> {
    let tag = c.u8(short)?;
    read_color_after(c, short, tag, depth)
}

/// A color or a color per appearance: tags 4, 5, 8, 13, 14, 15.
fn read_color_value(c: &mut Cursor<'_>, short: Short) -> Result<ColorValue, ValueProblem> {
    Ok(match c.u8(short)? {
        style_tag::COLOR_SET => ColorValue::Set(read_color_set(c, short)?),
        tag => ColorValue::Color(read_color_after(c, short, tag, 1)?),
    })
}

fn read_layer(c: &mut Cursor<'_>, short: Short) -> Result<Layer, ValueProblem> {
    let kind = c.u8(short)?;
    let repeating = kind & LayerImage::REPEATING != 0;
    let mut f4 = || -> Result<[f32; 4], ValueProblem> {
        Ok([c.f32(short)?, c.f32(short)?, c.f32(short)?, c.f32(short)?])
    };
    let tile = f4()?;
    let spacing = [c.f32(short)?, c.f32(short)?];
    let [rx, ry, clip, blend, mode, composite]: [u8; 6] = c.array(short)?;
    let image = match kind & !LayerImage::REPEATING {
        LayerImage::LINEAR => {
            let [x1, y1, x2, y2] = [c.f32(short)?, c.f32(short)?, c.f32(short)?, c.f32(short)?];
            LayerImage::Linear { x1, y1, x2, y2 }
        }
        LayerImage::RADIAL => {
            let [cx, cy, rx, ry] = [c.f32(short)?, c.f32(short)?, c.f32(short)?, c.f32(short)?];
            LayerImage::Radial { cx, cy, rx, ry }
        }
        LayerImage::CONIC => LayerImage::Conic {
            cx: c.f32(short)?,
            cy: c.f32(short)?,
            from: c.f32(short)?,
        },
        LayerImage::IMAGE => LayerImage::Image {
            index: c.u32(short)?,
        },
        _ => return Err(ValueProblem::UnknownTag),
    };
    let mut layer = Layer {
        image,
        repeating,
        tile,
        spacing,
        repeat: [rx, ry],
        clip,
        blend,
        mode,
        composite,
        space: ColorSpace::Srgb,
        hue: HueMethod::Shorter,
        stops: Vec::new(),
    };
    if !matches!(layer.image, LayerImage::Image { .. }) {
        layer.space = ColorSpace::from_code(c.u8(short)?);
        layer.hue = HueMethod::from_code(c.u8(short)?);
        // A stop takes at least 7 bytes: its position, a tag and a role code.
        let count = usize::from(c.u16(short)?);
        if count * 7 > c.remaining() {
            return Err(ValueProblem::Corrupt(c.short(short)));
        }
        for _ in 0..count {
            let position = c.f32(short)?;
            let color = read_color_value(c, short)?;
            layer.stops.push(Stop { position, color });
        }
    }
    Ok(layer)
}

fn read_filter(c: &mut Cursor<'_>, short: Short) -> Result<Filter, ValueProblem> {
    Ok(match c.u8(short)? {
        3 => Filter::DropShadow {
            x: c.f32(short)?,
            y: c.f32(short)?,
            blur: c.f32(short)?,
            color: read_color_value(c, short)?,
        },
        10 => {
            let material = Material::from_code(c.u8(short)?);
            let tint = read_bool(c, short)?
                .then(|| read_color_value(c, short))
                .transpose()?;
            Filter::Material { material, tint }
        }
        code => {
            let v = c.f32(short)?;
            Filter::amount(code, v).ok_or(ValueProblem::UnknownTag)?
        }
    })
}

/// The entries of a `ColorSet`, after its tag.
fn read_color_set(c: &mut Cursor<'_>, short: Short) -> Result<ColorSet, ValueProblem> {
    // An entry takes at least 5 bytes: scheme, contrast, a tag and a role code. More
    // entries than appearances, a color tag that isn't a color (another set included), or a
    // first entry that isn't (any, any) skip the record.
    let count = usize::from(c.u8(short)?);
    if count * 5 > c.remaining() {
        return Err(ValueProblem::Corrupt(c.short(short)));
    }
    let mut entries = Vec::with_capacity(count.min(APPEARANCES));
    for _ in 0..count {
        let scheme = c.u8(short)?;
        let contrast = c.u8(short)?;
        let color = read_color(c, short, 1)?;
        entries.push((scheme, contrast, color));
    }
    (count <= APPEARANCES)
        .then(|| ColorSet::from_entries(&entries))
        .flatten()
        .ok_or(ValueProblem::UnknownTag)
}

fn read_bool(c: &mut Cursor<'_>, s: Short) -> Result<bool, BufferError> {
    match c.u8(s)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(BufferError::InvalidBool {
            offset: c.offset() - 1,
        }),
    }
}

/// Reads one style value at the start of `bytes` and how many bytes it took: for
/// readers of other buffers that hold style values, the motion runtime's output (§6.2).
/// `Ok(None)` for a tag this version doesn't know, whose length can't be known.
pub fn read_style_value_prefix(bytes: &[u8]) -> Result<Option<(StyleValue, usize)>, BufferError> {
    let mut c = Cursor::new(bytes, 0);
    match read_style_value(&mut c, Short::RecordTooShort) {
        Ok(v) => Ok(Some((v, c.pos))),
        Err(ValueProblem::UnknownTag) => Ok(None),
        Err(ValueProblem::Corrupt(e)) => Err(e),
    }
}

/// The changes of one node as bytes (the format at the top of this module): each record's
/// style code, then its value ([`write_style_value`]).
pub fn encode(changes: &[(StyleProp, StyleValue)]) -> Vec<u8> {
    let mut out = Vec::new();
    encode_into(changes, &mut out);
    out
}

/// [`encode`] appending to `out`, whose allocation a caller reuses.
pub fn encode_into(changes: &[(StyleProp, StyleValue)], out: &mut Vec<u8>) {
    out.reserve(changes.len().saturating_mul(8));
    for (p, v) in changes {
        put_u16(out, p.code());
        write_style_value(out, v);
    }
}

/// Why [`decode`] stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The bytes are corrupt (the error class, with the offset it was found at).
    Corrupt(BufferError),
    /// A value tag, or a code inside a value, this version doesn't know, at this offset: its
    /// length is unknown, so nothing after it can be read.
    Unknown { offset: usize },
}

/// The records of a changes buffer: the reference reader of [`encode`]'s format, as the host's
/// reader must read it. It never panics and allocates in proportion to the input.
pub fn decode(bytes: &[u8]) -> Result<Vec<(StyleProp, StyleValue)>, DecodeError> {
    let mut c = Cursor::new(bytes, 0);
    let mut out = Vec::new();
    while c.remaining() > 0 {
        let style =
            StyleProp::from_code(c.u16(Short::RecordTooShort).map_err(DecodeError::Corrupt)?);
        let at = c.offset();
        match read_style_value(&mut c, Short::RecordTooShort) {
            Ok(v) => out.push((style, v)),
            Err(ValueProblem::Corrupt(e)) => return Err(DecodeError::Corrupt(e)),
            Err(ValueProblem::UnknownTag) => return Err(DecodeError::Unknown { offset: at }),
        }
    }
    Ok(out)
}
