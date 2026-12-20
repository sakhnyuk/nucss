//! `docs/CSS-SUPPORT.md`, written by asking the compiler: for every name CSS has, a tiny stylesheet that uses it is
//! compiled, and what comes back (nothing, a warning, an error) is the row. No list of what is supported is kept by
//! hand; the lists here are the *samples* a name needs to be compiled at all, and the few notes about what the
//! painters do that the compiler cannot know.
//!
//! The test fails when the committed page is not what the compiler says now. To write it again:
//! `NUC_BLESS=1 cargo test -p css-compiler --all-features support`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::css_names::{
    AT_RULES, FUNCTIONS, MEDIA_FEATURES, PROPERTIES, PSEUDO_CLASSES, PSEUDO_ELEMENTS, UNITS,
};
use crate::props::SHORTHANDS;

const PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/CSS-SUPPORT.md");

/// What the compiler says of a stylesheet.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Verdict {
    Clean,
    Warned(String),
    Refused(String),
}

impl Verdict {
    fn rank(&self) -> u8 {
        match self {
            Verdict::Clean => 0,
            Verdict::Warned(_) => 1,
            Verdict::Refused(_) => 2,
        }
    }
}

fn ask(css: &str) -> Verdict {
    ask_for(css, crate::TargetProfile::Nitro)
}

fn ask_for(css: &str, profile: crate::TargetProfile) -> Verdict {
    match crate::compile_for(&[("probe.css", css)], profile) {
        Err(errors) => Verdict::Refused(errors[0].message.clone()),
        Ok(compiled) => match compiled.warnings.first() {
            None => Verdict::Clean,
            Some(w) => Verdict::Warned(w.0.message.clone()),
        },
    }
}

/// The most favourable answer among several ways of writing the same thing.
fn best(candidates: impl IntoIterator<Item = String>) -> Verdict {
    let mut out: Option<Verdict> = None;
    for css in candidates {
        let v = ask(&css);
        if v == Verdict::Clean {
            return v;
        }
        if out.as_ref().is_none_or(|o| v.rank() < o.rank()) {
            out = Some(v);
        }
    }
    out.expect("a probe")
}

fn declaration(name: &str, value: &str) -> Verdict {
    ask(&format!(".p {{ {name}: {value} }}"))
}

/// A table cell: one line, no column breaks.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

