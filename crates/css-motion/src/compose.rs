//! `animation-composition`: a key frame's value over the value under the animation (CSS
//! Animations 2 §4.3, with the addition and accumulation of each value type from Web
//! Animations 1 §5.4 and the modules that define the types).
//!
//! The engine folds the node's own value into the key frames before a host gets them, so a host
//! plays `add` and `accumulate` as it plays `replace`. What can't be added here — a color the
//! host resolves (a system color, a color per appearance), a clip path — is left as the key
//! frame's own value.

use std::sync::Arc;

use css_schema::StyleProp;
use css_schema::motion::Composition;

use css_paint::StyleValue;
use css_paint::value::{ColorValue, Filter, HostColor, Shadow, Transform3Fn};

use crate::interp::{self, op};

/// The value a key frame shows for `prop` when it declares `value` over the underlying
/// `base` (the node's own value; `Null`: not declared, its initial value).
pub fn compose(
    prop: StyleProp,
    base: &StyleValue,
    value: &StyleValue,
    mode: Composition,
) -> StyleValue {
    let accumulate = match mode {
        Composition::Add => false,
        Composition::Accumulate => true,
        // `replace`, and a code this version doesn't know.
        _ => return value.clone(),
    };
    use StyleValue as V;
    // Not declared: the initial value, which for everything but `opacity` adds nothing.
    let one = V::Number(1.0);
    let base = match (prop, base) {
        (StyleProp::Opacity, V::Null) => &one,
        (_, V::Null) => return value.clone(),
        (_, b) => b,
    };
    if interp::is_layout(prop) {
        return layout(base, value).unwrap_or_else(|| value.clone());
    }
    match (base, value) {
        (V::Number(a), V::Number(b)) => {
            let sum = a + b;
            V::Number(if prop == StyleProp::Opacity {
                sum.clamp(0.0, 1.0)
            } else {
                sum
            })
        }
        (V::Em(a), V::Em(b)) => V::Em(a + b),
        // A radius: one length or a horizontal and a vertical one.
        (V::Number(a), V::Pair(x, y)) => V::Pair(a + x, a + y),
        (V::Pair(x, y), V::Number(b)) => V::Pair(x + b, y + b),
        (V::Pair(a, b), V::Pair(x, y)) => V::Pair(a + x, b + y),
        (V::Numbers(a), V::Numbers(b)) if a.len() == b.len() => {
            V::Numbers(a.iter().zip(b.iter()).map(|(a, b)| a + b).collect())
        }
        (V::Transform3(a), V::Transform3(b)) => V::Transform3(transforms(a, b, accumulate)),
        (V::Shadows(a), V::Shadows(b)) => V::Shadows(shadows(a, b, accumulate)),
        (V::Filters(a), V::Filters(b)) => V::Filters(filters(a, b, accumulate)),
        (a, b) => match (a.as_color(), b.as_color()) {
            (Some(a), Some(b)) => color(&a, &b).map_or_else(|| value.clone(), |c| host_value(&c)),
            _ => value.clone(),
        },
    }
}

/// Two layout values added: lengths and percentages as a `calc()` of their sum.
fn layout(a: &StyleValue, b: &StyleValue) -> Option<StyleValue> {
    if let (StyleValue::Number(a), StyleValue::Number(b)) = (a, b) {
        return Some(StyleValue::Number(a + b));
    }
    if let (Some((pa, fa)), Some((pb, fb))) = (interp::linear(a), interp::linear(b)) {
        return Some(interp::from_linear(pa + pb, fa + fb));
    }
    let (ea, eb) = (interp::expr(a)?, interp::expr(b)?);
    let mut out = vec![op::SUM, 2.0];
    out.extend(ea);
    out.extend(eb);
    Some(StyleValue::Numbers(out.into()))
}

/// Colors add component by component (Web Animations: as vectors of their channels), clamped;
/// `None` for a color only the host can resolve.
fn color(a: &HostColor, b: &HostColor) -> Option<HostColor> {
    match (a, b) {
        (
            HostColor::Rgba { r, g, b, a },
            HostColor::Rgba {
                r: r2,
                g: g2,
                b: b2,
                a: a2,
            },
        ) => Some(HostColor::Rgba {
            r: r.saturating_add(*r2),
            g: g.saturating_add(*g2),
            b: b.saturating_add(*b2),
            a: a.saturating_add(*a2),
        }),
        (HostColor::P3(x), HostColor::P3(y)) => Some(HostColor::P3([
            (x[0] + y[0]).clamp(0.0, 1.0),
            (x[1] + y[1]).clamp(0.0, 1.0),
            (x[2] + y[2]).clamp(0.0, 1.0),
            (x[3] + y[3]).clamp(0.0, 1.0),
        ])),
        _ => None,
    }
}

