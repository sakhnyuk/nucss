//! What lengths resolve against: the font sizes, the environment, the viewport and container
//! units.
//!
//! Everything here is plain data the engine fills in: no tree, no host types. One CSS `px` is
//! one point.

use css_schema::{
    self as schema, EnvVar, Length, LengthUnit, Style as Decl, StyleProp, TextStyle,
};

use crate::calc::CalcExpr;

/// The root font size in points at text scale 1. The engine passes `ROOT_FONT_SIZE ×
/// text scale` as [`Lens::rf`].
pub const ROOT_FONT_SIZE: f32 = 16.0;

/// The number of known `env()` variables: [`EnvVar`] codes `0..ENV_VARS`.
pub const ENV_VARS: usize = 10;

/// Every `env()` variable's bit in an env mask.
pub const ALL_ENV: u16 = (1 << ENV_VARS) - 1;

/// Edge insets in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

/// The surface (window or root view) environment, in points: what it gives lengths.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Env {
    /// The surface's size.
    pub width: f32,
    pub height: f32,
    /// What system UI and bars cover of each edge.
    pub safe_area: Insets,
    /// What the docked on-screen keyboard covers of the bottom edge; 0 without one.
    pub keyboard_bottom: f32,
}

/// The three viewports of a surface and the content box container units are of (CSS Values 4
/// §6.1.2, CSS Contain 3 §6): `(width, height)` each.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewport {
    /// `vw`, `vh`, `vmin`, `vmax` (also `lv*`): the surface's size.
    pub large: (f32, f32),
    /// `sv*`: the size without the safe area.
    pub small: (f32, f32),
    /// `dv*`: the size without the safe area and the keyboard.
    pub dynamic: (f32, f32),
    /// The content box of the node's nearest query container, for `cq*`: the width of an
    /// `inline-size` or `size` container, the height of a `size` one. `None` where there is
    /// none: the small viewport's.
    pub container: (Option<f32>, Option<f32>),
}

impl Viewport {
    /// The viewports of a surface, without a query container.
    pub fn of(env: &Env) -> Viewport {
        let s = env.safe_area;
        let w = (env.width - s.left - s.right).max(0.0);
        let bottom = s.bottom.max(env.keyboard_bottom);
        Viewport {
            large: (env.width.max(0.0), env.height.max(0.0)),
            small: (w, (env.height - s.top - s.bottom).max(0.0)),
            dynamic: (w, (env.height - s.top - bottom).max(0.0)),
            container: (None, None),
        }
    }

    /// A viewport or container length in points; `None` for another unit.
    pub fn resolve(&self, l: Length) -> Option<f32> {
        let v = self.resolve_unread(l);
        if v.is_some() {
            ENV_READ.with(|r| r.set(true));
        }
        v
    }

    fn resolve_unread(&self, l: Length) -> Option<f32> {
        use LengthUnit as U;
        let pick = |(w, h): (f32, f32), axis: u8| match axis {
            0 => w,
            1 => h,
            2 => w.min(h),
            _ => w.max(h),
        };
        let (vp, axis) = match l.unit {
            U::Vw => (self.large, 0),
            U::Vh => (self.large, 1),
            U::Vmin => (self.large, 2),
            U::Vmax => (self.large, 3),
            U::Svw => (self.small, 0),
            U::Svh => (self.small, 1),
            U::Svmin => (self.small, 2),
            U::Svmax => (self.small, 3),
            U::Dvw => (self.dynamic, 0),
            U::Dvh => (self.dynamic, 1),
            U::Dvmin => (self.dynamic, 2),
            U::Dvmax => (self.dynamic, 3),
            U::Cqw | U::Cqh | U::Cqmin | U::Cqmax => {
                CONTAINER_READ.with(|r| r.set(true));
                let cq = (
                    self.container.0.unwrap_or(self.small.0),
                    self.container.1.unwrap_or(self.small.1),
                );
                let axis = match l.unit {
                    U::Cqw => 0,
                    U::Cqh => 1,
                    U::Cqmin => 2,
                    _ => 3,
                };
                (cq, axis)
            }
            _ => return None,
        };
        Some(l.value / 100.0 * pick(vp, axis))
    }
}

