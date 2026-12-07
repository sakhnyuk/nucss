//! The motion records of one node: what the engine hands a host's animator, immediately before
//! the paint batch they belong to.
//!
//! All integers and floats little-endian, nothing aligned. Unlike a paint batch, every record
//! says how long it is, so a host skips a kind it doesn't know:
//!
//! ```text
//! batch  = record*
//! record = kind:u8 length:u32 payload[length]
//! ```
//!
//! | Kind | Payload |
//! |---|---|
//! | 1 `Transition` | `style:u16 duration:f32 delay:f32 easing flags:u8 [from:StyleValue] [n:u8 velocity:f32 × n]` |
//! | 2 `Cancel` | `style:u16` |
//! | 3 `Animations` | `count:u16 animation × count` |
//!
//! ```text
//! animation = id:u32 name:(len:u16 utf8) duration:f32 delay:f32 iterations:f32 direction:u8
//!             fill:u8 paused:u8 elapsed:f32 easing tracks:u16 track × tracks
//! track     = style:u16 frames:u16 frame × frames
//! frame     = offset:f32 easing has_value:u8 [value:StyleValue]
//! easing    = 0 x1:f32 y1:f32 x2:f32 y2:f32            cubic-bezier (the keywords too)
//!           | 1 count:u16 position:u8                  steps()
//!           | 2 n:u8 (input:f32 output:f32) × n        linear() (at most 64 points)
//!           | 3 stiffness:f32 damping:f32 settle:f32   a spring of mass 1; settle in ms
//! ```
//!
//! `points` (`u8`, at most 64 from `linear()` or sampled springs) and `velocity` (`u8`, at most 3
//! components) fit cleanly in one byte. `animations`, `tracks`, and `frames` use `u16`.
//!
//! Times are in ms and relative: nothing absolute crosses the boundary. `style` is a
//! `css_schema::StyleProp` code; a value is css-paint's `write_style_value`.
//!
//! - **Transition**: the paint record of `style` in the batch that follows animates to its new
//!   value over `duration` after `delay` (negative: it starts that far in). From the value on
//!   screen, or from `from` when flag 1 is set (`@starting-style`: nothing is on screen yet).
//!   With flag 2, the start velocity of each component of a number-valued style, in units per
//!   second (a spring that takes over a running transition keeps its speed). For a spring,
//!   `duration` is its perceptual duration and the animation runs for `settle`.
//! - **Cancel**: the running transition of `style` stops and the view shows its model value
//!   (the one a paint record of the same batch sets, when there is one). A paint record
//!   without a `Transition` or a `Cancel` of its style leaves a running animation as it is: the
//!   value under it changed (a percentage of a box that got a new size), not the transition.
//! - **Animations**: the node's whole list of keyframe animations, in `animation-name` order
//!   (a later one wins a style both set). A host starts the ids it doesn't have at `elapsed`
//!   ms into their time (delay included), stops the ids it has that are not in the list, and
//!   updates in place — keeping its clock — the ids whose key frames or play state changed. A
//!   frame without a value takes the view's base value (CSS's implicit key frames), again
//!   whenever the base value changes. `iterations` −1 is `infinite`. A spring never appears in
//!   a frame's easing: the engine sends it as `linear()` points.

use css_schema::motion::{AnimationDirection, FillMode};
use css_schema::{LinearPoint, StepPosition, StyleProp};

use css_paint::StyleValue;
use css_paint::wire::{read_style_value_prefix, write_style_value};

/// Record kinds.
pub mod kind {
    pub const TRANSITION: u8 = 1;
    pub const CANCEL: u8 = 2;
    pub const ANIMATIONS: u8 = 3;
}

/// Flags of a `Transition` record.
pub mod flag {
    /// A `from` value follows.
    pub const FROM: u8 = 1;
    /// Start velocities follow.
    pub const VELOCITY: u8 = 2;
}

/// An easing as a host plays it.
#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    /// A cubic Bézier through (0, 0) and (1, 1): the CSS keywords and `cubic-bezier()`.
    Cubic([f32; 4]),
    Steps(u16, StepPosition),
    /// `linear()` points; also a spring segment of a keyframe animation, sampled.
    Points(Vec<LinearPoint>),
    /// A spring of mass 1 (`-nuc-spring()` on a transition): Core Animation's stiffness and
    /// damping, and when it is at rest, in ms.
    Spring {
        stiffness: f32,
        damping: f32,
        settle: f32,
    },
}

