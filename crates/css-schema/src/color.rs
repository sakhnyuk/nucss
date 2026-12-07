//! Colors of CSS Color 4 and 5 the stylesheet can't compute at build time:
//! `color-mix()` and relative colors of a platform role or of `currentcolor`, as a tree the
//! core resolves — and the host evaluates where a role is in it.

use serde::{Deserialize, Serialize};

use crate::{Color, ColorSpace, HueMethod};

/// An `f32` compared and hashed by its bits: a number inside a color expression.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Num(#[serde(serialize_with = "crate::value::finite_f32")] pub f32);

impl PartialEq for Num {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for Num {}

impl std::hash::Hash for Num {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.0.to_bits().hash(h);
    }
}

/// A color expression (`Color::Expr`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColorExpr {
    /// `color-mix(in <space> <hue>, a pa?, b pb?)`: the shares as written, percentages.
    Mix {
        space: ColorSpace,
        hue: HueMethod,
        a: Color,
        pa: Option<Num>,
        b: Color,
        pb: Option<Num>,
    },
    /// `<function>(from <origin> c0 c1 c2 / alpha)`: a program per channel.
    From {
        model: ColorModel,
        origin: Color,
        channels: [Vec<ChannelOp>; 4],
    },
}

impl ColorExpr {
    /// The most instructions of one channel program, and the deepest nesting.
    pub const MAX_OPS: usize = 255;
    pub const MAX_DEPTH: usize = 8;

    /// The shares of a mix after CSS Color 5 §2.1's normalization: `b`'s share, 0–1, and the
    /// alpha multiplier; `None` when both are 0.
    pub fn shares(pa: Option<f32>, pb: Option<f32>) -> Option<(f32, f32)> {
        let (a, b) = match (pa, pb) {
            (None, None) => (50.0, 50.0),
            (Some(a), None) => (a, 100.0 - a),
            (None, Some(b)) => (100.0 - b, b),
            (Some(a), Some(b)) => (a, b),
        };
        let sum = a + b;
        if sum.is_nan() || sum <= 0.0 || a < 0.0 || b < 0.0 {
            return None;
        }
        Some((b / sum, if sum < 100.0 { sum / 100.0 } else { 1.0 }))
    }

    /// Whether every number is finite and every program within the bounds, at most `depth`
    /// expressions deep.
    pub fn is_known(&self, depth: usize) -> bool {
        if depth > Self::MAX_DEPTH {
            return false;
        }
        let num = |n: &Num| n.0.is_finite();
        match self {
            ColorExpr::Mix {
                a,
                pa,
                b,
                pb,
                space,
                hue,
            } => {
                space.is_known()
                    && hue.is_known()
                    && pa.as_ref().is_none_or(num)
                    && pb.as_ref().is_none_or(num)
                    && a.is_known_at(depth + 1)
                    && b.is_known_at(depth + 1)
            }
            ColorExpr::From {
                model,
                origin,
                channels,
            } => {
                model.is_known()
                    && channels.iter().all(|p| {
                        p.len() <= Self::MAX_OPS
                            && p.iter().all(|op| match op {
                                ChannelOp::Number(n) => num(n),
                                ChannelOp::Channel(i) => *i < 4,
                                ChannelOp::Apply(_) => true,
                            })
                    })
                    && origin.is_known_at(depth + 1)
            }
        }
    }
}

/// An expression inside a `Color::Expr`.
pub type ExprRef = Box<ColorExpr>;

/// The function of a relative color (CSS Color 5 §4): what its channels are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColorModel {
    /// `rgb()`: r, g, b 0–255.
    Rgb,
    /// `hsl()`: h in degrees, s and l 0–100.
    Hsl,
    /// `hwb()`: h in degrees, w and b 0–100.
    Hwb,
    /// `lab()`: l 0–100, a and b.
    Lab,
    /// `lch()`: l 0–100, c, h in degrees.
    Lch,
    /// `oklab()`: l 0–1, a and b.
    Oklab,
    /// `oklch()`: l 0–1, c, h in degrees.
    Oklch,
    /// `color(<space> …)`: the space's channels, 0–1.
    Color(ColorSpace),
    /// A code this version doesn't know.
    Unknown(u8),
}

impl ColorModel {
    /// `color(<space>)` is `16 + ` the space's code.
    pub const COLOR_BASE: u8 = 16;

    /// The code in the buffer.
    pub const fn code(self) -> u8 {
        match self {
            ColorModel::Rgb => 0,
            ColorModel::Hsl => 1,
            ColorModel::Hwb => 2,
            ColorModel::Lab => 3,
            ColorModel::Lch => 4,
            ColorModel::Oklab => 5,
            ColorModel::Oklch => 6,
            ColorModel::Color(s) => Self::COLOR_BASE + s.code(),
            ColorModel::Unknown(c) => c,
        }
    }

    /// From the buffer.
    pub const fn from_code(code: u8) -> Self {
        match code {
            0 => ColorModel::Rgb,
            1 => ColorModel::Hsl,
            2 => ColorModel::Hwb,
            3 => ColorModel::Lab,
            4 => ColorModel::Lch,
            5 => ColorModel::Oklab,
            6 => ColorModel::Oklch,
            c if c >= Self::COLOR_BASE => {
                ColorModel::Color(ColorSpace::from_code(c - Self::COLOR_BASE))
            }
            c => ColorModel::Unknown(c),
        }
    }

    /// Whether this model (and its space, for `color(<space>)`) is known to this version.
    pub const fn is_known(self) -> bool {
        match self {
            ColorModel::Color(s) => s.is_known(),
            ColorModel::Unknown(_) => false,
            _ => true,
        }
    }