fn host_value(c: &HostColor) -> StyleValue {
    ColorValue::Color(c.clone()).to_style()
}

/// A shadow's or a filter's color added to another's; the second where they can't be added.
fn color_value(a: &ColorValue, b: &ColorValue) -> ColorValue {
    match (a, b) {
        (ColorValue::Color(x), ColorValue::Color(y)) => {
            color(x, y).map_or_else(|| b.clone(), ColorValue::Color)
        }
        _ => b.clone(),
    }
}

/// Transform lists: `add` appends the key frame's list to the underlying one (CSS Transforms 1
/// §"Addition"); `accumulate` adds matching functions argument by argument, a scale about 1,
/// and appends where the lists don't match.
fn transforms(a: &[Transform3Fn], b: &[Transform3Fn], accumulate: bool) -> Arc<[Transform3Fn]> {
    use Transform3Fn as F;
    if accumulate && a.len() == b.len() {
        let pairs: Option<Vec<F>> = a
            .iter()
            .zip(b)
            .map(|(x, y)| match (x, y) {
                (F::Translate(a, b, c), F::Translate(x, y, z)) => {
                    Some(F::Translate(a + x, b + y, c + z))
                }
                (F::Scale(a, b, c), F::Scale(x, y, z)) => {
                    Some(F::Scale(a + x - 1.0, b + y - 1.0, c + z - 1.0))
                }
                (F::Rotate(a, b, c, d), F::Rotate(x, y, z, w)) if (a, b, c) == (x, y, z) => {
                    Some(F::Rotate(*a, *b, *c, d + w))
                }
                (F::Skew(a, b), F::Skew(x, y)) => Some(F::Skew(a + x, b + y)),
                (F::Perspective(a), F::Perspective(x)) => Some(F::Perspective(a + x)),
                _ => None,
            })
            .collect();
        if let Some(pairs) = pairs {
            return pairs.into();
        }
    }
    // One function over one of its kind is one function: `translate`, `rotate` and `scale`
    // stay what a host animates on its own key path.
    if let ([x], [y]) = (a, b) {
        let merged = match (x, y) {
            (F::Translate(a, b, c), F::Translate(x, y, z)) => {
                Some(F::Translate(a + x, b + y, c + z))
            }
            (F::Scale(a, b, c), F::Scale(x, y, z)) => Some(F::Scale(a * x, b * y, c * z)),
            (F::Rotate(a, b, c, d), F::Rotate(x, y, z, w)) if (a, b, c) == (x, y, z) => {
                Some(F::Rotate(*a, *b, *c, d + w))
            }
            _ => None,
        };
        if let Some(f) = merged {
            return Arc::from([f]);
        }
    }
    a.iter().chain(b).copied().collect()
}

/// Shadow lists: `add` appends; `accumulate` adds shadow by shadow where they pair up by
/// `inset`, the longer list's rest as it is.
fn shadows(a: &[Shadow], b: &[Shadow], accumulate: bool) -> Arc<[Shadow]> {
    if accumulate && a.iter().zip(b).all(|(x, y)| x.inset == y.inset) {
        let n = a.len().max(b.len());
        return (0..n)
            .map(|i| match (a.get(i), b.get(i)) {
                (Some(x), Some(y)) => Shadow {
                    x: x.x + y.x,
                    y: x.y + y.y,
                    blur: x.blur + y.blur,
                    spread: x.spread + y.spread,
                    inset: x.inset,
                    color: color_value(&x.color, &y.color),
                },
                (Some(s), None) | (None, Some(s)) => s.clone(),
                (None, None) => unreachable!("i is below the longer length"),
            })
            .collect();
    }
    a.iter().chain(b).cloned().collect()
}

/// Filter lists: `add` appends; `accumulate` adds function by function where the lists are the
/// same functions (Filter Effects 1 §"Accumulation": the functions whose initial value is 1
/// add about 1), and appends otherwise.
fn filters(a: &[Filter], b: &[Filter], accumulate: bool) -> Arc<[Filter]> {
    use Filter as F;
    if accumulate && a.len() == b.len() {
        let pairs: Option<Vec<F>> = a
            .iter()
            .zip(b)
            .map(|(x, y)| {
                Some(match (x, y) {
                    (F::Blur(a), F::Blur(b)) => F::Blur(a + b),
                    (F::Brightness(a), F::Brightness(b)) => F::Brightness(a + b - 1.0),
                    (F::Contrast(a), F::Contrast(b)) => F::Contrast(a + b - 1.0),
                    (F::Opacity(a), F::Opacity(b)) => F::Opacity((a + b - 1.0).clamp(0.0, 1.0)),
                    (F::Saturate(a), F::Saturate(b)) => F::Saturate(a + b - 1.0),
                    (F::Grayscale(a), F::Grayscale(b)) => F::Grayscale((a + b).min(1.0)),
                    (F::Invert(a), F::Invert(b)) => F::Invert((a + b).min(1.0)),
                    (F::Sepia(a), F::Sepia(b)) => F::Sepia((a + b).min(1.0)),
                    (F::HueRotate(a), F::HueRotate(b)) => F::HueRotate(a + b),
                    (
                        F::DropShadow { x, y, blur, color },
                        F::DropShadow {
                            x: x2,
                            y: y2,
                            blur: blur2,
                            color: color2,
                        },
                    ) => F::DropShadow {
                        x: x + x2,
                        y: y + y2,
                        blur: blur + blur2,
                        color: color_value(color, color2),
                    },
                    _ => return None,
                })
            })
            .collect();
        if let Some(pairs) = pairs {
            return pairs.into();
        }
    }
    a.iter().chain(b).cloned().collect()
}

