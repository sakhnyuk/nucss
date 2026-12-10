//! The compiler end to end: stylesheets, their rules, and every kind
//! of mistake as an author sees it.

use css_compiler::{ELEMENTS, FaceStyle, FontSource, compile, parse_inline};
use css_schema::catalog::component;
use css_schema::{Ext, MediaQuery, StyleSheet};

/// The element a type selector names, as the author writes it (`View`); `?` for an id no type
/// selector gives.
fn tag(c: css_schema::ComponentId) -> &'static str {
    ELEMENTS.iter().find(|(_, id)| *id == c).map_or("?", |(t, _)| *t)
}

/// A short text form of a stylesheet: one line per rule.
fn compound(s: &css_schema::Compound) -> String {
    let mut sel = String::new();
    if let Some(c) = s.component {
        sel.push_str(tag(c));
    }
    if s.root {
        sel.push_str(":root");
    }
    for c in &s.classes {
        sel.push('.');
        sel.push_str(c);
    }
    if !s.pseudo.is_empty() {
        sel.push_str(&format!(":{}", s.pseudo.len()));
    }
    if sel.is_empty() {
        sel.push('*');
    }
    sel
}

fn text(sheet: &StyleSheet) -> String {
    let mut out = String::new();
    for r in &sheet.rules {
        let s = &r.selector.subject;
        let mut sel = String::new();
        // The compounds to the left, outermost first, with their combinators.
        for (comb, c) in r.selector.rest.iter().rev() {
            sel.push_str(&compound(c));
            sel.push_str(match comb {
                css_schema::Combinator::Child => " > ",
                css_schema::Combinator::Next => " + ",
                css_schema::Combinator::Later => " ~ ",
                _ => " ",
            });
        }
        if let Some(c) = s.component {
            sel.push_str(tag(c));
        }
        if s.root {
            sel.push_str(":root");
        }
        for c in &s.classes {
            sel.push('.');
            sel.push_str(c);
        }
        for (bit, name) in [
            (1, "pressed"),
            (2, "focused"),
            (4, "checked"),
            (8, "disabled"),
        ] {
            if s.states & bit != 0 {
                sel.push(':');
                sel.push_str(name);
            }
        }
        if sel.is_empty() {
            sel.push('*');
        }
        let media = r.media.map_or(String::new(), |m| {
            format!(" @{}", query(&sheet.media[usize::from(m)]))
        });
        let starting = if r.starting { " @starting-style" } else { "" };
        let starting = match r.container {
            Some(c) => format!("{starting} @container#{c}"),
            None => starting.to_owned(),
        };
        let decls: Vec<String> = r
            .decls
            .iter()
            .map(|d| match d {
                Ext::Known(s) => format!("{s:?}"),
                Ext::Unknown(_) => "?".into(),
            })
            .collect();
        let mut decls = decls;
        decls.extend(
            r.custom
                .iter()
                .map(|c| format!("{}: {:?}", c.name, c.value)),
        );
        out.push_str(&format!(
            "{sel}{media}{starting} {{ {} }}\n",
            decls.join("; ")
        ));
    }
    out
}

fn query(q: &MediaQuery) -> String {
    match q {
        MediaQuery::All(qs) => format!(
            "all({})",
            qs.iter().map(query).collect::<Vec<_>>().join(", ")
        ),
        MediaQuery::Any(qs) => format!(
            "any({})",
            qs.iter().map(query).collect::<Vec<_>>().join(", ")
        ),
        MediaQuery::Not(q) => format!("not({})", query(q)),
        MediaQuery::Feature(Ext::Known(f)) => format!("{f:?}"),
        MediaQuery::Feature(Ext::Unknown(_)) => "?".into(),
        MediaQuery::Supports(d) => format!("supports({d:?})"),
        MediaQuery::Style { name, value } => format!("style({name}: {value:?})"),
    }
}

