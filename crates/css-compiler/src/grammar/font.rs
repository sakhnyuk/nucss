//! Fonts (CSS Fonts 4): widths, feature and variation settings — of an
//! element and of an `@font-face` rule.

use css_schema::{
    FontKerning, FontOpticalSizing, FontVariantCaps, FontVariantLigatures, FontVariantNumeric,
    FontVariantPosition, Style, StyleProp,
};

use crate::grammar::Problem;
use crate::grammar::value::{self, T, Tok};
use crate::suggest::did_you_mean;

fn whole(ts: &[T], msg: impl Into<String>) -> Problem {
    let (at, end) = match (ts.first(), ts.last()) {
        (Some(a), Some(b)) => (a.at, b.at + b.len),
        _ => (0, 1),
    };
    Problem::new(at, end.saturating_sub(at).max(1), msg)
}

/// The keywords of `font-width` (`font-stretch`) and their percentages.
const WIDTHS: [(&str, f32); 9] = [
    ("ultra-condensed", 50.0),
    ("extra-condensed", 62.5),
    ("condensed", 75.0),
    ("semi-condensed", 87.5),
    ("normal", 100.0),
    ("semi-expanded", 112.5),
    ("expanded", 125.0),
    ("extra-expanded", 150.0),
    ("ultra-expanded", 200.0),
];

