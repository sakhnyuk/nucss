//! Which styles a host animates, and which pairs of values interpolate.
//!
//! The engine never interpolates a visual value itself: the host's compositor does, from the
//! value on screen. What the engine must know is whether CSS would interpolate the two values
//! at all (CSS Transitions 1 §3: a transition starts only between values that "can be
//! interpolated"), so that a pair that can't either flips at half time (`transition-behavior:
//! allow-discrete`) or changes at once.

use css_schema::StyleProp;

use css_paint::StyleValue;
use css_paint::value::{Filter, Shadow};

/// How a visual style animates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One number: `opacity`, `outline-width`, `outline-offset`.
    Number,
    /// Any color.
    Color,
    /// A corner radius: one length or a horizontal and a vertical one.
    Radius,
    /// `transform`, `translate`, `rotate`, `scale`: `none` is the identity, lists that don't
    /// match interpolate as matrices.
    Transform,
    /// `transform-origin`, `perspective-origin`: lengths.
    Numbers,
    /// `perspective`: a length; `none` doesn't interpolate.
    Perspective,
    /// `box-shadow`: lists interpolate when their shadows pair up `inset` with `inset`.
    Shadows,
    /// `filter`: lists interpolate when their functions pair up.
    Filters,
    /// `clip-path`: paths of the same commands.
    Path,
    /// A layout property with a length, a percentage or a number (`width`, `margin-top`,
    /// `flex-grow`): no compositor animates it. The engine steps it itself and lays out at
    /// every frame, as CSS means it ([`is_layout`]).
    Layout,
    /// A text property that sizes the text and inherits (`font-size`, `line-height`,
    /// `letter-spacing`): the engine steps it too, through the node's cascade, so that what
    /// inherits it and every `em` length follow at each frame ([`is_metric`]).
    Metric,
}

/// The text properties the engine steps itself, in code order.
pub const METRICS: [StyleProp; 3] = [
    StyleProp::FontSize,
    StyleProp::LineHeight,
    StyleProp::LetterSpacing,
];

/// Whether `prop` is a text property the engine animates by styling and laying out at every
/// frame. Its values here are a `Number` in pt, an `Em` (a multiple of the font size), or
/// `Null` for `normal`, which doesn't interpolate.
pub fn is_metric(prop: StyleProp) -> bool {
    matches!(
        prop,
        StyleProp::FontSize | StyleProp::LineHeight | StyleProp::LetterSpacing
    )
}

/// Whether the engine itself animates `prop`, at every frame: no host gets a record of it.
pub fn engine_steps(prop: StyleProp) -> bool {
    is_layout(prop) || is_metric(prop)
}

/// Whether `prop` is a layout property the engine animates by laying out at every frame. Its
/// values here are a `Number` (`flex-grow`), a length in one of the forms of [`linear`] and
/// [`expr`], or `Null` for what doesn't interpolate (`auto`, a sizing keyword).
pub fn is_layout(prop: StyleProp) -> bool {
    use StyleProp as P;
    matches!(
        prop,
        P::Width
            | P::Height
            | P::MinWidth
            | P::MinHeight
            | P::MaxWidth
            | P::MaxHeight
            | P::MarginTop
            | P::MarginRight
            | P::MarginBottom
            | P::MarginLeft
            | P::PaddingTop
            | P::PaddingRight
            | P::PaddingBottom
            | P::PaddingLeft
            | P::Top
            | P::Right
            | P::Bottom
            | P::Left
            | P::RowGap
            | P::ColumnGap
            | P::FlexBasis
            | P::FlexGrow
            | P::FlexShrink
            | P::BorderTopWidth
            | P::BorderRightWidth
            | P::BorderBottomWidth
            | P::BorderLeftWidth
    )
}

/// The layout properties of [`is_layout`], in code order.
pub const LAYOUT: [StyleProp; 27] = {
    use StyleProp as P;
    [
        P::FlexGrow,
        P::FlexShrink,
        P::FlexBasis,
        P::RowGap,
        P::ColumnGap,
        P::Width,
        P::Height,
        P::MinWidth,
        P::MinHeight,
        P::MaxWidth,
        P::MaxHeight,
        P::PaddingTop,
        P::PaddingRight,
        P::PaddingBottom,
        P::PaddingLeft,
        P::MarginTop,
        P::MarginRight,
        P::MarginBottom,
        P::MarginLeft,
        P::Top,
        P::Right,
        P::Bottom,
        P::Left,
        P::BorderTopWidth,
        P::BorderRightWidth,
        P::BorderBottomWidth,
        P::BorderLeftWidth,
    ]
};

