//! Layout declarations mapped onto a `taffy::Style`: lengths and limits, grid tracks, alignment,
//! borders.

use css_schema::{self as schema, Style as Decl, StyleProp};
use taffy::geometry::{Point, Rect};
use taffy::prelude::{line, span};
use taffy::style::{
    self as ts, Dimension, GridTemplateComponent, LengthPercentage, LengthPercentageAuto,
};

use crate::calc::{CalcExpr, Calcs};
use crate::units::{Lens, len};

/// CSS's initial layout values as a Taffy style: Taffy's default with `display: block`
/// (Taffy's default is `flex`) and `box-sizing: content-box` (Taffy's is `border-box`). A
/// convenience for the engine's base style; [`layout_style`] takes any base.
pub fn css_initial() -> ts::Style {
    ts::Style {
        display: ts::Display::Block,
        box_sizing: ts::BoxSizing::ContentBox,
        ..ts::Style::default()
    }
}

/// A padding or a gap: never negative (a declaration that is, is used as 0).
fn lp(v: schema::LengthPercentage, lens: &Lens) -> LengthPercentage {
    match v {
        schema::LengthPercentage::Length(l) => LengthPercentage::length(len(l, lens).max(0.0)),
        schema::LengthPercentage::Percent(p) => LengthPercentage::percent(p.max(0.0) / 100.0),
    }
}

/// A size or a flex basis: never negative. The sizing keywords are Taffy's own (CSS Sizing 3
/// §3.2; `stretch` from CSS Sizing 4).
fn dim(v: schema::Dimension, lens: &Lens) -> Dimension {
    match v {
        schema::Dimension::Auto => Dimension::auto(),
        schema::Dimension::Length(l) => Dimension::length(len(l, lens).max(0.0)),
        schema::Dimension::Percent(p) => Dimension::percent(p.max(0.0) / 100.0),
        schema::Dimension::MinContent => Dimension::min_content(),
        schema::Dimension::MaxContent => Dimension::max_content(),
        schema::Dimension::FitContent => Dimension::fit_content(),
        schema::Dimension::FitContentOf(schema::LengthPercentage::Length(l)) => {
            Dimension::fit_content_px(len(l, lens).max(0.0))
        }
        schema::Dimension::FitContentOf(schema::LengthPercentage::Percent(p)) => {
            Dimension::fit_content_percent(p.max(0.0) / 100.0)
        }
        schema::Dimension::Stretch => Dimension::stretch(),
    }
}

/// A smallest or largest size: never negative. For `max-*`, `Auto` is `none`. `stretch` is set
/// after every declaration ([`apply_stretch_limits`]). SHORTCUT: `min-content`, `max-content` and
/// `fit-content` are `auto` (`none`) here: Taffy 0.16 takes them in sizes only, and the compiler
/// warns where that differs from CSS.
fn limit(v: schema::Dimension, lens: &Lens) -> LengthPercentageAuto {
    match v {
        schema::Dimension::Length(l) => LengthPercentageAuto::length(len(l, lens).max(0.0)),
        schema::Dimension::Percent(p) => LengthPercentageAuto::percent(p.max(0.0) / 100.0),
        _ => LengthPercentageAuto::auto(),
    }
}

/// Whether CSS lets the property be negative: a margin and an inset. Every other length
/// property of layout — a padding, a gap, a size, a flex basis — is used as 0 when its
/// declaration comes out below it (CSS Values 4 §10.12 for `calc()`).
fn may_be_negative(p: StyleProp) -> bool {
    matches!(
        p,
        StyleProp::MarginTop
            | StyleProp::MarginRight
            | StyleProp::MarginBottom
            | StyleProp::MarginLeft
            | StyleProp::Top
            | StyleProp::Right
            | StyleProp::Bottom
            | StyleProp::Left
    )
}

/// A margin or an inset: may be negative. The sizing keywords are not values of these
/// (`Style::is_known` refuses them).
fn lpa(v: schema::Dimension, lens: &Lens) -> LengthPercentageAuto {
    match v {
        schema::Dimension::Length(l) => LengthPercentageAuto::length(len(l, lens)),
        schema::Dimension::Percent(p) => LengthPercentageAuto::percent(p / 100.0),
        _ => LengthPercentageAuto::auto(),
    }
}

/// A track size written as an expression: a length now, or — with a percentage — a handle of
/// it for Taffy, which knows the grid's size. Never below 0: a track can't be negative, and
/// CSS clamps a `calc()` to the range its place allows (CSS Values 4 §10.12).
enum TrackCalc {
    Length(f32),
    Handle(taffy::CalcHandle),
}

fn track_calc(c: &schema::Calc, lens: &Lens, calcs: &mut Calcs) -> TrackCalc {
    if c.has_percent() {
        let e = CalcExpr::Max(vec![CalcExpr::Linear(0.0, 0.0), lens.resolve(c)]);
        TrackCalc::Handle(calcs.add(e))
    } else {
        TrackCalc::Length(lens.eval(c).max(0.0))
    }
}

fn min_breadth(b: &schema::Breadth, lens: &Lens, calcs: &mut Calcs) -> ts::MinTrackSizingFunction {
    match *b {
        schema::Breadth::Calc(ref c) => match track_calc(c, lens, calcs) {
            TrackCalc::Length(v) => ts::MinTrackSizingFunction::length(v),
            TrackCalc::Handle(h) => ts::MinTrackSizingFunction::calc(h),
        },
        schema::Breadth::Length(l) => ts::MinTrackSizingFunction::length(len(l, lens)),
        schema::Breadth::Percent(p) => ts::MinTrackSizingFunction::percent(p / 100.0),
        // `fr` is no minimum (the grammar refuses it): `auto`, as CSS treats an invalid one.
        schema::Breadth::Auto | schema::Breadth::Fr(_) => ts::MinTrackSizingFunction::auto(),
        schema::Breadth::MinContent => ts::MinTrackSizingFunction::min_content(),
        schema::Breadth::MaxContent => ts::MinTrackSizingFunction::max_content(),
    }
}

