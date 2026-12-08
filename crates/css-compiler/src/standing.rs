//! Whether text this compiler has no use for is CSS.
//!
//! The rule: CSS that nucss doesn't apply, or doesn't apply yet, is
//! a warning with the reason and is dropped, as a browser without the feature drops it; text
//! that is not CSS — an unknown name, a syntax that can't be read — is an error. One rule for a
//! stylesheet written by hand and one written by a tool (Tailwind): a utility whose CSS has no
//! native meaning must not stop an app from building, and a typo must still be found.
//!
//! "Is CSS" is answered from [`crate::css_names`], MDN's data: the names of the properties
//! with the keywords each takes, the pseudo-classes and pseudo-elements, the units, the
//! functions, the at-rules and the media features. It is a reading of names, not of grammar: a
//! value made of CSS's words in an order CSS doesn't allow is not told apart here. Where this
//! compiler has its own grammar for a property, that grammar reports such a value first.

use crate::css_names::{
    AT_RULES, FUNCTIONS, MEDIA_FEATURES, PROPERTIES, PSEUDO_CLASSES, PSEUDO_ELEMENTS, UNITS,
};
use crate::value::{T, Tok};

/// What CSS says of a property's value.
pub(crate) struct Property {
    keywords: &'static [&'static str],
    color: bool,
}

/// The CSS property `name` (any case); `None` if CSS has none of that name.
pub(crate) fn property(name: &str) -> Option<Property> {
    let lower = name.to_ascii_lowercase();
    PROPERTIES
        .binary_search_by(|(n, _, _)| (*n).cmp(lower.as_str()))
        .ok()
        .map(|i| Property {
            keywords: PROPERTIES[i].1,
            color: PROPERTIES[i].2,
        })
}

/// A vendor's own name (`-webkit-tap-highlight-color`, `:-moz-focusring`): outside the
/// standard by its prefix, and ignored by every engine it is not for.
pub(crate) fn vendor(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["-webkit-", "-moz-", "-ms-", "-o-", "-khtml-", "-apple-"]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn listed(list: &[&str], name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    list.binary_search(&lower.as_str()).is_ok()
}

/// A pseudo-class of CSS, without its colon.
pub(crate) fn pseudo_class(name: &str) -> bool {
    listed(PSEUDO_CLASSES, name)
}

/// A pseudo-element of CSS, without its colons.
pub(crate) fn pseudo_element(name: &str) -> bool {
    listed(PSEUDO_ELEMENTS, name)
}

/// A media feature of CSS, with or without a `min-` / `max-` prefix.
pub(crate) fn media_feature(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let bare = lower
        .strip_prefix("min-")
        .or_else(|| lower.strip_prefix("max-"))
        .unwrap_or(&lower);
    listed(MEDIA_FEATURES, bare) || vendor(&lower)
}

/// An at-rule of CSS, without its `@`.
pub(crate) fn at_rule(name: &str) -> bool {
    listed(AT_RULES, name) || vendor(name)
}

/// The units this compiler reads somewhere (lengths, angles, times, grid fractions): a
/// dimension it refused in one of them was refused for another reason than its unit.
const OWN_UNITS: [&str; 36] = [
    "px", "rem", "em", "vw", "vi", "lvw", "lvi", "vh", "vb", "lvh", "lvb", "vmin", "lvmin", "vmax",
    "lvmax", "svw", "svi", "svh", "svb", "svmin", "svmax", "dvw", "dvi", "dvh", "dvb", "dvmin",
    "dvmax", "cqw", "cqi", "cqh", "cqb", "cqmin", "cqmax", "deg", "s", "ms",
];

fn css_wide(word: &str) -> bool {
    matches!(
        word,
        "inherit" | "initial" | "unset" | "revert" | "revert-layer"
    )
}

impl Property {
    /// Whether a bare word is a value CSS allows for the property.
    fn takes(&self, word: &str) -> bool {
        let lower = word.to_ascii_lowercase();
        css_wide(&lower)
            || self.keywords.binary_search(&lower.as_str()).is_ok()
            || self.keywords.first() == Some(&"<ident>")
            || (self.color
                && (lower == "currentcolor"
                    || crate::value::named_color(&lower).is_some()
                    || crate::value::system_color(&lower).is_some()))
    }
}

fn function(name: &str) -> bool {
    listed(FUNCTIONS, name) || vendor(name)
}

/// CSS's math functions beyond `calc()`, `min()`, `max()` and `clamp()` (CSS Values 4 §10, Values 5): CSS
/// takes one wherever it takes the number, length, angle or time it gives. This compiler reads them in the
/// channels of a relative color only (`grammar/value.rs` `ChannelFn`); anywhere else one of them is CSS it
/// doesn't support.
const MATH: &[&str] = &[
    "abs", "acos", "asin", "atan", "atan2", "cos", "exp", "hypot", "log", "mod", "pow", "progress", "random", "rem",
    "round", "sibling-count", "sibling-index", "sign", "sin", "sqrt", "tan",
];

/// The functions of CSS some grammar of this compiler reads (in a value of a property; a selector's and an
/// at-rule's functions are not values). When a property's grammar refuses one of these, it judged it: a wrong
/// place or wrong arguments, a mistake. Every other function of CSS has no grammar here at all (`if()`,
/// `attr()`, `anchor()`, `contrast-color()` …): where it stands it is CSS this compiler doesn't support.
/// `tests::own_functions_are_read_somewhere` compiles a value with each.
const OWN_FUNCTIONS: &[&str] = &[
    "blur", "brightness", "calc", "calc-size", "circle", "clamp", "color", "color-mix", "conic-gradient", "contrast",
    "cross-fade", "cubic-bezier", "drop-shadow", "element", "ellipse", "env", "fit-content", "grayscale", "hsl",
    "hsla", "hue-rotate", "hwb", "image", "image-set", "inset", "invert", "lab", "lch", "light-dark", "linear",
    "linear-gradient", "matrix", "matrix3d", "max", "min", "minmax", "oklab", "oklch", "opacity", "paint", "path",
    "perspective", "polygon", "radial-gradient", "rect", "repeat", "repeating-conic-gradient",
    "repeating-linear-gradient", "repeating-radial-gradient", "rgb", "rgba", "rotate", "rotate3d", "rotatex",
    "rotatey", "rotatez", "saturate", "scale", "scale3d", "scalex", "scaley", "scalez", "scroll", "sepia", "shape",
    "skew", "skewx", "skewy", "steps", "translate", "translate3d", "translatex", "translatey", "translatez", "url",
    "var", "view", "xywh",
];

fn own_function(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    OWN_FUNCTIONS.contains(&lower.as_str()) || lower.starts_with("-nuc-")
}

/// The functions that hold color channels, where this compiler reads CSS's math functions.
fn color_function(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch" | "color"
    )
}