/// How `prop` animates in a host's compositor; `None` for a style that doesn't interpolate
/// there: one with keyword values (it can only flip), a text style that changes the text's
/// size (that is layout), and what no host draws yet.
pub fn kind(prop: StyleProp) -> Option<Kind> {
    use StyleProp as P;
    if is_layout(prop) {
        return Some(Kind::Layout);
    }
    if is_metric(prop) {
        return Some(Kind::Metric);
    }
    Some(match prop {
        P::Opacity | P::OutlineWidth | P::OutlineOffset => Kind::Number,
        P::Transform | P::Translate | P::Rotate | P::Scale => Kind::Transform,
        P::TransformOrigin | P::PerspectiveOrigin => Kind::Numbers,
        P::Perspective => Kind::Perspective,
        P::BoxShadow => Kind::Shadows,
        P::Filter => Kind::Filters,
        P::ClipPath => Kind::Path,
        p if p.is_radius() => Kind::Radius,
        // `accent-color` tints no control here.
        P::AccentColor => return None,
        p if p.takes_color() => Kind::Color,
        _ => return None,
    })
}

fn is_color(v: &StyleValue) -> bool {
    matches!(v, StyleValue::ColorSet(_)) || v.as_color().is_some()
}

fn shadows_pair(a: &[Shadow], b: &[Shadow]) -> bool {
    // The shorter list is padded with transparent shadows of the other's `inset` (CSS
    // Backgrounds 3 §6.1.1): only the common part can mismatch.
    a.iter().zip(b.iter()).all(|(x, y)| x.inset == y.inset)
}

fn filters_pair(a: &[Filter], b: &[Filter]) -> bool {
    // The shorter list is padded with the other's functions at their initial values (Filter
    // Effects 1 §12): the common part must be the same functions in the same order.
    a.iter().zip(b.iter()).all(|(x, y)| x.code() == y.code())
}

/// Whether CSS interpolates `prop` between `a` and `b`. `Null` is the property not declared:
/// its initial value (`opacity: 1`, a transparent color, no shadow, the identity transform,
/// a radius of 0), which interpolates with a declared one wherever the initial value does.
pub fn interpolable(prop: StyleProp, a: &StyleValue, b: &StyleValue) -> bool {
    use StyleValue as V;
    let Some(kind) = kind(prop) else {
        return false;
    };
    let null = |v: &V| matches!(v, V::Null);
    match kind {
        Kind::Number => {
            (null(a) || matches!(a, V::Number(_))) && (null(b) || matches!(b, V::Number(_)))
        }
        Kind::Color => (null(a) || is_color(a)) && (null(b) || is_color(b)),
        Kind::Radius => {
            let ok = |v: &V| null(v) || matches!(v, V::Number(_) | V::Pair(..));
            ok(a) && ok(b)
        }
        Kind::Transform => {
            let ok = |v: &V| null(v) || matches!(v, V::Transform(_) | V::Transform3(_));
            ok(a) && ok(b)
        }
        Kind::Numbers => match (a, b) {
            (V::Numbers(x), V::Numbers(y)) => x.len() == y.len(),
            // The initial origin is a percentage of the box the engine doesn't hold here.
            _ => false,
        },
        // `perspective: none` is not a length.
        Kind::Perspective => matches!((a, b), (V::Number(_), V::Number(_))),
        Kind::Shadows => match (a, b) {
            (V::Shadows(x), V::Shadows(y)) => shadows_pair(x, y),
            (V::Null, V::Shadows(_)) | (V::Shadows(_), V::Null) => true,
            _ => false,
        },
        Kind::Filters => match (a, b) {
            (V::Filters(x), V::Filters(y)) => filters_pair(x, y),
            (V::Null, V::Filters(_)) | (V::Filters(_), V::Null) => true,
            _ => false,
        },
        // A number with a number, and any `<length-percentage>` with any other: a length, a
        // percentage and a `calc()` mix as `calc(a × (1 − p) + b × p)` (CSS Values 4 §3.4.2).
        Kind::Layout => match (a, b) {
            (V::Number(_), V::Number(_)) => true,
            _ => is_expr(a) && is_expr(b),
        },
        // A length with a length, a multiple of the font size with another; `normal` with
        // nothing (CSS Inline 3, CSS Text 3).
        Kind::Metric => matches!((a, b), (V::Number(_), V::Number(_)) | (V::Em(_), V::Em(_))),
        Kind::Path => match (a, b) {
            (V::Path(x), V::Path(y)) => {
                x.even_odd == y.even_odd
                    && x.commands.len() == y.commands.len()
                    && x.commands
                        .iter()
                        .zip(y.commands.iter())
                        .all(|(p, q)| p.code() == q.code())
            }
            _ => false,
        },
    }
}

