//! Shadows with expressions and `text-shadow`, and `clip-path` (CSS Masking 1, CSS
//! Shapes 1): the declared values. The core resolves a shape into a path after layout
//! (`Path`).

use serde::{Deserialize, Serialize};

use crate::background::Position;
use crate::{Calc, Color, LengthPercentage};

/// One shadow of `box-shadow` or `text-shadow` whose lengths may be expressions. A
/// `box-shadow` of plain lengths stays a list of [`crate::BoxShadow`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShadowDecl {
    pub x: Calc,
    pub y: Calc,
    /// Not negative.
    pub blur: Calc,
    /// 0 in `text-shadow`.
    pub spread: Calc,
    /// `Color::Current` when the shadow names none.
    pub color: Color,
    /// Never in `text-shadow`.
    pub inset: bool,
}

/// `clip-path`: a shape and the box it is drawn in, or a box alone (its rounded outline).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipPath {
    pub shape: Option<Shape>,
    pub reference: GeometryBox,
}

/// A basic shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    /// `inset()`, `rect()`, `xywh()`: the offsets of the edges from the box's (top, right,
    /// bottom, left), and the corners' radii (horizontal, vertical; top-left first).
    Inset {
        edges: [Calc; 4],
        round: [(LengthPercentage, LengthPercentage); 4],
    },
    Circle {
        r: ShapeRadius,
        at: Position,
    },
    Ellipse {
        rx: ShapeRadius,
        ry: ShapeRadius,
        at: Position,
    },
    Polygon {
        even_odd: bool,
        points: Vec<(LengthPercentage, LengthPercentage)>,
    },
    /// `path()`: SVG path data, every command made absolute and a curve, in px of the box.
    Path {
        even_odd: bool,
        commands: Vec<PathCommand>,
    },
}

/// A radius of `circle()` or `ellipse()`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ShapeRadius {
    /// A percentage of a circle is of the box's diagonal over √2; of an ellipse, of its side.
    Length(LengthPercentage),
    ClosestSide,
    FarthestSide,
}

/// A command of `path()`, made absolute.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PathCommand {
    Move(f32, f32),
    Line(f32, f32),
    /// Two control points, then the end.
    Cubic([f32; 6]),
    Close,
}

code_enum! {
    /// The reference box of `clip-path` (`fill-box`, `stroke-box` and `view-box` are the border
    /// box: a view has no SVG geometry).
    pub enum GeometryBox: u8 {
        BorderBox = 0 => "border-box",
        PaddingBox = 1 => "padding-box",
        ContentBox = 2 => "content-box",
        MarginBox = 3 => "margin-box",
    }
}

impl ClipPath {
    /// The most points of a polygon and commands of a path.
    pub const MAX_COMMANDS: usize = 4096;

    pub fn is_known(&self) -> bool {
        let fin = |v: f32| v.is_finite();
        let lp = |v: &LengthPercentage| match v {
            LengthPercentage::Length(l) => l.unit.is_known() && fin(l.value),
            LengthPercentage::Percent(p) => fin(*p),
        };
        let pos = |p: &Position| lp(&p.x.offset) && lp(&p.y.offset);
        let radius = |r: &ShapeRadius| match r {
            ShapeRadius::Length(v) => lp(v),
            _ => true,
        };
        self.reference.is_known()
            && self.shape.as_ref().is_none_or(|s| match s {
                Shape::Inset { edges, round } => {
                    edges.iter().all(Calc::is_known) && round.iter().all(|(h, v)| lp(h) && lp(v))
                }
                Shape::Circle { r, at } => radius(r) && pos(at),
                Shape::Ellipse { rx, ry, at } => radius(rx) && radius(ry) && pos(at),
                Shape::Polygon { points, .. } => {
                    points.len() >= 3
                        && points.len() <= Self::MAX_COMMANDS
                        && points.iter().all(|(x, y)| lp(x) && lp(y))
                }
                Shape::Path { commands, .. } => {
                    !commands.is_empty()
                        && commands.len() <= Self::MAX_COMMANDS
                        && matches!(commands[0], PathCommand::Move(..))
                        && commands.iter().all(|c| match c {
                            PathCommand::Move(x, y) | PathCommand::Line(x, y) => fin(*x) && fin(*y),
                            PathCommand::Cubic(v) => v.iter().all(|x| fin(*x)),
                            PathCommand::Close => true,
                        })
                }
            })
    }
}