/// A function of CSS that this compiler has no grammar for where it stands: any function it reads nowhere, and a
/// math function outside a color's channels.
fn lacking(name: &str, in_color: bool) -> bool {
    let lower = name.to_ascii_lowercase();
    function(&lower) && !own_function(&lower) && !(in_color && MATH.contains(&lower.as_str()))
}

/// A function in a refused value that explains the refusal without a mistake: CSS has it and this compiler has no
/// grammar for it there. The one at `offset` (where the grammar stopped) when it is such a function, else the
/// first such function of the value, in source order. `None`: the refusal is the grammar's judgement of something it reads, or of something CSS lacks too.
pub(crate) fn lacking_function(ts: &[T], offset: usize) -> Option<String> {
    fn walk(ts: &[T], at: Option<usize>, in_color: bool) -> Option<String> {
        for t in ts {
            let Tok::Func(name, args) = &t.tok else { continue };
            if at.is_none_or(|o| o == t.at) && lacking(name, in_color) {
                return Some(name.to_ascii_lowercase());
            }
            let inside = in_color || color_function(name);
            if let Some(found) = args.iter().find_map(|arg| walk(arg, at, inside)) {
                return Some(found);
            }
        }
        None
    }
    walk(ts, Some(offset), false).or_else(|| walk(ts, None, false))
}

/// Whether the name is one of CSS's math functions this compiler reads in a color's channels only.
pub(crate) fn math_function(name: &str) -> bool {
    MATH.contains(&name.to_ascii_lowercase().as_str())
}

/// A function in a refused value that CSS doesn't have at all, with the nearest name it has: the one at `offset`,
/// when the grammar stopped at a function.
pub(crate) fn unknown_function(ts: &[T], offset: usize) -> Option<(String, Option<String>)> {
    let (t, _) = token_at(ts, offset)?;
    let Tok::Func(name, _) = &t.tok else { return None };
    let lower = name.to_ascii_lowercase();
    if name.is_empty() || matches!(name.as_str(), "[" | "{") || function(&lower) || own_function(&lower) {
        return None;
    }
    // Swapped letters first (`clac`): the same letters as a function of CSS; else the nearest name.
    let letters = |s: &str| {
        let mut l: Vec<char> = s.to_ascii_lowercase().chars().collect();
        l.sort_unstable();
        l
    };
    let swapped = FUNCTIONS
        .iter()
        .find(|f| letters(f) == letters(&lower))
        .map(|f| format!("did you mean `{f}`?"));
    let help = swapped.or_else(|| crate::suggest::did_you_mean(&lower, FUNCTIONS.iter().copied()));
    Some((name.clone(), help))
}

