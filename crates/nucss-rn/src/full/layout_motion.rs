//! Frame-by-frame CSS transitions of layout properties (`width`, `height`, `margin-*`, `padding-*`,
//! `top`/`right`/`bottom`/`left`, `gap`, `flex-grow`/`flex-shrink`/`flex-basis`, `border-*-width`)
//! for `CssView` nodes in `--features full`.
//!
//! Zero `unsafe` code, zero `thread_local!` state.

use css_layout::Calcs;
use css_motion::Transitions;
use css_motion::interp::{self, op};
use css_paint::StyleValue;
use css_schema::StyleProp;
use css_values::CalcExpr;
use taffy::{
    CalcHandle, CompactLength, CoreStyle, Dimension, FlexboxContainerStyle, FlexboxItemStyle,
    LayoutStyle, LengthPercentage, LengthPercentageAuto, Style,
};

/// A layout property of a style as Taffy holds it, used to fast-skip unchanged properties.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Raw {
    Number(f32),
    Length(CompactLength),
    None,
}

#[inline]
pub(crate) fn raw<S: CoreStyle + FlexboxContainerStyle + FlexboxItemStyle>(
    s: &S,
    prop: StyleProp,
) -> Raw {
    use StyleProp as P;
    Raw::Length(match prop {
        P::FlexGrow => return Raw::Number(s.flex_grow()),
        P::FlexShrink => return Raw::Number(s.flex_shrink()),
        P::FlexBasis => s.flex_basis().into_raw(),
        P::RowGap => s.gap().height.into_raw(),
        P::ColumnGap => s.gap().width.into_raw(),
        P::Width => s.size().width.into_raw(),
        P::Height => s.size().height.into_raw(),
        P::MinWidth => s.min_size().width.into_raw(),
        P::MinHeight => s.min_size().height.into_raw(),
        P::MaxWidth => s.max_size().width.into_raw(),
        P::MaxHeight => s.max_size().height.into_raw(),
        P::PaddingTop => s.padding().top.into_raw(),
        P::PaddingRight => s.padding().right.into_raw(),
        P::PaddingBottom => s.padding().bottom.into_raw(),
        P::PaddingLeft => s.padding().left.into_raw(),
        P::MarginTop => s.margin().top.into_raw(),
        P::MarginRight => s.margin().right.into_raw(),
        P::MarginBottom => s.margin().bottom.into_raw(),
        P::MarginLeft => s.margin().left.into_raw(),
        P::Top => s.inset().top.into_raw(),
        P::Right => s.inset().right.into_raw(),
        P::Bottom => s.inset().bottom.into_raw(),
        P::Left => s.inset().left.into_raw(),
        P::BorderTopWidth => s.border().top.into_raw(),
        P::BorderRightWidth => s.border().right.into_raw(),
        P::BorderBottomWidth => s.border().bottom.into_raw(),
        P::BorderLeftWidth => s.border().left.into_raw(),
        _ => return Raw::None,
    })
}

/// A length of a layout style as a value transitions compare and interpolate.
fn length(raw: CompactLength, calcs: &Calcs) -> StyleValue {
    match raw.tag() {
        CompactLength::LENGTH_TAG => interp::from_linear(raw.value(), 0.0),
        CompactLength::PERCENT_TAG => interp::from_linear(0.0, raw.value()),
        _ if raw.is_plain_calc() => match calcs.expr(raw.calc_value()) {
            Some(CalcExpr::Linear(pt, fraction)) => interp::from_linear(*pt, *fraction),
            Some(e) => {
                let mut out = Vec::new();
                encode(e, &mut out);
                StyleValue::Numbers(out.into())
            }
            None => StyleValue::Null,
        },
        _ => StyleValue::Null,
    }
}

fn encode(e: &CalcExpr, out: &mut Vec<f32>) {
    let list = |code: f32, items: &[CalcExpr], out: &mut Vec<f32>| {
        out.extend([code, items.len() as f32]);
        for i in items {
            encode(i, out);
        }
    };
    match e {
        CalcExpr::Linear(pt, fraction) => out.extend([op::LINEAR, *pt, *fraction]),
        CalcExpr::Scale(inner, k) => {
            out.extend([op::SCALE, *k]);
            encode(inner, out);
        }
        CalcExpr::Sum(items) => list(op::SUM, items, out),
        CalcExpr::Min(items) => list(op::MIN, items, out),
        CalcExpr::Max(items) => list(op::MAX, items, out),
        CalcExpr::Size(basis) => out.extend([op::SIZE, f32::from(basis.code())]),
    }
}