// ---------------------------------------------------------------------------------------------
// Layout lengths. A `<length-percentage>` of a layout property is held in one of three forms:
//
// - `Lengths([Pt(n)])`: a length;
// - `Lengths([Percent(f)])`: a percentage, as a fraction of what it is of;
// - `Lengths([Pt(n), Percent(f)])`: `calc(n + f × basis)`, what a length and a percentage are
//   between them;
// - `Numbers(…)`: any other `calc()` (one with `min()` or `max()`), as an expression in prefix
//   form: `0 pt fraction` a linear term, `1 n e × n` a sum, `2 k e` a product by a number,
//   `3 n e × n` a minimum, `4 n e × n` a maximum.
//
// The engine turns them into what its layout takes; nothing of a layout engine is known here.

/// Expression codes of the prefix form.
pub mod op {
    pub const LINEAR: f32 = 0.0;
    pub const SUM: f32 = 1.0;
    pub const SCALE: f32 = 2.0;
    pub const MIN: f32 = 3.0;
    pub const MAX: f32 = 4.0;
    /// `SIZE basis`: the size a size keyword gives the box (`calc-size()`, CSS Values 5), the
    /// basis a `css_schema::SizeBasis` code. An expression reads one basis.
    pub const SIZE: f32 = 5.0;
}

/// The size keyword bases an expression in prefix form reads (`op::SIZE`), in order; `None`
/// for what is no expression.
pub fn size_bases(e: &[f32]) -> Option<Vec<f32>> {
    fn walk(e: &[f32], out: &mut Vec<f32>) -> Option<usize> {
        let (&code, rest) = e.split_first()?;
        if code == op::LINEAR {
            (rest.len() >= 2).then_some(3)
        } else if code == op::SIZE {
            out.push(*rest.first()?);
            Some(2)
        } else if code == op::SCALE {
            Some(2 + walk(rest.get(1..)?, out)?)
        } else if code == op::SUM || code == op::MIN || code == op::MAX {
            let n = *rest.first()? as usize;
            let mut used = 2;
            for _ in 0..n {
                used += walk(e.get(used..)?, out)?;
            }
            Some(used)
        } else {
            None
        }
    }
    let mut out = Vec::new();
    (walk(e, &mut out)? == e.len()).then_some(out)
}

/// A layout length that is linear in what its percentage is of: its length in pt and its
/// fraction. `None` for another expression and for what is no length.
pub fn linear(v: &StyleValue) -> Option<(f32, f32)> {
    use css_paint::value::LengthValue as L;
    let StyleValue::Lengths(l) = v else {
        return None;
    };
    match &l[..] {
        [L::Pt(n)] => Some((*n, 0.0)),
        [L::Percent(f)] => Some((0.0, *f)),
        [L::Pt(n), L::Percent(f)] => Some((*n, *f)),
        _ => None,
    }
}

/// The layout length `pt + fraction × basis`, in its simplest form.
pub fn from_linear(pt: f32, fraction: f32) -> StyleValue {
    use css_paint::value::LengthValue as L;
    StyleValue::Lengths(if fraction == 0.0 {
        std::sync::Arc::from([L::Pt(pt)])
    } else if pt == 0.0 {
        std::sync::Arc::from([L::Percent(fraction)])
    } else {
        std::sync::Arc::from([L::Pt(pt), L::Percent(fraction)])
    })
}

/// Mixes two linear layout lengths `(pt, fraction)` a share `p` of the way from `a` to `b`.
pub fn linear_mix((pa, fa): (f32, f32), (pb, fb): (f32, f32), p: f64) -> (f32, f32) {
    let mix = |x: f32, y: f32| (f64::from(x) + (f64::from(y) - f64::from(x)) * p) as f32;
    (mix(pa, pb), mix(fa, fb))
}

fn is_expr(v: &StyleValue) -> bool {
    matches!(v, StyleValue::Numbers(e) if !e.is_empty()) || linear(v).is_some()
}