fn max_breadth(b: &schema::Breadth, lens: &Lens, calcs: &mut Calcs) -> ts::MaxTrackSizingFunction {
    match *b {
        schema::Breadth::Calc(ref c) => match track_calc(c, lens, calcs) {
            TrackCalc::Length(v) => ts::MaxTrackSizingFunction::length(v),
            TrackCalc::Handle(h) => ts::MaxTrackSizingFunction::calc(h),
        },
        schema::Breadth::Length(l) => ts::MaxTrackSizingFunction::length(len(l, lens)),
        schema::Breadth::Percent(p) => ts::MaxTrackSizingFunction::percent(p / 100.0),
        schema::Breadth::Fr(f) => ts::MaxTrackSizingFunction::fr(f.max(0.0)),
        schema::Breadth::Auto => ts::MaxTrackSizingFunction::auto(),
        schema::Breadth::MinContent => ts::MaxTrackSizingFunction::min_content(),
        schema::Breadth::MaxContent => ts::MaxTrackSizingFunction::max_content(),
    }
}

/// One track's sizing function.
fn track_size(t: &schema::Track, lens: &Lens, calcs: &mut Calcs) -> ts::TrackSizingFunction {
    let mut one = |b: schema::Breadth| ts::TrackSizingFunction {
        min: min_breadth(&b, lens, calcs),
        max: max_breadth(&b, lens, calcs),
    };
    match *t {
        schema::Track::Length(l) => one(schema::Breadth::Length(l)),
        schema::Track::Percent(p) => one(schema::Breadth::Percent(p)),
        // A flexible track's minimum is `auto` (CSS Grid 2 §7.2.4).
        schema::Track::Fr(f) => ts::TrackSizingFunction {
            min: ts::MinTrackSizingFunction::auto(),
            max: ts::MaxTrackSizingFunction::fr(f.max(0.0)),
        },
        schema::Track::Auto => one(schema::Breadth::Auto),
        schema::Track::MinContent => one(schema::Breadth::MinContent),
        schema::Track::MaxContent => one(schema::Breadth::MaxContent),
        schema::Track::MinMax(ref a, ref b) => ts::TrackSizingFunction {
            min: min_breadth(a, lens, calcs),
            max: max_breadth(b, lens, calcs),
        },
        // One expression is both sides, as one length is; a handle each, as each side owns
        // what it refers to.
        schema::Track::Calc(ref c) => one(schema::Breadth::Calc(c.clone())),
        schema::Track::FitContentCalc(ref c) => ts::TrackSizingFunction {
            min: ts::MinTrackSizingFunction::auto(),
            max: match track_calc(c, lens, calcs) {
                TrackCalc::Length(v) => ts::MaxTrackSizingFunction::fit_content_px(v),
                TrackCalc::Handle(h) => ts::MaxTrackSizingFunction::fit_content_calc(h),
            },
        },
        schema::Track::FitContent(v) => ts::TrackSizingFunction {
            min: ts::MinTrackSizingFunction::auto(),
            max: match v {
                schema::LengthPercentage::Length(l) => {
                    ts::MaxTrackSizingFunction::fit_content_px(len(l, lens).max(0.0))
                }
                schema::LengthPercentage::Percent(p) => {
                    ts::MaxTrackSizingFunction::fit_content_percent(p / 100.0)
                }
            },
        },
    }
}

/// A template's tracks and the names of its lines, for Taffy.
#[allow(clippy::type_complexity)]
fn template(
    t: &schema::GridTemplate,
    lens: &Lens,
    calcs: &mut Calcs,
) -> (Vec<GridTemplateComponent<String>>, Vec<Vec<String>>) {
    let items = t
        .items
        .iter()
        .map(|c| match c {
            schema::GridComponent::Single(tr) => {
                GridTemplateComponent::Single(track_size(tr, lens, calcs))
            }
            schema::GridComponent::Repeat {
                count,
                tracks,
                names,
            } => GridTemplateComponent::Repeat(ts::GridTemplateRepetition {
                count: match count {
                    schema::RepeatCount::Count(n) => ts::RepetitionCount::Count(*n),
                    schema::RepeatCount::AutoFill => ts::RepetitionCount::AutoFill,
                    schema::RepeatCount::AutoFit => ts::RepetitionCount::AutoFit,
                },
                tracks: tracks.iter().map(|t| track_size(t, lens, calcs)).collect(),
                line_names: names.clone(),
            }),
        })
        .collect();
    (items, t.names.clone())
}

fn grid_line(l: &schema::GridLine) -> ts::GridPlacement<String> {
    match l {
        schema::GridLine::Auto => ts::GridPlacement::Auto,
        schema::GridLine::Line(n) => line(*n),
        schema::GridLine::Span(n) => span(*n),
        schema::GridLine::Named(name, n) => ts::GridPlacement::NamedLine(name.clone(), *n),
        schema::GridLine::NamedSpan(name, n) => ts::GridPlacement::NamedSpan(name.clone(), *n),
    }
}

fn areas(a: &schema::GridAreas) -> ts::GridTemplateAreas<String> {
    ts::GridTemplateAreas {
        areas: a
            .areas
            .iter()
            .map(|r| ts::GridTemplateArea {
                name: r.name.clone(),
                row_start: r.row_start,
                row_end: r.row_end,
                column_start: r.column_start,
                column_end: r.column_end,
            })
            .collect(),
        row_count: a.rows,
        column_count: a.columns,
    }
}

fn align_items(v: schema::AlignItems) -> Option<ts::AlignItems> {
    Some(match v {
        schema::AlignItems::Start => ts::AlignItems::START,
        schema::AlignItems::End => ts::AlignItems::END,
        schema::AlignItems::FlexStart => ts::AlignItems::FLEX_START,
        schema::AlignItems::FlexEnd => ts::AlignItems::FLEX_END,
        schema::AlignItems::Center => ts::AlignItems::CENTER,
        schema::AlignItems::Baseline => ts::AlignItems::BASELINE,
        schema::AlignItems::Stretch => ts::AlignItems::STRETCH,
        schema::AlignItems::Normal => ts::AlignItems::NORMAL,
        schema::AlignItems::SelfStart => ts::AlignItems::SELF_START,
        schema::AlignItems::SelfEnd => ts::AlignItems::SELF_END,
        _ => return None,
    })
}