fn decode(e: &[f32]) -> Option<(CalcExpr, &[f32])> {
    let (&code, rest) = e.split_first()?;
    let list = |rest: &[f32]| -> Option<(Vec<CalcExpr>, usize)> {
        let (&n, mut rest) = rest.split_first()?;
        let total = rest.len();
        let mut items = Vec::new();
        for _ in 0..n as usize {
            let (item, after) = decode(rest)?;
            items.push(item);
            rest = after;
        }
        Some((items, 1 + total - rest.len()))
    };
    if code == op::LINEAR {
        let [pt, fraction, rest @ ..] = rest else {
            return None;
        };
        Some((CalcExpr::Linear(*pt, *fraction), rest))
    } else if code == op::SCALE {
        let (&k, rest) = rest.split_first()?;
        let (inner, rest) = decode(rest)?;
        Some((CalcExpr::Scale(Box::new(inner), k), rest))
    } else if code == op::SIZE {
        let (&basis, rest) = rest.split_first()?;
        let basis = css_schema::SizeBasis::from_code(basis as u8);
        basis.is_known().then_some((CalcExpr::Size(basis), rest))
    } else {
        let (items, used) = list(rest)?;
        let rest = &rest[used..];
        if code == op::SUM {
            Some((CalcExpr::Sum(items), rest))
        } else if code == op::MIN {
            Some((CalcExpr::Min(items), rest))
        } else if code == op::MAX {
            Some((CalcExpr::Max(items), rest))
        } else {
            None
        }
    }
}

fn keyword_size(raw: CompactLength) -> StyleValue {
    use css_schema::SizeBasis as B;
    let basis = match raw.tag() {
        CompactLength::AUTO_TAG => B::Auto,
        CompactLength::MIN_CONTENT_TAG => B::MinContent,
        CompactLength::MAX_CONTENT_TAG => B::MaxContent,
        CompactLength::FIT_CONTENT_KEYWORD_TAG => B::FitContent,
        CompactLength::STRETCH_TAG => B::Stretch,
        _ => return StyleValue::Null,
    };
    StyleValue::Numbers([op::SIZE, f32::from(basis.code())].as_slice().into())
}

/// Extracts a layout property value for transition comparison and interpolation.
pub(crate) fn get<S: CoreStyle + FlexboxContainerStyle + FlexboxItemStyle>(
    s: &S,
    prop: StyleProp,
    calcs: &Calcs,
    keywords: bool,
) -> StyleValue {
    match raw(s, prop) {
        Raw::Number(n) => StyleValue::Number(n),
        Raw::Length(l) => match length(l, calcs) {
            StyleValue::Null if keywords && matches!(prop, StyleProp::Width | StyleProp::Height) => {
                keyword_size(l)
            }
            v => v,
        },
        Raw::None => StyleValue::Null,
    }
}

fn signed(prop: StyleProp) -> bool {
    use StyleProp as P;
    matches!(
        prop,
        P::MarginTop
            | P::MarginRight
            | P::MarginBottom
            | P::MarginLeft
            | P::Top
            | P::Right
            | P::Bottom
            | P::Left
    )
}

#[derive(Clone, Copy)]
enum SafeLen {
    Length(f32),
    Percent(f32),
    Calc(CalcHandle),
}

impl SafeLen {
    #[inline]
    fn dim(self) -> Dimension {
        match self {
            Self::Length(v) => Dimension::length(v),
            Self::Percent(v) => Dimension::percent(v),
            Self::Calc(h) => Dimension::calc(h),
        }
    }

    #[inline]
    fn lpa(self) -> LengthPercentageAuto {
        match self {
            Self::Length(v) => LengthPercentageAuto::length(v),
            Self::Percent(v) => LengthPercentageAuto::percent(v),
            Self::Calc(h) => LengthPercentageAuto::calc(h),
        }
    }

    #[inline]
    fn lp(self) -> LengthPercentage {
        match self {
            Self::Length(v) => LengthPercentage::length(v),
            Self::Percent(v) => LengthPercentage::percent(v),
            Self::Calc(h) => LengthPercentage::calc(h),
        }
    }
}