/// The outermost token that starts at `offset`.
fn token_at(ts: &[T], offset: usize) -> Option<(&T, bool)> {
    fn find<'a>(ts: &'a [T], offset: usize, nested: bool) -> Option<(&'a T, bool)> {
        for t in ts {
            if t.at == offset {
                return Some((t, nested));
            }
            if let Tok::Func(_, args) = &t.tok
                && t.at < offset
                && offset < t.at + t.len
            {
                return args.iter().find_map(|arg| find(arg, offset, true));
            }
        }
        None
    }
    find(ts, offset, false)
}

/// Whether the token this compiler's grammar refused, at `offset` of the value `ts` of the
/// known property `prop`, is something CSS allows there: a keyword of the property that this
/// compiler has no meaning for (`display: table`), or a unit it doesn't read (`1lh`).
/// Then the declaration is CSS this compiler doesn't support, not a mistake.
///
/// A function this compiler reads is never told so: whether CSS allows `calc()` or
/// `fit-content()` in a place is grammar, not a name. Where this compiler knows a function is CSS
/// and leaves it out, its grammar says so itself ([`crate::error::Problem::unsupported`]); a
/// function it has no grammar for is [`lacking_function`]'s.
pub(crate) fn refused_token_is_css(prop: &str, ts: &[T], offset: usize) -> bool {
    let Some((t, nested)) = token_at(ts, offset) else {
        return false;
    };
    match &t.tok {
        // A word inside a function belongs to the function's grammar, which the names don't say.
        Tok::Ident(word) => !nested && property(prop).is_some_and(|p| p.takes(word)),
        Tok::Dim(_, unit) => listed(UNITS, unit) && !OWN_UNITS.contains(&unit.as_str()),
        _ => false,
    }
}