/// `align-self`: `auto` is no value of its own (Taffy's `None`: the parent's `align-items`).
fn align_self(v: schema::AlignSelf) -> Option<Option<ts::AlignSelf>> {
    use schema::AlignItems as I;
    let same = match v {
        schema::AlignSelf::Auto => return Some(None),
        schema::AlignSelf::Start => I::Start,
        schema::AlignSelf::End => I::End,
        schema::AlignSelf::FlexStart => I::FlexStart,
        schema::AlignSelf::FlexEnd => I::FlexEnd,
        schema::AlignSelf::Center => I::Center,
        schema::AlignSelf::Baseline => I::Baseline,
        schema::AlignSelf::Stretch => I::Stretch,
        schema::AlignSelf::Normal => I::Normal,
        schema::AlignSelf::SelfStart => I::SelfStart,
        schema::AlignSelf::SelfEnd => I::SelfEnd,
        _ => return None,
    };
    align_items(same).map(Some)
}

fn align_content(v: schema::AlignContent) -> Option<ts::AlignContent> {
    Some(match v {
        schema::AlignContent::Start => ts::AlignContent::START,
        schema::AlignContent::End => ts::AlignContent::END,
        schema::AlignContent::FlexStart => ts::AlignContent::FLEX_START,
        schema::AlignContent::FlexEnd => ts::AlignContent::FLEX_END,
        schema::AlignContent::Center => ts::AlignContent::CENTER,
        schema::AlignContent::Stretch => ts::AlignContent::STRETCH,
        schema::AlignContent::SpaceBetween => ts::AlignContent::SPACE_BETWEEN,
        schema::AlignContent::SpaceEvenly => ts::AlignContent::SPACE_EVENLY,
        schema::AlignContent::SpaceAround => ts::AlignContent::SPACE_AROUND,
        _ => return None,
    })
}

/// What the engine reads from a node's layout declarations besides the Taffy style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The node's last `order` (0 when none).
    pub order: i32,
    /// The node's last `z-index` (`None` for `auto` or no declaration).
    pub z_index: Option<i32>,
    /// Whether the node's last `display` is `contents`.
    pub contents: bool,
    /// Whether the node's last `display` is `none`.
    pub hidden: bool,
    /// Whether the node establishes a containing block for out-of-flow descendants via
    /// `transform`, `translate`, `rotate`, `scale`, `perspective`, `filter`, or `backdrop-filter`.
    pub contains_oof: bool,
    /// Whether the node's last `position` is `sticky`.
    pub sticky: bool,
    /// The declared `overflow` of each axis before the computed-value rule.
    pub declared_overflow: Point<ts::Overflow>,
}

/// A node's Taffy layout style together with the declaration facts computed in the same pass.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutFacts {
    pub style: ts::Style,
    pub order: i32,
    pub z_index: Option<i32>,
    pub contents: bool,
    pub hidden: bool,
    pub contains_oof: bool,
    pub sticky: bool,
    pub declared_overflow: Point<ts::Overflow>,
}

impl LayoutFacts {
    /// Splits this result into the Taffy style and its declaration [`Facts`].
    pub fn into_parts(self) -> (ts::Style, Facts) {
        (
            self.style,
            Facts {
                order: self.order,
                z_index: self.z_index,
                contents: self.contents,
                hidden: self.hidden,
                contains_oof: self.contains_oof,
                sticky: self.sticky,
                declared_overflow: self.declared_overflow,
            },
        )
    }
}

/// Single-pass accumulator for last-one-wins layout metadata and post-pass inputs.
struct LayoutAcc {
    order: i32,
    z_index: Option<i32>,
    contents: bool,
    hidden: bool,
    inline_level: bool,
    sticky: bool,
    /// Bitmask for `transform`, `translate`, `rotate`, `scale`, `perspective`, `filter`,
    /// `backdrop-filter` (bits 0..7).
    oof_bits: u8,
    declared_overflow: Point<ts::Overflow>,
    border_styles: [Option<schema::LineStyle>; 4],
    border_widths: [bool; 4],
    stretch: [bool; 4],
}

impl LayoutAcc {
    fn new() -> Self {
        Self {
            order: 0,
            z_index: None,
            contents: false,
            hidden: false,
            inline_level: false,
            sticky: false,
            oof_bits: 0,
            declared_overflow: Point {
                x: ts::Overflow::Visible,
                y: ts::Overflow::Visible,
            },
            border_styles: [None; 4],
            border_widths: [false; 4],
            stretch: [false; 4],
        }
    }

    fn set_oof(&mut self, bit: u8, set: bool) {
        if set {
            self.oof_bits |= 1 << bit;
        } else {
            self.oof_bits &= !(1 << bit);
        }
    }

    fn record_wide(&mut self, p: StyleProp) {
        match p {
            StyleProp::Display => {
                self.contents = false;
                self.hidden = false;
                self.inline_level = false;
            }
            StyleProp::Position => self.sticky = false,
            StyleProp::Order => self.order = 0,
            StyleProp::ZIndex => self.z_index = None,
            StyleProp::OverflowX => self.declared_overflow.x = ts::Overflow::Visible,
            StyleProp::OverflowY => self.declared_overflow.y = ts::Overflow::Visible,
            StyleProp::Transform => self.set_oof(0, false),
            StyleProp::Translate => self.set_oof(1, false),
            StyleProp::Rotate => self.set_oof(2, false),
            StyleProp::Scale => self.set_oof(3, false),
            StyleProp::Perspective => self.set_oof(4, false),
            StyleProp::Filter => self.set_oof(5, false),
            StyleProp::BackdropFilter => self.set_oof(6, false),
            StyleProp::BorderTopStyle => self.border_styles[0] = None,
            StyleProp::BorderRightStyle => self.border_styles[1] = None,
            StyleProp::BorderBottomStyle => self.border_styles[2] = None,
            StyleProp::BorderLeftStyle => self.border_styles[3] = None,
            StyleProp::BorderTopWidth => self.border_widths[0] = false,
            StyleProp::BorderRightWidth => self.border_widths[1] = false,
            StyleProp::BorderBottomWidth => self.border_widths[2] = false,
            StyleProp::BorderLeftWidth => self.border_widths[3] = false,
            StyleProp::MinWidth => self.stretch[0] = false,
            StyleProp::MaxWidth => self.stretch[1] = false,
            StyleProp::MinHeight => self.stretch[2] = false,
            StyleProp::MaxHeight => self.stretch[3] = false,
            _ => {}
        }
    }

    fn into_facts(self) -> Facts {
        Facts {
            order: self.order,
            z_index: self.z_index,
            contents: self.contents,
            hidden: self.hidden,
            contains_oof: self.oof_bits != 0,
            sticky: self.sticky,
            declared_overflow: self.declared_overflow,
        }
    }
}