fn assign(s: &mut Style, prop: StyleProp, v: SafeLen) {
    use StyleProp as P;
    match prop {
        P::FlexBasis => s.flex_basis = v.dim(),
        P::RowGap => s.gap.height = v.lp(),
        P::ColumnGap => s.gap.width = v.lp(),
        P::Width => s.size.width = v.dim(),
        P::Height => s.size.height = v.dim(),
        P::MinWidth => s.min_size.width = v.lpa(),
        P::MinHeight => s.min_size.height = v.lpa(),
        P::MaxWidth => s.max_size.width = v.lpa(),
        P::MaxHeight => s.max_size.height = v.lpa(),
        P::PaddingTop => s.padding.top = v.lp(),
        P::PaddingRight => s.padding.right = v.lp(),
        P::PaddingBottom => s.padding.bottom = v.lp(),
        P::PaddingLeft => s.padding.left = v.lp(),
        P::MarginTop => s.margin.top = v.lpa(),
        P::MarginRight => s.margin.right = v.lpa(),
        P::MarginBottom => s.margin.bottom = v.lpa(),
        P::MarginLeft => s.margin.left = v.lpa(),
        P::Top => s.inset.top = v.lpa(),
        P::Right => s.inset.right = v.lpa(),
        P::Bottom => s.inset.bottom = v.lpa(),
        P::Left => s.inset.left = v.lpa(),
        P::BorderTopWidth => s.border.top = v.lp(),
        P::BorderRightWidth => s.border.right = v.lp(),
        P::BorderBottomWidth => s.border.bottom = v.lp(),
        P::BorderLeftWidth => s.border.left = v.lp(),
        _ => {}
    }
}

fn set_number(s: &mut Style, prop: StyleProp, n: f32) {
    use StyleProp as P;
    match prop {
        P::FlexGrow => s.flex_grow = n.max(0.0),
        P::FlexShrink => s.flex_shrink = n.max(0.0),
        _ => {}
    }
}

fn set_linear(s: &mut Style, prop: StyleProp, pt: f32, fraction: f32, calcs: &mut Calcs) {
    let floor = |n: f32| if signed(prop) { n } else { n.max(0.0) };
    let v = if fraction == 0.0 {
        SafeLen::Length(floor(pt))
    } else if pt == 0.0 {
        SafeLen::Percent(floor(fraction))
    } else {
        let expr = CalcExpr::Linear(pt, fraction);
        let expr = if signed(prop) {
            expr
        } else {
            CalcExpr::Max(vec![expr, CalcExpr::Linear(0.0, 0.0)])
        };
        SafeLen::Calc(calcs.add(expr))
    };
    assign(s, prop, v);
}

fn set_linear_in_flight(
    s: &mut Style,
    prop: StyleProp,
    (pt, fraction): (f32, f32),
    (end_pt, end_fraction): (f32, f32),
    scale: f32,
    calcs: &mut Calcs,
) {
    if scale <= 0.0 {
        set_linear(s, prop, pt, fraction, calcs);
        return;
    }
    if fraction == end_fraction {
        let (pt, end_pt, k) = (f64::from(pt), f64::from(end_pt), f64::from(scale));
        let stepped = end_pt + ((pt - end_pt) * k).round() / k;
        set_linear(s, prop, stepped as f32, fraction, calcs);
        return;
    }
    let (expr, end, min) = if signed(prop) {
        (
            CalcExpr::Linear(pt, fraction),
            CalcExpr::Linear(end_pt, end_fraction),
            f32::NEG_INFINITY,
        )
    } else {
        let zero = || CalcExpr::Linear(0.0, 0.0);
        (
            CalcExpr::Max(vec![CalcExpr::Linear(pt, fraction), zero()]),
            CalcExpr::Max(vec![CalcExpr::Linear(end_pt, end_fraction), zero()]),
            0.0,
        )
    };
    assign(
        s,
        prop,
        SafeLen::Calc(calcs.add_stepped(expr, end, scale, min)),
    );
}

fn expression(v: &StyleValue) -> Option<CalcExpr> {
    match (interp::linear(v), v) {
        (Some((pt, fraction)), _) => Some(CalcExpr::Linear(pt, fraction)),
        (None, StyleValue::Numbers(e)) => match decode(e) {
            Some((expr, [])) => Some(expr),
            _ => None,
        },
        _ => None,
    }
}