#[cfg(test)]
mod tests {
    use css_paint::value::LengthValue;

    use super::*;

    const ADD: Composition = Composition::Add;
    const ACC: Composition = Composition::Accumulate;

    fn n(v: f32) -> StyleValue {
        StyleValue::Number(v)
    }

    fn t(fns: &[Transform3Fn]) -> StyleValue {
        StyleValue::Transform3(fns.into())
    }

    fn rgba(r: u8, a: u8) -> StyleValue {
        StyleValue::Rgba { r, g: 0, b: 0, a }
    }

    fn shadow(y: f32, inset: bool) -> Shadow {
        Shadow {
            x: 0.0,
            y,
            blur: 2.0,
            spread: 0.0,
            inset,
            color: ColorValue::Color(HostColor::Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 100,
            }),
        }
    }

    #[test]
    fn replace_is_the_key_frames_own_value() {
        assert_eq!(
            compose(StyleProp::Opacity, &n(0.5), &n(0.2), Composition::Replace),
            n(0.2)
        );
    }

    #[test]
    fn numbers_add_and_opacity_stays_in_its_range() {
        assert_eq!(
            compose(StyleProp::OutlineWidth, &n(2.0), &n(3.0), ADD),
            n(5.0)
        );
        assert_eq!(
            compose(StyleProp::OutlineWidth, &n(2.0), &n(3.0), ACC),
            n(5.0)
        );
        assert_eq!(compose(StyleProp::Opacity, &n(0.25), &n(0.5), ADD), n(0.75));
        assert_eq!(compose(StyleProp::Opacity, &n(0.8), &n(0.5), ADD), n(1.0));
        // Not declared: `opacity` is 1, anything else adds nothing.
        assert_eq!(
            compose(StyleProp::Opacity, &StyleValue::Null, &n(0.5), ADD),
            n(1.0)
        );
        assert_eq!(
            compose(StyleProp::OutlineWidth, &StyleValue::Null, &n(3.0), ADD),
            n(3.0)
        );
        // A radius with two lengths.
        assert_eq!(
            compose(
                StyleProp::BorderTopLeftRadius,
                &n(4.0),
                &StyleValue::Pair(2.0, 6.0),
                ADD
            ),
            StyleValue::Pair(6.0, 10.0)
        );
    }

    #[test]
    fn colors_add_by_channel() {
        assert_eq!(
            compose(
                StyleProp::BackgroundColor,
                &rgba(100, 200),
                &rgba(50, 100),
                ADD
            ),
            rgba(150, 255)
        );
        // A color the host resolves can't be added here: the key frame's own.
        let role = StyleValue::ColorRole(css_schema::ColorRole::Label);
        assert_eq!(
            compose(StyleProp::BackgroundColor, &role, &rgba(50, 100), ADD),
            rgba(50, 100)
        );
    }

    #[test]
    fn transforms_append_or_add_function_by_function() {
        use Transform3Fn as F;
        // The individual properties stay one function: a translation over another is their
        // sum, a scale over another their product.
        assert_eq!(
            compose(
                StyleProp::Translate,
                &t(&[F::Translate(10.0, 0.0, 0.0)]),
                &t(&[F::Translate(5.0, 20.0, 0.0)]),
                ADD
            ),
            t(&[F::Translate(15.0, 20.0, 0.0)])
        );
        assert_eq!(
            compose(
                StyleProp::Scale,
                &t(&[F::Scale(2.0, 2.0, 1.0)]),
                &t(&[F::Scale(1.5, 1.5, 1.0)]),
                ADD
            ),
            t(&[F::Scale(3.0, 3.0, 1.0)])
        );
        // Accumulated, a scale adds about 1.
        assert_eq!(
            compose(
                StyleProp::Scale,
                &t(&[F::Scale(2.0, 2.0, 1.0)]),
                &t(&[F::Scale(1.5, 1.5, 1.0)]),
                ACC
            ),
            t(&[F::Scale(2.5, 2.5, 1.0)])
        );
        assert_eq!(
            compose(
                StyleProp::Rotate,
                &t(&[F::Rotate(0.0, 0.0, 1.0, 30.0)]),
                &t(&[F::Rotate(0.0, 0.0, 1.0, 60.0)]),
                ADD
            ),
            t(&[F::Rotate(0.0, 0.0, 1.0, 90.0)])
        );
        // Lists: appended, the underlying one first.
        let base = [F::Translate(10.0, 0.0, 0.0), F::Rotate(0.0, 0.0, 1.0, 45.0)];
        let frame = [F::Scale(2.0, 2.0, 1.0)];
        assert_eq!(
            compose(StyleProp::Transform, &t(&base), &t(&frame), ADD),
            t(&[base[0], base[1], frame[0]])
        );
        // Accumulated lists of the same functions add; others append.
        let frame2 = [F::Translate(1.0, 2.0, 0.0), F::Rotate(0.0, 0.0, 1.0, 15.0)];
        assert_eq!(
            compose(StyleProp::Transform, &t(&base), &t(&frame2), ACC),
            t(&[F::Translate(11.0, 2.0, 0.0), F::Rotate(0.0, 0.0, 1.0, 60.0)])
        );
        assert_eq!(
            compose(StyleProp::Transform, &t(&base), &t(&frame), ACC),
            t(&[base[0], base[1], frame[0]])
        );
        // Nothing under it: the key frame's own.
        assert_eq!(
            compose(StyleProp::Transform, &StyleValue::Null, &t(&frame), ADD),
            t(&frame)
        );
    }

    #[test]
    fn shadows_and_filters_append_or_pair_up() {
        let s = |list: &[Shadow]| StyleValue::Shadows(list.into());
        let (a, b, inner) = (shadow(1.0, false), shadow(4.0, false), shadow(2.0, true));
        assert_eq!(
            compose(
                StyleProp::BoxShadow,
                &s(std::slice::from_ref(&a)),
                &s(std::slice::from_ref(&b)),
                ADD
            ),
            s(&[a.clone(), b.clone()])
        );
        let StyleValue::Shadows(sum) = compose(
            StyleProp::BoxShadow,
            &s(std::slice::from_ref(&a)),
            &s(std::slice::from_ref(&b)),
            ACC,
        ) else {
            panic!()
        };
        assert_eq!((sum.len(), sum[0].y, sum[0].blur), (1, 5.0, 4.0));
        // An outer over an inner shadow doesn't pair: appended.
        assert_eq!(
            compose(
                StyleProp::BoxShadow,
                &s(std::slice::from_ref(&a)),
                &s(std::slice::from_ref(&inner)),
                ACC
            ),
            s(&[a, inner])
        );
        let f = |list: &[Filter]| StyleValue::Filters(list.into());
        assert_eq!(
            compose(
                StyleProp::Filter,
                &f(&[Filter::Opacity(0.5)]),
                &f(&[Filter::Blur(2.0)]),
                ADD
            ),
            f(&[Filter::Opacity(0.5), Filter::Blur(2.0)])
        );
        // The same functions accumulate: `opacity()` about 1, `blur()` from 0.
        assert_eq!(
            compose(
                StyleProp::Filter,
                &f(&[Filter::Opacity(0.8), Filter::Blur(1.0)]),
                &f(&[Filter::Opacity(0.7), Filter::Blur(2.0)]),
                ACC
            ),
            f(&[Filter::Opacity(0.5), Filter::Blur(3.0)])
        );
    }

    #[test]
    fn layout_values_add_as_a_calc() {
        let pt = |v: f32| StyleValue::Lengths(Arc::from([LengthValue::Pt(v)]));
        let pc = |v: f32| StyleValue::Lengths(Arc::from([LengthValue::Percent(v)]));
        assert_eq!(
            compose(StyleProp::Width, &pt(100.0), &pt(20.0), ADD),
            pt(120.0)
        );
        assert_eq!(
            compose(StyleProp::Width, &pc(0.5), &pt(20.0), ADD),
            interp::from_linear(20.0, 0.5)
        );
        assert_eq!(compose(StyleProp::FlexGrow, &n(1.0), &n(2.0), ACC), n(3.0));
        // `auto` under it (no value here): the key frame's own.
        assert_eq!(
            compose(StyleProp::Width, &StyleValue::Null, &pt(20.0), ADD),
            pt(20.0)
        );
        // Text metrics.
        assert_eq!(
            compose(StyleProp::FontSize, &n(14.0), &n(4.0), ADD),
            n(18.0)
        );
        assert_eq!(
            compose(
                StyleProp::LineHeight,
                &StyleValue::Em(1.2),
                &StyleValue::Em(0.4),
                ADD
            ),
            StyleValue::Em(1.6)
        );
    }
}