/// Applies one declaration. Returns `false` if it can't be mapped (an unknown keyword, a
/// visual property, a CSS-wide keyword): the style is unchanged. A layout property that Taffy
/// doesn't read (`order`, `z-index`, `container-*`, `scroll-snap-*`, `border-*-style`) is
/// accepted and changes nothing here: the engine reads it from the declarations.
///
/// A `calc()` with a percentage adds its expression to `calcs` (a pending handle, see
/// [`Calcs::take_pending`]).
pub fn apply(s: &mut ts::Style, decl: &Decl, lens: &Lens, calcs: &mut Calcs) -> bool {
    let mut acc = LayoutAcc::new();
    apply_one(s, &mut acc, decl, lens, calcs)
}

fn apply_one(
    s: &mut ts::Style,
    acc: &mut LayoutAcc,
    decl: &Decl,
    lens: &Lens,
    calcs: &mut Calcs,
) -> bool {
    if !decl.is_known() {
        return false;
    }
    match decl {
        Decl::Calc(p, c) => {
            // With a percentage it is Taffy that knows what it is of: the style gets a handle
            // of the expression. Without one it is a length now.
            let (l, d, a) = if c.has_percent() && schema::Calc::PROPS.contains(p) {
                let expr = match lens.resolve(c) {
                    e if may_be_negative(*p) => e,
                    e => CalcExpr::Max(vec![CalcExpr::Linear(0.0, 0.0), e]),
                };
                let h = calcs.add(expr);
                (
                    LengthPercentage::calc(h),
                    Dimension::calc(h),
                    LengthPercentageAuto::calc(h),
                )
            } else {
                let v = match lens.eval(c) {
                    v if may_be_negative(*p) => v,
                    v => v.max(0.0),
                };
                (
                    LengthPercentage::length(v),
                    Dimension::length(v),
                    LengthPercentageAuto::length(v),
                )
            };
            match p {
                StyleProp::FlexBasis => s.flex_basis = d,
                StyleProp::RowGap => s.gap.height = l,
                StyleProp::ColumnGap => s.gap.width = l,
                StyleProp::Width => s.size.width = d,
                StyleProp::Height => s.size.height = d,
                StyleProp::MinWidth => {
                    acc.stretch[0] = false;
                    s.min_size.width = a;
                }
                StyleProp::MinHeight => {
                    acc.stretch[2] = false;
                    s.min_size.height = a;
                }
                StyleProp::MaxWidth => {
                    acc.stretch[1] = false;
                    s.max_size.width = a;
                }
                StyleProp::MaxHeight => {
                    acc.stretch[3] = false;
                    s.max_size.height = a;
                }
                StyleProp::PaddingTop => s.padding.top = l,
                StyleProp::PaddingRight => s.padding.right = l,
                StyleProp::PaddingBottom => s.padding.bottom = l,
                StyleProp::PaddingLeft => s.padding.left = l,
                StyleProp::MarginTop => s.margin.top = a,
                StyleProp::MarginRight => s.margin.right = a,
                StyleProp::MarginBottom => s.margin.bottom = a,
                StyleProp::MarginLeft => s.margin.left = a,
                StyleProp::Top => s.inset.top = a,
                StyleProp::Right => s.inset.right = a,
                StyleProp::Bottom => s.inset.bottom = a,
                StyleProp::Left => s.inset.left = a,
                // A text length (`font-size`, `line-height`…): not layout's.
                _ => return false,
            }
        }
        Decl::CalcSize(p, basis, k, plus) => {
            // `calc-size(<basis>, …)` (CSS Values 5): the basis keyword's size, measured before
            // each layout, in an expression Taffy resolves; a size is never negative.
            let size = CalcExpr::Scale(Box::new(CalcExpr::Size(*basis)), *k);
            let expr = CalcExpr::Max(vec![
                CalcExpr::Linear(0.0, 0.0),
                CalcExpr::Sum(vec![size, lens.resolve(plus)]),
            ]);
            let d = Dimension::calc(calcs.add(expr));
            match p {
                StyleProp::Width => s.size.width = d,
                StyleProp::Height => s.size.height = d,
                _ => return false,
            }
        }
        Decl::FitContentCalc(p, c) => {
            // `fit-content(<calc-sum>)`: never negative (CSS Sizing 3 §3.2 takes a
            // non-negative `<length-percentage>`); with a percentage a handle Taffy resolves
            // against the containing block, without one a length now.
            let target = match p {
                StyleProp::Width => &mut s.size.width,
                StyleProp::Height => &mut s.size.height,
                StyleProp::FlexBasis => &mut s.flex_basis,
                // SHORTCUT: a smallest or largest size is `auto` / `none`, as its other sizing
                // keywords (see `limit`). No calc handle is created for these.
                StyleProp::MinWidth => {
                    acc.stretch[0] = false;
                    s.min_size.width = LengthPercentageAuto::auto();
                    return true;
                }
                StyleProp::MinHeight => {
                    acc.stretch[2] = false;
                    s.min_size.height = LengthPercentageAuto::auto();
                    return true;
                }
                StyleProp::MaxWidth => {
                    acc.stretch[1] = false;
                    s.max_size.width = LengthPercentageAuto::auto();
                    return true;
                }
                StyleProp::MaxHeight => {
                    acc.stretch[3] = false;
                    s.max_size.height = LengthPercentageAuto::auto();
                    return true;
                }
                _ => return false,
            };
            *target = if c.has_percent() {
                let expr = CalcExpr::Max(vec![CalcExpr::Linear(0.0, 0.0), lens.resolve(c)]);
                Dimension::fit_content_calc(calcs.add(expr))
            } else {
                Dimension::fit_content_px(lens.eval(c).max(0.0))
            };
        }
        Decl::Display(v) => {
            s.display = match v {
                // An inline-level box is a block container, a flex container or a grid
                // container inside; what it is outside is `layout_facts`'s.
                schema::Display::Block | schema::Display::Inline | schema::Display::InlineBlock => {
                    ts::Display::Block
                }
                schema::Display::FlowRoot => ts::Display::FlowRoot,
                schema::Display::Flex | schema::Display::InlineFlex => ts::Display::Flex,
                schema::Display::Grid | schema::Display::InlineGrid => ts::Display::Grid,
                schema::Display::None => ts::Display::None,
                // No box: the engine lays the children out as the parent's (`is_contents`) and never lays this
                // node out; a block where it can't be `contents` (the engine's element rules).
                schema::Display::Contents => ts::Display::Block,
                _ => return false,
            };
            acc.inline_level = v.is_inline_level();
            acc.contents = *v == schema::Display::Contents;
            acc.hidden = *v == schema::Display::None;
        }
        Decl::Position(v) => {
            s.position = match v {
                schema::Position::Static => ts::Position::Static,
                schema::Position::Relative => ts::Position::Relative,
                schema::Position::Absolute => ts::Position::Absolute,
                // In flow, and its insets shift nothing (`layout_facts` drops them). Nothing pins
                // it while scrolling yet: the compiler warns (`noeffect::value`).
                schema::Position::Sticky => ts::Position::Relative,
                // Out of flow, against the layout root (the viewport) unless an ancestor claims it (Taffy's
                // `ContainingBlockClaims`).
                schema::Position::Fixed => ts::Position::Fixed,
                _ => return false,
            };
            acc.sticky = *v == schema::Position::Sticky;
        }
        Decl::FlexDirection(v) => {
            s.flex_direction = match v {
                schema::FlexDirection::Row => ts::FlexDirection::Row,
                schema::FlexDirection::Column => ts::FlexDirection::Column,
                schema::FlexDirection::RowReverse => ts::FlexDirection::RowReverse,
                schema::FlexDirection::ColumnReverse => ts::FlexDirection::ColumnReverse,
                _ => return false,
            }
        }
        Decl::BoxSizing(v) => {
            s.box_sizing = match v {
                schema::BoxSizing::BorderBox => ts::BoxSizing::BorderBox,
                schema::BoxSizing::ContentBox => ts::BoxSizing::ContentBox,
                _ => return false,
            }
        }
        Decl::FlexWrap(v) => {
            s.flex_wrap = match v {
                schema::FlexWrap::NoWrap => ts::FlexWrap::NoWrap,
                schema::FlexWrap::Wrap => ts::FlexWrap::Wrap,
                schema::FlexWrap::WrapReverse => ts::FlexWrap::WrapReverse,
                _ => return false,
            }
        }
        Decl::JustifyContent(v) => match align_content(*v) {
            Some(a) => s.justify_content = a,
            None => return false,
        },
        Decl::AlignContent(v) => match align_content(*v) {
            Some(a) => s.align_content = a,
            None => return false,
        },
        Decl::AlignItems(v) => match align_items(*v) {
            Some(a) => s.align_items = a,
            None => return false,
        },
        Decl::AlignSelf(v) => match align_self(*v) {
            Some(a) => s.align_self = a,
            None => return false,
        },
        Decl::FlexGrow(v) => s.flex_grow = v.max(0.0),
        Decl::FlexShrink(v) => s.flex_shrink = v.max(0.0),
        Decl::FlexBasis(v) => s.flex_basis = dim(*v, lens),
        Decl::RowGap(v) => s.gap.height = lp(*v, lens),
        Decl::ColumnGap(v) => s.gap.width = lp(*v, lens),
        Decl::Width(v) => s.size.width = dim(*v, lens),
        Decl::Height(v) => s.size.height = dim(*v, lens),
        Decl::MinWidth(v) => {
            acc.stretch[0] = *v == schema::Dimension::Stretch;
            s.min_size.width = limit(*v, lens);
        }
        Decl::MinHeight(v) => {
            acc.stretch[2] = *v == schema::Dimension::Stretch;
            s.min_size.height = limit(*v, lens);
        }
        Decl::MaxWidth(v) => {
            acc.stretch[1] = *v == schema::Dimension::Stretch;
            s.max_size.width = limit(*v, lens);
        }
        Decl::MaxHeight(v) => {
            acc.stretch[3] = *v == schema::Dimension::Stretch;
            s.max_size.height = limit(*v, lens);
        }
        Decl::AspectRatio(v) => s.aspect_ratio = Some(*v),
        Decl::PaddingTop(v) => s.padding.top = lp(*v, lens),
        Decl::PaddingRight(v) => s.padding.right = lp(*v, lens),
        Decl::PaddingBottom(v) => s.padding.bottom = lp(*v, lens),
        Decl::PaddingLeft(v) => s.padding.left = lp(*v, lens),
        Decl::MarginTop(v) => s.margin.top = lpa(*v, lens),
        Decl::MarginRight(v) => s.margin.right = lpa(*v, lens),
        Decl::MarginBottom(v) => s.margin.bottom = lpa(*v, lens),
        Decl::MarginLeft(v) => s.margin.left = lpa(*v, lens),
        Decl::Top(v) => s.inset.top = lpa(*v, lens),
        Decl::Right(v) => s.inset.right = lpa(*v, lens),
        Decl::Bottom(v) => s.inset.bottom = lpa(*v, lens),
        Decl::Left(v) => s.inset.left = lpa(*v, lens),
        // `Overflow` is `overflow-x`.
        Decl::Overflow(v) | Decl::OverflowY(v) => {
            let o = match v {
                schema::Overflow::Visible => ts::Overflow::Visible,
                schema::Overflow::Hidden => ts::Overflow::Hidden,
                schema::Overflow::Clip => ts::Overflow::Clip,
                schema::Overflow::Scroll => ts::Overflow::Scroll,
                _ => return false,
            };
            if matches!(decl, Decl::Overflow(_)) {
                s.overflow.x = o;
                acc.declared_overflow.x = o;
            } else {
                s.overflow.y = o;
                acc.declared_overflow.y = o;
            }
        }
        // Inputs of scroll snapping, read after layout.
        Decl::ScrollSnapType(_)
        | Decl::ScrollSnapAlign(..)
        | Decl::ScrollSnapStop(_)
        | Decl::ScrollPadding(..)
        | Decl::ScrollMargin(..) => {}
        Decl::GridTemplateColumns(v) => {
            (s.grid_template_columns, s.grid_template_column_names) = template(v, lens, calcs);
        }
        Decl::GridTemplateRows(v) => {
            (s.grid_template_rows, s.grid_template_row_names) = template(v, lens, calcs);
        }
        Decl::GridColumnStart(v) => s.grid_column.start = grid_line(v),
        Decl::GridColumnEnd(v) => s.grid_column.end = grid_line(v),
        Decl::GridRowStart(v) => s.grid_row.start = grid_line(v),
        Decl::GridRowEnd(v) => s.grid_row.end = grid_line(v),
        Decl::GridTemplateAreas(v) => s.grid_template_areas = v.as_ref().map(areas),
        Decl::GridAutoRows(v) => {
            s.grid_auto_rows = v.iter().map(|t| track_size(t, lens, calcs)).collect();
        }
        Decl::GridAutoColumns(v) => {
            s.grid_auto_columns = v.iter().map(|t| track_size(t, lens, calcs)).collect();
        }
        Decl::JustifyItems(v) => match v {
            None => s.justify_items = ts::AlignItems::NORMAL,
            Some(v) => match align_items(*v) {
                Some(a) => s.justify_items = a,
                None => return false,
            },
        },
        Decl::JustifySelf(v) => match v {
            None => s.justify_self = None,
            Some(v) => match align_items(*v) {
                Some(a) => s.justify_self = Some(a),
                None => return false,
            },
        },
        // Taffy has no `order`: the engine gives Taffy the children in order-modified document
        // order ([`crate::order`]).
        Decl::Order(o) => acc.order = *o,
        Decl::GridAutoFlow(v) => {
            s.grid_auto_flow = match v {
                schema::GridAutoFlow::Row => ts::GridAutoFlow::Row,
                schema::GridAutoFlow::Column => ts::GridAutoFlow::Column,
                schema::GridAutoFlow::RowDense => ts::GridAutoFlow::RowDense,
                schema::GridAutoFlow::ColumnDense => ts::GridAutoFlow::ColumnDense,
                _ => return false,
            }
        }
        // Paint order; layout doesn't read it.
        Decl::ZIndex(z) => acc.z_index = *z,
        // A query container's type and names: the engine reads them (size containment, `cq*`);
        // the Taffy style doesn't take them.
        Decl::ContainerType(_) | Decl::ContainerName(_) => {}
        Decl::Direction(d) => {
            s.direction = match d {
                schema::Direction::Ltr => ts::Direction::Ltr,
                schema::Direction::Rtl => ts::Direction::Rtl,
                _ => return false,
            };
        }
        // A border takes space like a CSS border; its color and the rest are visual.
        Decl::BorderTopWidth(l) => {
            acc.border_widths[0] = true;
            s.border.top = LengthPercentage::length(len(*l, lens).max(0.0));
        }
        Decl::BorderRightWidth(l) => {
            acc.border_widths[1] = true;
            s.border.right = LengthPercentage::length(len(*l, lens).max(0.0));
        }
        Decl::BorderBottomWidth(l) => {
            acc.border_widths[2] = true;
            s.border.bottom = LengthPercentage::length(len(*l, lens).max(0.0));
        }
        Decl::BorderLeftWidth(l) => {
            acc.border_widths[3] = true;
            s.border.left = LengthPercentage::length(len(*l, lens).max(0.0));
        }
        // A side whose style is `none` or `hidden` has no width: `layout_facts` reads the last
        // style of each side.
        Decl::BorderTopStyle(k) => acc.border_styles[0] = Some(*k),
        Decl::BorderRightStyle(k) => acc.border_styles[1] = Some(*k),
        Decl::BorderBottomStyle(k) => acc.border_styles[2] = Some(*k),
        Decl::BorderLeftStyle(k) => acc.border_styles[3] = Some(*k),
        // Visual properties that also establish an out-of-flow containing block: not applied to
        // Taffy style (`false`), tracked in `acc`.
        Decl::Transform(list) => {
            acc.set_oof(0, !list.is_empty());
            return false;
        }
        Decl::Transforms(StyleProp::Transform, list) => {
            acc.set_oof(0, !list.is_empty());
            return false;
        }
        Decl::Transforms(StyleProp::Translate, list) => {
            acc.set_oof(1, !list.is_empty());
            return false;
        }
        Decl::Transforms(StyleProp::Rotate, list) => {
            acc.set_oof(2, !list.is_empty());
            return false;
        }
        Decl::Transforms(StyleProp::Scale, list) => {
            acc.set_oof(3, !list.is_empty());
            return false;
        }
        Decl::Perspective(p) => {
            acc.set_oof(4, p.is_some());
            return false;
        }
        Decl::Filters(StyleProp::Filter, list) => {
            acc.set_oof(5, !list.is_empty());
            return false;
        }
        Decl::Filters(StyleProp::BackdropFilter, list) => {
            acc.set_oof(6, !list.is_empty());
            return false;
        }
        Decl::Wide(p, _) => {
            acc.record_wide(*p);
            return false;
        }
        // `Style` is non-exhaustive, and most of it is visual.
        _ => return false,
    }
    true
}