impl Curve {
    /// CSS's initial timing function, `ease`.
    pub const EASE: Curve = Curve::Cubic([0.25, 0.1, 0.25, 1.0]);
}

/// One style of a node starts a transition with the paint that follows.
#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    pub style: StyleProp,
    /// In ms.
    pub duration: f32,
    /// In ms; may be negative.
    pub delay: f32,
    pub curve: Curve,
    /// Where it starts when nothing is on screen (`@starting-style`); `None`: the value on
    /// screen.
    pub from: Option<StyleValue>,
    /// The start velocity of each component, units per second; empty: at rest.
    pub velocity: Vec<f32>,
}

/// A key frame of one style.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// 0 … 1.
    pub offset: f32,
    /// The easing of the segment that starts here.
    pub curve: Curve,
    /// `None`: the view's base value.
    pub value: Option<StyleValue>,
}

/// The key frames of one style of an animation, by ascending offset.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub style: StyleProp,
    pub frames: Vec<Frame>,
}

/// One running keyframe animation of a node.
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    /// Identifies this run of the animation: a restart is a new id.
    pub id: u32,
    pub name: String,
    /// One iteration, in ms.
    pub duration: f32,
    /// In ms; may be negative.
    pub delay: f32,
    /// A number ≥ 0, or −1 for `infinite`.
    pub iterations: f32,
    pub direction: AnimationDirection,
    pub fill: FillMode,
    pub paused: bool,
    /// How far into its time (delay included) it is, in ms, for a host that doesn't have it.
    pub elapsed: f32,
    /// `animation-timing-function`: the easing of a segment whose frame names none. Frames
    /// carry their own; this is for a host that builds implicit frames.
    pub curve: Curve,
    pub tracks: Vec<Track>,
}

/// A motion record.
#[derive(Clone, Debug, PartialEq)]
pub enum Record {
    Transition(Transition),
    Cancel(StyleProp),
    Animations(Vec<Animation>),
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

fn write_curve(out: &mut Vec<u8>, c: &Curve) {
    match c {
        Curve::Cubic(p) => {
            put_u8(out, 0);
            for v in p {
                put_f32(out, *v);
            }
        }
        Curve::Steps(n, position) => {
            put_u8(out, 1);
            put_u16(out, *n);
            put_u8(out, position.code());
        }
        Curve::Points(points) => {
            put_u8(out, 2);
            let n = points.len().min(usize::from(u8::MAX));
            put_u8(out, n as u8);
            for p in &points[..n] {
                put_f32(out, p.input);
                put_f32(out, p.output);
            }
        }
        Curve::Spring {
            stiffness,
            damping,
            settle,
        } => {
            put_u8(out, 3);
            put_f32(out, *stiffness);
            put_f32(out, *damping);
            put_f32(out, *settle);
        }
    }
}

fn write_payload(out: &mut Vec<u8>, r: &Record) -> u8 {
    match r {
        Record::Transition(t) => {
            put_u16(out, t.style.code());
            put_f32(out, t.duration);
            put_f32(out, t.delay);
            write_curve(out, &t.curve);
            let velocities = t.velocity.len().min(usize::from(u8::MAX));
            let flags = if t.from.is_some() { flag::FROM } else { 0 }
                | if velocities > 0 { flag::VELOCITY } else { 0 };
            put_u8(out, flags);
            if let Some(from) = &t.from {
                write_style_value(out, from);
            }
            if velocities > 0 {
                put_u8(out, velocities as u8);
                for v in &t.velocity[..velocities] {
                    put_f32(out, *v);
                }
            }
            kind::TRANSITION
        }
        Record::Cancel(style) => {
            put_u16(out, style.code());
            kind::CANCEL
        }
        Record::Animations(list) => {
            let n = list.len().min(usize::from(u16::MAX));
            put_u16(out, n as u16);
            for a in &list[..n] {
                put_u32(out, a.id);
                let mut name_len = a.name.len().min(usize::from(u16::MAX));
                while !a.name.is_char_boundary(name_len) {
                    name_len -= 1;
                }
                let name = &a.name.as_bytes()[..name_len];
                put_u16(out, name.len() as u16);
                out.extend_from_slice(name);
                put_f32(out, a.duration);
                put_f32(out, a.delay);
                put_f32(out, a.iterations);
                put_u8(out, a.direction.code());
                put_u8(out, a.fill.code());
                put_u8(out, u8::from(a.paused));
                put_f32(out, a.elapsed);
                write_curve(out, &a.curve);
                let tracks = a.tracks.len().min(usize::from(u16::MAX));
                put_u16(out, tracks as u16);
                for t in &a.tracks[..tracks] {
                    put_u16(out, t.style.code());
                    let frames = t.frames.len().min(usize::from(u16::MAX));
                    put_u16(out, frames as u16);
                    for f in &t.frames[..frames] {
                        put_f32(out, f.offset);
                        write_curve(out, &f.curve);
                        put_u8(out, u8::from(f.value.is_some()));
                        if let Some(v) = &f.value {
                            write_style_value(out, v);
                        }
                    }
                }
            }
            kind::ANIMATIONS
        }
    }
}

/// Appends the records to `out` in the format at the top of this module.
pub fn encode_into(records: &[Record], out: &mut Vec<u8>) {
    for r in records {
        let at = out.len();
        put_u8(out, 0);
        put_u32(out, 0);
        let kind = write_payload(out, r);
        let len = (out.len() - at - 5) as u32;
        out[at] = kind;
        out[at + 1..at + 5].copy_from_slice(&len.to_le_bytes());
    }
}

/// The records as bytes.
pub fn encode(records: &[Record]) -> Vec<u8> {
    let mut out = Vec::new();
    encode_into(records, &mut out);
    out
}

/// Why [`decode`] stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// A record or a value runs past the end of its bytes, at this offset of the batch.
    Truncated(usize),
    /// A value or a code inside a known record that this reader doesn't know, at this offset.
    Unknown(usize),
}