thread_local! {
    /// A length read the surface: a viewport or container unit, or an `env()` variable.
    static ENV_READ: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A length read a container unit (`cq*`).
    static CONTAINER_READ: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a length read a container unit (`cqw`, `cqh`, `cqmin`, `cqmax`) since the last call:
/// the value depends on the node's query container's box.
pub fn take_container_read() -> bool {
    CONTAINER_READ.with(|r| r.replace(false))
}

/// Whether a length read the surface (viewport or container units, `env()`) since the last call:
/// a host that styles again on a new surface only when its styles read it.
pub fn take_env_read() -> bool {
    ENV_READ.with(|r| r.replace(false))
}

/// The `env()` variables of a surface, by [`EnvVar`] code. A keyboard covering `k` pt at the
/// bottom of a `W × H` surface is the rectangle `top = H − k`, `width = W`, `height = k` (W3C
/// VirtualKeyboard API); no keyboard: all 0.
pub fn env_vars(env: &Env) -> [f32; ENV_VARS] {
    let s = env.safe_area;
    let k = env.keyboard_bottom;
    let (kt, kw, kh) = if k > 0.0 {
        ((env.height - k).max(0.0), env.width, k)
    } else {
        (0.0, 0.0, 0.0)
    };
    [s.top, s.right, s.bottom, s.left, kt, 0.0, 0.0, 0.0, kw, kh]
}

/// The bits of the variables whose values differ: with [`crate::env_mask`], which nodes to
/// restyle when the environment changes.
pub fn changed_vars(a: &[f32; ENV_VARS], b: &[f32; ENV_VARS]) -> u16 {
    let mut mask = 0;
    for i in 0..ENV_VARS {
        if a[i].to_bits() != b[i].to_bits() {
            mask |= 1 << i;
        }
    }
    mask
}

/// What the lengths of one node resolve against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// The root font size in pt (`rem`): [`ROOT_FONT_SIZE`] × the user's text scale.
    pub rf: f32,
    /// The node's own computed font size in pt (`em`); see [`font_size`]. For the
    /// declarations of `font-size` itself, the parent's.
    pub em: f32,
    /// The value of each known `env()` variable, by code ([`env_vars`]).
    pub vars: [f32; ENV_VARS],
    /// Viewport and container units.
    pub viewport: Viewport,
}

impl Lens {
    /// The lengths of a surface: `em` is `rem` until [`Lens::with_em`].
    pub fn new(rf: f32, env: &Env) -> Lens {
        Lens {
            rf,
            em: rf,
            vars: env_vars(env),
            viewport: Viewport::of(env),
        }
    }

    /// Lengths with no surface: no insets, every viewport 0 × 0.
    pub fn rf(rf: f32) -> Lens {
        Lens {
            rf,
            em: rf,
            vars: [0.0; ENV_VARS],
            viewport: Viewport::default(),
        }
    }

    /// The same with the node's font size.
    pub fn with_em(self, em: f32) -> Lens {
        Lens { em, ..self }
    }

    /// The same with the content box of the node's query container (`cq*`).
    pub fn with_container(mut self, cq: (Option<f32>, Option<f32>)) -> Lens {
        self.viewport.container = cq;
        self
    }

    fn var(&self, v: EnvVar) -> Option<f32> {
        ENV_READ.with(|r| r.set(true));
        self.vars
            .get(usize::from(v.code()))
            .copied()
            .filter(|_| v.is_known())
    }

    /// The value of an expression in pt, a percentage counting as 0. Non-finite results follow
    /// CSS Values 4 §10.12: `±∞` clamps to `±f32::MAX` and `NaN` becomes 0.
    pub fn eval(&self, c: &schema::Calc) -> f32 {
        crate::calc::clamp_non_finite(c.eval(&|l| len(l, self), &|v| self.var(v)))
    }