/// Computes the declaration [`Facts`] in one lightweight pass without building a Taffy style.
pub fn facts(decls: &[Decl]) -> Facts {
    let mut acc = LayoutAcc::new();
    for d in decls {
        if !d.is_known() {
            continue;
        }
        match d {
            Decl::Display(v) if v.is_known() => {
                acc.contents = *v == schema::Display::Contents;
                acc.hidden = *v == schema::Display::None;
            }
            Decl::Position(v) if v.is_known() => {
                acc.sticky = *v == schema::Position::Sticky;
            }
            Decl::Order(o) => acc.order = *o,
            Decl::ZIndex(z) => acc.z_index = *z,
            Decl::Overflow(v) | Decl::OverflowY(v) => {
                let o = match v {
                    schema::Overflow::Visible => ts::Overflow::Visible,
                    schema::Overflow::Hidden => ts::Overflow::Hidden,
                    schema::Overflow::Clip => ts::Overflow::Clip,
                    schema::Overflow::Scroll => ts::Overflow::Scroll,
                    _ => continue,
                };
                if matches!(d, Decl::Overflow(_)) {
                    acc.declared_overflow.x = o;
                } else {
                    acc.declared_overflow.y = o;
                }
            }
            Decl::Transform(list) => acc.set_oof(0, !list.is_empty()),
            Decl::Transforms(StyleProp::Transform, list) => acc.set_oof(0, !list.is_empty()),
            Decl::Transforms(StyleProp::Translate, list) => acc.set_oof(1, !list.is_empty()),
            Decl::Transforms(StyleProp::Rotate, list) => acc.set_oof(2, !list.is_empty()),
            Decl::Transforms(StyleProp::Scale, list) => acc.set_oof(3, !list.is_empty()),
            Decl::Perspective(p) => acc.set_oof(4, p.is_some()),
            Decl::Filters(StyleProp::Filter, list) => acc.set_oof(5, !list.is_empty()),
            Decl::Filters(StyleProp::BackdropFilter, list) => acc.set_oof(6, !list.is_empty()),
            Decl::Wide(p, _) => acc.record_wide(*p),
            _ => {}
        }
    }
    acc.into_facts()
}