/// A bounds-checked reader over one record's payload; `base` is its offset in the batch.
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
    base: usize,
}

impl Cursor<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], DecodeError> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|e| *e <= self.bytes.len())
            .ok_or(DecodeError::Truncated(self.base + self.pos))?;
        let s = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, DecodeError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, DecodeError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f32(&mut self) -> Result<f32, DecodeError> {
        Ok(f32::from_bits(self.u32()?))
    }

    fn value(&mut self) -> Result<StyleValue, DecodeError> {
        let at = self.base + self.pos;
        match read_style_value_prefix(&self.bytes[self.pos..]) {
            Ok(Some((v, used))) => {
                self.pos += used;
                Ok(v)
            }
            Ok(None) => Err(DecodeError::Unknown(at)),
            Err(_) => Err(DecodeError::Truncated(at)),
        }
    }

    fn curve(&mut self) -> Result<Curve, DecodeError> {
        let at = self.base + self.pos;
        Ok(match self.u8()? {
            0 => Curve::Cubic([self.f32()?, self.f32()?, self.f32()?, self.f32()?]),
            1 => {
                let n = self.u16()?;
                Curve::Steps(n, StepPosition::from_code(self.u8()?))
            }
            2 => {
                let n = self.u8()?;
                let mut points = Vec::with_capacity(usize::from(n));
                for _ in 0..n {
                    points.push(LinearPoint {
                        input: self.f32()?,
                        output: self.f32()?,
                    });
                }
                Curve::Points(points)
            }
            3 => Curve::Spring {
                stiffness: self.f32()?,
                damping: self.f32()?,
                settle: self.f32()?,
            },
            _ => return Err(DecodeError::Unknown(at)),
        })
    }
}

