//! Filters, blending and masks (CSS Filter Effects 1 and 2, CSS Compositing 1, CSS Masking 1):
//! `filter`, `backdrop-filter` with `-nuc-material()`,
//! `mix-blend-mode`, `isolation`, and `mask` with its longhands, whose layers are the
//! background's.

use css_schema::filter::FilterFn;
use css_schema::{
    BgBox, BgPosition, BgRepeat, BgSize, BlendMode, Image, Length, MaskComposite, MaskMode,
    Material, Style, StyleProp,
};

use crate::grammar::Problem;
use crate::grammar::background::{image, layers, position, repeat, size};
use crate::grammar::value::{self, T, Tok};
use crate::suggest::did_you_mean;

const FILTER_HELP: &str =
    "`filter: blur(4px) grayscale(1)`, `filter: drop-shadow(0 2px 6px rgb(0 0 0 / 0.3))`";
const BACKDROP_HELP: &str = "`backdrop-filter: -nuc-material(thin)`, `-nuc-material(glass, var(--accent))`, `blur(20px) saturate(180%)`";
const MASK_HELP: &str = "`mask: linear-gradient(black, transparent) luminance`, `mask: url(\"star.png\") center / contain no-repeat`";

fn whole(ts: &[T], msg: impl Into<String>) -> Problem {
    let (at, end) = match (ts.first(), ts.last()) {
        (Some(a), Some(b)) => (a.at, b.at + b.len),
        _ => (0, 1),
    };
    Problem::new(at, end.saturating_sub(at).max(1), msg)
}

fn one<'a>(ts: &'a [T], what: &str) -> Result<&'a T, Problem> {
    match ts {
        [t] => Ok(t),
        _ => Err(whole(ts, format!("`{what}` takes one value"))),
    }
}

/// An amount: a number or a percentage, not negative (`50%` is 0.5).
fn amount(t: &T, f: &str) -> Result<f32, Problem> {
    let v = match t.tok {
        Tok::Number(n) => n,
        Tok::Pct(p) => p / 100.0,
        _ => {
            return Err(t.problem(format!(
                "`{f}()` takes a number or a percentage: `{f}(0.5)`, `{f}(50%)`"
            )));
        }
    };
    if v < 0.0 {
        return Err(t.problem(format!("the amount of `{f}()` can't be negative")));
    }
    Ok(v)
}

fn blur_length(t: &T) -> Result<Length, Problem> {
    let l = value::length(t)?;
    if l.value < 0.0 {
        return Err(t.problem("a blur can't be negative"));
    }
    Ok(l)
}

/// `drop-shadow(<color>? <x> <y> <blur>?)`, the color before or after the lengths.
fn drop_shadow(t: &T, args: &[T]) -> Result<FilterFn, Problem> {
    let is_length =
        |a: &T| matches!(a.tok, Tok::Dim(..)) || matches!(a.tok, Tok::Number(v) if v == 0.0);
    let (color, lengths) = match args {
        [c, rest @ ..] if !is_length(c) => (Some(c), rest),
        _ => match args.iter().position(|a| !is_length(a)) {
            Some(i) => match &args[i..] {
                [c] => (Some(c), &args[..i]),
                [_, extra, ..] => {
                    return Err(extra
                        .problem("the color of `drop-shadow()` goes before or after its lengths"));
                }
                [] => (None, args),
            },
            None => (None, args),
        },
    };
    if let Some(bad) = lengths.iter().find(|a| !is_length(a)) {
        return Err(bad.problem("`drop-shadow()` takes one color and its lengths"));
    }
    let l = lengths
        .iter()
        .map(value::length)
        .collect::<Result<Vec<_>, _>>()?;
    let [x, y, blur] = match l.as_slice() {
        [x, y] => [*x, *y, Length::px(0.0)],
        [x, y, b] => [*x, *y, *b],
        _ => {
            return Err(t.problem(
                "`drop-shadow()` takes an x and a y offset and a blur: `drop-shadow(0 2px 6px black)` (there is no spread)",
            ));
        }
    };
    if blur.value < 0.0 {
        return Err(t.problem("a blur can't be negative"));
    }
    let color = color.map(value::color).transpose()?;
    Ok(FilterFn::DropShadow { x, y, blur, color })
}