/// The Taffy style and declaration [`Facts`] of a node in one pass: `base` (the engine's; see
/// [`css_initial`]) and the node's final declarations in cascade order, with lengths resolved by
/// `lens`. CSS-wide keywords must have been resolved by the cascade: one left here is ignored.
///
/// After the declarations, what CSS computes from several of them:
/// - `overflow`: with one axis `hidden` or `scroll`, `visible` and `clip` on the other are
///   `hidden` (CSS's `auto`; Taffy has none).
/// - border widths: a side whose last `border-*-style` is `none`/`hidden`, or that has none
///   (the initial `none`), takes no space — whatever its width, the base's included; a side
///   with a style and no width is `medium` ([`MEDIUM`]).
/// - `aspect-ratio`: the preferred size of each axis is clamped by its `min-*`/`max-*` (see
///   below).
/// - `position: sticky`: no insets (the box stays in flow; nothing pins it yet).
pub fn layout_facts(
    base: ts::Style,
    decls: &[Decl],
    lens: &Lens,
    calcs: &mut Calcs,
) -> LayoutFacts {
    let mut s = base;
    let mut acc = LayoutAcc::new();
    for d in decls {
        apply_one(&mut s, &mut acc, d, lens, calcs);
    }
    {
        let scrolls = |o: ts::Overflow| matches!(o, ts::Overflow::Hidden | ts::Overflow::Scroll);
        if scrolls(s.overflow.x) || scrolls(s.overflow.y) {
            for o in [&mut s.overflow.x, &mut s.overflow.y] {
                if !scrolls(*o) {
                    *o = ts::Overflow::Hidden;
                }
            }
        }
    }
    let drawn = acc.border_styles.map(|st| !st.is_none_or(no_border));
    for ((side, drawn), declared) in [
        &mut s.border.top,
        &mut s.border.right,
        &mut s.border.bottom,
        &mut s.border.left,
    ]
    .into_iter()
    .zip(drawn)
    .zip(acc.border_widths)
    {
        if !drawn {
            *side = LengthPercentage::length(0.0);
        } else if !declared {
            *side = LengthPercentage::length(MEDIUM);
        }
    }
    if acc.stretch.contains(&true) {
        apply_stretch_limits(&mut s, acc.stretch, calcs);
    }
    // A ratio transfers the size of an axis after its `min-*` and `max-*` (CSS Sizing 4 §5).
    // Taffy transfers the preferred size before it clamps it, so an item's base size came from
    // `width: 100%` past its `max-width`: the clamp goes into the preferred size, which leaves
    // the used size of that axis as it was.
    if s.aspect_ratio.is_some() {
        s.size.width = clamped_size(s.size.width, s.min_size.width, s.max_size.width, calcs);
        s.size.height = clamped_size(s.size.height, s.min_size.height, s.max_size.height, calcs);
    }
    // An inline-level box (`inline-flex`, `inline-block`, …). As a flex or grid item it is
    // blockified (CSS Display 3 §2.7): the flag below is read by block layout only. In a block
    // container an inline-level box is sized shrink-to-fit and is its own formatting context
    // (CSS 2.1 §10.3.9), which is how Taffy's block layout sizes an item it is told is a table:
    // not stretched to the container, its width its content's within the space there is. Out of
    // flow it is blockified too, and stretches between its insets as a block does.
    // SHORTCUT: there are no line boxes. Two inline-level boxes in a block container stand
    // one under the other, not side by side on a line; put them in a flex row. docs/TAILWIND.md.
    s.item_is_table = acc.inline_level && !s.position.is_out_of_flow();
    if acc.sticky {
        s.inset = Rect {
            left: LengthPercentageAuto::auto(),
            right: LengthPercentageAuto::auto(),
            top: LengthPercentageAuto::auto(),
            bottom: LengthPercentageAuto::auto(),
        };
    }
    LayoutFacts {
        style: s,
        order: acc.order,
        z_index: acc.z_index,
        contents: acc.contents,
        hidden: acc.hidden,
        contains_oof: acc.oof_bits != 0,
        sticky: acc.sticky,
        declared_overflow: acc.declared_overflow,
    }
}