    /// An expression with its lengths and variables resolved, for Taffy to evaluate against
    /// what its percentages are of. What has no percentage in it is folded into one length.
    pub fn resolve(&self, c: &schema::Calc) -> CalcExpr {
        use schema::Calc as C;
        if !c.has_percent() {
            return CalcExpr::Linear(self.eval(c), 0.0);
        }
        let all = |ts: &[C]| ts.iter().map(|t| self.resolve(t)).collect::<Vec<_>>();
        match c {
            C::Percent(p) => CalcExpr::Linear(0.0, p / 100.0),
            C::Length(_) => CalcExpr::Linear(self.eval(c), 0.0),
            C::Env { var, fallback } => match (self.var(*var), fallback) {
                (Some(v), _) => CalcExpr::Linear(v, 0.0),
                (None, Some(f)) => self.resolve(f),
                (None, None) => CalcExpr::Linear(0.0, 0.0),
            },
            C::Sum(ts) => {
                let ts = all(ts);
                let mut sum = (0.0, 0.0);
                for t in &ts {
                    let CalcExpr::Linear(pt, fraction) = t else {
                        return CalcExpr::Sum(ts);
                    };
                    sum = (sum.0 + pt, sum.1 + fraction);
                }
                CalcExpr::Linear(sum.0, sum.1)
            }
            C::Scale(e, k) => match self.resolve(e) {
                CalcExpr::Linear(pt, fraction) => CalcExpr::Linear(pt * k, fraction * k),
                e => CalcExpr::Scale(Box::new(e), *k),
            },
            C::Min(ts) => CalcExpr::Min(all(ts)),
            C::Max(ts) => CalcExpr::Max(all(ts)),
        }
    }
}

/// A length in pt. `px` is a point; `em` the lens' font size, `rem` its root font size; the
/// viewport and container units of its [`Viewport`]. An unknown unit is `rem`.
pub fn len(l: Length, lens: &Lens) -> f32 {
    match l.unit {
        LengthUnit::Px => l.value,
        LengthUnit::Em => l.value * lens.em,
        LengthUnit::Rem => l.value * lens.rf,
        _ => lens.viewport.resolve(l).unwrap_or(l.value * lens.rf),
    }
}

/// An expression in pt, its percentages of `basis`; an `env()` in it is its fallback (the
/// grammar keeps `env()` out of the properties resolved this way).
pub fn calc_at(c: &schema::Calc, lens: &Lens, basis: f32) -> f32 {
    c.eval_of(basis, &|l| len(l, lens), &|_| None)
}

/// The computed font size of a node in pt, from its declarations in cascade order: `None` when
/// it declares none (it inherits the parent's). `parent` is the parent's lens: `em` and
/// percentages in `font-size` are of the parent's font size. A text style (`var(--font-body)`)
/// is the size `role` gives for it (the host's reported sizes), else `rem`. The last declaration wins; a negative or non-finite size is 0.
pub fn font_size(
    decls: &[Decl],
    parent: &Lens,
    role: &dyn Fn(TextStyle) -> Option<f32>,
) -> Option<f32> {
    let mut out = None;
    for d in decls {
        match d {
            Decl::FontSize(schema::FontSize::Length(l)) => {
                out = Some(finite_size(len(*l, parent)));
            }
            Decl::FontSize(schema::FontSize::Role(t)) => {
                out = Some(
                    role(*t)
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .unwrap_or(parent.rf),
                );
            }
            Decl::Calc(StyleProp::FontSize, c) => {
                out = Some(finite_size(calc_at(c, parent, parent.em)));
            }
            _ => {}
        }
    }
    out
}