/// The records of a batch: the reference reader, as a host's reader must read it. A record of
/// a kind it doesn't know is skipped by its length. It never panics.
pub fn decode(bytes: &[u8]) -> Result<Vec<Record>, DecodeError> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes.len() - at < 5 {
            return Err(DecodeError::Truncated(at));
        }
        let kind = bytes[at];
        let len = u32::from_le_bytes([bytes[at + 1], bytes[at + 2], bytes[at + 3], bytes[at + 4]])
            as usize;
        let start = at + 5;
        let end = start
            .checked_add(len)
            .filter(|e| *e <= bytes.len())
            .ok_or(DecodeError::Truncated(at))?;
        let mut c = Cursor {
            bytes: &bytes[start..end],
            pos: 0,
            base: start,
        };
        match kind {
            kind::TRANSITION => {
                let style = StyleProp::from_code(c.u16()?);
                let duration = c.f32()?;
                let delay = c.f32()?;
                let curve = c.curve()?;
                let flags = c.u8()?;
                let from = if flags & flag::FROM != 0 {
                    Some(c.value()?)
                } else {
                    None
                };
                let mut velocity = Vec::new();
                if flags & flag::VELOCITY != 0 {
                    for _ in 0..c.u8()? {
                        velocity.push(c.f32()?);
                    }
                }
                out.push(Record::Transition(Transition {
                    style,
                    duration,
                    delay,
                    curve,
                    from,
                    velocity,
                }));
            }
            kind::CANCEL => out.push(Record::Cancel(StyleProp::from_code(c.u16()?))),
            kind::ANIMATIONS => {
                let mut list = Vec::new();
                for _ in 0..c.u16()? {
                    let id = c.u32()?;
                    let name_len = usize::from(c.u16()?);
                    let name = String::from_utf8_lossy(c.take(name_len)?).into_owned();
                    let duration = c.f32()?;
                    let delay = c.f32()?;
                    let iterations = c.f32()?;
                    let direction = AnimationDirection::from_code(c.u8()?);
                    let fill = FillMode::from_code(c.u8()?);
                    let paused = c.u8()? != 0;
                    let elapsed = c.f32()?;
                    let curve = c.curve()?;
                    let mut tracks = Vec::new();
                    for _ in 0..c.u16()? {
                        let style = StyleProp::from_code(c.u16()?);
                        let mut frames = Vec::new();
                        for _ in 0..c.u16()? {
                            let offset = c.f32()?;
                            let curve = c.curve()?;
                            let value = if c.u8()? != 0 { Some(c.value()?) } else { None };
                            frames.push(Frame {
                                offset,
                                curve,
                                value,
                            });
                        }
                        tracks.push(Track { style, frames });
                    }
                    list.push(Animation {
                        id,
                        name,
                        duration,
                        delay,
                        iterations,
                        direction,
                        fill,
                        paused,
                        elapsed,
                        curve,
                        tracks,
                    });
                }
                out.push(Record::Animations(list));
            }
            // A kind of a newer engine: skipped by its length.
            _ => {}
        }
        at = end;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn sample() -> Vec<Record> {
        vec![
            Record::Transition(Transition {
                style: StyleProp::Opacity,
                duration: 200.0,
                delay: -50.0,
                curve: Curve::EASE,
                from: None,
                velocity: Vec::new(),
            }),
            Record::Transition(Transition {
                style: StyleProp::Translate,
                duration: 500.0,
                delay: 0.0,
                curve: Curve::Spring {
                    stiffness: 157.9,
                    damping: 18.8,
                    settle: 812.5,
                },
                from: Some(StyleValue::Numbers(Arc::from([0.0, -12.0, 0.0]))),
                velocity: vec![120.0, 0.0],
            }),
            Record::Cancel(StyleProp::BackgroundColor),
            Record::Animations(vec![Animation {
                id: 7,
                name: "pop".to_owned(),
                duration: 450.0,
                delay: 100.0,
                iterations: -1.0,
                direction: AnimationDirection::Alternate,
                fill: FillMode::Both,
                paused: true,
                elapsed: 30.0,
                curve: Curve::Steps(4, StepPosition::JumpNone),
                tracks: vec![Track {
                    style: StyleProp::Opacity,
                    frames: vec![
                        Frame {
                            offset: 0.0,
                            curve: Curve::EASE,
                            value: None,
                        },
                        Frame {
                            offset: 0.3,
                            curve: Curve::Points(vec![
                                LinearPoint {
                                    input: 0.0,
                                    output: 0.0,
                                },
                                LinearPoint {
                                    input: 1.0,
                                    output: 1.0,
                                },
                            ]),
                            value: Some(StyleValue::Number(0.25)),
                        },
                        Frame {
                            offset: 1.0,
                            curve: Curve::EASE,
                            value: Some(StyleValue::Number(1.0)),
                        },
                    ],
                }],
            }]),
        ]
    }

    #[test]
    fn records_round_trip() {
        let records = sample();
        let bytes = encode(&records);
        assert_eq!(decode(&bytes).unwrap(), records);
        assert_eq!(decode(&[]).unwrap(), []);
    }

    #[test]
    fn the_bytes_of_a_transition() {
        let bytes = encode(&[Record::Transition(Transition {
            style: StyleProp::Opacity,
            duration: 200.0,
            delay: 0.0,
            curve: Curve::Cubic([0.0, 0.0, 1.0, 1.0]),
            from: None,
            velocity: Vec::new(),
        })]);
        let mut want = vec![kind::TRANSITION];
        want.extend_from_slice(&28u32.to_le_bytes());
        want.extend_from_slice(&StyleProp::Opacity.code().to_le_bytes());
        want.extend_from_slice(&200f32.to_le_bytes());
        want.extend_from_slice(&0f32.to_le_bytes());
        want.push(0);
        for v in [0f32, 0.0, 1.0, 1.0] {
            want.extend_from_slice(&v.to_le_bytes());
        }
        want.push(0);
        assert_eq!(bytes, want);
    }

    #[test]
    fn an_unknown_kind_is_skipped_by_its_length() {
        let mut bytes = vec![200u8];
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&[9, 9, 9]);
        bytes.extend(encode(&[Record::Cancel(StyleProp::Opacity)]));
        assert_eq!(
            decode(&bytes).unwrap(),
            [Record::Cancel(StyleProp::Opacity)]
        );
    }

    #[test]
    fn truncated_bytes_are_an_error_not_a_panic() {
        let bytes = encode(&sample());
        for cut in 1..bytes.len() {
            // Every prefix either decodes (it ends at a record boundary) or is an error.
            let _ = decode(&bytes[..cut]);
        }
        assert_eq!(decode(&bytes[..3]), Err(DecodeError::Truncated(0)));
        // A length that runs past the end.
        let mut long = vec![kind::CANCEL];
        long.extend_from_slice(&100u32.to_le_bytes());
        long.extend_from_slice(&[0, 0]);
        assert_eq!(decode(&long), Err(DecodeError::Truncated(0)));
        // A payload shorter than its record needs.
        let mut short = vec![kind::CANCEL];
        short.extend_from_slice(&1u32.to_le_bytes());
        short.push(0);
        assert_eq!(decode(&short), Err(DecodeError::Truncated(5)));
    }

    #[test]
    fn long_utf8_animation_name_truncates_on_char_boundary() {
        let base_anim = |name: String| Animation {
            id: 1,
            name,
            duration: 100.0,
            delay: 0.0,
            iterations: 1.0,
            direction: AnimationDirection::Normal,
            fill: FillMode::None,
            paused: false,
            elapsed: 0.0,
            curve: Curve::EASE,
            tracks: Vec::new(),
        };
        // 40,000 two-byte UTF-8 chars (80,000 bytes): `u16::MAX` (65,535) falls mid-character,
        // so truncation must step back to 65,534 bytes (32,767 complete `'é'` chars).
        let long_name = "é".repeat(40_000);
        let bytes = encode(&[Record::Animations(vec![base_anim(long_name)])]);
        // Inspect the raw name bytes in the wire payload directly to verify strict UTF-8.
        let name_len = u16::from_le_bytes([bytes[11], bytes[12]]) as usize;
        assert_eq!(name_len, 65_534);
        assert!(std::str::from_utf8(&bytes[13..13 + name_len]).is_ok());

        let decoded = decode(&bytes).unwrap();
        let Record::Animations(list) = &decoded[0] else {
            panic!("expected animations");
        };
        assert!(!list[0].name.contains('\u{FFFD}'));
        assert!(list[0].name.len() <= usize::from(u16::MAX));
        assert_eq!(list[0].name, "é".repeat(32_767));

        // Short UTF-8 names round-trip unchanged.
        let short = "поворот-é".to_owned();
        let bytes = encode(&[Record::Animations(vec![base_anim(short.clone())])]);
        let Record::Animations(list) = &decode(&bytes).unwrap()[0] else {
            panic!("expected animations");
        };
        assert_eq!(list[0].name, short);
    }

    #[test]
    fn u16_counters_round_trip_beyond_255() {
        let frames: Vec<Frame> = (0..300)
            .map(|i| Frame {
                offset: i as f32 / 299.0,
                curve: Curve::EASE,
                value: Some(StyleValue::Number(i as f32 / 300.0)),
            })
            .collect();
        let tracks: Vec<Track> = (0..270)
            .map(|i| Track {
                style: StyleProp::Opacity,
                frames: if i == 0 {
                    frames.clone()
                } else {
                    vec![frames[0].clone()]
                },
            })
            .collect();
        let animations: Vec<Animation> = (0..260)
            .map(|i| Animation {
                id: i + 1,
                name: format!("a{i}"),
                duration: 100.0,
                delay: 0.0,
                iterations: 1.0,
                direction: AnimationDirection::Normal,
                fill: FillMode::None,
                paused: false,
                elapsed: 0.0,
                curve: Curve::EASE,
                tracks: if i == 0 { tracks.clone() } else { Vec::new() },
            })
            .collect();
        let records = vec![Record::Animations(animations)];
        let bytes = encode(&records);
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded, records);
    }
}