/// `filter` (`backdrop` false) or `backdrop-filter`: `none`, or functions in order.
pub(crate) fn filters(ts: &[T], backdrop: bool) -> Result<Vec<FilterFn>, Problem> {
    let help = if backdrop { BACKDROP_HELP } else { FILTER_HELP };
    if let [t] = ts
        && t.ident() == Some("none")
    {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for t in ts {
        let Tok::Func(f, args) = &t.tok else {
            let w = t.ident().unwrap_or("");
            return Err(t
                .problem(format!("`{w}` is not a filter function"))
                .help(help));
        };
        let arg: &[T] = match args.as_slice() {
            [] => &[],
            [a] => a,
            [_, extra, ..] if f != "-nuc-material" => {
                return Err(whole(extra, format!("`{f}()` takes one argument")).help(help));
            }
            [a, ..] => a,
        };
        let single = |name: &str| -> Result<Option<&T>, Problem> {
            match arg {
                [] => Ok(None),
                [a] => Ok(Some(a)),
                _ => Err(whole(arg, format!("`{name}()` takes one value"))),
            }
        };
        let fun = match f.as_str() {
            "url" => {
                return Err(t
                    .problem("an SVG filter, `url()`, isn't supported yet: a native view has no SVG")
                    .help(help));
            }
            "blur" => FilterFn::Blur(match single(f)? {
                Some(a) => blur_length(a)?,
                None => Length::px(0.0),
            }),
            "hue-rotate" => FilterFn::HueRotate(match single(f)? {
                Some(a) if matches!(a.tok, Tok::Number(v) if v == 0.0) => 0.0,
                Some(a) => value::angle_deg(a)?,
                None => 0.0,
            }),
            "drop-shadow" => drop_shadow(t, arg)?,
            "-nuc-material" => {
                if !backdrop {
                    return Err(t
                        .problem("`-nuc-material()` is a value of `backdrop-filter`: a material is behind a view")
                        .help(BACKDROP_HELP));
                }
                let [name, rest @ ..] = args.as_slice() else {
                    return Err(t.problem("`-nuc-material()` takes a material").help(help));
                };
                let n = one(name, "-nuc-material")?;
                let w = n.ident().unwrap_or("");
                let m = Material::from_name(w).ok_or_else(|| {
                    n.problem(format!("`{w}` is not a material"))
                        .maybe_help(did_you_mean(
                            w,
                            Material::ALL.iter().filter_map(|m| m.name()),
                        ))
                })?;
                let tint = match rest {
                    [] => None,
                    [c] => Some(value::color(one(c, "-nuc-material")?)?),
                    [_, extra, ..] => {
                        return Err(whole(
                            extra,
                            "`-nuc-material()` takes a material and a tint",
                        ));
                    }
                };
                FilterFn::Material(m, tint)
            }
            _ => {
                let a = single(f)?;
                let v = match a {
                    Some(a) => amount(a, f)?,
                    None => 1.0,
                };
                match f.as_str() {
                    "brightness" => FilterFn::Brightness(v),
                    "contrast" => FilterFn::Contrast(v),
                    "grayscale" => FilterFn::Grayscale(v),
                    "invert" => FilterFn::Invert(v),
                    "opacity" => FilterFn::Opacity(v),
                    "saturate" => FilterFn::Saturate(v),
                    "sepia" => FilterFn::Sepia(v),
                    _ => {
                        let mut names = vec![
                            "blur",
                            "brightness",
                            "contrast",
                            "drop-shadow",
                            "grayscale",
                            "hue-rotate",
                            "invert",
                            "opacity",
                            "saturate",
                            "sepia",
                        ];
                        if backdrop {
                            names.push("-nuc-material");
                        }
                        return Err(t
                            .problem(format!("`{f}()` is not a filter function"))
                            .maybe_help(did_you_mean(f, names))
                            .help(help));
                    }
                }
            }
        };
        out.push(fun);
    }
    if out.len() > 255 {
        return Err(whole(ts, "a filter takes at most 255 functions"));
    }
    Ok(out)
}

fn blend_mode(t: &T) -> Result<BlendMode, Problem> {
    let w = t.ident().unwrap_or("");
    BlendMode::from_name(w).ok_or_else(|| {
        t.problem(format!("`{w}` is not a blend mode"))
            .maybe_help(did_you_mean(
                w,
                BlendMode::ALL.iter().filter_map(|k| k.name()),
            ))
    })
}

fn mask_box(t: &T, clip: bool) -> Result<BgBox, Problem> {
    let w = t.ident().unwrap_or("");
    match w {
        // SVG's boxes are the border box of a view, as for `clip-path`.
        "fill-box" | "stroke-box" | "view-box" => Ok(BgBox::BorderBox),
        "no-clip" if clip => Ok(BgBox::NoClip),
        _ => match BgBox::from_name(w) {
            Some(b @ (BgBox::BorderBox | BgBox::PaddingBox | BgBox::ContentBox)) => Ok(b),
            _ => Err(t
                .problem(format!("`{w}` is not a box of a mask"))
                .maybe_help(did_you_mean(
                    w,
                    ["border-box", "padding-box", "content-box", "no-clip"],
                ))),
        },
    }
}

fn mask_mode(t: &T) -> Result<MaskMode, Problem> {
    let w = t.ident().unwrap_or("");
    MaskMode::from_name(w).ok_or_else(|| {
        t.problem(format!("`{w}` is not a mask mode"))
            .maybe_help(did_you_mean(w, ["alpha", "luminance", "match-source"]))
    })
}

fn composite(t: &T) -> Result<MaskComposite, Problem> {
    let w = t.ident().unwrap_or("");
    MaskComposite::from_name(w).ok_or_else(|| {
        t.problem(format!("`{w}` is not a compositing operator"))
            .maybe_help(did_you_mean(w, ["add", "subtract", "intersect", "exclude"]))
    })
}

/// The longhands of this module.
pub(crate) fn longhand(p: StyleProp, ts: &[T]) -> Result<Style, Problem> {
    use StyleProp as P;
    let name = p.name().unwrap_or("?");
    let each = |f: &dyn Fn(&[T]) -> Result<(), Problem>| -> Result<Vec<&[T]>, Problem> {
        let parts = layers(ts, name)?;
        for x in &parts {
            f(x)?;
        }
        Ok(parts)
    };
    let ok = |_: &[T]| Ok(());
    Ok(match p {
        P::Filter => Style::Filters(P::Filter, filters(ts, false)?),
        P::BackdropFilter => Style::Filters(P::BackdropFilter, filters(ts, true)?),
        P::MixBlendMode => Style::MixBlendMode(blend_mode(one(ts, name)?)?),
        P::Isolation => {
            let t = one(ts, name)?;
            Style::Isolation(match t.ident() {
                Some("isolate") => true,
                Some("auto") => false,
                _ => {
                    return Err(t
                        .problem("`isolation` takes `auto` or `isolate`")
                        .help("every view of nucss is an isolated group already"));
                }
            })
        }
        P::MaskImage => Style::MaskImage(
            each(&ok)?
                .iter()
                .map(|x| image(one(x, name)?))
                .collect::<Result<_, _>>()?,
        ),
        P::MaskMode => Style::MaskMode(
            each(&ok)?
                .iter()
                .map(|x| mask_mode(one(x, name)?))
                .collect::<Result<_, _>>()?,
        ),
        P::MaskRepeat => Style::MaskRepeat(
            each(&ok)?
                .iter()
                .map(|x| repeat(x))
                .collect::<Result<_, _>>()?,
        ),
        P::MaskPosition => Style::MaskPosition(
            each(&ok)?
                .iter()
                .map(|x| position(x))
                .collect::<Result<_, _>>()?,
        ),
        P::MaskClip | P::MaskOrigin => {
            let clip = p == P::MaskClip;
            let v = each(&ok)?
                .iter()
                .map(|x| mask_box(one(x, name)?, clip))
                .collect::<Result<_, _>>()?;
            if clip {
                Style::MaskClip(v)
            } else {
                Style::MaskOrigin(v)
            }
        }
        P::MaskSize => Style::MaskSize(
            each(&ok)?
                .iter()
                .map(|x| size(x))
                .collect::<Result<_, _>>()?,
        ),
        P::MaskComposite => Style::MaskComposite(
            each(&ok)?
                .iter()
                .map(|x| composite(one(x, name)?))
                .collect::<Result<_, _>>()?,
        ),
        _ => {
            return Err(whole(
                ts,
                format!("`{name}` is not a property of filters or masks"),
            ));
        }
    })
}

/// The `mask` shorthand: layers of `<image> || <position> [/ <size>]? || <repeat> || <origin>
/// || [<clip> | no-clip] || <composite> || <mode>`. It sets every longhand: what a layer
/// doesn't give takes its initial value (`border-box` for both boxes, as CSS Masking's).
pub(crate) fn mask(ts: &[T]) -> Result<Vec<Style>, Problem> {
    if let [t] = ts
        && t.ident() == Some("none")
    {
        return mask(&[]).map(|mut v| {
            v[0] = Style::MaskImage(vec![Image::None]);
            v
        });
    }
    let parts: Vec<&[T]> = if ts.is_empty() {
        vec![&[]]
    } else {
        layers(ts, "mask")?
    };
    let (mut images, mut modes, mut reps, mut poss, mut clips, mut origins, mut sizes, mut comps) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    for layer in &parts {
        let (mut img, mut pos, mut sz, mut rep, mut mode, mut comp) =
            (None, None, None, None, None, None);
        let mut bx: Vec<BgBox> = Vec::new();
        let mut i = 0;
        while i < layer.len() {
            let t = &layer[i];
            let word = t.ident().unwrap_or("");
            let is_pos = |t: &T| {
                matches!(t.tok, Tok::Pct(_) | Tok::Dim(..))
                    || matches!(t.tok, Tok::Number(v) if v == 0.0)
                    || matches!(
                        t.ident(),
                        Some("left" | "right" | "top" | "bottom" | "center")
                    )
            };
            if is_pos(t) {
                if pos.is_some() {
                    return Err(t.problem("a layer takes one position").help(MASK_HELP));
                }
                let end = layer[i..]
                    .iter()
                    .position(|x| !is_pos(x))
                    .map_or(layer.len(), |j| i + j)
                    .min(i + 4);
                pos = Some(position(&layer[i..end]).map_err(|p| p.help(MASK_HELP))?);
                i = end;
                if layer.get(i).is_some_and(|x| x.tok == Tok::Slash) {
                    let start = i + 1;
                    let mut end = start;
                    while end < layer.len()
                        && end < start + 2
                        && (matches!(layer[end].tok, Tok::Pct(_) | Tok::Dim(..) | Tok::Number(_))
                            || matches!(layer[end].ident(), Some("auto" | "cover" | "contain")))
                    {
                        end += 1;
                    }
                    if end == start {
                        return Err(layer[i].problem("a size follows `/`").help(MASK_HELP));
                    }
                    sz = Some(size(&layer[start..end])?);
                    i = end;
                }
                continue;
            }
            if matches!(word, "repeat-x" | "repeat-y") || BgRepeat::from_name(word).is_some() {
                if rep.is_some() {
                    return Err(t.problem("a layer takes one repetition").help(MASK_HELP));
                }
                let two = BgRepeat::from_name(word).is_some()
                    && layer
                        .get(i + 1)
                        .and_then(T::ident)
                        .is_some_and(|w| BgRepeat::from_name(w).is_some());
                let k = if two { 2 } else { 1 };
                rep = Some(repeat(&layer[i..i + k])?);
                i += k;
                continue;
            }
            if MaskMode::from_name(word).is_some() {
                if mode.replace(mask_mode(t)?).is_some() {
                    return Err(t.problem("a layer takes one mode").help(MASK_HELP));
                }
                i += 1;
                continue;
            }
            if MaskComposite::from_name(word).is_some() {
                if comp.replace(composite(t)?).is_some() {
                    return Err(t
                        .problem("a layer takes one compositing operator")
                        .help(MASK_HELP));
                }
                i += 1;
                continue;
            }
            if matches!(
                word,
                "border-box"
                    | "padding-box"
                    | "content-box"
                    | "fill-box"
                    | "stroke-box"
                    | "view-box"
                    | "no-clip"
            ) {
                if bx.len() == 2 {
                    return Err(t.problem("a layer takes up to two boxes").help(MASK_HELP));
                }
                bx.push(mask_box(t, bx.len() == 1 || word == "no-clip")?);
                i += 1;
                continue;
            }
            if img.is_some() {
                return Err(t.problem("a layer takes one image").help(MASK_HELP));
            }
            img = Some(image(t).map_err(|p| p.help(MASK_HELP))?);
            i += 1;
        }
        images.push(img.unwrap_or(Image::None));
        poss.push(pos.unwrap_or(BgPosition::START));
        sizes.push(sz.unwrap_or(BgSize::AUTO));
        reps.push(rep.unwrap_or((BgRepeat::Repeat, BgRepeat::Repeat)));
        modes.push(mode.unwrap_or(MaskMode::MatchSource));
        comps.push(comp.unwrap_or(MaskComposite::Add));
        // One box is both; two are the origin, then the clip.
        let (origin, clip) = match bx.as_slice() {
            [] => (BgBox::BorderBox, BgBox::BorderBox),
            [BgBox::NoClip] => (BgBox::BorderBox, BgBox::NoClip),
            [b] => (*b, *b),
            [o, c] => (*o, *c),
            _ => (BgBox::BorderBox, BgBox::BorderBox),
        };
        if origin == BgBox::NoClip {
            return Err(whole(layer, "`no-clip` is a clip, the second box").help(MASK_HELP));
        }
        origins.push(origin);
        clips.push(clip);
    }
    Ok(vec![
        Style::MaskImage(images),
        Style::MaskMode(modes),
        Style::MaskRepeat(reps),
        Style::MaskPosition(poss),
        Style::MaskClip(clips),
        Style::MaskOrigin(origins),
        Style::MaskSize(sizes),
        Style::MaskComposite(comps),
    ])
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use super::*;

    fn ts(text: &str) -> Vec<T> {
        crate::grammar::value::tokens(text).unwrap()
    }

    #[test]
    fn filter_lists() {
        let f = |t: &str| filters(&ts(t), false);
        assert_eq!(
            f("blur(4px) grayscale() hue-rotate(90deg) opacity(50%)").unwrap(),
            [
                FilterFn::Blur(Length::px(4.0)),
                FilterFn::Grayscale(1.0),
                FilterFn::HueRotate(90.0),
                FilterFn::Opacity(0.5)
            ]
        );
        // `drop-shadow()` twice, the color on either side.
        let two = f("drop-shadow(0 2px 6px black) drop-shadow(red 1px 1px)").unwrap();
        assert_eq!(two.len(), 2);
        assert!(
            matches!(&two[1], FilterFn::DropShadow { color: Some(_), blur, .. } if blur.value == 0.0)
        );
        assert!(f("none").unwrap().is_empty());
        let e = f("url(#blur)").unwrap_err();
        assert!(e.message.contains("SVG"), "{e:?}");
        assert!(e.help.is_some());
        assert!(f("blur(-1px)").is_err() && f("invert(-1)").is_err());
        assert!(
            f("-nuc-material(thin)")
                .unwrap_err()
                .message
                .contains("backdrop-filter")
        );
        assert!(
            f("grayscal(1)")
                .unwrap_err()
                .help
                .unwrap()
                .contains("grayscale")
        );
        let b = filters(&ts("-nuc-material(glass, var(--accent))"), true).unwrap();
        assert!(matches!(
            &b[0],
            FilterFn::Material(Material::Glass, Some(_))
        ));
        assert!(filters(&ts("-nuc-material(frosted)"), true).is_err());
    }

    #[test]
    fn masks() {
        let m = mask(&ts("linear-gradient(black, transparent) luminance")).unwrap();
        assert_eq!(m[1], Style::MaskMode(vec![MaskMode::Luminance]));
        assert_eq!(m[5], Style::MaskOrigin(vec![BgBox::BorderBox]));
        let m = mask(&ts(
            "url(\"a.png\") center / contain no-repeat padding-box no-clip subtract",
        ))
        .unwrap();
        assert_eq!(m[4], Style::MaskClip(vec![BgBox::NoClip]));
        assert_eq!(m[5], Style::MaskOrigin(vec![BgBox::PaddingBox]));
        assert_eq!(m[7], Style::MaskComposite(vec![MaskComposite::Subtract]));
        assert_eq!(
            mask(&ts("none")).unwrap()[0],
            Style::MaskImage(vec![Image::None])
        );
        assert!(longhand(StyleProp::MaskClip, &ts("text")).is_err());
        assert!(longhand(StyleProp::Isolation, &ts("isolate")).is_ok());
        assert!(
            longhand(StyleProp::MixBlendMode, &ts("multipy"))
                .unwrap_err()
                .help
                .unwrap()
                .contains("multiply")
        );
    }
}
