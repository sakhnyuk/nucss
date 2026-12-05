//! The values of the CSS of motion: keyframe animations,
//! timelines, shared elements. The declarations that hold them are [`crate::Style`]'s; what the
//! core computes from them reaches hosts as `SetAnimations`, `Timeline` and `NavZoom`.

use serde::{Deserialize, Serialize};

use crate::style::LengthPercentage;

code_enum! {
    /// `animation-direction` (CSS Animations 1); the codes are `SetAnimations`'.
    pub enum AnimationDirection: u8 {
        Normal = 0 => "normal",
        Reverse = 1 => "reverse",
        Alternate = 2 => "alternate",
        AlternateReverse = 3 => "alternate-reverse",
    }
}

code_enum! {
    /// `animation-fill-mode`; the codes are `SetAnimations`'.
    pub enum FillMode: u8 {
        None = 0 => "none",
        Forwards = 1 => "forwards",
        Backwards = 2 => "backwards",
        Both = 3 => "both",
    }
}

code_enum! {
    /// `animation-play-state`.
    pub enum PlayState: u8 {
        Running = 0 => "running",
        Paused = 1 => "paused",
    }
}

code_enum! {
    /// `animation-composition` (CSS Animations 2 §4.9): how an animation's value combines with
    /// the value under it.
    pub enum Composition: u8 {
        Replace = 0 => "replace",
        Add = 1 => "add",
        Accumulate = 2 => "accumulate",
    }
}

code_enum! {
    /// The axis of a scroll or view timeline (Scroll-driven Animations 1): `block` is `y` and
    /// `inline` is `x` in the horizontal, left-to-right writing mode, the only one here.
    pub enum TimelineAxis: u8 {
        Block = 0 => "block",
        Inline = 1 => "inline",
        X = 2 => "x",
        Y = 3 => "y",
    }
}

impl TimelineAxis {
    /// Whether it is the vertical axis.
    pub const fn is_vertical(self) -> bool {
        matches!(self, TimelineAxis::Block | TimelineAxis::Y)
    }
}

code_enum! {
    /// The scroll container of `scroll()`.
    pub enum Scroller: u8 {
        Nearest = 0 => "nearest",
        Root = 1 => "root",
        Itself = 2 => "self",
    }
}

code_enum! {
    /// A named range of a view timeline (`animation-range`, Scroll-driven Animations 1 §4).
    pub enum RangeName: u8 {
        Cover = 0 => "cover",
        Contain = 1 => "contain",
        Entry = 2 => "entry",
        Exit = 3 => "exit",
        EntryCrossing = 4 => "entry-crossing",
        ExitCrossing = 5 => "exit-crossing",
    }
}

/// One `view-timeline-inset` side: `auto`, or a length or percentage of the scrollport.
pub type Inset = Option<LengthPercentage>;

/// An item of `animation-timeline`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AnimationTimeline {
    /// The clock.
    Auto,
    /// No timeline: the animation is inactive.
    None,
    /// A named timeline: `--page`.
    Named(String),
    /// `scroll(<scroller> <axis>)`: an anonymous scroll progress timeline.
    ScrollProgress(Scroller, TimelineAxis),
    /// `view(<axis> <inset>)`: an anonymous view progress timeline, the insets at the start
    /// and the end.
    ViewProgress(TimelineAxis, Inset, Inset),
}

/// One end of `animation-range`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RangeEdge {
    /// The timeline's start (or end).
    Normal,
    /// An offset from the timeline's start: a length, or a percentage of the timeline.
    Offset(LengthPercentage),
    /// A named range of a view timeline, with an offset into it (`entry 20%`; 0% at the start
    /// and 100% at the end when left out).
    Named(RangeName, Option<LengthPercentage>),
}

/// `timeline-scope`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TimelineScope {
    None,
    All,
    Names(Vec<String>),
}

/// Whether a name is a `<dashed-ident>`: `--` and at least one more character.
pub fn is_dashed(name: &str) -> bool {
    name.len() > 2 && name.starts_with("--")
}