/// A width keyword's percentage.
pub(crate) fn width_keyword(name: &str) -> Option<f32> {
    WIDTHS.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

/// One width: a keyword or a percentage above 0.
pub(crate) fn width(t: &T) -> Result<f32, Problem> {
    match &t.tok {
        Tok::Pct(p) if *p > 0.0 => Ok(*p),
        Tok::Pct(_) => Err(t.problem("a width is a percentage above 0")),
        _ => {
            let w = t.ident().unwrap_or("");
            width_keyword(w).ok_or_else(|| {
                t.problem(format!("`{w}` is not a font width"))
                    .maybe_help(did_you_mean(w, WIDTHS.iter().map(|(n, _)| *n)))
            })
        }
    }
}

/// An OpenType tag: four printable ASCII characters in a string.
fn tag(t: &T) -> Result<[u8; 4], Problem> {
    match &t.tok {
        Tok::Str(s) if s.len() == 4 && s.bytes().all(|b| (0x20..0x7f).contains(&b)) => {
            let b = s.as_bytes();
            Ok([b[0], b[1], b[2], b[3]])
        }
        _ => Err(t
            .problem("a tag is four ASCII characters in quotes: `\"tnum\"`")
            .help("`font-feature-settings: \"tnum\", \"ss01\" 1`")),
    }
}

/// `font-feature-settings` (`variations`: `font-variation-settings`): `normal`, or tags with a
/// value — a feature's integer or `on`/`off` (1 when none is given), a variation's number.
pub(crate) fn settings(ts: &[T], variations: bool) -> Result<Vec<([u8; 4], f32)>, Problem> {
    if let [t] = ts
        && t.ident() == Some("normal")
    {
        return Ok(Vec::new());
    }
    let mut out: Vec<([u8; 4], f32)> = Vec::new();
    for part in ts.split(|t| t.tok == Tok::Comma) {
        let (tag, value) = match (part, variations) {
            ([t], false) => (tag(t)?, 1.0),
            ([t, v], false) => (
                tag(t)?,
                match (&v.tok, v.ident()) {
                    (_, Some("on")) => 1.0,
                    (_, Some("off")) => 0.0,
                    (Tok::Number(n), _) if n.fract() == 0.0 && *n >= 0.0 => *n,
                    _ => return Err(v.problem("a feature's value is `on`, `off` or an integer")),
                },
            ),
            ([t, v], true) => (tag(t)?, value::number(v)?),
            _ if variations => {
                return Err(whole(
                    part,
                    "a variation is a tag and a number: `\"wght\" 650`",
                ));
            }
            _ => {
                return Err(whole(
                    part,
                    "a feature is a tag and an optional value: `\"ss01\" 1`",
                ));
            }
        };
        // A later setting of a tag replaces an earlier one (CSS Fonts 4).
        out.retain(|(t, _)| *t != tag);
        out.push((tag, value));
    }
    if out.len() > 255 {
        return Err(whole(ts, "at most 255 settings"));
    }
    Ok(out)
}

/// `font-variant-numeric`: `normal`, or one of each group (CSS Fonts 4 §6.7).
fn numeric(ts: &[T]) -> Result<u16, Problem> {
    use FontVariantNumeric as N;
    if let [t] = ts
        && t.ident() == Some("normal")
    {
        return Ok(0);
    }
    let groups: [&[u16]; 5] = [
        &[N::LINING_NUMS, N::OLDSTYLE_NUMS],
        &[N::PROPORTIONAL_NUMS, N::TABULAR_NUMS],
        &[N::DIAGONAL_FRACTIONS, N::STACKED_FRACTIONS],
        &[N::ORDINAL],
        &[N::SLASHED_ZERO],
    ];
    let mut bits = 0u16;
    for t in ts {
        let w = t.ident().unwrap_or("");
        let Some((bit, _)) = N::ALL.iter().find(|(_, n)| *n == w) else {
            return Err(t
                .problem(format!("`{w}` is not a value of `font-variant-numeric`"))
                .maybe_help(did_you_mean(w, N::ALL.iter().map(|(_, n)| *n))));
        };
        let group = groups
            .iter()
            .find(|g| g.contains(bit))
            .copied()
            .unwrap_or(&[]);
        if group.iter().any(|b| bits & b != 0) {
            return Err(t.problem("`font-variant-numeric` takes one value of each kind"));
        }
        bits |= bit;
    }
    Ok(bits)
}

/// `font-variant-ligatures`: `normal`, `none`, or one of each pair.
fn ligatures(ts: &[T]) -> Result<u16, Problem> {
    use FontVariantLigatures as L;
    match ts {
        [t] if t.ident() == Some("normal") => return Ok(0),
        [t] if t.ident() == Some("none") => return Ok(L::NONE),
        _ => {}
    }
    let mut bits = 0u16;
    for t in ts {
        let w = t.ident().unwrap_or("");
        let Some((bit, _)) = L::ALL.iter().find(|(b, n)| *n == w && *b != L::NONE) else {
            return Err(t
                .problem(format!("`{w}` is not a value of `font-variant-ligatures`"))
                .maybe_help(did_you_mean(w, L::ALL.iter().map(|(_, n)| *n))));
        };
        // A value and its `no-` form are one pair: bits 2k and 2k + 1.
        let pair = if bit.trailing_zeros() % 2 == 0 {
            bit | bit << 1
        } else {
            bit | bit >> 1
        };
        if bits & pair != 0 {
            return Err(t.problem("`font-variant-ligatures` takes one value of each kind"));
        }
        bits |= bit;
    }
    Ok(bits)
}

fn keyword<K>(
    t: &T,
    what: &str,
    from: fn(&str) -> Option<K>,
    names: &[&str],
) -> Result<K, Problem> {
    let w = t.ident().unwrap_or("");
    from(w).ok_or_else(|| {
        t.problem(format!("`{w}` is not a value of `{what}`"))
            .maybe_help(did_you_mean(w, names.iter().copied()))
    })
}

const CAPS: [&str; 7] = [
    "normal",
    "small-caps",
    "all-small-caps",
    "petite-caps",
    "all-petite-caps",
    "unicase",
    "titling-caps",
];

/// The longhands of this module.
pub(crate) fn longhand(p: StyleProp, ts: &[T]) -> Result<Style, Problem> {
    use StyleProp as P;
    let name = p.name().unwrap_or("?");
    let one = || match ts {
        [t] => Ok(t),
        _ => Err(whole(ts, format!("`{name}` takes one value"))),
    };
    Ok(match p {
        P::FontVariantNumeric => Style::FontVariantNumeric(numeric(ts)?),
        P::FontVariantLigatures => Style::FontVariantLigatures(ligatures(ts)?),
        P::FontVariantCaps => {
            Style::FontVariantCaps(keyword(one()?, name, FontVariantCaps::from_name, &CAPS)?)
        }
        P::FontVariantPosition => Style::FontVariantPosition(keyword(
            one()?,
            name,
            FontVariantPosition::from_name,
            &["normal", "sub", "super"],
        )?),
        P::FontFeatureSettings => Style::FontFeatureSettings(settings(ts, false)?),
        P::FontVariationSettings => Style::FontVariationSettings(settings(ts, true)?),
        P::FontWidth => Style::FontWidth(width(one()?)?),
        P::FontOpticalSizing => Style::FontOpticalSizing(keyword(
            one()?,
            name,
            FontOpticalSizing::from_name,
            &["auto", "none"],
        )?),
        P::FontKerning => Style::FontKerning(keyword(
            one()?,
            name,
            FontKerning::from_name,
            &["auto", "normal", "none"],
        )?),
        _ => return Err(whole(ts, format!("`{name}` is not a font property"))),
    })
}

/// `font-variant`: `normal`, `none` (ligatures off), or values of its longhands in any order
/// (`east-asian`, `alternates` and `emoji` values aren't read yet). It sets the four.
pub(crate) fn variant(ts: &[T]) -> Result<Vec<Style>, Problem> {
    use FontVariantLigatures as L;
    use FontVariantNumeric as N;
    let all = |lig: u16| {
        vec![
            Style::FontVariantLigatures(lig),
            Style::FontVariantCaps(FontVariantCaps::Normal),
            Style::FontVariantNumeric(0),
            Style::FontVariantPosition(FontVariantPosition::Normal),
        ]
    };
    match ts {
        [t] if t.ident() == Some("normal") => return Ok(all(0)),
        [t] if t.ident() == Some("none") => return Ok(all(L::NONE)),
        _ => {}
    }
    let (mut lig, mut num, mut caps, mut pos) = (Vec::new(), Vec::new(), None, None);
    for t in ts {
        let w = t.ident().unwrap_or("");
        if L::ALL.iter().any(|(b, n)| *n == w && *b != L::NONE) {
            lig.push(t.clone());
        } else if N::ALL.iter().any(|(_, n)| *n == w) {
            num.push(t.clone());
        } else if let Some(c) = FontVariantCaps::from_name(w).filter(|_| w != "normal") {
            if caps.replace(c).is_some() {
                return Err(t.problem("`font-variant` takes one kind of capitals"));
            }
        } else if let Some(p) = FontVariantPosition::from_name(w).filter(|_| w != "normal") {
            if pos.replace(p).is_some() {
                return Err(t.problem("`font-variant` takes one position"));
            }
        } else {
            return Err(t
                .problem(format!("`{w}` is not a value of `font-variant` nucss reads yet"))
                .help("its values are those of `font-variant-ligatures`, `-caps`, `-numeric` and `-position`"));
        }
    }
    Ok(vec![
        Style::FontVariantLigatures(if lig.is_empty() { 0 } else { ligatures(&lig)? }),
        Style::FontVariantCaps(caps.unwrap_or(FontVariantCaps::Normal)),
        Style::FontVariantNumeric(if num.is_empty() { 0 } else { numeric(&num)? }),
        Style::FontVariantPosition(pos.unwrap_or(FontVariantPosition::Normal)),
    ])
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use super::*;

    fn ts(text: &str) -> Vec<T> {
        crate::grammar::value::tokens(text).unwrap()
    }

    #[test]
    fn widths_and_settings() {
        assert_eq!(width(&ts("condensed")[0]).unwrap(), 75.0);
        assert_eq!(width(&ts("110%")[0]).unwrap(), 110.0);
        assert!(
            width(&ts("condesed")[0])
                .unwrap_err()
                .help
                .unwrap()
                .contains("condensed")
        );
        assert_eq!(
            settings(
                &ts("\"tnum\", \"ss01\" 2, \"liga\" off, \"tnum\" on"),
                false
            )
            .unwrap(),
            [(*b"ss01", 2.0), (*b"liga", 0.0), (*b"tnum", 1.0)]
        );
        assert_eq!(
            settings(&ts("\"wght\" 650, \"opsz\" 32"), true).unwrap(),
            [(*b"wght", 650.0), (*b"opsz", 32.0)]
        );
        assert!(settings(&ts("normal"), true).unwrap().is_empty());
        assert!(settings(&ts("tnum"), false).is_err());
        assert!(settings(&ts("\"wght\""), true).is_err());
    }

    #[test]
    fn variants() {
        use FontVariantNumeric as N;
        assert_eq!(
            longhand(
                StyleProp::FontVariantNumeric,
                &ts("tabular-nums slashed-zero")
            )
            .unwrap(),
            Style::FontVariantNumeric(N::TABULAR_NUMS | N::SLASHED_ZERO)
        );
        assert!(
            longhand(
                StyleProp::FontVariantNumeric,
                &ts("tabular-nums proportional-nums")
            )
            .is_err()
        );
        assert_eq!(
            longhand(
                StyleProp::FontVariantLigatures,
                &ts("no-common-ligatures discretionary-ligatures")
            )
            .unwrap(),
            Style::FontVariantLigatures(
                FontVariantLigatures::NO_COMMON | FontVariantLigatures::DISCRETIONARY
            )
        );
        assert!(
            longhand(
                StyleProp::FontVariantLigatures,
                &ts("common-ligatures no-common-ligatures")
            )
            .is_err()
        );
        let v = variant(&ts("small-caps tabular-nums super")).unwrap();
        assert_eq!(v[1], Style::FontVariantCaps(FontVariantCaps::SmallCaps));
        assert_eq!(v[2], Style::FontVariantNumeric(N::TABULAR_NUMS));
        assert_eq!(v[3], Style::FontVariantPosition(FontVariantPosition::Super));
        assert!(variant(&ts("jis78")).is_err());
    }
}