/// The Taffy style of a node: thin wrapper over [`layout_facts`].
pub fn layout_style(base: ts::Style, decls: &[Decl], lens: &Lens, calcs: &mut Calcs) -> ts::Style {
    layout_facts(base, decls, lens, calcs).style
}

/// The `overflow` of each axis as the declarations give it, before the computed-value rule
/// [`layout_style`] applies for the layout (`visible` beside a scrolling axis is `hidden` there):
/// the last declaration of each axis, `visible` without one.
pub fn declared_overflow(decls: &[Decl]) -> Point<ts::Overflow> {
    facts(decls).declared_overflow
}

/// Whether the user can't scroll each axis (x, y) of a scroll container whose declared `overflow`
/// is `declared` (CSS Overflow 3 §3.1). An axis scrolls when it is `scroll` (`auto` is `scroll`
/// here), or `visible` beside an axis that is `scroll` or `hidden`: it computes to `auto`.
/// `hidden` and `clip` never scroll by the user's hand, and neither does `visible` beside
/// `visible` or `clip` (the box is no scroll container then).
pub fn scroll_locks(declared: Point<ts::Overflow>) -> (bool, bool) {
    use ts::Overflow as O;
    let scrolls = |axis: O, other: O| {
        axis == O::Scroll || (axis == O::Visible && matches!(other, O::Scroll | O::Hidden))
    };
    (
        !scrolls(declared.x, declared.y),
        !scrolls(declared.y, declared.x),
    )
}