/// Validates a prefix expression and checks that every `op::SIZE` basis matches `basis`,
/// without allocating.
fn check_expr_basis(e: &[f32], basis: &mut Option<f32>) -> Option<()> {
    fn walk(e: &[f32], basis: &mut Option<f32>) -> Option<usize> {
        let (&code, rest) = e.split_first()?;
        if code == op::LINEAR {
            (rest.len() >= 2).then_some(3)
        } else if code == op::SIZE {
            let b = *rest.first()?;
            match *basis {
                None => *basis = Some(b),
                Some(prev) if prev == b => {}
                Some(_) => return None,
            }
            Some(2)
        } else if code == op::SCALE {
            Some(2 + walk(rest.get(1..)?, basis)?)
        } else if code == op::SUM || code == op::MIN || code == op::MAX {
            let n = *rest.first()? as usize;
            let mut used = 2;
            for _ in 0..n {
                used += walk(e.get(used..)?, basis)?;
            }
            Some(used)
        } else {
            None
        }
    }
    (walk(e, basis)? == e.len()).then_some(())
}

/// A layout length as an expression in prefix form; `None` for what is no length.
pub fn expr(v: &StyleValue) -> Option<Vec<f32>> {
    match v {
        StyleValue::Numbers(e) if !e.is_empty() => Some(e.to_vec()),
        _ => linear(v).map(|(pt, fraction)| vec![op::LINEAR, pt, fraction]),
    }
}

/// The value of a layout property a share `p` of the way from `a` to `b` (CSS Values 4 §3.4.2:
/// lengths, percentages and `calc()`s interpolate as `calc(a × (1 − p) + b × p)`; `p` may be
/// outside 0 … 1, as a spring's is). `None` when the two don't interpolate.
pub fn layout_mix(a: &StyleValue, b: &StyleValue, p: f64) -> Option<StyleValue> {
    if let (StyleValue::Number(x), StyleValue::Number(y)) = (a, b) {
        return Some(StyleValue::Number(
            (f64::from(*x) + (f64::from(*y) - f64::from(*x)) * p) as f32,
        ));
    }
    if let (Some(la), Some(lb)) = (linear(a), linear(b)) {
        if p == 0.0 {
            return Some(a.clone());
        }
        if p == 1.0 {
            return Some(b.clone());
        }
        let (pt, fraction) = linear_mix(la, lb, p);
        return Some(from_linear(pt, fraction));
    }
    let lin_a;
    let ea: &[f32] = match a {
        StyleValue::Numbers(e) if !e.is_empty() => e,
        _ => {
            let (pt, fraction) = linear(a)?;
            lin_a = [op::LINEAR, pt, fraction];
            &lin_a
        }
    };
    let lin_b;
    let eb: &[f32] = match b {
        StyleValue::Numbers(e) if !e.is_empty() => e,
        _ => {
            let (pt, fraction) = linear(b)?;
            lin_b = [op::LINEAR, pt, fraction];
            &lin_b
        }
    };
    // Two size keywords interpolate only with the same basis (CSS Values 5 §calc-size()).
    let mut basis = None;
    check_expr_basis(ea, &mut basis)?;
    check_expr_basis(eb, &mut basis)?;
    // At an end the value is that end's own expression, not a sum that equals it.
    if p == 0.0 {
        return Some(a.clone());
    }
    if p == 1.0 {
        return Some(b.clone());
    }
    let mut out = Vec::with_capacity(ea.len() + eb.len() + 6);
    out.extend([op::SUM, 2.0, op::SCALE, (1.0 - p) as f32]);
    out.extend_from_slice(ea);
    out.extend([op::SCALE, p as f32]);
    out.extend_from_slice(eb);
    Some(StyleValue::Numbers(out.into()))
}

/// The numeric components of a style (at most 3), stored inline without a heap allocation.
#[derive(Clone, Copy, Debug)]
pub struct Components {
    values: [f64; 4],
    len: u8,
}

impl Components {
    pub const fn one(a: f64) -> Self {
        Self {
            values: [a, 0.0, 0.0, 0.0],
            len: 1,
        }
    }

    pub const fn two(a: f64, b: f64) -> Self {
        Self {
            values: [a, b, 0.0, 0.0],
            len: 2,
        }
    }

    pub const fn three(a: f64, b: f64, c: f64) -> Self {
        Self {
            values: [a, b, c, 0.0],
            len: 3,
        }
    }
}

impl std::ops::Deref for Components {
    type Target = [f64];

    fn deref(&self) -> &[f64] {
        &self.values[..usize::from(self.len)]
    }
}

impl AsRef<[f64]> for Components {
    fn as_ref(&self) -> &[f64] {
        self
    }
}