    /// The CSS function: `rgb`, `oklch`, `color(display-p3)`.
    pub fn name(self) -> String {
        match self {
            ColorModel::Rgb => "rgb".into(),
            ColorModel::Hsl => "hsl".into(),
            ColorModel::Hwb => "hwb".into(),
            ColorModel::Lab => "lab".into(),
            ColorModel::Lch => "lch".into(),
            ColorModel::Oklab => "oklab".into(),
            ColorModel::Oklch => "oklch".into(),
            ColorModel::Color(s) => format!("color({})", s.name().unwrap_or("?")),
            ColorModel::Unknown(c) => format!("#{c}"),
        }
    }
}

/// One instruction of a channel program: a postfix program over the origin's channels in the
/// function's model (`calc(l + 10%)` is `channel 2, number 10, add`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChannelOp {
    /// Push the origin's channel: 0–2 the color's, 3 its alpha (code 0, then the index).
    Channel(u8),
    /// Push a number (code 1, then the `f32`).
    Number(Num),
    /// Pop the operands of an operation and push its result (its code, no argument).
    Apply(ChannelFn),
}

/// The operations of a channel program, CSS's math functions (CSS Values 4 §10), by code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChannelFn {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
    /// `clamp(min, v, max)`: three operands.
    Clamp,
    Abs,
    Sign,
    Neg,
    /// `round(v, step)` to the nearest.
    Round,
    Mod,
    Rem,
    Pow,
    Sqrt,
    Exp,
    /// The natural logarithm.
    Log,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Hypot,
}

impl ChannelFn {
    /// Every operation, in code order: its code is `2 +` its index.
    pub const ALL: [ChannelFn; 25] = [
        ChannelFn::Add,
        ChannelFn::Sub,
        ChannelFn::Mul,
        ChannelFn::Div,
        ChannelFn::Min,
        ChannelFn::Max,
        ChannelFn::Clamp,
        ChannelFn::Abs,
        ChannelFn::Sign,
        ChannelFn::Neg,
        ChannelFn::Round,
        ChannelFn::Mod,
        ChannelFn::Rem,
        ChannelFn::Pow,
        ChannelFn::Sqrt,
        ChannelFn::Exp,
        ChannelFn::Log,
        ChannelFn::Sin,
        ChannelFn::Cos,
        ChannelFn::Tan,
        ChannelFn::Asin,
        ChannelFn::Acos,
        ChannelFn::Atan,
        ChannelFn::Atan2,
        ChannelFn::Hypot,
    ];

    /// The op code in the buffer.
    pub fn code(self) -> u8 {
        let i = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        2 + u8::try_from(i).unwrap_or(0)
    }

    /// From the buffer; `None` for a code this version doesn't know.
    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.get(usize::from(code.checked_sub(2)?)).copied()
    }

    /// How many operands it takes.
    pub const fn arity(self) -> usize {
        match self {
            ChannelFn::Clamp => 3,
            ChannelFn::Abs
            | ChannelFn::Sign
            | ChannelFn::Neg
            | ChannelFn::Sqrt
            | ChannelFn::Exp
            | ChannelFn::Log
            | ChannelFn::Sin
            | ChannelFn::Cos
            | ChannelFn::Tan
            | ChannelFn::Asin
            | ChannelFn::Acos
            | ChannelFn::Atan => 1,
            _ => 2,
        }
    }

    /// The CSS name.
    pub const fn name(self) -> &'static str {
        match self {
            ChannelFn::Add => "+",
            ChannelFn::Sub => "-",
            ChannelFn::Mul => "*",
            ChannelFn::Div => "/",
            ChannelFn::Min => "min",
            ChannelFn::Max => "max",
            ChannelFn::Clamp => "clamp",
            ChannelFn::Abs => "abs",
            ChannelFn::Sign => "sign",
            ChannelFn::Neg => "neg",
            ChannelFn::Round => "round",
            ChannelFn::Mod => "mod",
            ChannelFn::Rem => "rem",
            ChannelFn::Pow => "pow",
            ChannelFn::Sqrt => "sqrt",
            ChannelFn::Exp => "exp",
            ChannelFn::Log => "log",
            ChannelFn::Sin => "sin",
            ChannelFn::Cos => "cos",
            ChannelFn::Tan => "tan",
            ChannelFn::Asin => "asin",
            ChannelFn::Acos => "acos",
            ChannelFn::Atan => "atan",
            ChannelFn::Atan2 => "atan2",
            ChannelFn::Hypot => "hypot",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_model_is_known_rejects_unknown_model_and_unknown_space() {
        assert!(ColorModel::Rgb.is_known());
        assert!(ColorModel::Color(ColorSpace::DisplayP3).is_known());
        assert!(!ColorModel::Unknown(9).is_known());
        assert!(!ColorModel::Color(ColorSpace::Unknown(99)).is_known());
        assert!(!ColorModel::from_code(9).is_known());
        assert!(!ColorModel::from_code(ColorModel::COLOR_BASE + 99).is_known());

        let from_unknown_space = ColorExpr::From {
            model: ColorModel::Color(ColorSpace::Unknown(99)),
            origin: Color::Current,
            channels: [
                vec![ChannelOp::Channel(0)],
                vec![ChannelOp::Channel(1)],
                vec![ChannelOp::Channel(2)],
                vec![ChannelOp::Channel(3)],
            ],
        };
        assert!(!from_unknown_space.is_known(1));

        let from_known_space = ColorExpr::From {
            model: ColorModel::Color(ColorSpace::DisplayP3),
            origin: Color::Current,
            channels: [
                vec![ChannelOp::Channel(0)],
                vec![ChannelOp::Channel(1)],
                vec![ChannelOp::Channel(2)],
                vec![ChannelOp::Channel(3)],
            ],
        };
        assert!(from_known_space.is_known(1));
    }
}