fn names(list: &[String]) -> String {
    list.iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Rows of one kind of name, grouped by the compiler's answer.
#[derive(Default)]
struct Rows {
    clean: Vec<String>,
    /// Applied, but some keywords warn.
    partly: Vec<(String, Vec<(String, String)>)>,
    /// Warns, by the reason.
    warned: BTreeMap<String, Vec<String>>,
    /// Warns with nothing more than "nucss doesn't support it".
    unsupported: Vec<String>,
    refused: BTreeMap<String, Vec<String>>,
}

/// A warning that says no more than that nucss lacks the name or the value.
fn generic(message: &str) -> bool {
    message.contains("nucss doesn't support")
}

/// The warning without the probe's own name in it, so names with one reason share a row.
fn reason(message: &str, name: &str) -> String {
    let message = message.replace(&format!("`{name}`"), "it");
    for prefix in ["it has no effect: ", "it selects nothing here: "] {
        if let Some(rest) = message.strip_prefix(prefix) {
            return rest.to_owned();
        }
    }
    message
}

/// Words a property's value syntax names that are no value on their own: they only stand beside another
/// (`safe center`, `inset 0 0 1px`). A probe with the word alone would say nothing about CSS support.
fn modifier(property: &str, word: &str) -> bool {
    matches!(word, "safe" | "unsafe" | "first" | "last" | "legacy")
        || matches!(
            (property, word),
            ("box-shadow", "inset")
                | ("color-scheme", "only")
                | ("rotate", "x" | "y" | "z")
                | ("text-indent", "hanging" | "each-line")
                | ("font-feature-settings", "on" | "off")
        )
        || (property.starts_with("grid") && word == "span")
}

impl Rows {
    fn add(&mut self, label: String, name: &str, verdict: Verdict) {
        match verdict {
            Verdict::Clean => self.clean.push(label),
            Verdict::Warned(m) if generic(&m) => self.unsupported.push(label),
            Verdict::Warned(m) => self.warned.entry(reason(&m, name)).or_default().push(label),
            Verdict::Refused(m) => self
                .refused
                .entry(reason(&m, name))
                .or_default()
                .push(label),
        }
    }

    fn write(&self, out: &mut String, what: &str) {
        if !self.clean.is_empty() {
            let _ = writeln!(
                out,
                "**Applied** ({}):\n\n{}\n",
                self.clean.len(),
                names(&self.clean)
            );
        }
        if !self.partly.is_empty() {
            let _ = writeln!(
                out,
                "**Applied, but some values are dropped** ({}):\n\n| {what} | dropped value | why |\n|---|---|---|",
                self.partly.len()
            );
            for (name, values) in &self.partly {
                let mut by_reason: BTreeMap<&str, Vec<String>> = BTreeMap::new();
                for (value, why) in values {
                    by_reason.entry(why).or_default().push(value.clone());
                }
                for (why, values) in by_reason {
                    let _ = writeln!(out, "| `{name}` | {} | {} |", names(&values), cell(why));
                }
            }
            out.push('\n');
        }
        if !self.warned.is_empty() {
            let _ = writeln!(
                out,
                "**No effect, with a reason** (the warning's text):\n\n| why | {what} |\n|---|---|"
            );
            for (why, list) in &self.warned {
                let _ = writeln!(out, "| {} | {} |", cell(why), names(list));
            }
            out.push('\n');
        }
        if !self.unsupported.is_empty() {
            let _ = writeln!(
                out,
                "**Not supported** ({}; a warning, the declaration is dropped):\n\n{}\n",
                self.unsupported.len(),
                names(&self.unsupported)
            );
        }
        if !self.refused.is_empty() {
            let _ = writeln!(out, "**Build error**:\n\n| message | {what} |\n|---|---|");
            for (why, list) in &self.refused {
                let _ = writeln!(out, "| {} | {} |", cell(why), names(list));
            }
            out.push('\n');
        }
    }
}

/// Styles the engine composes and hands to its painters; no author writes them.
const ENGINE_ONLY: &[&str] = &["-nuc-hit", "-nuc-placeholder", "-nuc-runs", "-nuc-stack"];

/// Names a browser does not need a prefix for, plus nucss's own (`-nuc-*`).
fn listed(name: &str) -> bool {
    (!name.starts_with('-') || name.starts_with("-nuc-")) && !ENGINE_ONLY.contains(&name)
}

fn property_names() -> BTreeSet<String> {
    PROPERTIES
        .iter()
        .map(|p| p.0)
        .chain(SHORTHANDS.iter().copied())
        .chain(css_schema::StyleProp::ALL.iter().filter_map(|p| p.name()))
        .filter(|n| listed(n))
        .map(str::to_owned)
        .collect()
}

fn properties() -> Rows {
    let mut rows = Rows::default();
    for name in property_names() {
        let initial = declaration(&name, "initial");
        if initial != Verdict::Clean {
            rows.add(name.clone(), &name, initial);
            continue;
        }
        let keywords = PROPERTIES
            .iter()
            .find(|p| p.0 == name)
            .map_or(&[][..], |p| p.1);
        // A keyword the compiler warns about is dropped. A keyword it refuses alone may be one that only
        // stands beside another (`safe`, `first`), which a name list cannot tell apart: not listed.
        // A shorthand's words are its longhands' values, and a flow-relative name's are its physical
        // property's: both are tried there.
        let keywords = if css_schema::StyleProp::from_name(&name).is_some() {
            keywords
        } else {
            &[][..]
        };
        let dropped: Vec<(String, String)> = keywords
            .iter()
            .filter(|k| **k != "<ident>" && !k.starts_with('-') && !modifier(&name, k))
            .filter_map(|k| match declaration(&name, k) {
                Verdict::Warned(m) if generic(&m) => {
                    Some(((*k).to_owned(), "not supported".to_owned()))
                }
                Verdict::Warned(m) => Some(((*k).to_owned(), reason(&m, &format!("{name}: {k}")))),
                _ => None,
            })
            .collect();
        if dropped.is_empty() {
            rows.clean.push(name);
        } else {
            rows.partly.push((name, dropped));
        }
    }
    rows
}

/// Selectors that are not a pseudo-class or a pseudo-element.
const SELECTORS: &[(&str, &str)] = &[
    ("universal `*`", "*"),
    ("type `View`", "View"),
    ("class `.a`", ".a"),
    ("id `#a`", "#a"),
    ("descendant `a b`", ".a .b"),
    ("child `a > b`", ".a > .b"),
    ("next sibling `a + b`", ".a + .b"),
    ("later sibling `a ~ b`", ".a ~ .b"),
    ("list `a, b`", ".a, .b"),
    ("attribute `[data-x]`", ".a[data-x]"),
    ("attribute value `[data-x=\"y\"]`", ".a[data-x=\"y\"]"),
    ("attribute word `[data-x~=\"y\"]`", ".a[data-x~=\"y\"]"),
    ("attribute prefix `[data-x^=\"y\"]`", ".a[data-x^=\"y\"]"),
    ("attribute substring `[data-x*=\"y\"]`", ".a[data-x*=\"y\"]"),
    ("any other attribute `[type]`", ".a[type]"),
    ("nesting `&`", ".a { & .b"),
];

fn selector(sel: &str) -> String {
    if let Some((outer, inner)) = sel.split_once(" { ") {
        format!("{outer} {{ {inner} {{ color: red }} }}")
    } else {
        format!("{sel} {{ color: red }}")
    }
}

/// Arguments a functional pseudo-class or pseudo-element may take; one of them fits each.
const ARGUMENTS: &[&str] = &[".a", "2", "en", "ltr", "x", "> .a", "2n of .a"];

fn pseudo(colons: &str, name: &str) -> Verdict {
    best(
        std::iter::once(format!(".p{colons}{name} {{ color: red }}")).chain(
            ARGUMENTS
                .iter()
                .map(|a| format!(".p{colons}{name}({a}) {{ color: red }}")),
        ),
    )
}

fn pseudo_rows(colons: &str, list: &[&str]) -> Rows {
    let mut rows = Rows::default();
    for name in list.iter().filter(|n| listed(n)) {
        let label = format!("{colons}{name}");
        let verdict = pseudo(colons, name);
        rows.add(label.clone(), &label, verdict);
    }
    rows
}

/// An at-rule needs a prelude and a body of its own to be compiled at all. Every name in `AT_RULES` has one here.
const AT_RULE_SAMPLES: &[(&str, &str)] = &[
    ("charset", "@charset \"utf-8\";"),
    ("color-profile", "@color-profile --a { src: url(a.icc) }"),
    (
        "container",
        "@container (width > 1px) { .p { color: red } }",
    ),
    (
        "counter-style",
        "@counter-style a { system: cyclic; symbols: \"a\" }",
    ),
    ("custom-media", "@custom-media --a (width > 1px);"),
    ("document", "@document url(a) { .p { color: red } }"),
    (
        "font-face",
        "@font-face { font-family: A; src: url(a.ttf) }",
    ),
    (
        "font-feature-values",
        "@font-feature-values A { @styleset { a: 1 } }",
    ),
    (
        "font-palette-values",
        "@font-palette-values --a { font-family: A }",
    ),
    ("function", "@function --a() { result: 1px }"),
    ("import", "@import \"a.css\";"),
    ("keyframes", "@keyframes a { to { opacity: 0 } }"),
    ("layer", "@layer a { .p { color: red } }"),
    ("media", "@media (width > 1px) { .p { color: red } }"),
    (
        "namespace",
        "@namespace svg url(http://www.w3.org/2000/svg);",
    ),
    ("page", "@page { margin: 1px }"),
    ("position-try", "@position-try --a { top: 1px }"),
    (
        "property",
        "@property --a { syntax: \"<length>\"; inherits: false; initial-value: 0px }",
    ),
    ("scope", "@scope (.a) { .p { color: red } }"),
    ("starting-style", "@starting-style { .p { opacity: 0 } }"),
    (
        "supports",
        "@supports (display: grid) { .p { color: red } }",
    ),
    ("view-transition", "@view-transition { navigation: auto }"),
];

/// `@import` reads a file, so it is compiled with one to read.
fn at_rule(sample: &str) -> Verdict {
    if !sample.starts_with("@import") {
        return ask(sample);
    }
    let mut load = |_: usize, _: &str| Ok(".a { color: red }".to_owned());
    match crate::compile_with(&[("probe.css", sample)], &mut load) {
        Err(errors) => Verdict::Refused(errors[0].message.clone()),
        Ok(c) => c
            .warnings
            .first()
            .map_or(Verdict::Clean, |w| Verdict::Warned(w.0.message.clone())),
    }
}

fn at_rules() -> Rows {
    let mut rows = Rows::default();
    for name in AT_RULES.iter().filter(|n| listed(n)) {
        let sample = AT_RULE_SAMPLES
            .iter()
            .find(|s| s.0 == *name)
            .unwrap_or_else(|| panic!("no sample for `@{name}` in AT_RULE_SAMPLES"))
            .1;
        let label = format!("@{name}");
        rows.add(label.clone(), &label, at_rule(sample));
    }
    rows
}

const MEDIA_VALUES: &[&str] = &[
    "1px", "1", "1/1", "dark", "light", "hover", "none", "fine", "coarse", "reduce", "more",
    "portrait", "ios",
];

fn media_rows() -> Rows {
    let mut rows = Rows::default();
    // `platform` is nucss's own.
    for name in MEDIA_FEATURES
        .iter()
        .chain(&["platform"])
        .filter(|n| listed(n))
    {
        let verdict = best(
            std::iter::once(format!("@media ({name}) {{ .p {{ color: red }} }}")).chain(
                MEDIA_VALUES
                    .iter()
                    .map(|v| format!("@media ({name}: {v}) {{ .p {{ color: red }} }}")),
            ),
        );
        rows.add((*name).to_owned(), name, verdict);
    }
    rows
}

/// Where a unit may stand: a length, an angle, a time, a grid track, a resolution.
fn unit_rows() -> Rows {
    let mut rows = Rows::default();
    for unit in UNITS {
        let verdict = best([
            format!(".p {{ width: 1{unit} }}"),
            format!(".p {{ rotate: 1{unit} }}"),
            format!(".p {{ transition-duration: 1{unit} }}"),
            format!(".p {{ grid-template-columns: 1{unit} }}"),
            format!("@media (min-resolution: 1{unit}) {{ .p {{ color: red }} }}"),
        ]);
        rows.add((*unit).to_owned(), unit, verdict);
    }
    rows
}

/// A declaration that uses each function of CSS. Every name in `FUNCTIONS` has one here: the test says which is
/// missing when the name list grows.
const FUNCTION_SAMPLES: &[(&str, &str)] = &[
    ("alpha", "color: alpha(from red / 0.5)"),
    ("layer", "@import \"a.css\" layer(a);"),
    ("leader", "content: leader(dotted)"),
    (
        "palette-mix",
        "font-palette: palette-mix(in oklab, light, dark)",
    ),
    ("param", "background-image: url(a.svg param(--a, red))"),
    ("target-counter", "content: target-counter(url(#a), page)"),
    (
        "target-counters",
        "content: target-counters(url(#a), page, \".\")",
    ),
    ("target-text", "content: target-text(url(#a))"),
    ("abs", "width: abs(-1px)"),
    ("acos", "rotate: acos(1)"),
    ("anchor", "top: anchor(--a bottom)"),
    ("anchor-size", "width: anchor-size(--a width)"),
    ("asin", "rotate: asin(0)"),
    ("atan", "rotate: atan(1)"),
    ("atan2", "rotate: atan2(1, 1)"),
    ("attr", "width: attr(data-w px)"),
    ("blur", "filter: blur(2px)"),
    ("brightness", "filter: brightness(2)"),
    ("calc", "width: calc(1px + 1px)"),
    ("calc-size", "height: calc-size(auto, size)"),
    ("circle", "clip-path: circle(50%)"),
    ("clamp", "width: clamp(1px, 2px, 3px)"),
    ("color", "color: color(display-p3 1 0 0)"),
    ("color-mix", "color: color-mix(in oklab, red, blue)"),
    (
        "conic-gradient",
        "background-image: conic-gradient(red, blue)",
    ),
    ("contrast", "filter: contrast(2)"),
    ("contrast-color", "color: contrast-color(red)"),
    ("cos", "scale: cos(0)"),
    ("counter", "content: counter(a)"),
    ("counters", "content: counters(a, \".\")"),
    (
        "cross-fade",
        "background-image: cross-fade(url(a.png), url(b.png), 50%)",
    ),
    (
        "cubic-bezier",
        "transition-timing-function: cubic-bezier(0, 0, 1, 1)",
    ),
    ("device-cmyk", "color: device-cmyk(0 0 0 1)"),
    ("drop-shadow", "filter: drop-shadow(1px 1px 1px red)"),
    ("element", "background-image: element(#a)"),
    ("ellipse", "clip-path: ellipse(50% 40%)"),
    ("env", "padding-top: env(safe-area-inset-top)"),
    ("exp", "scale: exp(0)"),
    ("fit-content", "width: fit-content(10px)"),
    ("grayscale", "filter: grayscale(1)"),
    ("hsl", "color: hsl(0 100% 50%)"),
    ("hsla", "color: hsla(0, 100%, 50%, 0.5)"),
    ("hue-rotate", "filter: hue-rotate(90deg)"),
    ("hwb", "color: hwb(0 0% 0%)"),
    ("hypot", "width: hypot(3px, 4px)"),
    ("if", "width: if(style(--a: 1): 1px; else: 2px)"),
    ("image", "background-image: image(red)"),
    ("image-set", "background-image: image-set(url(a.png) 1x)"),
    ("inset", "clip-path: inset(1px)"),
    ("invert", "filter: invert(1)"),
    ("lab", "color: lab(50% 0 0)"),
    ("lch", "color: lch(50% 0 0)"),
    ("light-dark", "color: light-dark(red, blue)"),
    ("linear", "transition-timing-function: linear(0, 0.5, 1)"),
    (
        "linear-gradient",
        "background-image: linear-gradient(red, blue)",
    ),
    ("log", "scale: log(2)"),
    ("matrix", "transform: matrix(1, 0, 0, 1, 0, 0)"),
    (
        "matrix3d",
        "transform: matrix3d(1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1)",
    ),
    ("max", "width: max(1px, 2px)"),
    ("min", "width: min(1px, 2px)"),
    ("minmax", "grid-template-columns: minmax(1px, 1fr)"),
    ("mod", "width: mod(5px, 2px)"),
    ("oklab", "color: oklab(50% 0 0)"),
    ("oklch", "color: oklch(50% 0 0)"),
    ("opacity", "filter: opacity(0.5)"),
    ("paint", "background-image: paint(a)"),
    ("path", "clip-path: path(\"M0 0L1 1\")"),
    ("perspective", "transform: perspective(100px)"),
    ("polygon", "clip-path: polygon(0 0, 100% 0, 0 100%)"),
    ("pow", "width: calc(pow(2, 2) * 1px)"),
    ("progress", "opacity: progress(1px, 0px, 2px)"),
    (
        "radial-gradient",
        "background-image: radial-gradient(red, blue)",
    ),
    ("random", "width: random(1px, 2px)"),
    ("ray", "offset-path: ray(45deg)"),
    ("rect", "clip-path: rect(0 1px 1px 0)"),
    ("rem", "width: rem(5px, 2px)"),
    ("repeat", "grid-template-columns: repeat(2, 1fr)"),
    (
        "repeating-conic-gradient",
        "background-image: repeating-conic-gradient(red 0deg, blue 10deg)",
    ),
    (
        "repeating-linear-gradient",
        "background-image: repeating-linear-gradient(red 0px, blue 10px)",
    ),
    (
        "repeating-radial-gradient",
        "background-image: repeating-radial-gradient(red 0px, blue 10px)",
    ),
    ("rgb", "color: rgb(255 0 0)"),
    ("rgba", "color: rgba(255, 0, 0, 0.5)"),
    ("rotate", "transform: rotate(10deg)"),
    ("rotate3d", "transform: rotate3d(1, 0, 0, 10deg)"),
    ("rotateX", "transform: rotateX(10deg)"),
    ("rotateY", "transform: rotateY(10deg)"),
    ("rotateZ", "transform: rotateZ(10deg)"),
    ("round", "width: round(5px, 2px)"),
    ("saturate", "filter: saturate(2)"),
    ("scale", "transform: scale(2)"),
    ("scale3d", "transform: scale3d(1, 1, 1)"),
    ("scaleX", "transform: scaleX(2)"),
    ("scaleY", "transform: scaleY(2)"),
    ("scaleZ", "transform: scaleZ(2)"),
    ("scroll", "animation-timeline: scroll()"),
    ("sepia", "filter: sepia(1)"),
    ("shape", "clip-path: shape(from 0 0, line to 1px 1px)"),
    ("sibling-count", "width: calc(sibling-count() * 1px)"),
    ("sibling-index", "width: calc(sibling-index() * 1px)"),
    ("sign", "scale: sign(-1px)"),
    ("sin", "scale: sin(90deg)"),
    ("skew", "transform: skew(10deg)"),
    ("skewX", "transform: skewX(10deg)"),
    ("skewY", "transform: skewY(10deg)"),
    ("sqrt", "scale: sqrt(4)"),
    ("steps", "transition-timing-function: steps(4)"),
    ("superellipse", "corner-shape: superellipse(2)"),
    ("symbols", "list-style-type: symbols(\"*\")"),
    ("tan", "scale: tan(45deg)"),
    ("translate", "transform: translate(1px, 1px)"),
    ("translate3d", "transform: translate3d(1px, 1px, 0)"),
    ("translateX", "transform: translateX(1px)"),
    ("translateY", "transform: translateY(1px)"),
    ("translateZ", "transform: translateZ(1px)"),
    ("url", "background-image: url(a.png)"),
    ("var", "width: var(--a, 1px)"),
    ("view", "animation-timeline: view()"),
    ("xywh", "clip-path: xywh(0 0 1px 1px)"),
];

fn function_rows() -> Rows {
    let mut rows = Rows::default();
    for name in FUNCTIONS.iter().filter(|n| listed(n)) {
        let sample = FUNCTION_SAMPLES
            .iter()
            .find(|s| s.0.eq_ignore_ascii_case(name))
            .unwrap_or_else(|| panic!("no sample for `{name}()` in FUNCTION_SAMPLES"))
            .1;
        let label = format!("{name}()");
        let verdict = if sample.starts_with('@') {
            at_rule(sample)
        } else {
            ask(&format!(".p {{ {sample} }}"))
        };
        rows.add(label.clone(), &label, verdict);
    }
    rows
}

/// What the compiler cannot know: a name it takes and a painter or a component treats otherwise than a browser.
/// Each is keyed by the CSS name it is about; the test fails on a key that is not one.
const NOTES: &[(&str, &str)] = &[
    (
        "overflow",
        "On a `View`, `auto` and `scroll` clip and do not scroll: scrolling is the `ScrollView` component. `hidden` \
         also cuts the view's own outer `box-shadow`. iOS clips children at the outer edge and draws the border over \
         them (a translucent border shows a clipped child through it); Android clips them to the padding box, as CSS.",
    ),
    (
        "z-index",
        "Orders a parent's children only: a box does not rise above its parent's later siblings. See [stacking](STACKING.md).",
    ),
    (
        "pointer-events",
        "A `ScrollView` with `none` and a child with `auto` still takes presses on its own area. See [stacking](STACKING.md).",
    ),
    (
        "transform",
        "NitroUI's `translation`, `scale` and `rotation` props write the same view properties: the later write wins. On \
         Android a transform with a skew or a perspective is drawn, but a press lands on the box where it is laid out \
         (a debug build reports it).",
    ),
    (
        "::placeholder",
        "On iOS a multiline `TextInput`'s placeholder takes its color, not its font.",
    ),
    (
        "hover",
        "`(hover: hover)` never matches, so Tailwind's `hover:` utilities do not apply. The `:hover` pseudo-class \
         follows a pointer (an iPad's trackpad or mouse), not a finger.",
    ),
    (
        "resolution",
        "`@nucss/rn` and `@nucss/rn-lite` answer `resolution`, `min-resolution` and `max-resolution` from the device \
         pixel ratio (`dppx`, `x`, `dpi`, `dpcm`). NitroUI's engine does not have the ratio: there the query is false, \
         with a warning.",
    ),
    (
        ":checked",
        "In `@nucss/rn` and `@nucss/rn-lite`, matches `Switch` (`value`), `aria-checked`, and \
         `accessibilityState.checked`. In NitroUI (`@nucss/nitro-ui`), selects nothing with a warning; use an \
         attribute selector such as `[aria-checked=\"true\"]`.",
    ),
    (
        ":invalid",
        "In `@nucss/rn` and `@nucss/rn-lite`, matches `aria-invalid` (`true`, `grammar`, `spelling`). In NitroUI \
         (`@nucss/nitro-ui`), selects nothing with a warning; use an attribute selector such as \
         `[aria-invalid=\"true\"]`.",
    ),
    (
        "clip-path",
        "Drawn on iOS, not on Android (a debug build reports it).",
    ),
    (
        "mix-blend-mode",
        "Drawn on iOS, not on Android (a debug build reports it).",
    ),
    (
        "perspective",
        "On Android the property on a parent does not apply to its children (a debug build reports it).",
    ),
    (
        "text-decoration-style",
        "On Android a style other than `solid` is drawn only on a line with a `text-decoration-thickness`, a \
         `text-underline-offset` or an `overline` (a debug build reports the rest).",
    ),
];

const MATRIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../site/src/support.json");

/// Probe concrete values. A property accepting `initial` says little about a particular layout or paint.
const EXAMPLES: &[(&str, &str)] = &[
    ("display: grid", ".fields { display: grid; }"),
    (
        "display: flex",
        ".fields { display: flex; flex-direction: row; gap: 12px; }",
    ),
    (
        "grid-template-areas",
        r#".fields { grid-template-areas: "passenger passenger seat" "gate boards group" "date departs arrives"; }"#,
    ),
    (":has()", ".gate:has(.previous) { color: var(--accent); }"),
    ("clip-path", ".avatar { clip-path: circle(50%); }"),
    (
        "@container",
        "@container (min-width: 320px) { .tile { padding: 24px; } }",
    ),
    (
        "mask-image",
        ".ticket { mask-image: radial-gradient(circle, transparent, black); }",
    ),
    (
        "repeating-linear-gradient()",
        ".barcode { background-image: repeating-linear-gradient(90deg, black 0 2px, transparent 2px 9px); }",
    ),
    (
        "box-shadow",
        ".card { box-shadow: 0 4px 12px rgb(0 0 0 / 0.15); }",
    ),
    ("border-radius", ".card { border-radius: 12px; }"),
    (
        "transition",
        ".save { transition: opacity 150ms ease-out; }",
    ),
    (
        "@keyframes",
        "@keyframes fade { from { opacity: 0; } to { opacity: 1; } } .banner { animation: fade 200ms ease-out; }",
    ),
    (
        "var()",
        ":root { --brand: #0a84ff; } .link { color: var(--brand, #0a84ff); }",
    ),
    (
        "@media (platform:)",
        "@media (platform: ios) { .bar { padding-top: 12px; } }",
    ),
    (
        "env(safe-area-inset-*)",
        ".header { padding-top: env(safe-area-inset-top, 0px); }",
    ),
    (
        "light-dark()",
        ".card { color-scheme: light dark; background-color: light-dark(#ffffff, #141218); }",
    ),
];

fn examples(out: &mut String) -> String {
    use crate::TargetProfile::{Nitro, RnFull, RnLite};
    let mut matrix = serde_json::Map::new();
    out.push_str("## Compiler examples by package\n\nEach result describes the specific CSS example. A clean build does not guarantee the same rendering on both [platforms](PLATFORMS.md). The full lists below use the NitroUI profile.\n\n");
    out.push_str(
        "| Example | React Native Full | React Native Lite | NitroUI |\n|---|---|---|---|\n",
    );
    for &(name, css) in EXAMPLES {
        let mut row = serde_json::json!({ "css": css });
        let _ = write!(out, "| `{css}` |");
        for (id, profile) in [("full", RnFull), ("lite", RnLite), ("nitro", Nitro)] {
            let (status, message) = match ask_for(css, profile) {
                Verdict::Clean => ("Accepted", String::new()),
                Verdict::Warned(m) => ("Warning", m),
                Verdict::Refused(m) => ("Build error", m),
            };
            row[id] = serde_json::json!({"status": status, "message": message});
            let _ = write!(out, " {status} |");
        }
        out.push('\n');
        matrix.insert(name.to_owned(), row);
    }
    out.push('\n');
    serde_json::to_string_pretty(&matrix).unwrap() + "\n"
}

fn page() -> (String, String) {
    let mut out = String::new();
    out.push_str(
        "# CSS support\n\n\
         <!-- Generated by crates/css-compiler/src/support.rs. Do not edit; to write it again:\n     \
         NUC_BLESS=1 cargo test -p css-compiler --all-features support -->\n\n\
         Every name CSS has, and what nucss does with it. The compiler builds a one-line stylesheet for each \
         name, and this page lists its answers.\n\n\
         | Status | Meaning |\n|---|---|\n\
         | Applied | The compiler keeps it and the engine uses it. The result can still differ from a browser's: \
         [Tailwind parity](TAILWIND-PARITY.md) measures how close it is |\n\
         | No effect, not supported | Valid CSS that nucss does not apply. The build succeeds with a warning, and \
         the declaration or rule is dropped, as a browser drops what it lacks |\n\
         | Build error | The compiler refuses it. Text that is not CSS, such as a typo, is always an error |\n\n\
         Vendor-prefixed names (`-webkit-…`, `-moz-…`) are not listed. They are dropped with a warning, except the \
         aliases that utility frameworks write: `-webkit-line-clamp`, `-webkit-backdrop-filter`, \
         `-webkit-text-decoration`.\n\n",
    );
    let matrix = examples(&mut out);
    out.push_str("## Differences from a browser\n\n| name | difference |\n|---|---|\n");
    for (name, note) in NOTES {
        let _ = writeln!(out, "| `{name}` | {} |", cell(note));
    }
    out.push_str("\n## Properties\n\n");
    properties().write(&mut out, "property");
    out.push_str("## Selectors\n\n");
    let mut selectors = Rows::default();
    for (label, sel) in SELECTORS {
        selectors.add((*label).to_owned(), label, ask(&selector(sel)));
    }
    // The labels carry their own code marks.
    let _ = writeln!(out, "| selector | status |\n|---|---|");
    for (label, sel) in SELECTORS {
        let status = match ask(&selector(sel)) {
            Verdict::Clean => "applied".to_owned(),
            Verdict::Warned(m) => format!("no effect: {m}"),
            Verdict::Refused(m) => format!("build error: {m}"),
        };
        let _ = writeln!(out, "| {label} | {} |", cell(&status));
    }
    out.push_str("\n### Pseudo-classes\n\n");
    pseudo_rows(":", PSEUDO_CLASSES).write(&mut out, "pseudo-class");
    out.push_str("### Pseudo-elements\n\n");
    pseudo_rows("::", PSEUDO_ELEMENTS).write(&mut out, "pseudo-element");
    out.push_str("## At-rules\n\n");
    at_rules().write(&mut out, "at-rule");
    out.push_str("## Media features\n\n");
    media_rows().write(&mut out, "feature");
    out.push_str("## Functions\n\nEach function is tried in one property. A function can be accepted in one property and not in another.\n\n");
    function_rows().write(&mut out, "function");
    out.push_str("## Units\n\n");
    unit_rows().write(&mut out, "unit");
    while out.ends_with('\n') {
        out.pop();
    }
    out.push('\n');
    (out, matrix)
}

#[test]
fn the_committed_page_is_what_the_compiler_says() {
    let (now, matrix) = page();
    if std::env::var_os("NUC_BLESS").is_some() {
        std::fs::write(MATRIX, &matrix).unwrap();
        std::fs::write(PAGE, &now).expect("docs/CSS-SUPPORT.md is written");
        return;
    }
    assert!(
        std::fs::read_to_string(MATRIX).unwrap_or_default() == matrix,
        "site/src/support.json is stale. Run NUC_BLESS=1 cargo test -p css-compiler --all-features support"
    );
    let committed = std::fs::read_to_string(PAGE).unwrap_or_default();
    if let Some((i, (a, b))) = committed
        .lines()
        .zip(now.lines())
        .enumerate()
        .find(|(_, (a, b))| a != b)
    {
        panic!(
            "docs/CSS-SUPPORT.md is stale at line {}:\n  committed: {a:.200}\n  compiler:  {b:.200}\n\
             write it again with `NUC_BLESS=1 cargo test -p css-compiler --all-features support`",
            i + 1
        );
    }
    assert!(
        committed == now,
        "docs/CSS-SUPPORT.md is stale: write it again with `NUC_BLESS=1 cargo test -p css-compiler --all-features support`"
    );
}

#[test]
fn every_note_is_about_a_name_of_css() {
    for (name, _) in NOTES {
        let known = property_names().contains(*name)
            || name
                .strip_prefix("::")
                .is_some_and(|n| PSEUDO_ELEMENTS.contains(&n))
            || name
                .strip_prefix(':')
                .is_some_and(|n| PSEUDO_CLASSES.contains(&n))
            || MEDIA_FEATURES.contains(name);
        assert!(known, "NOTES has `{name}`, which is no name of CSS");
    }
}