impl PartialEq for Components {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl PartialEq<[f64]> for Components {
    fn eq(&self, other: &[f64]) -> bool {
        **self == *other
    }
}

impl<const N: usize> PartialEq<[f64; N]> for Components {
    fn eq(&self, other: &[f64; N]) -> bool {
        **self == *other
    }
}

/// The components of a number-valued style, for the speed a spring takes over: `opacity` as
/// one number, `translate` as x, y, z in pt, `scale` as x, y, z, `rotate` as an angle in
/// degrees about the z axis. `None` for anything else, and for a value that isn't in that
/// simple form.
pub fn components(prop: StyleProp, v: &StyleValue) -> Option<Components> {
    use css_paint::value::Transform3Fn as F;
    let f = f64::from;
    if is_layout(prop) {
        return match v {
            StyleValue::Number(n) => Some(Components::one(f(*n))),
            // A length and a fraction of what its percentage is of.
            _ => linear(v).map(|(pt, fraction)| Components::two(f(pt), f(fraction))),
        };
    }
    if is_metric(prop) {
        return match v {
            StyleValue::Number(n) | StyleValue::Em(n) => Some(Components::one(f(*n))),
            _ => None,
        };
    }
    match (prop, v) {
        (StyleProp::Opacity, StyleValue::Number(n)) => Some(Components::one(f(*n))),
        (StyleProp::Opacity, StyleValue::Null) => Some(Components::one(1.0)),
        (StyleProp::Translate, StyleValue::Null) => Some(Components::three(0.0, 0.0, 0.0)),
        (StyleProp::Scale, StyleValue::Null) => Some(Components::three(1.0, 1.0, 1.0)),
        (StyleProp::Rotate, StyleValue::Null) => Some(Components::one(0.0)),
        (
            StyleProp::Translate | StyleProp::Scale | StyleProp::Rotate,
            StyleValue::Transform3(fns),
        ) => match (prop, &fns[..]) {
            (StyleProp::Translate, []) => Some(Components::three(0.0, 0.0, 0.0)),
            (StyleProp::Scale, []) => Some(Components::three(1.0, 1.0, 1.0)),
            (StyleProp::Rotate, []) => Some(Components::one(0.0)),
            (StyleProp::Translate, [F::Translate(x, y, z)]) => {
                Some(Components::three(f(*x), f(*y), f(*z)))
            }
            (StyleProp::Scale, [F::Scale(x, y, z)]) => {
                Some(Components::three(f(*x), f(*y), f(*z)))
            }
            (StyleProp::Rotate, [F::Rotate(x, y, z, angle)])
                if *x == 0.0 && *y == 0.0 && *z != 0.0 =>
            {
                Some(Components::one(f(*angle) * f(z.signum())))
            }
            _ => None,
        },
        _ => None,
    }
}

/// The value of `prop` with these components: the inverse of [`components`]. `like` is a value
/// of the shape wanted, where the components alone don't say it (a length or a percentage).
pub fn from_components(prop: StyleProp, c: &[f64], like: &StyleValue) -> Option<StyleValue> {
    use css_paint::value::Transform3Fn as F;
    let f = |v: f64| v as f32;
    if is_layout(prop) {
        return match (like, c) {
            (StyleValue::Number(_), [v]) => Some(StyleValue::Number(f(*v))),
            (_, [pt, fraction]) => Some(from_linear(f(*pt), f(*fraction))),
            _ => None,
        };
    }
    if is_metric(prop) {
        return match (like, c) {
            (StyleValue::Em(_), [v]) => Some(StyleValue::Em(f(*v))),
            (StyleValue::Number(_), [v]) => Some(StyleValue::Number(f(*v))),
            _ => None,
        };
    }
    let one = |func: F| Some(StyleValue::Transform3(std::sync::Arc::from([func])));
    match (prop, c) {
        (StyleProp::Opacity, [v]) => Some(StyleValue::Number(f(*v))),
        (StyleProp::Translate, [x, y, z]) => one(F::Translate(f(*x), f(*y), f(*z))),
        (StyleProp::Scale, [x, y, z]) => one(F::Scale(f(*x), f(*y), f(*z))),
        (StyleProp::Rotate, [angle]) => one(F::Rotate(0.0, 0.0, 1.0, f(*angle))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use css_paint::value::{ColorValue, HostColor, Transform3Fn};

    use super::*;

    fn rgba(r: u8) -> StyleValue {
        StyleValue::Rgba {
            r,
            g: 0,
            b: 0,
            a: 255,
        }
    }

    fn shadow(inset: bool) -> Shadow {
        Shadow {
            x: 0.0,
            y: 1.0,
            blur: 2.0,
            spread: 0.0,
            inset,
            color: ColorValue::Color(HostColor::Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 128,
            }),
        }
    }

    #[test]
    fn what_a_compositor_animates() {
        assert_eq!(kind(StyleProp::Opacity), Some(Kind::Number));
        assert_eq!(kind(StyleProp::BackgroundColor), Some(Kind::Color));
        assert_eq!(kind(StyleProp::Color), Some(Kind::Color));
        assert_eq!(kind(StyleProp::BorderTopLeftRadius), Some(Kind::Radius));
        assert_eq!(kind(StyleProp::Translate), Some(Kind::Transform));
        assert_eq!(kind(StyleProp::BoxShadow), Some(Kind::Shadows));
        // Keywords flip.
        assert_eq!(kind(StyleProp::TextAlign), None);
        assert_eq!(kind(StyleProp::MixBlendMode), None);
        // What sizes a text is the engine's own, as layout is.
        assert_eq!(kind(StyleProp::FontSize), Some(Kind::Metric));
        assert!(METRICS.iter().all(|p| is_metric(*p) && engine_steps(*p)));
        assert!(engine_steps(StyleProp::Width) && !engine_steps(StyleProp::Opacity));
        // Layout properties: the engine's own, at every frame.
        assert_eq!(kind(StyleProp::Width), Some(Kind::Layout));
        assert!(LAYOUT.iter().all(|p| is_layout(*p)));
        assert!(!is_layout(StyleProp::Opacity) && !is_layout(StyleProp::Display));
    }

    #[test]
    fn numbers_colors_and_the_undeclared() {
        let n = StyleValue::Number;
        assert!(interpolable(StyleProp::Opacity, &n(0.2), &n(1.0)));
        // Not declared is the initial value.
        assert!(interpolable(StyleProp::Opacity, &StyleValue::Null, &n(0.5)));
        assert!(interpolable(
            StyleProp::BackgroundColor,
            &rgba(1),
            &StyleValue::Null
        ));
        assert!(interpolable(
            StyleProp::BackgroundColor,
            &rgba(1),
            &StyleValue::ColorRole(css_schema::ColorRole::Label)
        ));
        assert!(!interpolable(StyleProp::BackgroundColor, &rgba(1), &n(1.0)));
        assert!(interpolable(
            StyleProp::BorderTopLeftRadius,
            &n(4.0),
            &StyleValue::Pair(8.0, 2.0)
        ));
        // `perspective: none` to a length flips.
        assert!(!interpolable(
            StyleProp::Perspective,
            &StyleValue::Null,
            &n(400.0)
        ));
        assert!(interpolable(StyleProp::Perspective, &n(200.0), &n(400.0)));
        // A style with keyword values never interpolates.
        assert!(!interpolable(
            StyleProp::TextAlign,
            &StyleValue::Keyword(0),
            &StyleValue::Keyword(1)
        ));
    }

    #[test]
    fn transforms_always_shadows_by_inset() {
        let t = |f: Transform3Fn| StyleValue::Transform3(Arc::from([f]));
        assert!(interpolable(
            StyleProp::Transform,
            &t(Transform3Fn::Translate(1.0, 0.0, 0.0)),
            &t(Transform3Fn::Rotate(0.0, 0.0, 1.0, 45.0))
        ));
        assert!(interpolable(
            StyleProp::Scale,
            &StyleValue::Null,
            &t(Transform3Fn::Scale(2.0, 2.0, 1.0))
        ));
        let s = |list: &[bool]| {
            StyleValue::Shadows(list.iter().map(|i| shadow(*i)).collect::<Vec<_>>().into())
        };
        assert!(interpolable(
            StyleProp::BoxShadow,
            &s(&[false]),
            &s(&[false, true])
        ));
        assert!(interpolable(
            StyleProp::BoxShadow,
            &StyleValue::Null,
            &s(&[true])
        ));
        assert!(!interpolable(
            StyleProp::BoxShadow,
            &s(&[false]),
            &s(&[true])
        ));
    }

    fn pt(v: f32) -> StyleValue {
        StyleValue::Lengths(Arc::from([css_paint::value::LengthValue::Pt(v)]))
    }

    fn pc(v: f32) -> StyleValue {
        StyleValue::Lengths(Arc::from([css_paint::value::LengthValue::Percent(v)]))
    }

    /// `min(100%, 400px)` in prefix form.
    fn min_expr() -> StyleValue {
        StyleValue::Numbers(Arc::from([
            op::MIN,
            2.0,
            op::LINEAR,
            0.0,
            1.0,
            op::LINEAR,
            400.0,
            0.0,
        ]))
    }

    #[test]
    fn text_metrics_interpolate_in_one_unit() {
        let n = StyleValue::Number;
        let em = StyleValue::Em;
        assert!(interpolable(StyleProp::FontSize, &n(14.0), &n(20.0)));
        assert!(interpolable(StyleProp::LineHeight, &em(1.2), &em(1.6)));
        assert!(interpolable(StyleProp::LetterSpacing, &n(0.0), &n(2.0)));
        // A multiple against a length, and `normal` against anything: no value between them.
        assert!(!interpolable(StyleProp::LineHeight, &em(1.2), &n(20.0)));
        assert!(!interpolable(
            StyleProp::LineHeight,
            &StyleValue::Null,
            &n(20.0)
        ));
        assert_eq!(
            components(StyleProp::FontSize, &n(14.0)).as_deref(),
            Some([14.0].as_slice())
        );
        assert_eq!(
            from_components(StyleProp::LineHeight, &[1.4], &em(1.0)),
            Some(em(1.4))
        );
        assert_eq!(
            from_components(StyleProp::FontSize, &[17.0], &n(0.0)),
            Some(n(17.0))
        );
    }

    #[test]
    fn layout_lengths_interpolate_with_each_other() {
        assert!(interpolable(StyleProp::Width, &pt(10.0), &pt(200.0)));
        assert!(interpolable(StyleProp::Width, &pc(0.1), &pc(1.0)));
        // A length with a percentage, and either with a `calc()`.
        assert!(interpolable(StyleProp::Width, &pt(10.0), &pc(1.0)));
        assert!(interpolable(
            StyleProp::Width,
            &from_linear(-20.0, 1.0),
            &pt(50.0)
        ));
        assert!(interpolable(StyleProp::Width, &min_expr(), &pc(0.5)));
        // `auto` (no value here) changes at once; a length is no number.
        assert!(!interpolable(
            StyleProp::Height,
            &StyleValue::Null,
            &pt(100.0)
        ));
        assert!(!interpolable(
            StyleProp::FlexGrow,
            &StyleValue::Number(1.0),
            &pt(1.0)
        ));
        assert!(interpolable(
            StyleProp::FlexGrow,
            &StyleValue::Number(0.0),
            &StyleValue::Number(1.0)
        ));
    }

    #[test]
    fn a_layout_length_is_a_length_and_a_fraction() {
        assert_eq!(linear(&pt(40.0)), Some((40.0, 0.0)));
        assert_eq!(linear(&pc(0.25)), Some((0.0, 0.25)));
        assert_eq!(linear(&from_linear(-20.0, 1.0)), Some((-20.0, 1.0)));
        assert_eq!(linear(&min_expr()), None);
        // The simplest form: what has no percentage is a length, and the other way round.
        assert_eq!(from_linear(12.0, 0.0), pt(12.0));
        assert_eq!(from_linear(0.0, 0.5), pc(0.5));
        assert_eq!(
            components(StyleProp::Width, &pt(40.0)).as_deref(),
            Some([40.0, 0.0].as_slice())
        );
        assert_eq!(
            components(StyleProp::Width, &pc(0.5)).as_deref(),
            Some([0.0, 0.5].as_slice())
        );
        assert_eq!(components(StyleProp::Width, &min_expr()), None);
        assert_eq!(
            from_components(StyleProp::Width, &[25.0, 0.0], &pt(0.0)),
            Some(pt(25.0))
        );
        assert_eq!(
            from_components(StyleProp::Width, &[10.0, 0.5], &pc(0.0)),
            Some(from_linear(10.0, 0.5))
        );
        assert_eq!(
            from_components(StyleProp::FlexGrow, &[2.0], &StyleValue::Number(0.0)),
            Some(StyleValue::Number(2.0))
        );
    }

    #[test]
    fn layout_values_mix_as_calc() {
        // A length to a length, a percentage to a percentage: as they were.
        // A size keyword (`calc-size()`'s `size`) mixes with a length; two keywords only when
        // they are the same.
        let auto = StyleValue::Numbers([op::SIZE, 0.0].as_slice().into());
        let min = StyleValue::Numbers([op::SIZE, 1.0].as_slice().into());
        let half = layout_mix(&pt(0.0), &auto, 0.5).unwrap();
        assert_eq!(size_bases(&expr(&half).unwrap()), Some(vec![0.0]));
        assert_eq!(layout_mix(&auto, &min, 0.5), None);
        assert_eq!(layout_mix(&auto, &auto, 1.0), Some(auto.clone()));
        assert_eq!(size_bases(&[op::SUM, 2.0, op::SIZE, 0.0, op::LINEAR, 1.0, 0.0]), Some(vec![0.0]));
        assert_eq!(size_bases(&[op::SIZE]), None);
        assert_eq!(layout_mix(&pt(10.0), &pt(30.0), 0.25), Some(pt(15.0)));
        assert_eq!(layout_mix(&pc(0.2), &pc(0.6), 0.5), Some(pc(0.4)));
        // 100px to 50%: calc(75px + 12.5%) a quarter of the way.
        assert_eq!(
            layout_mix(&pt(100.0), &pc(0.5), 0.25),
            Some(from_linear(75.0, 0.125))
        );
        // The ends are the values themselves.
        assert_eq!(layout_mix(&pt(100.0), &pc(0.5), 0.0), Some(pt(100.0)));
        assert_eq!(layout_mix(&pt(100.0), &pc(0.5), 1.0), Some(pc(0.5)));
        // calc(100% − 20px) to 50px.
        assert_eq!(
            layout_mix(&from_linear(-20.0, 1.0), &pt(50.0), 0.5),
            Some(from_linear(15.0, 0.5))
        );
        // A spring past its end.
        assert_eq!(layout_mix(&pt(0.0), &pt(100.0), 1.1), Some(pt(110.0)));
        // `min()` to a length: a sum of the two, each by its share.
        let half = layout_mix(&min_expr(), &pt(200.0), 0.5).unwrap();
        let StyleValue::Numbers(e) = &half else {
            panic!("{half:?}")
        };
        assert_eq!(
            e[..],
            [
                op::SUM,
                2.0,
                op::SCALE,
                0.5,
                op::MIN,
                2.0,
                op::LINEAR,
                0.0,
                1.0,
                op::LINEAR,
                400.0,
                0.0,
                op::SCALE,
                0.5,
                op::LINEAR,
                200.0,
                0.0
            ]
        );
        assert_eq!(layout_mix(&min_expr(), &pt(200.0), 0.0), Some(min_expr()));
        // Numbers.
        assert_eq!(
            layout_mix(&StyleValue::Number(1.0), &StyleValue::Number(4.0), 0.5),
            Some(StyleValue::Number(2.5))
        );
        assert_eq!(layout_mix(&StyleValue::Null, &pt(1.0), 0.5), None);
    }

    #[test]
    fn components_of_number_valued_styles() {
        let t = |f: Transform3Fn| StyleValue::Transform3(Arc::from([f]));
        assert_eq!(
            components(StyleProp::Opacity, &StyleValue::Number(0.5)).as_deref(),
            Some([0.5].as_slice())
        );
        assert_eq!(
            components(
                StyleProp::Translate,
                &t(Transform3Fn::Translate(10.0, -4.0, 0.0))
            )
            .as_deref(),
            Some([10.0, -4.0, 0.0].as_slice())
        );
        assert_eq!(
            components(StyleProp::Scale, &StyleValue::Null).as_deref(),
            Some([1.0, 1.0, 1.0].as_slice())
        );
        assert_eq!(
            components(
                StyleProp::Rotate,
                &t(Transform3Fn::Rotate(0.0, 0.0, 1.0, 90.0))
            )
            .as_deref(),
            Some([90.0].as_slice())
        );
        // An axis other than z has no single angle on screen.
        assert_eq!(
            components(
                StyleProp::Rotate,
                &t(Transform3Fn::Rotate(1.0, 0.0, 0.0, 90.0))
            ),
            None
        );
        assert_eq!(components(StyleProp::BackgroundColor, &rgba(1)), None);
        // And back.
        for (prop, c) in [
            (StyleProp::Opacity, vec![0.25]),
            (StyleProp::Translate, vec![3.0, -2.0, 0.0]),
            (StyleProp::Scale, vec![1.5, 0.5, 1.0]),
            (StyleProp::Rotate, vec![-30.0]),
        ] {
            let v = from_components(prop, &c, &StyleValue::Null).unwrap();
            assert_eq!(components(prop, &v).as_deref(), Some(c.as_slice()));
        }
    }
}