/// For a property this compiler doesn't have: `Ok` when its value is made of what CSS allows
/// for it — keywords of the property (or a colour, or the author's own names where it takes
/// them), CSS's units, CSS's functions — else the word that is not, as a message.
pub(crate) fn value_is_css(name: &str, css: &Property, ts: &[T]) -> Result<(), (usize, usize, String)> {
    for t in ts {
        match &t.tok {
            Tok::Ident(word) if !css.takes(word) => {
                return Err((t.at, t.len, format!("`{word}` is not a value of `{name}`")));
            }
            Tok::Dim(_, unit) if !listed(UNITS, unit) => {
                return Err((t.at, t.len, format!("`{unit}` is not a unit of CSS")));
            }
            Tok::Func(function_name, _)
                if !matches!(function_name.as_str(), "" | "[" | "{") && !function(function_name) =>
            {
                return Err((
                    t.at,
                    t.len,
                    format!("`{function_name}()` is not a function of CSS"),
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(prop: &str, value: &str, word: &str) -> bool {
        let ts = crate::value::tokens(value).unwrap();
        refused_token_is_css(prop, &ts, value.find(word).unwrap())
    }

    #[test]
    fn the_tables_are_sorted_for_the_searches() {
        assert!(PROPERTIES.windows(2).all(|w| w[0].0 < w[1].0));
        for list in [PSEUDO_CLASSES, PSEUDO_ELEMENTS, UNITS, FUNCTIONS, AT_RULES, MEDIA_FEATURES] {
            assert!(list.windows(2).all(|w| w[0] < w[1]));
        }
        for (name, keywords, _) in PROPERTIES {
            assert!(keywords.windows(2).all(|w| w[0] < w[1]), "{name}");
        }
    }

    #[test]
    fn css_has_the_names_a_browser_has_and_not_a_typo() {
        assert!(property("float").is_some());
        assert!(property("Scrollbar-Color").is_some());
        assert!(property("inset-inline-start").is_some());
        assert!(property("colr").is_none());
        assert!(vendor("-webkit-tap-highlight-color") && !vendor("--tw-ring") && !vendor("webkit"));
        assert!(pseudo_class("visited") && pseudo_class("dir") && !pseudo_class("hoover"));
        assert!(pseudo_element("details-content") && !pseudo_element("befor"));
        assert!(media_feature("forced-colors") && media_feature("min-resolution") && !media_feature("widht"));
        assert!(at_rule("scope") && at_rule("-webkit-keyframes") && !at_rule("medai"));
    }

    #[test]
    fn a_refused_token_is_css_when_css_allows_it_there() {
        // A keyword of the property that this compiler has no meaning for.
        assert!(refused("display", "table-cell", "table-cell"));
        assert!(refused("position", "fixed", "fixed"));
        assert!(!refused("display", "flexx", "flexx"));
        // A unit it doesn't read; one it reads was refused for another reason.
        assert!(refused("min-height", "1lh", "1lh"));
        assert!(!refused("margin", "1px 2px 3px 4px 5px", "5px"));
        assert!(!refused("width", "12ppx", "12ppx"));
        // A function is the grammar's to judge: `calc()` of numbers is no width.
        assert!(!refused("width", "calc((3 + 4))", "calc"));
        assert!(!refused("margin-left", "fit-content(1px)", "fit-content"));
        // A word inside a function is the function's business.
        assert!(!refused("background-image", "linear-gradient(to rihgt, red, blue)", "rihgt"));
        assert!(refused("width", "calc(1lh * 2)", "1lh"));
    }

    #[test]
    fn the_function_lists_say_what_they_claim() {
        // Math and the functions this compiler reads are functions of CSS (`repeat()` is missing from the names'
        // list; the transforms are spelled `rotateX` there), and no function is both.
        let css: Vec<String> = FUNCTIONS.iter().map(|f| f.to_ascii_lowercase()).collect();
        for f in MATH {
            assert!(css.iter().any(|c| c == f), "{f}");
            assert!(!own_function(f), "{f}");
        }
        for f in OWN_FUNCTIONS {
            assert!(css.iter().any(|c| c == f) || *f == "repeat", "{f}");
        }
        // Every function of CSS is read somewhere, or math, or has no grammar here: what the last ones are.
        let none: Vec<&str> = css
            .iter()
            .map(String::as_str)
            .filter(|f| !own_function(f) && !MATH.contains(f))
            .collect();
        assert_eq!(
            none,
            [
                "alpha", "anchor", "anchor-size", "attr", "contrast-color", "counter", "counters", "if", "layer",
                "leader", "palette-mix", "param", "ray", "symbols", "target-counter", "target-counters", "target-text"
            ]
        );
    }

    #[test]
    fn a_function_without_a_grammar_explains_a_refusal() {
        let lacking = |value: &str, at: &str| {
            let ts = crate::value::tokens(value).unwrap();
            lacking_function(&ts, value.find(at).unwrap())
        };
        // Where the grammar stopped, and nested in a function it reads.
        assert_eq!(lacking("abs(-1px)", "abs"), Some("abs".into()));
        assert_eq!(lacking("calc(1px + round(1.4px, 1px))", "round"), Some("round".into()));
        assert_eq!(lacking("IF(media(width > 1px): 1px; else: 2px)", "IF"), Some("if".into()));
        // The grammar stopped elsewhere (a shorthand's whole value): the first such function of the value.
        assert_eq!(lacking("1px solid contrast-color(red)", "1px"), Some("contrast-color".into()));
        // Math in a color's channels is read: a refusal there is the grammar's judgement.
        assert_eq!(lacking("rgb(from red calc(abs(r)) g b) oops", "oops"), None);
        // A function this compiler reads, and one CSS doesn't have.
        assert_eq!(lacking("calc((3 + 4))", "calc"), None);
        assert_eq!(lacking("fit-content(1px)", "fit-content"), None);
        assert_eq!(lacking("clac(1px)", "clac"), None);
        let unknown = |value: &str| unknown_function(&crate::value::tokens(value).unwrap(), 0);
        assert_eq!(unknown("clac(1px)"), Some(("clac".into(), Some("did you mean `calc`?".into()))));
        assert_eq!(unknown("frobnicate(1px)"), Some(("frobnicate".into(), None)));
        assert_eq!(unknown("abs(1px)"), None);
        assert_eq!(unknown("rotateX(1deg)"), None);
    }

    #[test]
    fn a_value_of_a_property_this_compiler_lacks_is_read_by_its_words() {
        let check = |name: &str, value: &str| {
            let ts = crate::value::tokens(value).unwrap();
            value_is_css(name, &property(name).unwrap(), &ts).map_err(|(_, _, m)| m)
        };
        assert_eq!(check("float", "left"), Ok(()));
        assert_eq!(check("float", "lft"), Err("`lft` is not a value of `float`".into()));
        assert_eq!(check("scrollbar-color", "red rebeccapurple"), Ok(()));
        assert_eq!(check("fill", "currentcolor"), Ok(()));
        assert_eq!(check("columns", "3 12ppx"), Err("`ppx` is not a unit of CSS".into()));
        assert_eq!(check("will-change", "transform, opacity"), Ok(()));
        assert_eq!(check("border-spacing", "calc(1px * 2) 0"), Ok(()));
        assert_eq!(check("border-spacing", "clac(1px)"), Err("`clac()` is not a function of CSS".into()));
        assert_eq!(check("zoom", "inherit"), Ok(()));
    }
}