/// `stretch` in `min-*` / `max-*` (CSS Sizing 4 §3.1): the containing block's size less the box's
/// margins (an `auto` one as 0), as a border box, never negative. Taffy 0.16 takes no sizing
/// keyword in a limit, but this one needs no measuring: it is a percentage of the same containing
/// block a percentage limit is of, so it is that expression (`calc(100% - margins)`, less the
/// padding and border for `box-sizing: content-box`), and like a percentage it is unset where the
/// containing block's size is indefinite. In the block axis a percentage margin or padding is of
/// the containing block's width, which no expression of its height can say: the bound stays unset
/// there (SHORTCUT, a rare combination).
fn apply_stretch_limits(s: &mut ts::Style, stretch: [bool; 4], calcs: &mut Calcs) {
    use taffy::CompactLength as C;
    let term = |c: C, calcs: &Calcs| -> Option<CalcExpr> {
        match c.tag() {
            C::AUTO_TAG => Some(CalcExpr::Linear(0.0, 0.0)),
            C::LENGTH_TAG => Some(CalcExpr::Linear(c.value(), 0.0)),
            C::PERCENT_TAG => Some(CalcExpr::Linear(0.0, c.value())),
            _ if c.is_plain_calc() => calcs.expr(c.calc_value()).cloned(),
            _ => None,
        }
    };
    let content_box = s.box_sizing == ts::BoxSizing::ContentBox;
    for (horizontal, slots) in [(true, [0, 1]), (false, [2, 3])] {
        if !slots.iter().any(|&i| stretch[i]) {
            continue;
        }
        let mut outside = if horizontal {
            vec![s.margin.left.into_raw(), s.margin.right.into_raw()]
        } else {
            vec![s.margin.top.into_raw(), s.margin.bottom.into_raw()]
        };
        if content_box {
            outside.extend(if horizontal {
                [
                    s.padding.left,
                    s.padding.right,
                    s.border.left,
                    s.border.right,
                ]
                .map(|v| v.into_raw())
            } else {
                [
                    s.padding.top,
                    s.padding.bottom,
                    s.border.top,
                    s.border.bottom,
                ]
                .map(|v| v.into_raw())
            });
        }
        let terms: Option<Vec<CalcExpr>> = outside.into_iter().map(|c| term(c, calcs)).collect();
        let value = terms
            .filter(|ts| horizontal || !ts.iter().any(CalcExpr::has_fraction))
            .map(|ts| {
                let handle = calcs.add(CalcExpr::Max(vec![
                    CalcExpr::Linear(0.0, 0.0),
                    CalcExpr::Sum(vec![
                        CalcExpr::Linear(0.0, 1.0),
                        CalcExpr::Scale(Box::new(CalcExpr::Sum(ts)), -1.0),
                    ]),
                ]));
                LengthPercentageAuto::calc(handle)
            })
            .unwrap_or(LengthPercentageAuto::auto());
        let (min, max) = if horizontal {
            (&mut s.min_size.width, &mut s.max_size.width)
        } else {
            (&mut s.min_size.height, &mut s.max_size.height)
        };
        if stretch[slots[0]] {
            *min = value;
        }
        if stretch[slots[1]] {
            *max = value;
        }
    }
}

/// `max(min, min(size, max))` of one axis, as one expression; the size as it is when it is
/// `auto` or neither bound is set.
fn clamped_size(
    size: Dimension,
    min: LengthPercentageAuto,
    max: LengthPercentageAuto,
    calcs: &mut Calcs,
) -> Dimension {
    use taffy::CompactLength as C;
    let expr = |c: C, calcs: &Calcs| match c.tag() {
        C::LENGTH_TAG => Some(CalcExpr::Linear(c.value(), 0.0)),
        C::PERCENT_TAG => Some(CalcExpr::Linear(0.0, c.value())),
        _ if c.is_plain_calc() => calcs.expr(c.calc_value()).cloned(),
        _ => None,
    };
    let Some(mut e) = expr(size.into_raw(), calcs) else {
        return size;
    };
    let (lo, hi) = (expr(min.into_raw(), calcs), expr(max.into_raw(), calcs));
    if lo.is_none() && hi.is_none() {
        return size;
    }
    if let Some(hi) = hi {
        e = CalcExpr::Min(vec![e, hi]);
    }
    if let Some(lo) = lo {
        e = CalcExpr::Max(vec![lo, e]);
    }
    if !e.has_fraction() {
        return Dimension::length(e.eval(0.0));
    }
    Dimension::calc(calcs.add(e))
}

/// `medium`, the initial `border-width`, in pt.
pub const MEDIUM: f32 = 3.0;

/// The last `border-*-style` of each side (top, right, bottom, left) — `None` for a side
/// without one, or whose last is a CSS-wide keyword (none of them inherits: the initial value,
/// `none`) — and whether its last width declaration is a width (a CSS-wide keyword puts back
/// the initial `medium`).
pub fn border_decls(decls: &[Decl]) -> ([Option<schema::LineStyle>; 4], [bool; 4]) {
    let (mut styles, mut widths) = ([None; 4], [false; 4]);
    for d in decls {
        match d {
            Decl::BorderTopStyle(k) => styles[0] = Some(*k),
            Decl::BorderRightStyle(k) => styles[1] = Some(*k),
            Decl::BorderBottomStyle(k) => styles[2] = Some(*k),
            Decl::BorderLeftStyle(k) => styles[3] = Some(*k),
            Decl::BorderTopWidth(_) => widths[0] = true,
            Decl::BorderRightWidth(_) => widths[1] = true,
            Decl::BorderBottomWidth(_) => widths[2] = true,
            Decl::BorderLeftWidth(_) => widths[3] = true,
            Decl::Wide(p, _) => match p {
                StyleProp::BorderTopStyle => styles[0] = None,
                StyleProp::BorderRightStyle => styles[1] = None,
                StyleProp::BorderBottomStyle => styles[2] = None,
                StyleProp::BorderLeftStyle => styles[3] = None,
                StyleProp::BorderTopWidth => widths[0] = false,
                StyleProp::BorderRightWidth => widths[1] = false,
                StyleProp::BorderBottomWidth => widths[2] = false,
                StyleProp::BorderLeftWidth => widths[3] = false,
                _ => {}
            },
            _ => {}
        }
    }
    (styles, widths)
}

/// Whether a border style draws nothing (its side's width computes to 0).
pub fn no_border(s: schema::LineStyle) -> bool {
    matches!(s, schema::LineStyle::None | schema::LineStyle::Hidden)
}