fn finite_size(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use schema::Calc as C;

    #[test]
    fn units_resolve_against_the_lens() {
        let env = Env {
            width: 400.0,
            height: 800.0,
            safe_area: Insets {
                top: 50.0,
                right: 0.0,
                bottom: 30.0,
                left: 0.0,
            },
            keyboard_bottom: 300.0,
        };
        let lens = Lens::new(20.0, &env).with_em(10.0);
        let l = |value, unit| Length { value, unit };
        assert_eq!(len(Length::px(7.0), &lens), 7.0);
        assert_eq!(len(Length::rem(1.5), &lens), 30.0);
        assert_eq!(len(l(2.0, LengthUnit::Em), &lens), 20.0);
        assert_eq!(len(l(50.0, LengthUnit::Vw), &lens), 200.0);
        assert_eq!(len(l(10.0, LengthUnit::Vh), &lens), 80.0);
        assert_eq!(len(l(10.0, LengthUnit::Vmax), &lens), 80.0);
        assert_eq!(len(l(10.0, LengthUnit::Svh), &lens), 72.0);
        // The keyboard is larger than the bottom safe area: 800 - 50 - 300.
        assert_eq!(len(l(10.0, LengthUnit::Dvh), &lens), 45.0);
        // No container: the small viewport.
        assert_eq!(len(l(10.0, LengthUnit::Cqh), &lens), 72.0);
        let lens = lens.with_container((Some(120.0), None));
        assert_eq!(len(l(50.0, LengthUnit::Cqw), &lens), 60.0);
        assert_eq!(len(l(50.0, LengthUnit::Cqmin), &lens), 60.0);
        assert_eq!(
            lens.vars,
            [50.0, 0.0, 30.0, 0.0, 500.0, 0.0, 0.0, 0.0, 400.0, 300.0]
        );
    }

    #[test]
    fn an_expression_reads_env_and_folds() {
        let env = Env {
            width: 400.0,
            height: 800.0,
            safe_area: Insets {
                top: 0.0,
                right: 0.0,
                bottom: 34.0,
                left: 0.0,
            },
            keyboard_bottom: 0.0,
        };
        let lens = Lens::new(ROOT_FONT_SIZE, &env);
        let bottom = C::env(EnvVar::SafeAreaInsetBottom);
        assert_eq!(lens.eval(&C::sum([bottom.clone(), C::px(10.0)])), 44.0);
        assert_eq!(
            lens.resolve(&C::sum([C::Percent(100.0), bottom.scale(-1.0)])),
            CalcExpr::Linear(-34.0, 1.0)
        );
        // An unknown variable: its fallback, else 0.
        let unknown = EnvVar::Unknown(99);
        assert_eq!(lens.eval(&C::env_or(unknown, C::px(5.0))), 5.0);
        assert_eq!(lens.eval(&C::env(unknown)), 0.0);
    }

    #[test]
    fn changed_vars_are_bits() {
        let a = [0.0; ENV_VARS];
        let mut b = a;
        b[2] = 34.0;
        b[9] = 300.0;
        assert_eq!(changed_vars(&a, &b), (1 << 2) | (1 << 9));
        assert_eq!(changed_vars(&a, &a), 0);
    }

    /// `em` in `font-size` is of the parent's font size; the node's own `em` is of its own.
    #[test]
    fn font_size_is_of_the_parent() {
        let parent = Lens::rf(16.0).with_em(20.0);
        let none = |_| None;
        let em = |v| Length {
            value: v,
            unit: LengthUnit::Em,
        };
        assert_eq!(font_size(&[], &parent, &none), None);
        let fs = |l| Decl::FontSize(schema::FontSize::Length(l));
        assert_eq!(font_size(&[fs(em(1.5))], &parent, &none), Some(30.0));
        assert_eq!(
            font_size(&[fs(Length::rem(2.0))], &parent, &none),
            Some(32.0)
        );
        // The last one wins.
        assert_eq!(
            font_size(&[fs(em(1.5)), fs(Length::px(12.0))], &parent, &none),
            Some(12.0)
        );
        // `calc(50% + 1em)`: both of the parent's.
        let calc = Decl::Calc(
            StyleProp::FontSize,
            C::sum([C::Percent(50.0), C::Length(em(1.0))]),
        );
        assert_eq!(font_size(&[calc], &parent, &none), Some(30.0));
        // A text style: the size the host reports, else rem.
        let role = Decl::FontSize(schema::FontSize::Role(TextStyle::Headline));
        assert_eq!(
            font_size(std::slice::from_ref(&role), &parent, &none),
            Some(16.0)
        );
        assert_eq!(font_size(&[role], &parent, &|_| Some(17.0)), Some(17.0));
        // Negative is 0.
        assert_eq!(
            font_size(&[fs(Length::px(-3.0))], &parent, &none),
            Some(0.0)
        );
    }

    #[test]
    fn non_finite_calc_eval_clamps_per_css_values_4() {
        let lens = Lens::rf(ROOT_FONT_SIZE);
        // `calc(1e38px * 10)` overflows f32 to +∞ -> f32::MAX.
        assert_eq!(lens.eval(&C::px(1e38).scale(10.0)), f32::MAX);
        // Negative overflow -> -f32::MAX.
        assert_eq!(lens.eval(&C::px(-1e38).scale(10.0)), -f32::MAX);
        // Sum of two large lengths -> f32::MAX.
        assert_eq!(lens.eval(&C::sum([C::px(2e38), C::px(2e38)])), f32::MAX);
        // NaN (`+∞ + -∞`) -> 0.0.
        assert_eq!(
            lens.eval(&C::sum([
                C::px(1e38).scale(10.0),
                C::px(-1e38).scale(10.0),
            ])),
            0.0
        );
    }
}