fn set(s: &mut Style, prop: StyleProp, v: &StyleValue, calcs: &mut Calcs) {
    if let StyleValue::Number(n) = v {
        set_number(s, prop, *n);
        return;
    }
    if let Some((pt, fraction)) = interp::linear(v) {
        set_linear(s, prop, pt, fraction, calcs);
        return;
    }
    let Some(expr) = expression(v) else {
        return;
    };
    let expr = if signed(prop) {
        expr
    } else {
        CalcExpr::Max(vec![expr, CalcExpr::Linear(0.0, 0.0)])
    };
    assign(s, prop, SafeLen::Calc(calcs.add(expr)));
}

fn set_in_flight(
    s: &mut Style,
    prop: StyleProp,
    v: &StyleValue,
    end: &StyleValue,
    scale: f32,
    calcs: &mut Calcs,
) {
    if scale <= 0.0 {
        set(s, prop, v, calcs);
        return;
    }
    if let (Some(cur), Some(end_lin)) = (interp::linear(v), interp::linear(end)) {
        set_linear_in_flight(s, prop, cur, end_lin, scale, calcs);
        return;
    }
    let (Some(expr), Some(end)) = (expression(v), expression(end)) else {
        set(s, prop, v, calcs);
        return;
    };
    if expr.size_basis().is_some() || end.size_basis().is_some() {
        set(s, prop, v, calcs);
        return;
    }
    let (expr, end, min) = if signed(prop) {
        (expr, end, f32::NEG_INFINITY)
    } else {
        let zero = || CalcExpr::Linear(0.0, 0.0);
        (
            CalcExpr::Max(vec![expr, zero()]),
            CalcExpr::Max(vec![end, zero()]),
            0.0,
        )
    };
    assign(
        s,
        prop,
        SafeLen::Calc(calcs.add_stepped(expr, end, scale, min)),
    );
}

/// Schedule metadata produced by stepping active layout transitions at `now_s`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StepMeta {
    /// True if at least one layout transition is currently past its delay and needs display-link frames.
    pub frames: bool,
    /// Earliest future start timestamp (clock seconds) among delayed layout transitions.
    pub wake: Option<f64>,
}

/// Produces a stepped `LayoutStyle` by overlaying every active layout transition in `transitions`
/// at `now_s` on top of `target`. Any `calc()` handles allocated are pending in `calcs` for the
/// caller to `take_pending()` + `claim()`.
pub(crate) fn step_transitions(
    target: &LayoutStyle,
    transitions: &Transitions,
    now_s: f64,
    scale: f32,
    calcs: &mut Calcs,
) -> (LayoutStyle, StepMeta) {
    let mut style = target.to_style();
    let mut frames = false;
    let mut wake: Option<f64> = None;
    let mut wake_at = |at: f64| {
        if at > now_s {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
    };

    for r in &transitions.running {
        if !interp::is_layout(r.prop) {
            continue;
        }
        if r.active_at(now_s) {
            frames = true;
        } else {
            wake_at(r.starts_at());
        }
        let p = r.progress(now_s);
        let before_start = now_s <= r.starts_at();
        if let Some(from) = r.from.as_ref() {
            if let (StyleValue::Number(a), StyleValue::Number(b)) = (from, &r.to) {
                let v = if before_start {
                    *a
                } else {
                    (f64::from(*a) + (f64::from(*b) - f64::from(*a)) * p) as f32
                };
                set_number(&mut style, r.prop, v);
                continue;
            }
            if let (Some(la), Some(lb)) = (interp::linear(from), interp::linear(&r.to)) {
                let cur = if before_start {
                    la
                } else {
                    interp::linear_mix(la, lb, p)
                };
                if p > 0.0 {
                    set_linear_in_flight(&mut style, r.prop, cur, lb, scale, calcs);
                } else {
                    set_linear(&mut style, r.prop, cur.0, cur.1, calcs);
                }
                continue;
            }
        }
        if let Some(v) = r.current_at(now_s, p) {
            if p > 0.0 {
                set_in_flight(&mut style, r.prop, &v, &r.to, scale, calcs);
            } else {
                set(&mut style, r.prop, &v, calcs);
            }
        }
    }

    (LayoutStyle::from_style(style), StepMeta { frames, wake })
}