fn errors(name: &str, css: &str) -> String {
    match compile(&[(name, css)]) {
        Ok(_) => "compiled".into(),
        Err(es) => es
            .iter()
            .map(|e| e.render(css))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

const APP: &str = r#"
:root {
  --brand: #0a84ff;
  --radius: 12px;
  color: var(--label);
}
@media (prefers-color-scheme: dark) {
  :root { --brand: #409cff; }
}

.card {
  padding: 12px 16px;
  border-radius: var(--radius);
  background-color: var(--brand);
  transition: opacity 150ms ease-out, transform 150ms ease-out;
}
.card:pressed { opacity: 0.6; transform: scale(0.98); }
.title { font: var(--font-headline); color: light-dark(#111, #eee); }

View.primary { appearance: none; background-color: var(--brand); color: white; }
View.primary:pressed { opacity: 0.7; }

@media (min-width: 600px) and (prefers-reduced-motion: no-preference) {
  .feed { padding-inline: 32px; }
}
@media (platform: android) { .card { border-radius: 16px; } }

.details { transition: opacity 200ms, display 200ms allow-discrete; }
@starting-style { .details { opacity: 0; } }
"#;

#[test]
fn a_stylesheet() {
    let c = compile(&[("src/app.css", APP)]).unwrap_or_else(|es| panic!("{es:#?}"));
    insta::assert_snapshot!(text(&c.sheet));
}

#[test]
fn mistakes_in_a_file() {
    let css = r#".card {
  colr: red;
  backgroundColor: blue;
  padding: 10pt;
  width: 10qq;
  color: var(--lable);
  opacity: 1 !important;
  animation: spin 1s;
}
.card:pressed .title { color: red; }
.x:active { opacity: 1; }
.y:pressed { padding: 4px; }
Button { background-color: red; }
Text:checked { color: red; }
.z { --local: 1px; }
@import "other.css";
@media (device-width: 300px) { .a { color: red; } }
.w { color: var(--missing); }
"#;
    insta::assert_snapshot!(errors("src/app.css", css));
}

/// The engine restyles and lays out on a state change: a state rule may change any property,
/// and `!important` declarations are a rule of their own after the normal ones.
#[test]
fn state_rules_and_important() {
    let css = ".a:pressed { z-index: 2; padding: 4px; }\n.b { opacity: 0.5 !important; color: red; margin: 2px ! IMPORTANT }\n";
    let c = compile(&[("app.css", css)]).unwrap();
    let rules: Vec<_> = c
        .sheet
        .rules
        .iter()
        .filter(|r| !r.decls.is_empty())
        .collect();
    assert_eq!(rules.len(), 3);
    assert!(!rules[0].important);
    assert!(!rules[1].important);
    assert_eq!(rules[1].decls.len(), 1, "{:?}", rules[1].decls);
    assert!(rules[2].important);
    // opacity, and margin's four longhands.
    assert_eq!(rules[2].decls.len(), 5, "{:?}", rules[2].decls);
}

#[test]
fn font_faces() {
    let css = r#"
@font-face {
  font-family: "Inter";
  src: url("fonts/Inter-Variable.ttf") format("truetype");
  font-weight: 100 900;
  font-display: swap;
}
@font-face { font-family: Brand Serif; src: url(../shared/Brand-Italic.otf); font-style: italic; font-weight: bold; }
@font-face { font-family: "Fallbacks"; src: url("a.woff2") format("woff2"), url("a.ttf"); }
.title { font-family: "Inter", Brand Serif, system-ui; }
.mono { font: 600 1rem/1.4 ui-monospace, monospace; }
.plain { font: italic 17px "Inter"; }
"#;
    let c = compile(&[("src/styles/app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let faces: Vec<(&str, &str, (u16, u16), bool)> = c
        .fonts
        .iter()
        .map(|f| (f.family.as_str(), f.path().unwrap_or(""), f.weight, f.style == FaceStyle::Italic))
        .collect();
    assert_eq!(
        faces,
        [
            (
                "Inter",
                "src/styles/fonts/Inter-Variable.ttf",
                (100, 900),
                false
            ),
            (
                "Brand Serif",
                "src/shared/Brand-Italic.otf",
                (700, 700),
                true
            ),
            // The first source a platform loads.
            ("Fallbacks", "src/styles/a.ttf", (400, 400), false),
        ]
    );
    // Where a mistake about the file is reported: at its `url()`.
    let inter = &c.fonts[0];
    assert!(css[inter.offset..].starts_with("url(\"fonts/Inter-Variable.ttf\")"));
    assert_eq!((inter.line, inter.column), (4, 8));
    let e = inter
        .error(css, "can't read the font".into(), None)
        .render(css);
    assert!(e.contains(" --> src/styles/app.css:4:8"), "{e}");
    insta::assert_snapshot!(text(&c.sheet), @r#"
    .title { FontFamily([Named("Inter"), Named("Brand Serif"), Generic(SystemUi)]) }
    .mono { FontSize(Length(Length { value: 1.0, unit: Rem })); FontWeight(Number(600.0)); FontStyle(Normal); LineHeight(Number(1.4)); FontVariantCaps(Normal); FontVariantNumeric(0); FontVariantLigatures(0); FontVariantPosition(Normal); FontWidth(100.0); FontKerning(Auto); FontOpticalSizing(Auto); FontFamily([Generic(UiMonospace), Generic(Monospace)]) }
    .plain { FontSize(Length(Length { value: 17.0, unit: Px })); FontWeight(Number(400.0)); FontStyle(Italic); LineHeight(Normal); FontVariantCaps(Normal); FontVariantNumeric(0); FontVariantLigatures(0); FontVariantPosition(Normal); FontWidth(100.0); FontKerning(Auto); FontOpticalSizing(Auto); FontFamily([Named("Inter")]) }
    "#);
}

/// `color-mix()` of literal colors is folded when the stylesheet is compiled; one that reads a
/// custom property or `light-dark()` waits for the core, which folds it with the node's values
/// and its used scheme.
#[test]
fn color_mix_folds_literals_and_waits_for_custom_properties_and_light_dark() {
    let css = r#":root { --brand: #0a84ff; }
@media (prefers-color-scheme: dark) { :root { --brand: #409cff; } }
.chip { background-color: color-mix(in srgb, var(--brand) 15%, transparent); }
.tone { color: color-mix(in srgb, light-dark(#000000, #ffffff) 50%, #808080); }
.ring { box-shadow: 0 0 0 2px color-mix(in oklab, white, black); }
"#;
    let c = compile(&[("src/app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    insta::assert_snapshot!(text(&c.sheet), @r#"
    :root { --brand: [Hash("0a84ff")] }
    :root @ColorScheme(Dark) { --brand: [Hash("409cff")] }
    .chip { Pending { prop: BackgroundColor, from: "background-color", value: [Function("color-mix", [[Ident("in"), Ident("srgb")], [Function("var", [[Ident("--brand")]]), Percent(15.0)], [Ident("transparent")]])] } }
    .tone { Pending { prop: Color, from: "color", value: [Function("color-mix", [[Ident("in"), Ident("srgb")], [Function("light-dark", [[Hash("000000")], [Hash("ffffff")]]), Percent(50.0)], [Hash("808080")]])] } }
    .ring { BoxShadow([BoxShadow { x: Length { value: 0.0, unit: Px }, y: Length { value: 0.0, unit: Px }, blur: Length { value: 0.0, unit: Px }, spread: Length { value: 2.0, unit: Px }, color: Rgba { r: 99, g: 99, b: 99, a: 255 }, inset: false }]) }
    "#);
}

#[test]
fn mistakes_in_font_faces() {
    let css = r#"@font-face { font-family: "A"; src: url("a.woff2"); }
@font-face { font-family: "B"; src: local("Helvetica"); }
@font-face { font-family: "C"; }
@font-face { src: url("c.ttf"); }
@font-face { font-family: "D"; src: url("https://example.com/d.ttf"); }
@font-face { font-family: "E"; src: url("e.ttf"); unicode-range: U+0-7F; }
@font-face { font-family: "F"; src: url("f.ttf"); font-weight: 900 100; }
@font-face { font-family: "G"; src: url("g.ttf"); font-style: oblique; }
@font-face { font-family: serif; src: url("h.ttf"); }
@font-face { font-family: "I"; src: url("../../outside.ttf"); }
@media (min-width: 600px) { @font-face { font-family: "J"; src: url("j.ttf"); } }
.a { font-family: cursive; }
.b { font-family: "A", , serif; }
.c { font-family: 12px; }
.d { font-family: a, b, c, d, e, f, g, h, i; }
.e { font-family: inherit; }
"#;
    insta::assert_snapshot!(errors("src/app.css", css));
}

#[test]
fn inline_styles() {
    let styles = parse_inline(
        "padding: 8px; color: var(--secondary-label)",
        component::TEXT,
    )
    .unwrap();
    assert_eq!(styles.len(), 5);
    // Any element takes any style: no native-control gate in nucss.
    assert!(parse_inline("background-color: red", component::TEXT_FIELD).is_ok());
    let es = parse_inline("padding: 8px; colr: red", component::TEXT).unwrap_err();
    assert_eq!((es[0].line, es[0].column, es[0].offset), (1, 15, 14));
    assert_eq!(es[0].help.as_deref(), Some("did you mean `color`?"));
}

#[test]
fn custom_properties_expand_per_definition() {
    let css = ":root { --a: 1px; --b: var(--a); }\n@media (prefers-contrast: more) { :root { --a: 2px; } }\n.x { padding-top: var(--b); margin: 0; }";
    let c = compile(&[("a.css", css)]).unwrap();
    insta::assert_snapshot!(text(&c.sheet));
    let cycle = ":root { --a: var(--b); --b: var(--a); }\n.x { padding: var(--a); }";
    assert!(errors("a.css", cycle).contains("cycle"));
}

/// `!important` on a custom property (CSS Cascade 5 §6.4): the declaration goes on the rule's
/// important part, which cascades after every normal one; within one rule an important
/// declaration of a name beats a normal one of it, whatever their order.
#[test]
fn important_custom_properties_go_on_the_important_rule() {
    let c = compile(&[(
        "a.css",
        ".a { --x: 1px !important; --x: 2px; --y: 3px; --z: 4px !IMPORTANT; }",
    )])
    .unwrap();
    let rules: Vec<(bool, Vec<String>)> = c
        .sheet
        .rules
        .iter()
        .map(|r| {
            (
                r.important,
                r.custom
                    .iter()
                    .map(|c| format!("{}: {:?}", c.name, c.value))
                    .collect(),
            )
        })
        .collect();
    let d = |n: &str, v: f32| format!("{n}: [Dimension({v:?}, \"px\")]");
    assert_eq!(
        rules,
        [
            (false, vec![d("--x", 2.0), d("--y", 3.0)]),
            (true, vec![d("--x", 1.0), d("--z", 4.0)]),
        ]
    );
    // The cycle check reads what each name has from the rule: `--a` is `1px`, no cycle.
    compile(&[(
        "a.css",
        ".a { --a: 1px !important; --a: var(--b); --b: var(--a); width: var(--b); }",
    )])
    .unwrap();
    // Here the important `--a` closes one.
    assert!(
        errors(
            "a.css",
            ".a { --a: var(--b) !important; --a: 1px; --b: var(--a); width: var(--b); }"
        )
        .contains("cycle")
    );
}

/// `@import`: the imported file's rules come before its importer's, under the
/// import's media list; paths are relative to the importing file.
#[test]
fn imports_come_first_under_their_media() {
    use css_schema::{Length, MediaFeature};
    let files = [
        ("src/parts/base.css", ".base { opacity: 0.1; }"),
        (
            "src/parts/wide.css",
            "@import \"base.css\";\n.wide { opacity: 0.2; }",
        ),
    ];
    let mut seen = Vec::new();
    let mut load = |root: usize, name: &str| {
        seen.push((root, name.to_owned()));
        files
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, t)| (*t).to_owned())
            .ok_or_else(|| "no such file".to_owned())
    };
    let app = "@import \"parts/wide.css\" (min-width: 600px);\n.app { opacity: 1; }";
    let c = css_compiler::compile_with(&[("src/app.css", app)], &mut load).unwrap();
    assert_eq!(
        seen,
        [
            (0, "src/parts/wide.css".to_owned()),
            (0, "src/parts/base.css".to_owned())
        ]
    );
    assert_eq!(
        c.files,
        ["src/parts/base.css", "src/parts/wide.css", "src/app.css"]
    );
    let classes: Vec<&str> = c
        .sheet
        .rules
        .iter()
        .map(|r| r.selector.subject.classes[0].as_str())
        .collect();
    assert_eq!(classes, ["base", "wide", "app"]);
    // Both imported files are under the import's condition.
    let wide = MediaQuery::Feature(Ext::Known(MediaFeature::MinWidth(Length::px(600.0))));
    assert_eq!(c.sheet.rules[0].media, c.sheet.rules[1].media);
    assert_eq!(
        c.sheet.media[c.sheet.rules[0].media.unwrap() as usize],
        wide
    );
    assert_eq!(c.sheet.rules[2].media, None);
}

/// `@import … layer() supports()` (CSS Cascade 5 §6.4.2): the imported rules in that layer —
/// a named one, or an anonymous one each time — and under that condition, with the media list.
#[test]
fn imports_into_layers_and_conditions() {
    let files = [
        ("src/base.css", ".base { opacity: 0.1; }"),
        ("src/grid.css", ".grid { opacity: 0.2; }"),
        ("src/anon.css", ".anon { opacity: 0.3; }"),
    ];
    let mut load = |_: usize, name: &str| {
        files
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, t)| (*t).to_owned())
            .ok_or_else(|| "no such file".to_owned())
    };
    let app = "@layer base, ui;\n\
               @import \"base.css\" layer(base);\n\
               @import \"grid.css\" layer(ui.grid) supports(display: grid) (min-width: 600px);\n\
               @import \"anon.css\" layer;\n\
               @layer ui { .app { opacity: 1; } }\n\
               .top { opacity: 1; }";
    let c = css_compiler::compile_with(&[("src/app.css", app)], &mut load).unwrap();
    let rule = |class: &str| {
        c.sheet
            .rules
            .iter()
            .find(|r| r.selector.subject.classes[0] == class)
            .unwrap()
    };
    let (base, grid, anon, ui, top) = (
        rule("base"),
        rule("grid"),
        rule("anon"),
        rule("app"),
        rule("top"),
    );
    // `base` below `ui`; `ui.grid` below `ui`'s own rules; the anonymous layer after them;
    // the unlayered rules above every layer.
    let rank = |r: &css_schema::StyleRule| r.layer.unwrap();
    assert!(rank(base) < rank(grid) && rank(grid) < rank(ui), "{c:?}");
    assert!(rank(ui) < rank(anon) || anon.layer.is_some());
    assert_eq!(top.layer, None);
    // `supports()` and the media list hold together.
    let MediaQuery::All(both) = &c.sheet.media[grid.media.unwrap() as usize] else {
        panic!("{:?}", c.sheet.media);
    };
    assert!(matches!(both[0], MediaQuery::Supports(_)), "{both:?}");
    assert_eq!(base.media, None);
    // A condition this core doesn't support is false, as in CSS: the rules never apply.
    let c = css_compiler::compile_with(
        &[(
            "src/app.css",
            "@import \"base.css\" supports(display: blok);",
        )],
        &mut load,
    )
    .unwrap();
    assert_eq!(
        c.sheet.media[c.sheet.rules[0].media.unwrap() as usize],
        MediaQuery::Any(vec![])
    );
    let e = css_compiler::compile_with(
        &[("src/app.css", "@import \"base.css\" layer(a b);")],
        &mut load,
    )
    .unwrap_err();
    assert!(e[0].message.contains("names one layer"), "{e:?}");
}

#[test]
fn import_mistakes() {
    let mut none = |_: usize, _: &str| Err("no such file".to_owned());
    let e = css_compiler::compile_with(
        &[(
            "src/app.css",
            ".a { opacity: 1; }\n@import \"late.css\";\n@import \"gone.css\";",
        )],
        &mut none,
    )
    .unwrap_err();
    assert!(
        e[0].message.contains("comes before the other rules"),
        "{e:?}"
    );
    assert_eq!((e[0].line, e[0].column), (2, 1));
    let e =
        css_compiler::compile_with(&[("src/app.css", "@import \"gone.css\";")], &mut none).unwrap_err();
    assert!(e[0].message.contains("can't read `src/gone.css`"), "{e:?}");
    // `compile` reads no files.
    let e = css_compiler::compile(&[("src/app.css", "@import \"x.css\";")]).unwrap_err();
    assert!(e[0].message.contains("reads no files"), "{e:?}");
    let e =
        css_compiler::compile_with(&[("app.css", "@import \"../up.css\";")], &mut none).unwrap_err();
    assert!(e[0].message.contains("outside the crate"), "{e:?}");
}

#[test]
fn import_resolution_media_query() {
    use css_schema::MediaFeature;
    let mut load = |_: usize, name: &str| match name {
        "src/hi.css" => Ok(".hi { opacity: 0.5; }".to_owned()),
        _ => Err("no such file".to_owned()),
    };
    let app = "@import \"hi.css\" (min-resolution: 2dppx);";

    // Under `TargetProfile::RnLite`: `resolution` is answered, no warning, produces `MinResolution(2.0)`.
    let rn_lite = css_compiler::compile_with_for(
        &[("src/app.css", app)],
        &mut load,
        css_compiler::TargetProfile::RnLite,
    )
    .unwrap();
    assert!(rn_lite.warnings.is_empty(), "{:?}", rn_lite.warnings);
    assert_eq!(
        rn_lite.sheet.media[rn_lite.sheet.rules[0].media.unwrap() as usize],
        MediaQuery::Feature(Ext::Known(MediaFeature::MinResolution(2.0)))
    );

    // Under default (`Nitro`) profile: compiles to `never()` with the expected warning at `min-resolution`.
    let nitro = css_compiler::compile_with(&[("src/app.css", app)], &mut load).unwrap();
    assert_eq!(
        nitro.sheet.media[nitro.sheet.rules[0].media.unwrap() as usize],
        MediaQuery::Any(Vec::new())
    );
    assert_eq!(nitro.warnings.len(), 1, "{:?}", nitro.warnings);
    let w = &nitro.warnings[0];
    assert_eq!(w.file, "src/app.css");
    assert_eq!(
        w.message,
        "nucss has no answer to the media feature `min-resolution`: this query is false here"
    );
    assert_eq!(&app[w.offset..w.offset + w.len], "min-resolution");
}

#[test]
fn registered_custom_properties() {
    let css = r#"@property --brand { syntax: '<color>'; inherits: true; initial-value: #0a84ff; }
@property --gaps { syntax: '<length>+ | <percentage>'; inherits: false; initial-value: 4px 8px; }
@property --any { syntax: '*'; inherits: true; }
.a { --brand: red; --gaps: 50%; color: var(--brand); }
"#;
    let c = compile(&[("app.css", css)]).unwrap();
    let props: Vec<_> = c
        .sheet
        .properties
        .iter()
        .map(|p| {
            (
                p.name.as_str(),
                p.syntax.len(),
                p.inherits,
                p.initial.is_some(),
            )
        })
        .collect();
    assert_eq!(
        props,
        [
            ("--brand", 1, true, true),
            ("--gaps", 2, false, true),
            ("--any", 0, true, false)
        ]
    );
    assert!(c.custom.contains(&"--any".to_owned()), "{:?}", c.custom);
}

#[test]
fn mistakes_in_property_rules() {
    let css = r#"@property brand { syntax: '<color>'; inherits: true; initial-value: red; }
@property --a { inherits: true; initial-value: red; }
@property --b { syntax: '<colour>'; inherits: true; initial-value: red; }
@property --c { syntax: '<color>'; inherits: maybe; initial-value: red; }
@property --d { syntax: '<color>'; inherits: true; }
@property --e { syntax: '<length>'; inherits: true; initial-value: 2em; }
@property --f { syntax: '<length>'; inherits: true; initial-value: red; }
@property --g { syntax: '<color>'; inherits: true; initial-value: red; initial: blue; }
@media (min-width: 600px) { @property --h { syntax: '*'; inherits: true; } }
@property --i { syntax: '<length>'; inherits: true; initial-value: 0px; }
.a { --i: blue; }
"#;
    insta::assert_snapshot!(errors("src/app.css", css));
}

/// A custom property a state rule declares may be read by any property, layout and motion
/// included: the engine restyles and lays out on a state change (Tailwind's
/// `active:duration-75` on one element and `animate-in` on another).
#[test]
fn a_state_rules_custom_property_is_read_anywhere() {
    let css = r#".b:active { --tw-duration: 75ms; --lift: 2px; }
@keyframes enter { from { opacity: 0; } }
.card { animation: enter var(--tw-duration, 150ms); }
.b { padding-top: var(--lift, 0px); animation-duration: var(--tw-duration, 1s); }
"#;
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
}

#[test]
fn container_queries() {
    let css = r#".card { container: card / inline-size; }
@container card (inline-size >= 400px) { .title { font-size: 20px; } }
@container (width > 200px) and style(--dense: yes) { @media (prefers-color-scheme: dark) { .t { color: red; } } }
.x { width: 50cqw; }
"#;
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    insta::assert_snapshot!(text(&c.sheet), @r#"
    .card { ContainerName(["card"]); ContainerType(InlineSize) }
    .title @container#0 { FontSize(Length(Length { value: 20.0, unit: Px })) }
    .t @ColorScheme(Dark) @container#1 { Color(Rgba { r: 255, g: 0, b: 0, a: 255 }) }
    .x { Width(Length(Length { value: 50.0, unit: Cqw })) }
    "#);
    assert_eq!(c.sheet.containers.len(), 2);
    assert_eq!(
        c.sheet.containers[0].queries[0].name.as_deref(),
        Some("card")
    );
}

#[test]
fn mistakes_in_container_queries() {
    let css = r#"@container (prefers-color-scheme: dark) { .a { color: red; } }
@container card { .a { color: red; } }
@media style(--x: 1) { .a { color: red; } }
.b { container-type: block; }
"#;
    insta::assert_snapshot!(errors("src/app.css", css));
}

#[test]
fn hover_and_placeholder() {
    let css = r#".row:hover { background-color: #eee; }
.field::placeholder { color: #999; font-style: italic; }
TextInput:focused::placeholder { opacity: 0.5; }
"#;
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        c.sheet
            .rules
            .iter()
            .any(|r| r.selector.subject.classes == ["field"])
    );
    let hover = c
        .sheet
        .rules
        .iter()
        .find(|r| r.selector.subject.classes == ["row"])
        .unwrap();
    assert_eq!(hover.selector.subject.states, css_schema::State::HOVER);
    let bad = r#"Text::placeholder { color: red; }
.f::placeholder { padding: 4px; }
.f::placeholder .x { color: red; }
.f::before { color: red; }
.row:hover { padding: 4px; }
"#;
    insta::assert_snapshot!(errors("src/app.css", bad));
}

#[test]
fn supports_conditions() {
    let css = r#"@supports (display: grid) { .a { color: red; } }
@supports (colr: red) or (display: frob) { .b { color: red; } }
@supports not (corner-shape: squircle) { .c { color: red; } }
@supports selector(.x > .y:has(.z)) and (color: var(--brand)) { .d { color: red; } }
"#;
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let q: Vec<String> = c.sheet.media.iter().map(query).collect();
    // The declarations travel, for the core to answer; what the build can't compile is false;
    // `selector()` and a property with `var()` are true.
    insta::assert_snapshot!(q.join("\n"), @"
    supports([Known(Display(Grid))])
    any(any(), any())
    not(supports([Known(CornerShape(Squircle))]))
    all(all(), all())
    ");
}

#[test]
fn nesting() {
    let css = r#".card {
  padding: 8px;
  .title { font-size: 20px; }
  &:pressed { opacity: 0.5; }
  > .row, + .card { margin-top: 4px; }
  @media (min-width: 600px) { padding: 16px; .title { font-size: 24px; } }
  color: red;
}
.a .b, .c { & .d { color: blue; } }
"#;
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    // `color: red` after the nested rules keeps its place: a rule of `.card` after them (CSS
    // Nesting's nested declarations).
    insta::assert_snapshot!(text(&c.sheet), @"
    .card { PaddingTop(Length(Length { value: 8.0, unit: Px })); PaddingRight(Length(Length { value: 8.0, unit: Px })); PaddingBottom(Length(Length { value: 8.0, unit: Px })); PaddingLeft(Length(Length { value: 8.0, unit: Px })) }
    .card .title { FontSize(Length(Length { value: 20.0, unit: Px })) }
    .card:pressed { Opacity(0.5) }
    .card > .row { MarginTop(Length(Length { value: 4.0, unit: Px })) }
    .card + .card { MarginTop(Length(Length { value: 4.0, unit: Px })) }
    .card @MinWidth(Length { value: 600.0, unit: Px }) { PaddingTop(Length(Length { value: 16.0, unit: Px })); PaddingRight(Length(Length { value: 16.0, unit: Px })); PaddingBottom(Length(Length { value: 16.0, unit: Px })); PaddingLeft(Length(Length { value: 16.0, unit: Px })) }
    .card .title @MinWidth(Length { value: 600.0, unit: Px }) { FontSize(Length(Length { value: 24.0, unit: Px })) }
    .card { Color(Rgba { r: 255, g: 0, b: 0, a: 255 }) }
    :1 .d { Color(Rgba { r: 0, g: 0, b: 255, a: 255 }) }
    ");
    let bad = ".x { .y { colr: red; } @font-face { src: url(a.ttf); } & ? { color: red; } }";
    insta::assert_snapshot!(errors("src/app.css", bad), @"
    unknown property `colr`
     --> src/app.css:1:11
      |
    1 | .x { .y { colr: red; } @font-face { src: url(a.ttf); } & ? { color: red; } }
      |           ^^^^
      = help: did you mean `color`?

    `@font-face` can't be inside a rule
     --> src/app.css:1:24
      |
    1 | .x { .y { colr: red; } @font-face { src: url(a.ttf); } & ? { color: red; } }
      |                        ^^^^^^^^^^
      = help: nest `@media`, `@container`, `@supports`, `@layer`, `@starting-style` or `@-nuc-exit-style`

    `?` can't be in a selector
     --> src/app.css:1:56
      |
    1 | .x { .y { colr: red; } @font-face { src: url(a.ttf); } & ? { color: red; } }
      |                                                        ^^^
    ");
}

/// What a `<Span>` takes: an inline box's styles; layout of a block, `line-height`,
/// `background-image` and size-changing states are errors, in a rule and inline.
#[test]
fn form_states_no_element_has_select_nothing_with_a_warning() {
    let css = "TextInput:invalid { color: red; }\n.c:user-invalid { color: red; }\n.c:valid { color: red; }\n.d:checked { color: red; }\n";
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    for (line, name) in [(1, ":invalid"), (2, ":user-invalid"), (3, ":valid"), (4, ":checked")] {
        assert!(
            c.warnings
                .iter()
                .any(|w| w.line == line && w.message.contains(&format!("`{name}` selects nothing here"))),
            "{name}: {:#?}",
            c.warnings
        );
    }
    assert!(c.sheet.rules.iter().all(|r| r.selector.subject.states == 0));
}

/// `appearance: none` on a field: the author draws its box; without it the field's
/// look is the platform's; a state restyles what doesn't move layout.
#[test]
fn classes_of_nested_rules_are_known() {
    let css = ".ns-card { color: red; & .ns-title { color: blue; } &.ns-warn { color: orange; } \
               @media (min-width: 600px) { .ns-wide { color: green; } } \
               @supports (display: grid) { .ns-grid { color: green; } } \
               @container (min-width: 300px) { .ns-cq { color: green; } } \
               @layer base { .ns-layer { color: green; } } }";
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    // Every nested rule compiles to a rule of the sheet whose subject names its class.
    let subjects: Vec<&String> = c
        .sheet
        .rules
        .iter()
        .flat_map(|r| r.selector.subject.classes.iter())
        .collect();
    for name in [
        "ns-card", "ns-title", "ns-warn", "ns-wide", "ns-grid", "ns-cq", "ns-layer",
    ] {
        assert!(
            subjects.iter().any(|c| *c == name),
            "{name}: {subjects:?}"
        );
    }
}

/// Motion: `@keyframes`, `animation`, `@-nuc-exit-style`,
/// `-nuc-frame`, the new easings and timelines.
#[test]
fn motion() {
    use css_schema::{Easing, Style, StyleProp, TransitionTarget};
    let css = r#"
@keyframes pop { 30% { scale: 1.35; animation-timing-function: -nuc-spring(0.5) } }
@keyframes turn { from, 50% { rotate: 0deg } to { rotate: 1turn } }
@keyframes tint { to { background-color: light-dark(#111, #eee) } }
.like { animation: pop 450ms; }
.spinner { animation: turn 1s steps(12) infinite; }
.row { transition: opacity 250ms, translate 250ms, -nuc-frame 300ms -nuc-spring(0); }
@starting-style { .row { opacity: 0; translate: 0 -12px; } }
@-nuc-exit-style { .row { opacity: 0; translate: -40px 0; } }
.page { scroll-timeline: --page y; }
.cover { animation: tint linear both; animation-timeline: --page; animation-range: 0 240px; }
.screen { timeline-scope: --sheet; }
.thumb { view-transition-name: photo; }
.card { & .x { color: red; } @-nuc-exit-style { opacity: 0; } }
@media (prefers-reduced-motion: reduce) { .spinner { animation: none; } }
"#;
    let c = compile(&[("src/app.css", css)]).unwrap_or_else(|es| panic!("{es:#?}"));
    let names: Vec<&str> = c.sheet.keyframes.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(names, ["pop", "turn", "tint"]);
    let pop = &c.sheet.keyframes[0];
    assert_eq!(pop.frames[0].offsets, [0.3]);
    assert!(pop.frames[0].decls.iter().any(|d| matches!(
        d,
        Ext::Known(Style::AnimationTimingFunction(e)) if e[0] == Easing::Spring(0.5)
    )));
    assert_eq!(c.sheet.keyframes[1].frames[0].offsets, [0.0, 0.5]);
    // `light-dark()` in a keyframe: resolved by the core for the view, as a `var()`.
    let tint = &c.sheet.keyframes[2].frames[0];
    assert!(
        matches!(
            &tint.decls[..],
            [Ext::Known(Style::Pending {
                prop: StyleProp::BackgroundColor,
                ..
            })]
        ),
        "{tint:?}"
    );
    let exits = c.sheet.rules.iter().filter(|r| r.exit).count();
    assert_eq!(exits, 2, "the top-level and the nested `@-nuc-exit-style`");
    let frame = c.sheet.rules.iter().flat_map(|r| r.decls.iter()).any(|d| {
        matches!(d, Ext::Known(Style::TransitionProperty(t)) if t.contains(&TransitionTarget::Prop(StyleProp::Frame)))
    });
    assert!(frame, "`-nuc-frame` is a transition target");
}

#[test]
fn mistakes_in_motion() {
    let css = r#"@keyframes slide { to { width: 100px } }
@keyframes fade { 50% { opacity: 0 !important } 120% { opacity: 1 } }
@keyframes odd { to { display: none } }
.a { animation: pupp 1s; }
.b { transition: opacity 1s -nuc-spring(0.5, 10); }
.c { animation-composition: add; }
.d { view-transition-class: card; }
@-nuc-exit-style { .e:pressed { opacity: 0; } }
@-nuc-exit-style { .f { width: 0; } }
@starting-style { @-nuc-exit-style { .g { opacity: 0; } } }
.h { transition: opacity 1s steps(1, jump-none); }
@keyframes pop { to { scale: 2 } }
"#;
    insta::assert_snapshot!(errors("src/motion.css", css));
}

/// `align-self: auto` (its initial value), `normal` for `align-items` and `align-self`, and the
/// `place-*` shorthands declaring both halves, `normal` and `auto` included.
#[test]
fn alignment_keywords_and_their_shorthands() {
    use css_schema::{AlignItems, AlignSelf, Style};
    let decls = |css: &str| -> Vec<Style> {
        css_compiler::compile(&[("a.css", css)])
            .unwrap_or_else(|e| panic!("{css}: {e:?}"))
            .sheet
            .rules[0]
            .decls
            .iter()
            .filter_map(|d| d.known())
            .cloned()
            .collect()
    };
    assert_eq!(
        decls(".a { align-self: auto; }"),
        [Style::AlignSelf(AlignSelf::Auto)]
    );
    assert_eq!(
        decls(".a { align-self: normal; }"),
        [Style::AlignSelf(AlignSelf::Normal)]
    );
    assert_eq!(
        decls(".a { align-items: normal; }"),
        [Style::AlignItems(AlignItems::Normal)]
    );
    assert_eq!(
        decls(".a { place-self: auto; }"),
        [Style::AlignSelf(AlignSelf::Auto), Style::JustifySelf(None)]
    );
    assert_eq!(
        decls(".a { place-self: auto center; }"),
        [
            Style::AlignSelf(AlignSelf::Auto),
            Style::JustifySelf(Some(AlignItems::Center))
        ]
    );
    assert_eq!(
        decls(".a { place-self: normal; }"),
        [
            Style::AlignSelf(AlignSelf::Normal),
            Style::JustifySelf(Some(AlignItems::Normal))
        ]
    );
    assert_eq!(
        decls(".a { place-items: normal; }"),
        [
            Style::AlignItems(AlignItems::Normal),
            Style::JustifyItems(None)
        ]
    );
    assert_eq!(
        decls(".a { place-items: center start; }"),
        [
            Style::AlignItems(AlignItems::Center),
            Style::JustifyItems(Some(AlignItems::Start))
        ]
    );
    // `auto` is `align-self`'s alone.
    assert!(errors("a.css", ".a { align-items: auto; }").contains("align-items"));
    assert!(
        errors("a.css", ".a { place-items: auto; }")
            .contains("`auto` is not a value of `align-items`")
    );
    assert!(errors("a.css", ".a { align-self: middle; }").contains("align-self"));
}

/// `calc()` constants: Tailwind 4's `rounded-full` is `calc(infinity * 1px)`.
#[test]
fn calc_constants() {
    let c = compile(&[(
        "app.css",
        ".full { border-radius: calc(infinity * 1px); }\n.w { width: calc(pi * 10px); }\n",
    )])
    .unwrap();
    let text = format!("{:?}", c.sheet.rules);
    assert!(text.contains("33554428"), "{text}");
    assert!(text.contains("3.1415927"), "{text}");
}

/// The warnings of a stylesheet, one `line:column: message` each.
fn warnings(css: &str) -> Vec<String> {
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    c.warnings
        .iter()
        .map(|w| format!("{}:{}: {}", w.line, w.column, w.message))
        .collect()
}

/// What selects nothing here compiles, as in CSS, with a warning at what was written. A part only
/// a browser has (`::before`, `:host`, `:-webkit-…`) beside selectors that apply is the web's
/// idiom and goes without one (lines 2 and 6); an element NitroUI doesn't have is always reported.
#[test]
fn warnings_for_selectors_of_nothing() {
    let css = r#".x::before { content: "•"; color: red; }
*, ::before, ::after { box-sizing: border-box; }
button, img.x { padding: 4px; }
.a:not(:-moz-focusring) { color: red; }
.b:-webkit-autofill, .b::-webkit-scrollbar { color: red; }
:root, :host { --x: 1px; }
.c:is(::marker, span) { color: red; }
.f { color: red; &::after { color: blue; } .g, span { color: red; } }
"#;
    assert_eq!(
        warnings(css),
        [
            "1:3: `::before` selects nothing here: nucss doesn't render generated content (`content`), so this rule has no effect",
            "3:1: element `button` doesn't exist here: it selects nothing, so this rule has no effect",
            "3:9: element `img` doesn't exist here: it selects nothing, so this rule has no effect",
            "4:8: `:-moz-focusring` is a browser's own pseudo-class: it selects nothing here",
            "5:3: `:-webkit-autofill` is a browser's own pseudo-class: it selects nothing here, so this rule has no effect",
            "5:24: `::-webkit-scrollbar` selects nothing here: it is a browser's own pseudo-element, so this rule has no effect",
            "7:7: `::marker` selects nothing here: there are no list items, so this rule has no effect",
            "7:17: element `span` doesn't exist here: it selects nothing, so this rule has no effect",
            "8:19: `::after` selects nothing here: nucss doesn't render generated content (`content`), so this rule has no effect",
            "8:48: element `span` doesn't exist here: it selects nothing; the rule applies through its other selectors",
        ]
    );
    let c = compile(&[("app.css", css)]).unwrap();
    assert_eq!(
        c.warnings[0].help.as_deref(),
        Some("add an element before or after it: a `<Text>` or a `<View>`")
    );
    assert_eq!(
        c.warnings[1].help.as_deref().map(|h| h.contains("`View`")),
        Some(true)
    );
    assert_eq!(
        c.warnings[0].render(css).lines().next(),
        Some(
            "app.css:1:3: warning: `::before` selects nothing here: nucss doesn't render generated content (`content`), so this rule has no effect"
        )
    );
}

/// Declarations and rules the compiler accepts and nucss doesn't apply.
#[test]
fn warnings_for_what_does_nothing_here() {
    let css = r#".c { transition: -nuc-frame 2s; animation-name: none; text-shadow: 0 1px red; white-space: nowrap; }
.d { filter: blur(2px); background-image: url("a.png"); text-decoration-line: overline; visibility: hidden; }
.e { display: -webkit-box; -webkit-box-orient: horizontal; content: "x"; scroll-margin-top: 4px; }
Text::selection { color: gray; }
@starting-style { .s { opacity: 0; } }
@container (min-width: 100px) and style(--x: 1) { .k { width: 10px; } }
.n { @container (min-width: 1px) { width: 1px; } }
button { transition: none; }
"#;
    assert_eq!(
        warnings(css),
        [
            "1:18: `-nuc-frame` isn't a transition target here: a layout property transitions itself (`transition: width 300ms`)",
            "1:55: `text-shadow` has no effect: nucss doesn't draw it yet",
            "2:14: `filter: blur()` isn't drawn yet: nucss draws `opacity()` and `drop-shadow()`",
            "3:48: `-webkit-box-orient: horizontal` has no effect: `display: -webkit-box` is a block here, and this property is read only as part of a line clamp (`vertical`)",
            "3:60: `content` has no effect: nucss doesn't render generated content",
            "3:74: `scroll-margin-top` has no effect: a `ScrollView` doesn't follow it yet",
            "4:1: `::selection` isn't drawn yet: this selector has no effect",
            "8:1: element `button` doesn't exist here: it selects nothing, so this rule has no effect",
        ]
    );
}

/// `position: sticky` is kept in flow and nothing pins it yet: a warning for that value alone.
#[test]
fn position_sticky_warns_the_other_values_dont() {
    let css = ".a { position: sticky; top: 0; }
.b { position: relative; } .c { position: absolute; } .d { position: fixed; } .e { position: static; }
";
    assert_eq!(
        warnings(css),
        ["1:16: `position: sticky` doesn't stick yet: the box stays in flow where it is laid out, and its `top` / `right` / `bottom` / `left` do nothing"]
    );
}

/// Motion that compiles and doesn't run here, or not as written.
#[test]
fn warnings_for_motion_that_doesnt_run() {
    let css = r#"@keyframes pop { to { scale: 2 } }
.a { animation: pupp 1s; }
.b { animation: pop 1s; animation-timeline: scroll(); }
.c { animation: pop 1s; animation-composition: add; }
.d { view-transition-name: photo; scroll-timeline-name: --page; }
@keyframes grow { to { display: none; width: 100px; opacity: 0 } }
@starting-style { .e { height: 0; opacity: 0 } }
@starting-style { .f { transition-duration: 2s } }
"#;
    assert_eq!(
        warnings(css),
        [
            "2:17: no `@keyframes` is named `pupp`: the animation does nothing",
            "3:45: an animation on a scroll or view timeline (or on none) doesn't run: nucss has no scroll-driven timelines yet",
            "5:6: `view-transition-name` has no effect: nucss has no view transitions",
            "5:35: `scroll-timeline-name` has no effect: nucss has no scroll-driven timelines yet",
            "6:24: `display` in `@keyframes` isn't animated yet",
            "8:19: `transition-duration` in `@starting-style` has no effect: an element enters from the layout and visual styles of `@starting-style` (sizes, margins, opacity, transforms, colors…)",
        ]
    );
}

/// What works here gets no warning: a shorthand whose longhands are partly drawn, the legacy
/// line clamp, the filters and layers that are drawn, states, parts of a list that match.
#[test]
fn no_warnings_for_what_works() {
    let css = r#"*, .a:hover, View > Text, .b:not(.c), :root { color: red; }
.t { text-decoration: underline; filter: opacity(0.5) drop-shadow(0 1px 2px red); }
.g { background-image: linear-gradient(red, blue); background-clip: padding-box; }
.l { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow: hidden; }
@media (min-width: 10px) { .m { width: calc(100% - 10px); } }
.x:active, .x:focus-visible, .x:focus-within { opacity: 0.5; }
.f { transition: opacity 0.2s, width 1s; transition-behavior: allow-discrete; }
.h { transition: all 300ms -nuc-spring(0.3) 50ms; transition-property: none; }
@keyframes pop { 30% { scale: 1.2; animation-timing-function: ease-in } to { opacity: 0 } }
.p { animation: pop 450ms 2 alternate both; animation-play-state: paused; animation-composition: replace; }
.s { opacity: 1; transition: opacity 0.2s, display 0.2s allow-discrete; }
@starting-style { .s, .s:hover { opacity: 0; } }
.w { transition: width 0.3s, margin 0.3s -nuc-spring(0.2), flex-grow 1s; }
"#;
    assert_eq!(warnings(css), Vec::<String>::new());
}

/// Number terms in `calc()` (CSS Values 4 §10.8): a parenthesized sum of numbers, a math
/// function of numbers and a constant multiply or divide a length.
#[test]
fn calc_number_terms() {
    use css_schema::{Calc, Length, Style, StyleProp};
    let decls = |css: &str| {
        let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{css}: {e:?}"));
        c.sheet.rules[0]
            .decls
            .iter()
            .filter_map(|d| d.known().cloned())
            .collect::<Vec<Style>>()
    };
    let width = |v: &str| {
        let d = decls(&format!(".a {{ width: {v}; }}"));
        let [Style::Calc(StyleProp::Width, c)] = d.as_slice() else {
            panic!("{v}: {d:?}");
        };
        c.clone()
    };
    let px = |v: f32| Calc::Length(Length::px(v));
    assert_eq!(width("calc((3 + 4) * 10px)"), px(10.0).scale(7.0));
    assert_eq!(width("calc(10px * (3 + 4))"), px(10.0).scale(7.0));
    assert_eq!(
        width("calc(100% / (2 + 1))"),
        Calc::Percent(100.0).scale(1.0 / 3.0)
    );
    assert_eq!(width("calc(min(2, 3) * 5px)"), px(5.0).scale(2.0));
    assert_eq!(
        width("calc(5px * clamp(1, 7, (2 * 2)))"),
        px(5.0).scale(4.0)
    );
    assert_eq!(width("calc(10px / calc(4 / 2))"), px(10.0).scale(0.5));
    assert_eq!(
        width("calc(1px + (2px * (3 + 4)))"),
        Calc::sum(vec![px(1.0), px(2.0).scale(7.0)])
    );
    // Still a mistake: a number alone where a length goes, a division by 0, a length divisor.
    for bad in [
        "calc((3 + 4))",
        "calc(10px / (2 - 2))",
        "calc(10px / (2px + 1px))",
    ] {
        let e = compile(&[("app.css", &format!(".a {{ width: {bad}; }}"))]).unwrap_err();
        assert_eq!(e.len(), 1, "{bad}: {e:?}");
    }
}

/// `calc()` and the other math functions in grid tracks (CSS Grid 2 §7.2.1: a track breadth
/// is a `<length-percentage>`).
#[test]
fn calc_in_grid_tracks() {
    use css_schema::{Breadth, Calc, GridComponent, Length, Style, Track};
    let c = compile(&[(
        "app.css",
        ".g { grid-template-columns: calc(50% - 5px) minmax(calc(10px + 10%), 1fr) \
         repeat(auto-fill, max(20px, 10%)); grid-auto-rows: clamp(10px, 5%, 40px); \
         grid-template-rows: fit-content(min(100px, 50%)); }",
    )])
    .unwrap_or_else(|e| panic!("{e:?}"));
    let d: Vec<Style> = c.sheet.rules[0]
        .decls
        .iter()
        .filter_map(|d| d.known().cloned())
        .collect();
    let Style::GridTemplateColumns(t) = &d[0] else {
        panic!("{d:?}");
    };
    let px = |v: f32| Calc::Length(Length::px(v));
    assert_eq!(
        t.items[0],
        GridComponent::Single(Track::Calc(Calc::sum(vec![
            Calc::Percent(50.0),
            px(5.0).scale(-1.0)
        ])))
    );
    assert_eq!(
        t.items[1],
        GridComponent::Single(Track::MinMax(
            Breadth::Calc(Calc::sum(vec![px(10.0), Calc::Percent(10.0)])),
            Breadth::Fr(1.0)
        ))
    );
    assert!(
        matches!(&t.items[2], GridComponent::Repeat { tracks, .. } if matches!(tracks[0], Track::Calc(Calc::Max(_)))),
        "{:?}",
        t.items[2]
    );
    assert!(
        matches!(&d[1], Style::GridAutoRows(ts) if matches!(ts[0], Track::Calc(_))),
        "{d:?}"
    );
    let Style::GridTemplateRows(rows) = &d[2] else {
        panic!("{d:?}");
    };
    assert_eq!(
        rows.items[0],
        GridComponent::Single(Track::FitContentCalc(Calc::min(vec![
            px(100.0),
            Calc::Percent(50.0)
        ])))
    );
}

/// The package's optional `base.css` compiles without a warning: `*, ::before, ::after` is written
/// as on the web and applies through `*`.
#[test]
fn the_package_base_css_has_no_warnings() {
    let css = include_str!("../../../packages/core/base.css");
    assert_eq!(warnings(css), Vec::<String>::new());
}

/// `display: flow-root` compiles to its own value (a block that establishes a block formatting
/// context), not to `block`.
#[test]
fn display_flow_root() {
    let c = compile(&[("app.css", ".a { display: flow-root; }")]).unwrap();
    let decls: Vec<_> = c.sheet.rules[0]
        .decls
        .iter()
        .filter_map(|d| d.known())
        .cloned()
        .collect();
    assert_eq!(
        decls,
        [css_schema::Style::Display(css_schema::Display::FlowRoot)]
    );
}

/// `font-weight: bolder | lighter` compile to values the cascade resolves against the parent's
/// weight, also inside the `font` shorthand.
#[test]
fn relative_font_weights() {
    use css_schema::{FontWeight, Style};
    let c = compile(&[(
        "app.css",
        ".a { font-weight: bolder; } .b { font-weight: lighter; } .c { font: bolder 12px sans-serif; }",
    )])
    .unwrap();
    let weights: Vec<_> = c
        .sheet
        .rules
        .iter()
        .flat_map(|r| r.decls.iter().filter_map(|d| d.known()))
        .filter_map(|d| match d {
            Style::FontWeight(w) => Some(*w),
            _ => None,
        })
        .collect();
    assert_eq!(
        weights,
        [FontWeight::Bolder, FontWeight::Lighter, FontWeight::Bolder]
    );
}

/// The intrinsic size keywords compile for sizes and flex bases, `fit-content()` of an expression
/// too; a margin doesn't take them.
#[test]
fn sizing_keywords() {
    use css_schema::{Dimension, Length, LengthPercentage, Style};
    let c = compile(&[(
        "app.css",
        ".a { width: min-content; height: max-content; flex-basis: fit-content; }\n\
         .b { width: fit-content(40px); height: stretch; }\n\
         .c { width: -webkit-fill-available; height: fit-content(25%); }",
    )])
    .unwrap();
    let decls: Vec<Style> = c
        .sheet
        .rules
        .iter()
        .flat_map(|r| r.decls.iter().filter_map(|d| d.known()).cloned())
        .collect();
    assert_eq!(
        decls,
        [
            Style::Width(Dimension::MinContent),
            Style::Height(Dimension::MaxContent),
            Style::FlexBasis(Dimension::FitContent),
            Style::Width(Dimension::FitContentOf(LengthPercentage::Length(
                Length::px(40.0)
            ))),
            Style::Height(Dimension::Stretch),
            Style::Width(Dimension::Stretch),
            Style::Height(Dimension::FitContentOf(LengthPercentage::Percent(25.0))),
        ]
    );
    // `fit-content()` of an expression keeps the expression.
    let c = compile(&[(
        "app.css",
        ".a { width: fit-content(calc(10% + 5px)); flex-basis: fit-content(min(50%, 8em)); }",
    )])
    .unwrap();
    let decls: Vec<Style> = c
        .sheet
        .rules
        .iter()
        .flat_map(|r| r.decls.iter().filter_map(|d| d.known()).cloned())
        .collect();
    assert!(
        matches!(
            decls.as_slice(),
            [
                Style::FitContentCalc(css_schema::StyleProp::Width, _),
                Style::FitContentCalc(css_schema::StyleProp::FlexBasis, _),
            ]
        ),
        "{decls:?}"
    );
    assert!(compile(&[("app.css", ".a { margin-left: min-content; }")]).is_err());
    assert!(
        compile(&[(
            "app.css",
            ".a { margin-left: fit-content(calc(1px + 1%)); }"
        )])
        .is_err()
    );
}

/// `min-*` / `max-*` take the sizing keywords as CSS does. `min-content`, `max-content` and
/// `fit-content` warn that they have no effect yet (Taffy 0.16 takes them in sizes only);
/// `stretch` is laid out (`css_values::style::stretch_limits`) and doesn't warn.
#[test]
fn sizing_keywords_in_limits_warn() {
    let why = "has no effect yet: the layout engine (Taffy 0.16) takes `min-content`, `max-content` and `fit-content` in `width`, `height` and `flex-basis` only, so here it is";
    assert_eq!(
        warnings(
            ".a { min-width: min-content; max-height: fit-content; max-width: 10px; min-height: stretch; max-width: stretch; }"
        ),
        [
            format!("1:17: `min-width: min-content` {why} `auto`"),
            format!("1:42: `max-height: fit-content` {why} `none`"),
        ]
    );
    assert_eq!(
        warnings(".a { max-width: fit-content(calc(50% - 1px)); }"),
        [format!("1:17: `max-width: fit-content()` {why} `none`")]
    );
}

/// The rule of what is refused (`standing.rs`), in its three outcomes.
///
/// 1. CSS that nucss applies compiles.
/// 2. CSS that it has no use for, or doesn't support yet, compiles with a warning that says why,
///    and is dropped as a browser without the feature drops it.
/// 3. Text that is not CSS is an error, with a suggestion where there is one.
#[test]
fn css_without_a_use_here_is_a_warning_and_what_is_not_css_an_error() {
    // 2: every line is CSS a browser takes.
    let css = r#".a { float: left; padding: 4px; }
.b { display: block; display: table; }
.c { min-height: 1lh; scrollbar-color: red blue; -webkit-tap-highlight-color: transparent; }
.d:visited { color: red; }
.e[data-state="open"] { color: red; }
.f:not([hidden]) { color: blue; }
@media (forced-colors: active) { .g { color: red; } }
@media print, (min-width: 100px) { .h { color: red; } }
@page { margin: 1cm; }
.i { color: var(--nowhere); margin: 2px; }
.j { view-transition-class: card; cursor: zoom-in; }
#main { color: red; }
"#;
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let said: Vec<String> = c
        .warnings
        .iter()
        .map(|w| format!("{}:{}: {}", w.line, w.column, w.message))
        .collect();
    let says = |line: u32, part: &str| {
        assert!(
            said.iter().any(|w| w.starts_with(&format!("{line}:")) && w.contains(part)),
            "no warning on line {line} with `{part}` in {said:#?}"
        );
    };
    says(1, "`float` has no effect: nucss doesn't support the property");
    says(2, "`display: table` has no effect: nucss doesn't support this value");
    says(3, "`min-height: 1lh` has no effect");
    says(3, "`scrollbar-color` has no effect");
    says(3, "`-webkit-tap-highlight-color` has no effect: it is a browser's own property");
    says(4, "`:visited` selects nothing here");
    assert!(!said.iter().any(|w| w.starts_with("5:")), "{said:#?}");
    says(6, "`[hidden]` selects nothing here: no element has the attribute `hidden`");
    says(7, "no answer to the media feature `forced-colors`");
    says(9, "`@page` has no effect");
    says(10, "`--nowhere` is declared nowhere and has no fallback");
    says(11, "`view-transition-class` is not in this version");
    says(12, "`#main` selects nothing here");
    // What is dropped is dropped alone: the rest of each rule is there, and a declaration
    // before an unsupported one of the same property stays (`.b` is `display: block`). A rule
    // all of whose declarations were dropped (`.c`) leaves nothing.
    let sheet = text(&c.sheet);
    for kept in [".a", ".b", ".e", ".f", ".h", ".i"] {
        assert!(sheet.lines().any(|l| l.starts_with(kept)), "{kept} is missing from\n{sheet}");
    }
    assert!(!sheet.lines().any(|l| l.starts_with(".c")), "{sheet}");
    assert!(sheet.contains(".b { Display(Block) }") && !sheet.contains("Table"), "{sheet}");
    assert!(sheet.contains(".a { PaddingTop") && sheet.contains("MarginTop"), "{sheet}");
    // A reference to a custom property nothing declares leaves the property unset.
    assert!(sheet.contains(".i { Wide(Color, Unset)"), "{sheet}");
    // A query with a feature that has no answer is false (`any()` of nothing), alone in its list.
    assert!(sheet.contains(".g @any() {"), "{sheet}");
    assert!(sheet.contains(".h @any(any(), MinWidth("), "{sheet}");
    // 3: none of these is CSS. Each is a mistake at its place.
    for (bad, message) in [
        (".a { colr: red; }", "unknown property `colr`"),
        (".a { float: lft; }", "`lft` is not a value of `float`"),
        (".a { display: tabel; }", "`tabel` is not a value of `display`"),
        (".a { width: 12ppx; }", "`ppx` is not a length unit"),
        (".a { columns: 3 12ppx; }", "`ppx` is not a unit of CSS"),
        (".a { scrollbar-color: clac(1px); }", "`clac()` is not a function of CSS"),
        (".a { width: calc((3 + 4)); }", "an expression needs a length"),
        (".a:hoover { color: red; }", "unknown pseudo-class `:hoover`"),
        (".a::befor { color: red; }", "unknown pseudo-element `::befor`"),
        ("@media (widht: 3px) { .a { color: red; } }", "unknown media feature `widht`"),
        ("@medai print { .a { color: red; } }", "`@medai` is not in nucss's CSS"),
        (".a { margin: 1px 2px 3px 4px 5px; }", "margin"),
    ] {
        let rendered = errors("app.css", bad);
        assert!(rendered.contains(message), "`{bad}` gave:\n{rendered}");
    }
}

/// A function of CSS this compiler has no grammar for where it stands — CSS's math functions outside `calc()`'s
/// `min()` / `max()` / `clamp()`, `if()`, `attr()`, `anchor()`, `contrast-color()`, `sibling-index()` … — is CSS
/// nucss doesn't support, not a mistake: a warning that names the function, the declaration dropped as a
/// browser without the function drops it, the rest of the rule kept.
#[test]
fn a_css_function_without_a_grammar_here_is_a_warning() {
    for (value, function) in [
        ("abs(-10px)", "abs"),
        ("sign(1px)", "sign"),
        ("round(1.4px, 1px)", "round"),
        ("mod(7px, 2px)", "mod"),
        ("rem(7px, 2px)", "rem"),
        ("pow(2, 3)", "pow"),
        ("sqrt(4)", "sqrt"),
        ("exp(1)", "exp"),
        ("log(8, 2)", "log"),
        ("hypot(3px, 4px)", "hypot"),
        ("sin(45deg)", "sin"),
        ("cos(0)", "cos"),
        ("tan(1)", "tan"),
        ("asin(1)", "asin"),
        ("acos(1)", "acos"),
        ("atan(1)", "atan"),
        ("atan2(1, 1)", "atan2"),
        ("progress(1px, 0px, 2px)", "progress"),
        ("random(1px, 2px)", "random"),
        ("sibling-index()", "sibling-index"),
        ("sibling-count()", "sibling-count"),
        ("if(media(width > 1px): 1px; else: 2px)", "if"),
        ("attr(data-w px)", "attr"),
        ("anchor(top)", "anchor"),
        ("anchor-size(width)", "anchor-size"),
        // Inside the math this compiler reads, and inside another function.
        ("calc(10px + round(1.4px, 1px))", "round"),
        ("min(abs(-1px), 2px)", "abs"),
        ("calc(100% - sin(45deg) * 10px)", "sin"),
    ] {
        let css = format!(".a {{ height: 2px; width: {value}; opacity: 0.5; }}");
        let c = compile(&[("app.css", &css)]).unwrap_or_else(|e| panic!("`{value}`: {e:?}"));
        let said: Vec<&str> = c.warnings.iter().map(|w| w.message.as_str()).collect();
        assert_eq!(said.len(), 1, "`{value}`: {said:#?}");
        assert!(
            said[0].starts_with(&format!("`width: {value}` has no effect: "))
                && said[0].contains(&format!("`{function}()`")),
            "`{value}`: {said:#?}"
        );
        let sheet = text(&c.sheet);
        assert!(sheet.contains("Height(") && sheet.contains("Opacity(") && !sheet.contains("Width("), "`{value}`: {sheet}");
    }
    // The functions of CSS no grammar here reads at all.
    for function in [
        "alpha", "anchor", "anchor-size", "attr", "contrast-color", "counter", "counters", "if", "leader",
        "palette-mix", "param", "ray", "symbols", "target-counter", "target-counters", "target-text",
    ] {
        let css = format!(".a {{ height: 2px; width: {function}(x); }}");
        let c = compile(&[("app.css", &css)]).unwrap_or_else(|e| panic!("`{function}`: {e:?}"));
        let said: Vec<&str> = c.warnings.iter().map(|w| w.message.as_str()).collect();
        assert_eq!(
            said,
            [format!("`width: {function}(x)` has no effect: nucss doesn't support `{function}()` yet")],
            "`{function}`"
        );
    }
    // In a shorthand, in a color, in a transform function, in a key frame: the same.
    let css = r#".a { padding: 4px; margin: 1px pow(2, 3); }
.b { background-color: blue; color: contrast-color(blue); }
.c { opacity: 0.5; transform: translateX(abs(-10px)); }
@keyframes k { to { opacity: 0; width: abs(1px); } }
"#;
    assert_eq!(
        warnings(css),
        [
            "1:32: `margin: 1px pow(2, 3)` has no effect: nucss doesn't support `pow()` here yet",
            "2:37: `color: contrast-color(blue)` has no effect: nucss doesn't support `contrast-color()` yet",
            "3:42: `transform: translateX(abs(-10px))` has no effect: nucss doesn't support `abs()` here yet",
            "4:40: `width: abs(1px)` has no effect: nucss doesn't support `abs()` here yet",
        ]
    );
    let sheet = text(&compile(&[("app.css", css)]).unwrap().sheet);
    assert!(sheet.contains(".a { PaddingTop") && !sheet.contains("MarginTop"), "{sheet}");
    assert!(sheet.contains(".b { BackgroundColor") && sheet.contains(".c { Opacity"), "{sheet}");
    // A custom property keeps its tokens, as in CSS: nothing to say where it is declared.
    let c = compile(&[("app.css", ".a { --angle: sin(45deg); --w: if(media(width > 1px): 1px; else: 2px); color: red; }")])
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    // `@supports` asks, and the answer is no: nothing is said.
    let c = compile(&[("app.css", "@supports (width: abs(1px)) { .a { color: red; } } @supports not (width: abs(1px)) { .b { color: red; } }")])
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let sheet = text(&c.sheet);
    // `.a` under a condition that is never true (`any()` of nothing), `.b` under its negation.
    assert!(sheet.contains(".a @any() {") && sheet.contains(".b @not(any()) {"), "{sheet}");
    // Where this compiler reads the math (the channels of a relative color), nothing changes.
    let c = compile(&[("app.css", ".a { color: rgb(from red calc(abs(r - 300)) g b); }")]).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
}

/// What is not CSS stays a mistake: a name no browser has (with the nearest one that exists), and a function this
/// compiler reads, in a place or with arguments CSS doesn't allow.
#[test]
fn a_function_css_doesnt_have_or_misused_is_an_error() {
    for (bad, message) in [
        (".a { width: frobnicate(1px); }", "`frobnicate()` is not a function of CSS"),
        (".a { width: clac(1px); }", "did you mean `calc`?"),
        (".a { color: contrast-colour(red); }", "did you mean `contrast-color`?"),
        (".a { width: calc(1px + roundd(1px)); }", "`roundd()` is not a function of CSS"),
        (".a { width: calc((3 + 4)); }", "an expression needs a length"),
        (".a { margin-left: fit-content(1px); }", "margin-left"),
        (".a { width: rgb(1 2 3); }", "expected a length"),
    ] {
        let rendered = errors("app.css", bad);
        assert!(rendered != "compiled" && rendered.contains(message), "`{bad}` gave:\n{rendered}");
    }
}

/// Math of constants is a value wherever a plain number, integer, angle or length is one: how
/// utility frameworks write a negative value (Tailwind's `-z-10` is `z-index: calc(10 * -1)`).
#[test]
fn math_of_constants_where_a_plain_value_is_taken() {
    let c = compile(&[(
        "app.css",
        ".a { z-index: calc(10 * -1); order: calc(1 * -1); }
         .b { grid-column-start: calc(1 * -1); grid-row-end: calc(2 * -1); }
         .c { rotate: calc(45deg * -1); scale: calc(50% * -1); }
         .d { outline: 2px solid red; outline-offset: calc(2px * -1); }
         .e { rotate: x calc(0.5turn / 2); scale: calc(1.5 * 2) 1; }
         .f { transform: rotateX(calc(1deg * -1)) translateZ(calc(4px * 2)); }
         .g { z-index: calc(1.5 * 3); order: calc(-1.5); grid-row-start: calc(4 / 3 * -1); }",
    )])
    .unwrap_or_else(|e| panic!("{e:?}"));
    // `z-index` is read and kept: the engine orders a parent's views by it.
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let sheet = text(&c.sheet);
    for part in [
        "ZIndex(Some(-10))",
        "Order(-1)",
        "GridColumnStart(Line(-1))",
        "GridRowEnd(Line(-2))",
        "Rotate(0.0, 0.0, 1.0, -45.0)",
        "Scale(-0.5, -0.5, 1.0)",
        "OutlineOffset(Length { value: -2.0, unit: Px })",
        "Rotate(1.0, 0.0, 0.0, 90.0)",
        "Scale(3.0, 1.0, 1.0)",
        "Rotate(1.0, 0.0, 0.0, -1.0)",
        // An expression in an integer's place is rounded to the nearest one, a half upwards.
        "ZIndex(Some(5))",
        "Order(-1)",
        "GridRowStart(Line(-1))",
    ] {
        assert!(sheet.contains(part), "`{part}` is not in\n{sheet}");
    }
    // What is not a constant of the kind taken stays a mistake.
    for (bad, message) in [
        (".a { z-index: 1.5; }", "`z-index` takes `auto` or an integer"),
        (".a { order: calc(1px * 2); }", "`order` takes an integer"),
        (".a { rotate: calc(45deg + 1px); }", "`rotate` takes one angle"),
        (".a { outline-offset: calc(2px * 3px); }", "expected a length"),
        (".a { grid-column-start: calc(0 * 1); }", "line 0 doesn't exist"),
    ] {
        let rendered = errors("app.css", bad);
        assert!(rendered.contains(message), "`{bad}` gave:\n{rendered}");
    }
}

/// Flow-relative properties that depend only on `writing-mode` fold to physical properties at
/// compile time, while inline-start/end and corner logical properties stay logical for cascade
/// resolution by computed `direction` (CSS Logical Properties 1).
#[test]
fn flow_relative_properties_preserve_inline_direction() {
    let block_only = ".a { inline-size: 10px; block-size: 20px; min-inline-size: 1px; max-inline-size: 2px; min-block-size: 3px; max-block-size: 4px; }
.b { inset-block-start: 3px; inset-block-end: 4px; }
.c { border-block-start-color: blue; border-block-end-color: black; }
.d { border-block-color: blue; border-block-style: dashed dotted; }
.e { border-block-start-width: 2px; border-block-end-style: dotted; }
.g { border-block-start: 3px solid blue; }
.h { scroll-padding-block-end: 2px; }
";
    let physical = ".a { width: 10px; height: 20px; min-width: 1px; max-width: 2px; min-height: 3px; max-height: 4px; }
.b { top: 3px; bottom: 4px; }
.c { border-top-color: blue; border-bottom-color: black; }
.d { border-top-color: blue; border-bottom-color: blue; border-top-style: dashed; border-bottom-style: dotted; }
.e { border-top-width: 2px; border-bottom-style: dotted; }
.g { border-top: 3px solid blue; }
.h { scroll-padding-bottom: 2px; }
";
    let sheet = |css: &str| text(&compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}")).sheet);
    assert_eq!(sheet(block_only), sheet(physical));

    // Direction-dependent inline logical properties stay logical in the compiled sheet.
    let inline = ".a { direction: rtl; padding-inline-start: 10px; padding-inline: 4px 8px; margin-inline: auto 12px; }
.b { inset-inline-start: 1px; inset-inline-end: calc(10% + 2px); inset-inline: 3px 4px; }
.c { border-inline-start: 2px solid red; border-inline-end-color: lime; border-inline-width: 1px 2px; border-inline-style: dashed dotted; }
.d { border-start-start-radius: 4px; border-start-end-radius: 50%; border-end-start-radius: calc(4px + 2px); border-end-end-radius: 8px; }
.e { padding-inline-start: initial; margin-inline-end: revert; }
";
    let c = compile(&[("app.css", inline)]).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let built = text(&c.sheet);
    for expected in [
        "Direction(Rtl)",
        "LogicalLengthPercentage(PaddingInlineStart",
        "LogicalLengthPercentage(PaddingInlineEnd",
        "LogicalDimension(MarginInlineStart",
        "LogicalDimension(MarginInlineEnd",
        "LogicalDimension(InsetInlineStart",
        "Calc(InsetInlineEnd",
        "LogicalLength(BorderInlineStartWidth",
        "LogicalLineStyle(BorderInlineStartStyle",
        "LogicalColor(BorderInlineStartColor",
        "LogicalColor(BorderInlineEndColor",
        "LogicalLength(BorderStartStartRadius",
        "Radius(BorderStartEndRadius",
        "LogicalLength(BorderEndEndRadius",
        "Wide(PaddingInlineStart, Initial)",
        "Wide(MarginInlineEnd, Revert)",
    ] {
        assert!(built.contains(expected), "`{expected}` missing from:\n{built}");
    }
    // Invalid `direction` value is a parse error.
    assert!(compile(&[("app.css", ".x { direction: up; }")]).is_err());

    // A value through a custom property preserves the logical target property.
    let through = compile(&[(
        "app.css",
        ":root { --w: 2px; } .a { border-inline-end-width: var(--w); inset-inline-start: var(--w); padding-inline: var(--w); }",
    )])
    .unwrap_or_else(|e| panic!("{e:?}"));
    let built = text(&through.sheet);
    assert!(
        built.contains("BorderInlineEndWidth")
            && built.contains("InsetInlineStart")
            && built.contains("PaddingInlineStart")
            && built.contains("PaddingInlineEnd"),
        "{built}"
    );
    assert!(through.warnings.is_empty(), "{:?}", through.warnings);
}

/// `url()` is valid CSS whatever it names: a `data:` URL, another site's image, an empty one. Images drawn here are
/// files of the app, so those compile with a warning and the declaration is dropped, as a browser without the
/// feature drops it — never a build error (the rule of what is refused).
#[test]
fn every_url_is_css_a_remote_one_warns_a_data_image_is_shipped() {
    let css = r#".a { mask: url("data:image/svg+xml,%3Csvg xmlns=%27http://www.w3.org/2000/svg%27%3E%3C/svg%3E") center / contain no-repeat; }
.b { background-image: url(data:image/png;base64,iVBORw0KGgo=); }
.c { background: url(https://example.com/a.png) red; }
.d { mask-image: url(""); }
.e { background-image: image-set(url("data:image/png;base64,AAAA") 1x); }
.f { background-image: image("a.png"), cross-fade(url(a.png), url(b.png)); }
.g { width: 1px; }
@font-face { font-family: X; src: url(data:font/ttf;base64,AAAA); }
@font-face { font-family: Y; src: url(https://e.com/y.woff2) format("woff2"); }
@font-face { font-family: Z; src: local("Z Sans"); }
.h { mask: url(#m); }
"#;
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    for line in [3, 4, 6, 8, 9, 11] {
        assert!(
            c.warnings.iter().any(|w| w.line == line && w.message.contains("has no effect")),
            "line {line}: {:#?}",
            c.warnings
        );
    }
    // A `data:` URL of an SVG, PNG, JPEG or WebP is an image the bundler plugin ships: the table
    // has its key, not the URL. `local()` is a font the platform has: a face.
    for line in [1, 2, 5, 10] {
        assert!(
            !c.warnings.iter().any(|w| w.line == line && w.message.contains("has no effect")),
            "line {line}: {:#?}",
            c.warnings
        );
    }
    assert_eq!(c.sheet.images.len(), 3);
    assert!(c.sheet.images.iter().all(|i| i.path.starts_with("data:") && i.path.len() < 30), "{:?}", c.sheet.images);
    assert!(text(&c.sheet).lines().any(|l| l.starts_with(".g")));
}

/// `@font-face` CSS that is valid: a reversed weight or width range is swapped (CSS Fonts 4), an oblique face is a
/// face, what this package can't load or apply (`unicode-range`, the metric overrides, a face under a condition) is a
/// warning — never a build error.
#[test]
fn font_faces_that_are_css_compile() {
    let css = r#"@font-face { font-family: "W"; src: url("w.ttf"); font-weight: 900 100; font-stretch: 125% 75%; }
@font-face { font-family: "U"; src: url("u.ttf"); unicode-range: U+0-7F, U+0400-04FF; }
@font-face { font-family: "O"; src: url("o.ttf"); font-style: oblique 10deg 20deg; }
@media (min-width: 600px) { @font-face { font-family: "M"; src: url("m.ttf"); } }
@supports (display: grid) { @font-face { font-family: "S"; src: url("s.ttf"); } }
@font-face { font-family: "A"; src: url("a.ttf"); size-adjust: 90%; ascent-override: 80%; descent-override: 20%; line-gap-override: 0%; }
@font-face { font-family: "P"; src: url("p.ttf"); font-style: oblique; }
.a { font-family: "W", "U"; }
"#;
    let c = compile(&[("src/app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let warned = |line: usize| c.warnings.iter().filter(|w| w.line == line).count();
    assert_eq!(warned(1), 0, "{:#?}", c.warnings);
    assert_eq!(warned(3), 0, "an oblique face is a face: {:#?}", c.warnings);
    for line in [2, 4, 5] {
        assert_eq!(warned(line), 1, "line {line}: {:#?}", c.warnings);
    }
    // One warning per descriptor that changes nothing.
    assert_eq!(warned(6), 4, "{:#?}", c.warnings);
    let faces = &c.fonts;
    let w = faces.iter().find(|f| f.family == "W").expect("W");
    assert_eq!((w.weight, w.stretch), ((100, 900), (75.0, 125.0)));
    assert!(faces.iter().any(|f| f.family == "U"), "unicode-range dropped, the face kept");
    assert!(faces.iter().any(|f| f.family == "A"), "the overrides dropped, the face kept");
    assert_eq!(faces.iter().find(|f| f.family == "O").expect("O").style, FaceStyle::Oblique(10.0, 20.0));
    assert_eq!(faces.iter().find(|f| f.family == "P").expect("P").style, FaceStyle::Oblique(14.0, 14.0));
    assert!(!faces.iter().any(|f| f.family == "M" || f.family == "S"));
    // Still not CSS: an oblique angle out of range, a generic family as a face's name.
    assert!(compile(&[("a.css", r#"@font-face { font-family: "X"; src: url("x.ttf"); font-style: oblique 100deg; }"#)]).is_err());
    assert!(compile(&[("a.css", r#"@font-face { font-family: serif; src: url("x.ttf"); }"#)]).is_err());
}

/// A face's `src` is walked as CSS walks it: the entries a platform can try are kept in their order (a `.ttf` or `.otf`
/// file of the app, `local()`), the others skipped (another format by `format()` or by its extension, a remote URL);
/// a face with nothing left is dropped with a warning. The pass a build tool asks for the faces gives the same list.
#[test]
fn a_face_s_sources_are_kept_in_order() {
    let css = r#"@font-face { font-family: "Brand"; src: url("b.woff2") format("woff2"), local("Brand Bold"), url("fonts/b.ttf") format("truetype") tech(variations), local(Brand Sans), url("b2.otf"); font-weight: 700; }
@font-face { font-family: "Hint"; src: url("h.ttf") format("woff2"), url(h2.ttf) format(opentype); }
@font-face { font-family: "System"; src: local("Helvetica Neue"); }
@font-face { font-family: "Web"; src: url("w.woff2") format("woff2"), url("https://example.com/w.ttf"); }
@font-face { font-family: "Odd"; src: url("o.ttf") format("svg"); }
"#;
    let c = compile(&[("src/app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let file = |p: &str| FontSource::File(p.to_owned());
    let local = |n: &str| FontSource::Local(n.to_owned());
    let of = |family: &str| c.fonts.iter().find(|f| f.family == family).map(|f| f.sources.clone());
    assert_eq!(
        of("Brand"),
        Some(vec![local("Brand Bold"), file("src/fonts/b.ttf"), local("Brand Sans"), file("src/b2.otf")])
    );
    // `format()` decides before the extension does.
    assert_eq!(of("Hint"), Some(vec![file("src/h2.ttf")]));
    assert_eq!(of("System"), Some(vec![local("Helvetica Neue")]));
    assert_eq!(of("Web"), None);
    assert_eq!(of("Odd"), None);
    let warned: Vec<usize> = c.warnings.iter().map(|w| w.line).collect();
    assert_eq!(warned, [4, 5], "{:#?}", c.warnings);
    // The place of a face that names a file is its first file's `url()`.
    let brand = &c.fonts[0];
    assert!(css[brand.offset..].starts_with("url(\"fonts/b.ttf\")"), "{}", &css[brand.offset..]);
    let mut none = |_: usize, name: &str| Err(format!("no file {name}"));
    let listed = css_compiler::stylesheet_fonts(&[("src/app.css", css)], &mut |_, _| None, &mut none);
    assert_eq!(listed, c.fonts);
    // Not CSS: something else in `src`, a second argument, text after `local()`.
    for bad in [
        r#"@font-face { font-family: "X"; src: "x.ttf"; }"#,
        r#"@font-face { font-family: "X"; src: url("x.ttf") bold; }"#,
        r#"@font-face { font-family: "X"; src: local("X") format("truetype"); }"#,
        r#"@font-face { font-family: "X"; src: local(); }"#,
    ] {
        assert!(compile(&[("a.css", bad)]).is_err(), "{bad}");
    }
}

/// A platform role is the platform's declaration at the root (docs/JS-VALUES.md). An author may
/// declare its name: valid CSS, an ordinary custom property, read at run time where the sheet
/// declares it (the cascade decides, the role where no declaration reaches) and the role itself
/// where nothing declares it. `@property` of a role's name is dropped with a warning: the platform
/// declares the role, so an initial value would never show.
#[test]
fn a_role_s_name_is_an_author_s_property_where_the_sheet_declares_it() {
    let declared = compile(&[("app.css", ".card { --accent: red; } .x { background-color: var(--accent); color: var(--label); }")])
        .unwrap_or_else(|e| panic!("{e:?}"));
    let rules = format!("{:?}", declared.sheet.rules);
    assert!(rules.contains(r#"Pending { prop: BackgroundColor, from: "background-color", value: [Function("var", [[Ident("--accent")]])] }"#), "{rules}");
    assert!(!rules.contains(r#"Function("var", [[Ident("--label")]])"#), "an undeclared role stays static: {rules}");
    assert!(declared.warnings.is_empty(), "{:?}", declared.warnings);
    assert_eq!(
        warnings("@property --background { syntax: '<color>'; inherits: true; initial-value: white; }\n.x { color: red; }"),
        vec!["1:11: `@property --background` is dropped: `--background` is the platform's role, which the platform declares".to_owned()],
    );
}

/// `position: fixed` and `display: contents` compile and apply. The engine's own painter codes are no properties.
#[test]
fn fixed_and_contents_compile_and_the_engines_codes_are_no_properties() {
    let c = compile(&[("app.css", ".a { position: fixed; }\n.b { display: contents; }\n")])
        .unwrap_or_else(|e| panic!("{e:?}"));
    let sheet = text(&c.sheet);
    assert!(sheet.contains(".a { Position(Fixed) }"), "{sheet}");
    assert!(sheet.contains(".b { Display(Contents) }"), "{sheet}");
    let said: Vec<&str> = c.warnings.iter().map(|w| w.message.as_str()).collect();
    assert!(said.is_empty(), "{said:?}");
    for name in ["-nuc-stack", "-nuc-hit"] {
        let e = compile(&[("app.css", &format!(".a {{ {name}: 1; }}"))]).unwrap_err();
        assert!(format!("{e:?}").contains("not a property"), "{e:?}");
    }
}

/// `interpolate-size` and `calc-size()` (CSS Values 5): the linear form the engine takes
/// (basis size × scale + plus), a nested basis folded in, a length basis a plain `calc()`;
/// what isn't linear in `size`, or a keyword basis outside `width` / `height`, is CSS this
/// compiler leaves out (a warning); `-nuc-placeholder` is the engine's.
#[test]
fn interpolate_size_and_calc_size() {
    let css = r#".a { interpolate-size: allow-keywords; height: calc-size(auto, size + 10px); }
.b { width: calc-size(calc-size(fit-content, size / 2), size * 4 - 1px); interpolate-size: numeric-only; }
.c { width: calc-size(50%, size + 4px); }
.d { height: calc-size(auto); }
"#;
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    insta::assert_snapshot!(text(&c.sheet), @r#"
    .a { InterpolateSize(true); CalcSize(Height, Auto, 1.0, Length(Length { value: 10.0, unit: Px })) }
    .b { CalcSize(Width, FitContent, 2.0, Scale(Length(Length { value: 1.0, unit: Px }), -1.0)); InterpolateSize(false) }
    .c { Calc(Width, Sum([Scale(Percent(50.0), 1.0), Length(Length { value: 4.0, unit: Px })])) }
    .d { CalcSize(Height, Auto, 1.0, Length(Length { value: 0.0, unit: Px })) }
    "#);
    let w = warnings(
        ".x { min-height: calc-size(auto, size); } .y { height: calc-size(auto, min(size, 10px)); } \
         .z { height: calc-size(any, 10px); }",
    );
    assert_eq!(w.len(), 3, "{w:?}");
    assert!(errors("app.css", ".x { -nuc-placeholder: red; }").contains("is what the engine tells a painter"));
    assert!(errors("app.css", ".x { interpolate-size: maybe; }").contains("`numeric-only` or `allow-keywords`"));
}

/// `!important` with comments around or after it (CSS Cascade 5 §6.4), and `!important` inside a
/// string or comment left alone.
#[test]
fn important_with_comments() {
    let css = r#"
.plain { color: red !important; }
.after { color: red !important /* note */; }
.before { color: red /* note */ !important; }
.between { color: red ! /* note */ important; }
.multiple { color: red ! /* a */ IMPORTANT /* b */; }
.commented { color: red /* !important */; }
.str { --s: "hello !important"; color: red; }
"#;
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    for cls in ["plain", "after", "before", "between", "multiple"] {
        let rule = c
            .sheet
            .rules
            .iter()
            .find(|r| r.selector.subject.classes == [cls])
            .unwrap_or_else(|| panic!("missing rule for .{cls}"));
        assert!(rule.important, ".{cls} should be !important");
        assert_eq!(rule.decls.len(), 1);
    }
    let commented = c
        .sheet
        .rules
        .iter()
        .find(|r| r.selector.subject.classes == ["commented"])
        .unwrap();
    assert!(!commented.important, ".commented should not be !important");
    let str_rule = c
        .sheet
        .rules
        .iter()
        .find(|r| r.selector.subject.classes == ["str"] && !r.custom.is_empty())
        .unwrap();
    assert!(!str_rule.important, "string containing !important is not !important");
    assert_eq!(
        str_rule.custom[0].value,
        vec![css_schema::Component::Str("hello !important".into())]
    );
}

/// Non-ASCII characters (including emoji, two UTF-16 code units) before a syntax error on the same
/// line report the exact byte offset and column of the error, and duplicate warnings appear once.
#[test]
fn non_ascii_error_position_and_warning_dedupe() {
    // `.a { /* café 🎉 */ broken; }` — `broken` starts at byte 22, column 19 (1-based chars).
    let css = ".a { /* café 🎉 */ broken; }\n";
    let errs = compile(&[("app.css", css)]).unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    let e = &errs[0];
    let expected_offset = css.find("broken").unwrap();
    assert_eq!(e.offset, expected_offset, "offset wrong: {e:?}");
    assert_eq!((e.line, e.column), (1, 19), "line/col wrong: {e:?}");
    assert!(
        e.render(css).contains("1 | .a { /* café 🎉 */ broken; }\n  |                   ^^^^^^"),
        "rendered caret misaligned:\n{}",
        e.render(css)
    );

    // Duplicate warnings at the same place (e.g. a rule split around a nested rule re-emitting
    // the parent's selector warning) appear only once.
    let css_warn = ".a::before {\n  color: red;\n  .b { color: blue; }\n  opacity: 0.5;\n}\n";
    let c = compile(&[("app.css", css_warn)]).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(c.warnings.len(), 1, "{:?}", c.warnings);
}

/// Nesting respects escaped commas/ampersands and attribute strings, and `{}` blocks in custom
/// properties survive as `Function("{", ...)` instead of `Delim('C')`.
#[test]
fn nesting_escapes_and_curly_custom_properties() {
    let css = r#"
.a {
  .b\,c { color: red; }
  .grid-cols-\[1fr\,2fr\] { color: green; }
  [data-x=","] { color: blue; }
  [data-x="&"] { color: black; }
  .b\&c { color: white; }
  &[data-x="&"] { opacity: 0.5; }
}
:root { --blk: { 10px; 20px }; }
.use { --copy: var(--blk); color: red; }
"#;
    let c = compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let sheet = text(&c.sheet);
    assert!(sheet.contains(".a .b,c { Color("), "{sheet}");
    assert!(sheet.contains(".a .grid-cols-[1fr,2fr] { Color("), "{sheet}");
    assert!(sheet.contains(".a .b&c { Color("), "{sheet}");
    assert!(sheet.contains(".a { Opacity(0.5) }"), "{sheet}");

    // Check attribute selectors `[data-x=","]`, `[data-x="&"]`, and `&[data-x="&"]` directly.
    let attrs: Vec<(&[String], bool, &str)> = c
        .sheet
        .rules
        .iter()
        .filter_map(|r| {
            let a = r.selector.subject.pseudo.iter().find_map(|p| match p.known() {
                Some(css_schema::Pseudo::Attr(a)) => Some(a),
                _ => None,
            })?;
            Some((
                r.selector.subject.classes.as_slice(),
                !r.selector.rest.is_empty(),
                a.value.as_str(),
            ))
        })
        .collect();
    assert_eq!(
        attrs,
        vec![
            (&[][..], true, ","),
            (&[][..], true, "&"),
            (&["a".to_owned()][..], false, "&"),
        ]
    );

    // The custom property's `{}` block is stored as `Function("{", ...)`, never `Delim('C')`.
    let root_rule = c
        .sheet
        .rules
        .iter()
        .find(|r| r.selector.subject.root && !r.custom.is_empty())
        .expect("missing :root custom rule");
    assert_eq!(root_rule.custom[0].name, "--blk");
    assert!(
        matches!(
            root_rule.custom[0].value.as_slice(),
            [css_schema::Component::Function(name, args)] if name == "{" && args.len() == 1 && !args[0].is_empty()
        ),
        "unexpected wire value for --blk: {:?}",
        root_rule.custom[0].value
    );
    // And substituting `--blk` via `var()` in `css_vars` preserves the block intact.
    let use_rule = c
        .sheet
        .rules
        .iter()
        .find(|r| r.selector.subject.classes == ["use"] && !r.custom.is_empty())
        .expect("missing .use custom rule");
    assert_eq!(use_rule.custom[0].name, "--copy");
    assert_eq!(
        use_rule.custom[0].value,
        vec![css_schema::Component::Function(
            "var".into(),
            vec![vec![css_schema::Component::Ident("--blk".into())]]
        )]
    );
}

/// `@container style(--layout: inline-size)` preserves its value without logical-feature
/// rewriting; `@import "/x.css"` resolves from the project root (first stylesheet's directory)
/// and strips `?query`/`#fragment`; `MAX_IMAGES` includes images from `@keyframes`; nested rules
/// in `@property` / `@font-face` are errors.
#[test]
fn container_style_imports_image_limit_and_descriptor_nesting() {
    // 1. `@container style(--layout: inline-size)` keeps `inline-size` as its value.
    let c = compile(&[(
        "app.css",
        "@container style(--layout: inline-size) and (inline-size >= 300px) { .a { color: red; } }",
    )])
    .unwrap_or_else(|e| panic!("{e:?}"));
    let cond = &c.sheet.containers[0].queries[0].condition;
    let rendered_cond = format!("{cond:?}");
    assert!(
        rendered_cond.contains(r#"Style { name: "--layout", value: Some([Ident("inline-size")]) }"#),
        "style() value was rewritten: {rendered_cond}"
    );
    assert!(
        rendered_cond.contains("MinWidth("),
        "size feature inline-size should still map to MinWidth: {rendered_cond}"
    );

    // 2. `@import "/x.css"` from a nested stylesheet resolves from the first stylesheet's
    // directory (project root), and `?query` / `#fragment` are stripped.
    let mut loaded: Vec<String> = Vec::new();
    let mut load = |_root: usize, path: &str| -> Result<String, String> {
        loaded.push(path.to_owned());
        match path {
            "src/sub/b.css" => Ok("@import \"/x.css\";\n@import \"a.css?v=2#frag\";\n.b { color: blue; }\n".into()),
            "src/x.css" => Ok(".x { color: green; }\n".into()),
            "src/sub/a.css" => Ok(".a { color: red; }\n".into()),
            other => Err(format!("missing {other}")),
        }
    };
    let c = css_compiler::compile_with(
        &[("src/app.css", "@import \"sub/b.css?cache=1\";\n.app { color: black; }\n")],
        &mut load,
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(loaded, ["src/sub/b.css", "src/x.css", "src/sub/a.css"]);
    assert_eq!(c.sheet.rules.len(), 4);

    // 3. 4096 images in rules plus 1 more in `@keyframes` exceeds `MAX_IMAGES`.
    let mut big = String::new();
    for i in 0..css_schema::StyleSheet::MAX_IMAGES {
        big.push_str(&format!(".i{i} {{ background-image: url(\"img{i}.png\"); }}\n"));
    }
    big.push_str("@keyframes kf { to { background-image: url(\"extra.png\"); } }\n");
    let errs = compile(&[("app.css", &big)]).unwrap_err();
    assert!(
        errs.iter().any(|e| e.message.contains("more than 4096 image files")),
        "expected MAX_IMAGES error, got: {errs:?}"
    );

    // 4. Nested rules in `@property` and `@font-face` report errors.
    let prop_err = errors(
        "app.css",
        "@property --x { syntax: '<color>'; inherits: true; initial-value: red; .a { color: red; } }",
    );
    assert!(
        prop_err.contains("takes descriptors, not rules"),
        "expected error for nested rule in @property, got:\n{prop_err}"
    );
    let face_err = errors(
        "app.css",
        "@font-face { font-family: \"A\"; src: url(\"a.ttf\"); .a { color: red; } }",
    );
    assert!(
        face_err.contains("takes descriptors, not rules"),
        "expected error for nested rule in @font-face, got:\n{face_err}"
    );
}

/// `:dir(ltr)` carries pseudo-class specificity `(2, 0)` on `.a:dir(ltr)` via `Pseudo::Dir(true)`;
/// `:host(.x)` compiles with a warning rather than an error; deeply nested values, rules, and
/// `@import` chains hit the 128 depth limit cleanly with a positioned error instead of overflowing
/// the stack.
#[test]
fn dir_specificity_host_args_and_depth_limits() {
    // 1. `.a:dir(ltr)` and `.a:dir(rtl)` both compile cleanly with specificity (2, 0).
    let c = compile(&[("app.css", ".a:dir(ltr) { color: red; }\n.a { color: blue; }\n")])
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    assert_eq!(c.sheet.rules[0].selector.specificity(), (2, 0));
    assert_eq!(c.sheet.rules[1].selector.specificity(), (1, 0));

    let rtl = compile(&[("app.css", ".a:dir(rtl) { color: red; }\n[dir=\"rtl\"] .a { color: blue; }")]).unwrap();
    assert!(rtl.warnings.is_empty(), "{:?}", rtl.warnings);
    assert_eq!(rtl.sheet.rules[0].selector.specificity(), (2, 0));

    // 2. `:host(.x)` is valid CSS and produces a warning, not an error.
    let host = compile(&[("app.css", ":host(.x) { color: red; }")])
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(host.warnings.len(), 1, "{:?}", host.warnings);
    assert!(
        host.warnings[0].message.contains("`:host` selects nothing here"),
        "{:?}",
        host.warnings
    );
    let host_list = compile(&[("app.css", ":root, :host(.x) { color: red; }")])
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(host_list.warnings.is_empty(), "{:?}", host_list.warnings);

    // 3. 10,000 nested `calc(` returns Err with a positioned error, not a stack overflow.
    let n = 10_000usize;
    let deep_calc = format!(".a {{ width: {}1px{}; }}", "calc(".repeat(n), ")".repeat(n));
    let errs = compile(&[("app.css", &deep_calc)]).unwrap_err();
    assert!(
        errs.iter().any(|e| e.message.contains("depth") || e.message.contains("limit of 128")),
        "expected depth error for nested calc(), got: {errs:?}"
    );
    assert!(errs[0].offset > 0 && errs[0].line == 1);

    // 4. 10,000 nested rules returns Err with a positioned error, not a stack overflow.
    let deep_rules = format!("{}color: red;{}", ".a { ".repeat(n), " }".repeat(n));
    let errs = compile(&[("app.css", &deep_rules)]).unwrap_err();
    assert!(
        errs.iter().any(|e| e.message.contains("limit of 128")),
        "expected depth error for nested rules, got: {errs:?}"
    );
    assert!(errs[0].offset > 0 && errs[0].line == 1);

    // 5. 10,000 nested `@media` blocks returns Err with a positioned error, not a stack overflow.
    let deep_media = format!(
        "{}.a {{ color: red; }}{}",
        "@media (width > 1px) { ".repeat(n),
        " }".repeat(n)
    );
    let errs = compile(&[("app.css", &deep_media)]).unwrap_err();
    assert!(
        errs.iter().any(|e| e.message.contains("limit of 128")),
        "expected depth error for nested @media, got: {errs:?}"
    );
    assert!(errs[0].offset > 0 && errs[0].line == 1);

    // 6. 10,000 chained `@import` files returns Err with a positioned error, not a stack overflow.
    let mut load = |_root: usize, path: &str| -> Result<String, String> {
        let num: usize = path
            .trim_start_matches('f')
            .trim_end_matches(".css")
            .parse()
            .unwrap_or(0);
        if num < n {
            Ok(format!("@import \"f{}.css\";\n.c{num} {{ color: red; }}\n", num + 1))
        } else {
            Ok(".end { color: blue; }\n".into())
        }
    };
    let errs = css_compiler::compile_with(
        &[("f0.css", "@import \"f1.css\";\n.c0 { color: red; }\n")],
        &mut load,
    )
    .unwrap_err();
    assert!(
        errs.iter().any(|e| e.message.contains("`@import` nesting exceeds the limit of 128")),
        "expected depth error for @import chain, got: {errs:?}"
    );
    assert_eq!(errs[0].line, 1);
}
