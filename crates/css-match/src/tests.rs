//! Tests: matching, indexes and conditions on hand-built stylesheets, and matching over an
//! in-memory tree with stylesheets compiled from CSS by `css-compiler`.

use std::cell::Cell;

use css_schema::catalog::component::{BOX, SPAN, TEXT};
use css_schema::{
    ColorScheme, Combinator, ComponentId, Compound, Contrast, Ext, Hover, Length, MediaFeature,
    MediaQuery, Orientation, Platform, Pointer, Pseudo, Selector, State, Style, StyleRule,
    StyleSheet,
};

use crate::*;

// ---------------------------------------------------------------------------------------------
// The in-memory tree.

struct N {
    component: ComponentId,
    classes: Vec<String>,
    attrs: Vec<(Box<str>, Box<str>)>,
    parent: Option<usize>,
    children: Vec<usize>,
    states: u16,
    text: bool,
    has_text: bool,
}

#[derive(Default)]
struct Tree {
    nodes: Vec<N>,
    /// Positions from a sibling cache instead of scanning.
    siblings: Option<Siblings<usize>>,
    steps: Cell<u64>,
}

impl Tree {
    fn add(&mut self, parent: Option<usize>, component: ComponentId, classes: &str) -> usize {
        let k = self.nodes.len();
        self.nodes.push(N {
            component,
            classes: classes.split_whitespace().map(str::to_owned).collect(),
            attrs: Vec::new(),
            parent,
            children: Vec::new(),
            states: 0,
            text: false,
            has_text: false,
        });
        if let Some(p) = parent {
            self.nodes[p].children.push(k);
            if let Some(s) = &self.siblings {
                s.forget(p);
            }
        }
        k
    }

    fn root(classes: &str) -> (Tree, usize) {
        let mut t = Tree::default();
        let r = t.add(None, BOX, classes);
        (t, r)
    }

    fn view(&mut self, parent: usize, classes: &str) -> usize {
        self.add(Some(parent), BOX, classes)
    }

    fn set(&mut self, n: usize, states: u16) {
        self.nodes[n].states = states;
    }

    fn set_attr(&mut self, n: usize, name: &str, value: &str) {
        self.nodes[n].attrs.push((Box::from(name), Box::from(value)));
    }
}

impl MatchTree for Tree {
    type Key = usize;
    fn component(&self, n: usize) -> ComponentId {
        self.nodes[n].component
    }
    fn classes(&self, n: usize) -> &[String] {
        &self.nodes[n].classes
    }
    fn parent(&self, n: usize) -> Option<usize> {
        self.nodes[n].parent
    }
    fn children(&self, n: usize) -> &[usize] {
        &self.nodes[n].children
    }
    fn states(&self, n: usize) -> u16 {
        self.nodes[n].states
    }
    fn attributes(&self, n: usize) -> &[(Box<str>, Box<str>)] {
        &self.nodes[n].attrs
    }
    fn is_text(&self, n: usize) -> bool {
        self.nodes[n].text
    }
    fn has_text(&self, n: usize) -> bool {
        self.nodes[n].has_text
    }
    fn is_rtl(&self, mut n: usize) -> bool {
        loop {
            if let Some((_, v)) = self.nodes[n].attrs.iter().find(|(k, _)| &**k == "dir") {
                if v.eq_ignore_ascii_case("rtl") {
                    return true;
                }
                if v.eq_ignore_ascii_case("ltr") {
                    return false;
                }
            }
            match self.nodes[n].parent {
                Some(p) => n = p,
                None => return false,
            }
        }
    }
    fn steps(&self, n: usize) {
        self.steps.set(self.steps.get() + n as u64);
    }
    fn position(&self, n: usize) -> Position {
        match &self.siblings {
            Some(s) => s.position(self, n),
            None => scan_position(self, n),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Helpers.

/// A stylesheet compiled from CSS; it must compile and check cleanly.
fn css(text: &str) -> Sheet {
    let compiled = match css_compiler::compile(&[("test.css", text)]) {
        Ok(c) => c,
        Err(e) => panic!("{text}: {e:?}"),
    };
    let (sheet, diag) = Sheet::new(&compiled.sheet);
    assert!(diag.is_empty(), "{diag:?}");
    sheet
}

/// Each test rule declares `opacity: 0.NN`: its tag is NN.
fn tag(sheet: &Sheet, i: u32) -> u32 {
    let r = &sheet.stylesheet().rules[i as usize];
    r.decls
        .iter()
        .find_map(|d| match d.known() {
            Some(Style::Opacity(v)) => Some((v * 100.0).round() as u32),
            _ => None,
        })
        .unwrap_or_else(|| panic!("rule {i} has no opacity: {r:?}"))
}

/// The tags of the rules that apply to `n` now, in the order returned.
fn applied(sheet: &Sheet, t: &Tree, n: usize) -> Vec<u32> {
    applied_in(sheet, t, n, &Env::new(400.0, 800.0))
}

fn applied_in(sheet: &Sheet, t: &Tree, n: usize, env: &Env) -> Vec<u32> {
    let bits = sheet.condition_bits(env);
    let mut cache = MatchCache::new();
    sheet
        .match_node(&mut cache, t, n, &bits)
        .into_iter()
        .map(|i| tag(sheet, i))
        .collect()
}

fn rule(media: Option<u16>, classes: &[&str], states: u16) -> StyleRule {
    StyleRule {
        selector: Selector::compound(Compound {
            classes: classes.iter().map(|c| (*c).to_owned()).collect(),
            states,
            ..Compound::default()
        }),
        media,
        container: None,
        layer: None,
        starting: false,
        exit: false,
        important: false,
        decls: Vec::new(),
        custom: Vec::new(),
    }
}

fn kinds(diag: &[Diagnostic]) -> Vec<DiagKind> {
    diag.iter().map(|d| d.kind).collect()
}

// ---------------------------------------------------------------------------------------------
// Matching, indexes and conditions on hand-built stylesheets.

#[test]
fn bad_rules_are_dropped_and_classes_normalized() {
    let many: Vec<String> = (0..40).map(|i| format!("c{i}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let mut deep = MediaQuery::Feature(Ext::Known(MediaFeature::ColorScheme(ColorScheme::Dark)));
    for _ in 0..200 {
        deep = MediaQuery::Not(Box::new(deep));
    }
    let sheet = StyleSheet {
        rules: vec![
            rule(None, &["b", "a", "b"], 0),
            rule(Some(5), &["x"], 0),
            rule(None, &many, 0),
            // A state bit no version knows.
            rule(None, &["y"], 1024),
            rule(Some(0), &["z"], State::PRESSED),
            rule(None, &["w"], State::FOCUS_WITHIN),
        ],
        media: vec![deep],
        ..StyleSheet::default()
    };
    let mut diag = Vec::new();
    let out = checked(&sheet, &mut diag);
    assert_eq!(out.rules.len(), 3);
    assert_eq!(out.rules[0].selector.subject.classes, ["a", "b"]);
    assert_eq!(out.media, [MediaQuery::Any(Vec::new())]);
    assert_eq!(kinds(&diag), [DiagKind::StylesheetInvalid; 3]);
}

#[test]
fn conditions() {
    let mut env = Env::new(400.0, 800.0);
    env.dark = true;
    env.contrast = Contrast::More;
    let f = |f| MediaQuery::Feature(Ext::Known(f));
    assert!(holds(
        &f(MediaFeature::ColorScheme(ColorScheme::Dark)),
        &env,
        1
    ));
    assert!(holds(&f(MediaFeature::Contrast(Contrast::More)), &env, 1));
    assert!(holds(
        &f(MediaFeature::MinWidth(Length::rem(25.0))),
        &env,
        1
    ));
    assert!(!holds(
        &f(MediaFeature::MinWidth(Length::px(401.0))),
        &env,
        1
    ));
    assert!(holds(&f(MediaFeature::Platform(Platform::Ios)), &env, 1));
    let android = Env {
        platform: Platform::Android,
        ..env
    };
    assert!(!holds(
        &f(MediaFeature::Platform(Platform::Ios)),
        &android,
        1
    ));
    assert!(!holds(&MediaQuery::Feature(Ext::Unknown(vec![9])), &env, 1));
    assert!(!holds(&MediaQuery::Any(vec![]), &env, 1));
    assert!(holds(&MediaQuery::All(vec![]), &env, 1));
}

#[test]
fn complex_selectors_are_checked_by_their_limits() {
    let row = |classes: &[&str]| Compound {
        classes: classes.iter().map(|c| (*c).to_owned()).collect(),
        ..Compound::default()
    };
    let complex = |rest: Vec<(Combinator, Compound)>| StyleRule {
        selector: Selector {
            subject: row(&["t"]),
            rest,
        },
        ..rule(None, &[], 0)
    };
    let mut nested = Selector::compound(row(&["z", "y"]));
    for _ in 0..20 {
        nested = Selector::compound(Compound {
            pseudo: vec![Ext::Known(Pseudo::Not(vec![nested]))],
            ..Compound::default()
        });
    }
    let sheet = StyleSheet {
        rules: vec![
            // Kept, with the classes of every compound sorted, also inside `:is()`.
            complex(vec![(
                Combinator::Descendant,
                Compound {
                    pseudo: vec![Ext::Known(Pseudo::Is(vec![Selector::compound(row(&[
                        "b", "a",
                    ]))]))],
                    ..row(&["d", "c", "d"])
                },
            )]),
            // 40 compounds: dropped.
            complex(vec![(Combinator::Child, row(&["x"])); 40]),
            // A state no version knows in an ancestor: never matches, dropped silently.
            complex(vec![(
                Combinator::Descendant,
                Compound {
                    states: 1024,
                    ..row(&["x"])
                },
            )]),
            // Lists nested deeper than the limit: dropped.
            StyleRule {
                selector: nested,
                ..rule(None, &[], 0)
            },
            // A container condition that isn't there: dropped.
            StyleRule {
                container: Some(3),
                ..rule(None, &["k"], 0)
            },
        ],
        ..StyleSheet::default()
    };
    let mut diag = Vec::new();
    let out = checked(&sheet, &mut diag);
    assert_eq!(out.rules.len(), 1);
    let (_, c) = &out.rules[0].selector.rest[0];
    assert_eq!(c.classes, ["c", "d"]);
    let Some(Pseudo::Is(list)) = c.pseudo[0].known() else {
        panic!("{c:?}")
    };
    assert_eq!(list[0].subject.classes, ["a", "b"]);
    assert_eq!(kinds(&diag), [DiagKind::StylesheetInvalid; 3]);
}

#[test]
fn resolution_is_the_device_pixel_ratio() {
    let f = |f| MediaQuery::Feature(Ext::Known(f));
    let at = |resolution: f32| Env {
        resolution,
        ..Env::new(390.0, 844.0)
    };
    let min2 = f(MediaFeature::MinResolution(2.0));
    let max1 = f(MediaFeature::MaxResolution(1.0));
    for (r, min, max) in [(1.0, false, true), (2.0, true, false), (3.0, true, false)] {
        assert_eq!(holds(&min2, &at(r), 1), min, "{r}x");
        assert_eq!(holds(&max1, &at(r), 1), max, "{r}x");
    }
    // A host that does not say: neither comparison holds, nor does `not` flip unknown to true.
    let unknown_portrait = Env::new(390.0, 844.0);
    let unknown_landscape = Env::new(844.0, 390.0);
    assert!(!holds(&min2, &unknown_portrait, 1));
    assert!(!holds(&max1, &unknown_portrait, 1));

    let lt2 = MediaQuery::Not(Box::new(min2));
    let any_res = MediaQuery::Not(Box::new(f(MediaFeature::MaxResolution(0.0))));
    let portrait = f(MediaFeature::Orientation(Orientation::Portrait));

    // When resolution is known, `(resolution < 2x)` and `(resolution)` work as expected.
    assert!(holds(&lt2, &at(1.0), 1));
    assert!(!holds(&lt2, &at(2.0), 1));
    assert!(holds(&any_res, &at(1.0), 1));

    // When resolution is `NaN` (unknown), Kleene 3-valued logic keeps `Not`, `All`, `Any` accurate.
    assert!(!holds(&lt2, &unknown_portrait, 1));
    assert!(!holds(&any_res, &unknown_portrait, 1));
    assert!(holds(
        &MediaQuery::Any(vec![lt2.clone(), portrait.clone()]),
        &unknown_portrait,
        1
    ));
    assert!(!holds(
        &MediaQuery::Any(vec![lt2.clone(), portrait.clone()]),
        &unknown_landscape,
        1
    ));
    assert!(!holds(
        &MediaQuery::All(vec![lt2, portrait]),
        &unknown_portrait,
        1
    ));
}

#[test]
fn the_features_of_series_s8() {
    let f = |f| MediaQuery::Feature(Ext::Known(f));
    let phone = Env::new(400.0, 800.0);
    let landscape = Env {
        reduced_transparency: true,
        pointer: Pointer::Coarse,
        any_pointer: Env::ANY_COARSE | Env::ANY_FINE,
        hover: Hover::None,
        any_hover: Hover::Hover,
        ..Env::new(800.0, 400.0)
    };
    let both = |q: &MediaQuery| (holds(q, &phone, 1), holds(q, &landscape, 1));
    assert_eq!(
        both(&f(MediaFeature::MinHeight(Length::px(600.0)))),
        (true, false)
    );
    assert_eq!(
        both(&f(MediaFeature::MaxHeight(Length::rem(30.0)))),
        (false, true)
    );
    assert_eq!(both(&f(MediaFeature::MinAspectRatio(1.0))), (false, true));
    assert_eq!(both(&f(MediaFeature::MaxAspectRatio(0.5))), (true, false));
    assert_eq!(
        both(&f(MediaFeature::Orientation(Orientation::Portrait))),
        (true, false)
    );
    assert_eq!(
        both(&f(MediaFeature::Orientation(Orientation::Landscape))),
        (false, true)
    );
    assert_eq!(both(&f(MediaFeature::Hover(Hover::Hover))), (false, false));
    assert_eq!(
        both(&f(MediaFeature::AnyHover(Hover::Hover))),
        (false, true)
    );
    assert_eq!(both(&f(MediaFeature::AnyHover(Hover::None))), (true, false));
    assert_eq!(
        both(&f(MediaFeature::Pointer(Pointer::Coarse))),
        (true, true)
    );
    assert_eq!(
        both(&f(MediaFeature::AnyPointer(Pointer::Fine))),
        (false, true)
    );
    assert_eq!(
        both(&f(MediaFeature::AnyPointer(Pointer::None))),
        (false, false)
    );
    assert_eq!(
        both(&f(MediaFeature::ReducedTransparency(true))),
        (false, true)
    );
    // `@supports`: what was decoded as known.
    let known = MediaQuery::Supports(vec![Ext::Known(Style::Opacity(0.5))]);
    let unknown = MediaQuery::Supports(vec![Ext::Unknown(vec![200, 1])]);
    assert_eq!(both(&known), (true, true));
    assert_eq!(both(&unknown), (false, false));
    assert!(holds(&MediaQuery::Not(Box::new(unknown)), &phone, 1));
    // A style query is a container's: never the viewport's.
    let style = MediaQuery::Style {
        name: "--x".into(),
        value: None,
    };
    assert_eq!(both(&style), (false, false));
}

// ---------------------------------------------------------------------------------------------
// Conditions: viewport units, the sheet's bits, containers.

#[test]
fn viewport_units_in_conditions_are_of_the_viewport() {
    let f = |f| MediaQuery::Feature(Ext::Known(f));
    let vw = |v| Length {
        value: v,
        unit: css_schema::LengthUnit::Vw,
    };
    let env = Env::new(400.0, 800.0);
    // `min-width: 100vw` holds at any width; 101vw never does.
    assert!(holds(&f(MediaFeature::MinWidth(vw(100.0))), &env, 1));
    assert!(!holds(&f(MediaFeature::MinWidth(vw(101.0))), &env, 1));
    // `em` is `rem` in a condition, and `rem` follows the root font size.
    let big = Env {
        root_font_size: 20.0,
        ..env
    };
    let em = Length {
        value: 20.0,
        unit: css_schema::LengthUnit::Em,
    };
    assert_eq!(
        (
            holds(&f(MediaFeature::MinWidth(em)), &env, 1),
            holds(&f(MediaFeature::MinWidth(em)), &big, 1)
        ),
        (true, true)
    );
    assert!(!holds(
        &f(MediaFeature::MinWidth(Length::rem(21.0))),
        &big,
        1
    ));
}

#[test]
fn media_rules_apply_while_their_condition_holds() {
    let s = css("
        .a { opacity: 0.01 }
        @media (min-width: 500px) { .a { opacity: 0.02 } }
        @media (prefers-color-scheme: dark) { .a { opacity: 0.03 } }
    ");
    let (t, r) = Tree::root("a");
    assert_eq!(applied(&s, &t, r), [1]);
    let wide = Env::new(600.0, 800.0);
    assert_eq!(applied_in(&s, &t, r, &wide), [1, 2]);
    let dark = Env { dark: true, ..wide };
    assert_eq!(applied_in(&s, &t, r, &dark), [1, 2, 3]);
    // The node's match lists the conditions it reads: what an environment change looks at.
    let mut cache = MatchCache::new();
    let m = s.kind_match(&mut cache, BOX, &["a".into()]).unwrap();
    assert_eq!(m.conds, [0, 1]);
}

#[test]
fn container_rules_take_the_nodes_container_bits() {
    let s = css("
        .card { container-type: inline-size; opacity: 0.01 }
        @container (min-width: 300px) { .title { opacity: 0.02 } }
        @container (min-height: 100px) { .title { opacity: 0.03 } }
    ");
    let (mut t, card) = Tree::root("card");
    let title = t.view(card, "title");
    let media = s.condition_bits(&Env::new(400.0, 800.0));
    let mut cache = MatchCache::new();
    let mut m = Matcher::new(&t);
    let nm = s
        .node_match(&mut cache, &mut m, title, true)
        .matched
        .unwrap();
    // Container conditions come after the media ones.
    let media_len = s.stylesheet().media.len() as u16;
    assert_eq!(nm.conds, [media_len, media_len + 1]);
    assert_eq!(
        query_reads_size(&s.stylesheet().containers[0].queries[0].condition),
        (true, false)
    );
    assert_eq!(
        query_reads_size(&s.stylesheet().containers[1].queries[0].condition),
        (false, true)
    );
    // The caller finds the container and gives its facts.
    let env = Env::new(400.0, 800.0);
    let facts = |w: f32| ContainerFacts {
        size: Some((w, 50.0)),
        env: &env,
        font_size: 16.0,
        container_units: (None, None),
        style: None,
    };
    let cbits: Vec<u16> = (0..2u16)
        .filter(|c| s.container_holds(*c, |_| Some(facts(320.0))))
        .collect();
    assert_eq!(cbits, [0]);
    let bits = s.node_bits(&media, &cbits);
    let tags: Vec<u32> = s
        .applying(&nm, &bits, 0, false)
        .into_iter()
        .map(|i| tag(&s, i))
        .collect();
    assert_eq!(tags, [2]);
    // Too narrow, or no container at all: nothing.
    assert!(!s.container_holds(0, |_| Some(facts(200.0))));
    assert!(!s.container_holds(0, |_| None));
    // Before the container's first layout a size feature is false, as CSS's unknown.
    assert!(!s.container_holds(0, |_| Some(ContainerFacts {
        size: None,
        ..facts(0.0)
    })));
}

#[test]
fn container_conditions_resolve_relative_units_against_the_container() {
    // CSS Contain 3 §6: relative units in a container condition are computed against the query
    // container: `em` its font size, `rem` the root's, viewport units the viewport, `cq*` the
    // container's own nearest containers (else the small viewport).
    let s = css("
        @container (min-width: 50vw) { .x { opacity: 0.01 } }
        @container (min-width: 50svw) { .x { opacity: 0.02 } }
        @container (min-height: 50dvh) { .x { opacity: 0.03 } }
        @container (min-width: 10em) { .x { opacity: 0.04 } }
        @container (min-width: 10rem) { .x { opacity: 0.05 } }
        @container (min-width: 50cqw) { .x { opacity: 0.06 } }
    ");
    let env = Env {
        safe_area: Insets {
            left: 100.0,
            right: 100.0,
            ..Insets::default()
        },
        keyboard: Insets {
            bottom: 200.0,
            ..Insets::default()
        },
        ..Env::new(1000.0, 600.0)
    };
    let facts = |w: f32, h: f32, units| ContainerFacts {
        size: Some((w, h)),
        env: &env,
        font_size: 20.0,
        container_units: units,
        style: None,
    };
    let holding = |w: f32, h: f32, units: (Option<f32>, Option<f32>)| -> Vec<u16> {
        (0..6u16)
            .filter(|c| s.container_holds(*c, |_| Some(facts(w, h, units))))
            .collect()
    };
    // 50vw = 500, 50svw = 400 (1000 less the side insets), 50dvh = 200 (600 less the keyboard),
    // 10em = 200 (the container's 20 pt), 10rem = 160, 50cqw = 400 (the small viewport, no
    // container above).
    assert_eq!(holding(399.0, 199.0, (None, None)), [3, 4]);
    assert_eq!(holding(400.0, 200.0, (None, None)), [1, 2, 3, 4, 5]);
    assert_eq!(holding(500.0, 0.0, (None, None)), [0, 1, 3, 4, 5]);
    // With a container above 600 wide, 50cqw is 300.
    assert_eq!(holding(300.0, 0.0, (Some(600.0), None)), [3, 4, 5]);
}

#[test]
fn container_style_queries_ask_the_caller() {
    let s = css("@container style(--dense: yes) { .x { opacity: 0.01 } }");
    let yes = |name: &str, v: Option<&[css_schema::Component]>| {
        name == "--dense" && v.is_some_and(|v| v == [css_schema::Component::Ident("yes".into())])
    };
    let env = Env::new(400.0, 800.0);
    let facts = |style| ContainerFacts {
        size: None,
        env: &env,
        font_size: 16.0,
        container_units: (None, None),
        style,
    };
    assert!(s.container_holds(0, |_| Some(facts(Some(&yes)))));
    assert!(!s.container_holds(0, |_| Some(facts(None))));
}

// ---------------------------------------------------------------------------------------------
// Indexes and caches.

#[test]
fn simple_rules_are_matched_once_per_kind() {
    let s = css("
        .a { opacity: 0.01 }
        .b.a { opacity: 0.02 }
        View { opacity: 0.03 }
        Text { opacity: 0.04 }
        * { opacity: 0.05 }
        :root { opacity: 0.06 }
    ");
    assert!(s.complex().is_empty());
    let mut t = Tree::default();
    let r = t.add(None, BOX, "a b");
    let x = t.add(Some(r), BOX, "b a");
    let y = t.add(Some(r), TEXT, "a");
    // By cascade order: `*` and `:root`… `:root` is a pseudo-class (0,1,0) like `.a`.
    assert_eq!(applied(&s, &t, r), [5, 3, 1, 6, 2]);
    assert_eq!(applied(&s, &t, x), [5, 3, 1, 2]);
    assert_eq!(applied(&s, &t, y), [5, 4, 1]);
    // One kind matched once, whatever the order of its classes.
    let mut cache = MatchCache::new();
    let one = s
        .kind_match(&mut cache, BOX, &["a".into(), "b".into()])
        .unwrap();
    let two = s
        .kind_match(&mut cache, BOX, &["b".into(), "a".into(), "a".into()])
        .unwrap();
    assert!(std::sync::Arc::ptr_eq(&one, &two));
    assert_eq!(cache.stats.kind_matchings, 1);
    assert!(one.root);
    assert!(s.names_class("b") && !s.names_class("c"));
}

#[test]
fn nodes_with_the_same_rules_share_one_match() {
    let s = css(".list .row { opacity: 0.01 } .row { opacity: 0.02 }");
    let (mut t, list) = Tree::root("list");
    let rows: Vec<usize> = (0..3).map(|_| t.view(list, "row")).collect();
    let mut cache = MatchCache::new();
    let mut m = Matcher::new(&t);
    let got: Vec<_> = rows
        .iter()
        .map(|r| s.node_match(&mut cache, &mut m, *r, true).matched.unwrap())
        .collect();
    assert!(got.windows(2).all(|w| std::sync::Arc::ptr_eq(&w[0], &w[1])));
    assert_eq!(cache.stats.kind_matchings, 1);
    assert_eq!(cache.stats.node_matchings, 3);
}

#[test]
fn the_ancestor_bloom_filter_skips_rules_without_matching() {
    let s = css(".nowhere .x { opacity: 0.01 } .list .x { opacity: 0.02 }");
    let (mut t, list) = Tree::root("list");
    let x = t.view(list, "x");
    let mut m = Matcher::new(&t);
    let (rules, _) = s.complex().matching(s.stylesheet(), &mut m, x, true);
    assert_eq!(rules.iter().map(|i| tag(&s, *i)).collect::<Vec<_>>(), [2]);
    // `.nowhere` is in no ancestor: the bloom filter skipped the first rule. The second took
    // two compound checks.
    assert_eq!(m.visits, 2);
}

#[test]
fn the_ancestor_bloom_filter_sees_past_sibling_combinators() {
    // A compound joined by `>` or a descendant combinator is an ancestor of the subject even
    // left of a sibling combinator: `.on` is a sibling, `.nowhere` / `.list` its parent.
    let s = css("
        .nowhere > .on ~ * { opacity: 0.01 }
        .list > .on ~ * { opacity: 0.02 }
        .list .on + .row .x { opacity: 0.03 }
    ");
    let (mut t, list) = Tree::root("list");
    let on = t.view(list, "on");
    let row = t.view(list, "row");
    let x = t.view(row, "x");
    let _ = on;
    let mut m = Matcher::new(&t);
    let (rules, _) = s.complex().matching(s.stylesheet(), &mut m, row, true);
    assert_eq!(rules.iter().map(|i| tag(&s, *i)).collect::<Vec<_>>(), [2]);
    // The first rule never ran: `.nowhere` is above no node. The second: the subject, `.on`,
    // `.list`. The third is indexed by `.x`.
    assert_eq!(m.visits, 3);
    // An ancestor's sibling: `.on` is before `.row`, which holds `.x`.
    assert_eq!(applied(&s, &t, x), [3]);
}

#[test]
fn bloom_bits_spread_over_the_whole_filter() {
    let mut seen_first = [0u64; 4];
    let mut seen_second = [0u64; 4];
    for i in 0..2000 {
        let ((w1, b1), (w2, b2)) = crate::sheet::bloom_bits(crate::sheet::class_key(&format!("c{i}")));
        seen_first[w1] |= b1;
        seen_second[w2] |= b2;
    }
    let set1: u32 = seen_first.iter().map(|w| w.count_ones()).sum();
    let set2: u32 = seen_second.iter().map(|w| w.count_ones()).sum();
    assert!(set1 > 200, "first bit: {set1} of 256 bits reachable");
    assert!(set2 > 200, "second bit: {set2} of 256 bits reachable");
    // `.bn-col` and `.sl-types` have distinct two-bit signatures.
    let mut bn = [0u64; 4];
    crate::sheet::bloom_add(&mut bn, crate::sheet::class_key("bn-col"));
    let mut sl = [0u64; 4];
    crate::sheet::bloom_add(&mut sl, crate::sheet::class_key("sl-types"));
    assert!((0..4).any(|k| sl[k] & !bn[k] != 0));
}

#[test]
fn is_and_where_selectors_are_indexed_by_class() {
    let s = css("
        :where(.a.b) { opacity: 0.01 }
        :is(.x, .y.z) { opacity: 0.02 }
        :is(.p, .q):where(.c) { opacity: 0.03 }
        :is(.m, *) { opacity: 0.04 }
        :is(.par > .kid, .alt) { opacity: 0.05 }
    ");
    assert!(s.complex().other.len() == 1, "only `:is(.m, *)` falls into `other`");
    assert!(s.complex().by_class.contains_key("a") || s.complex().by_class.contains_key("b"));
    assert!(s.complex().by_class.contains_key("x"));
    assert!(s.complex().by_class.contains_key("c"));
    assert!(s.complex().by_class.contains_key("kid"));
    assert!(s.complex().by_class.contains_key("alt"));

    let (mut t, root) = Tree::root("par");
    let ab = t.view(root, "a b");
    let yz = t.view(root, "y z");
    let qc = t.view(root, "q c");
    let kid = t.view(root, "kid");
    let alt = t.view(root, "alt");
    let plain = t.view(root, "plain");
    assert_eq!(applied(&s, &t, ab), [1, 4]);
    assert_eq!(applied(&s, &t, yz), [4, 2]);
    assert_eq!(applied(&s, &t, qc), [3, 4]);
    assert_eq!(applied(&s, &t, kid), [4, 5]);
    assert_eq!(applied(&s, &t, alt), [4, 5]);
    assert_eq!(applied(&s, &t, plain), [4]);
}

#[test]
fn child_combinator_checks_parent_before_subject_pseudo() {
    // `.sl-types > View:last-of-type` under a `.bn-col` parent must reject the parent before
    // querying `position(n)` (which would populate `Siblings`).
    let s = css(".sl-types > View:last-of-type { opacity: 0.01 }");
    let (mut t, root) = Tree::root("bn-col");
    t.siblings = Some(Siblings::default());
    let child = t.view(root, "");
    let mut m = Matcher::new(&t);
    let (rules, _) = s.complex().matching(s.stylesheet(), &mut m, child, true);
    assert!(rules.is_empty());
    // Even if we bypass the bloom filter and invoke `fits` directly, parent check runs before
    // `:last-of-type`, so `Siblings` stays empty.
    assert!(!m.fits(&s.stylesheet().rules[0].selector, child));
    assert!(t.siblings.as_ref().unwrap().is_empty());
}

#[test]
fn stylesheets_load_from_the_compilers_bytes() {
    let compiled = css_compiler::compile(&[("t.css", ".a { opacity: 0.5 }")]).unwrap();
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    let (s, diag) = Sheet::from_bytes(&bytes).unwrap();
    assert!(diag.is_empty());
    assert_eq!(s.stylesheet().rules.len(), 1);
    let err = Sheet::from_bytes(&[0xff, 0xff, 0xff]).unwrap_err();
    assert_eq!(err.kind, DiagKind::Undecodable);
}

// ---------------------------------------------------------------------------------------------
// Combinators and structure.

#[test]
fn combinators() {
    let s = css("
        .list .t { opacity: 0.01 }
        .row > .t { opacity: 0.02 }
        .a + .t { opacity: 0.03 }
        .a ~ .t { opacity: 0.04 }
        .list > .t { opacity: 0.05 }
    ");
    let (mut t, list) = Tree::root("list");
    let row = t.view(list, "row");
    let a = t.view(row, "a");
    let mid = t.view(row, "t");
    let last = t.view(row, "t");
    let _ = a;
    assert_eq!(applied(&s, &t, mid), [1, 2, 3, 4]);
    assert_eq!(applied(&s, &t, last), [1, 2, 4]);
    let direct = t.view(list, "t");
    assert_eq!(applied(&s, &t, direct), [1, 5]);
}

#[test]
fn strings_between_spans_are_no_elements() {
    let s = css(".a + * { opacity: 0.01 } *:first-child { opacity: 0.02 }");
    let mut t = Tree::default();
    let text = t.add(None, TEXT, "");
    let s1 = t.add(Some(text), SPAN, "a");
    let string = t.add(Some(text), SPAN, "");
    t.nodes[string].text = true;
    let s2 = t.add(Some(text), SPAN, "");
    let _ = s1;
    // `+` passes over the string; `*` never takes it.
    assert_eq!(applied(&s, &t, s2), [1]);
    assert_eq!(applied(&s, &t, string), Vec::<u32>::new());
    assert_eq!(t.position(s2).index, 2);
}

#[test]
fn structural_pseudo_classes() {
    let s = css("
        .i:first-child { opacity: 0.01 }
        .i:last-child { opacity: 0.02 }
        .i:only-child { opacity: 0.03 }
        .i:nth-child(2n+1) { opacity: 0.04 }
        .i:nth-last-child(1) { opacity: 0.05 }
        Text:first-of-type { opacity: 0.06 }
        Text:last-of-type { opacity: 0.07 }
        Text:nth-of-type(2) { opacity: 0.08 }
        .i:empty { opacity: 0.09 }
    ");
    for cached in [false, true] {
        let mut t = Tree {
            siblings: cached.then(Siblings::new),
            ..Tree::default()
        };
        let r = t.add(None, BOX, "");
        let k: Vec<usize> = [BOX, TEXT, BOX, TEXT, TEXT]
            .iter()
            .map(|c| t.add(Some(r), *c, "i"))
            .collect();
        let child = t.add(Some(k[2]), BOX, "i");
        t.nodes[k[3]].has_text = true;
        assert_eq!(applied(&s, &t, k[0]), [1, 4, 9], "cached {cached}");
        assert_eq!(applied(&s, &t, k[1]), [6, 9]);
        // Has a child: not empty.
        assert_eq!(applied(&s, &t, k[2]), [4]);
        // Has text: not empty.
        assert_eq!(applied(&s, &t, k[3]), [8]);
        // `Text:…` (specificity 0,1,1) before `.i:…` (0,2,0).
        assert_eq!(applied(&s, &t, k[4]), [7, 2, 4, 5, 9]);
        assert_eq!(applied(&s, &t, child), [1, 2, 3, 4, 5, 9]);
    }
}

#[test]
fn the_sibling_cache_answers_as_a_scan_and_follows_changes() {
    let mut t = Tree {
        siblings: Some(Siblings::new()),
        ..Tree::default()
    };
    let r = t.add(None, BOX, "");
    let kids: Vec<usize> = (0..50).map(|_| t.add(Some(r), BOX, "")).collect();
    for k in &kids {
        assert_eq!(t.position(*k), scan_position(&t, *k));
    }
    // One pass over the list for the whole cached run: 50 steps (the scans above are counted
    // too, so compare a second run).
    t.steps.set(0);
    for k in &kids {
        let _ = t.position(*k);
    }
    assert_eq!(t.steps.get(), 0);
    // A new child: `add` forgets the parent's index.
    let late = t.add(Some(r), TEXT, "");
    assert_eq!(t.position(late).index, 51);
    assert_eq!(t.position(kids[0]).count, 51);
}

#[test]
fn nth_child_of_a_selector_counts_only_its_matches() {
    let s = css("
        .i:nth-child(2 of .on) { opacity: 0.01 }
        .i:nth-last-child(1 of .on) { opacity: 0.02 }
        .i:nth-child(1 of :disabled) { opacity: 0.03 }
    ");
    let (mut t, r) = Tree::root("");
    let k: Vec<usize> = ["i", "i on", "i", "i on", "i on"]
        .iter()
        .map(|c| t.view(r, c))
        .collect();
    assert_eq!(applied(&s, &t, k[1]), Vec::<u32>::new());
    assert_eq!(applied(&s, &t, k[3]), [1]);
    assert_eq!(applied(&s, &t, k[4]), [2]);
    assert_eq!(applied(&s, &t, k[0]), Vec::<u32>::new());
    // States inside `of S`: the first disabled sibling.
    t.set(k[2], State::DISABLED);
    t.set(k[4], State::DISABLED);
    assert_eq!(applied(&s, &t, k[2]), [3]);
    assert_eq!(applied(&s, &t, k[4]), [2]);
    // `of S` reads the node and its siblings.
    let st = s.complex().states;
    assert_eq!(st.own & State::DISABLED, State::DISABLED);
    assert_eq!(st.other & State::DISABLED, State::DISABLED);
}

#[test]
fn has_with_relative_selectors() {
    let s = css("
        .card:has(.badge) { opacity: 0.01 }
        .card:has(> .badge) { opacity: 0.02 }
        .card:has(+ .card) { opacity: 0.03 }
        .card:has(~ .end) { opacity: 0.04 }
        .card:has(.row > .badge) { opacity: 0.05 }
        .card:not(:has(.badge)) { opacity: 0.06 }
    ");
    let (mut t, r) = Tree::root("");
    let c1 = t.view(r, "card");
    let row = t.view(c1, "row");
    t.view(row, "badge");
    let c2 = t.view(r, "card");
    t.view(c2, "badge");
    let c3 = t.view(r, "card");
    t.view(r, "end");
    assert_eq!(applied(&s, &t, c1), [1, 3, 4, 5]);
    assert_eq!(applied(&s, &t, c2), [1, 2, 3, 4]);
    assert_eq!(applied(&s, &t, c3), [4, 6]);
    let ix = s.complex();
    assert!(ix.reads_children);
    // The relative combinator of `:has(+ .card)` / `:has(~ .end)` does not
    // make the sheet `structural` (see the note on `ComplexIndex::structural`).
    assert!(!ix.structural);
    // `:has()` reads what comes after the node: late.
    let mut m = Matcher::new(&t);
    let mut cache = MatchCache::new();
    let early = s.node_match(&mut cache, &mut m, c1, false);
    assert!(early.matched.is_none() && early.later);
}

#[test]
fn reader_compounds_are_indexed_and_matched() {
    let s = css(".a:has(.b) .c { opacity: 0.01 } .d .c { opacity: 0.02 }");
    assert_eq!(s.complex().readers, [(0, 0)]);
    let (mut t, a) = Tree::root("a");
    let b = t.view(a, "b");
    let c = t.view(a, "c");
    let mut m = Matcher::new(&t);
    let bits = m.reader_bits(s.stylesheet(), &s.complex().readers, a);
    assert_eq!(&*bits, &[1]);
    let bits = m.reader_bits(s.stylesheet(), &s.complex().readers, b);
    assert_eq!(&*bits, &[0]);
    assert_eq!(applied(&s, &t, c), [1]);
}

// ---------------------------------------------------------------------------------------------
// States.

#[test]
fn subject_states_are_left_to_applying() {
    let s =
        css(".btn { opacity: 0.01 } .btn:active { opacity: 0.02 } .btn:disabled { opacity: 0.03 }");
    let (mut t, b) = Tree::root("btn");
    let mut cache = MatchCache::new();
    let m = s.kind_match(&mut cache, BOX, &["btn".into()]).unwrap();
    // One match for every state: its rules, and the states they name.
    assert_eq!(m.rules.len(), 3);
    assert_eq!(m.states, State::PRESSED | State::DISABLED);
    let tags = |states| -> Vec<u32> {
        s.applying(&m, &[], states, true)
            .into_iter()
            .map(|i| tag(&s, i))
            .collect()
    };
    assert_eq!(tags(0), [1]);
    assert_eq!(tags(State::PRESSED), [1, 2]);
    assert_eq!(
        tags(State::PRESSED | State::DISABLED | State::HOVER),
        [1, 2, 3]
    );
    // And through the tree.
    t.set(b, State::DISABLED);
    assert_eq!(applied(&s, &t, b), [1, 3]);
    // Subject states read nothing else.
    assert_eq!(s.complex().states, StateReads::default());
}

#[test]
fn states_match_on_any_compound() {
    let s = css("
        .group:hover .x { opacity: 0.01 }
        .a:disabled + .b { opacity: 0.02 }
        .field:focus-within > .label { opacity: 0.03 }
        .x:not(:active) { opacity: 0.04 }
        .x:is(:hover, :focus) { opacity: 0.05 }
    ");
    let (mut t, g) = Tree::root("group");
    let x = t.view(g, "x");
    let a = t.view(g, "a");
    let b = t.view(g, "b");
    let field = t.view(g, "field");
    let label = t.view(field, "label");
    assert_eq!(applied(&s, &t, x), [4]);
    assert_eq!(applied(&s, &t, b), Vec::<u32>::new());
    assert_eq!(applied(&s, &t, label), Vec::<u32>::new());
    t.set(g, State::HOVER);
    t.set(a, State::DISABLED);
    t.set(field, State::FOCUS_WITHIN);
    // `.x:not(:active)` (0,2,0) before `.group:hover .x` (0,3,0).
    assert_eq!(applied(&s, &t, x), [4, 1]);
    assert_eq!(applied(&s, &t, b), [2]);
    assert_eq!(applied(&s, &t, label), [3]);
    // States inside the subject's lists.
    t.set(x, State::PRESSED | State::FOCUSED);
    assert_eq!(applied(&s, &t, x), [5, 1]);
    // What a change of each bit invalidates.
    let st = s.complex().states;
    assert_eq!(st.own, State::PRESSED | State::HOVER | State::FOCUSED);
    assert_eq!(
        st.other,
        State::HOVER | State::DISABLED | State::FOCUS_WITHIN
    );
    assert_eq!(st.has, 0);
}

#[test]
fn states_inside_has() {
    let s = css(".card:has(.input:focus) { opacity: 0.01 } .card:has(:disabled) { opacity: 0.02 }");
    let (mut t, card) = Tree::root("card");
    let input = t.view(card, "input");
    assert_eq!(applied(&s, &t, card), Vec::<u32>::new());
    t.set(input, State::FOCUSED);
    assert_eq!(applied(&s, &t, card), [1]);
    t.set(input, State::DISABLED);
    assert_eq!(applied(&s, &t, card), [2]);
    assert_eq!(s.complex().states.has, State::FOCUSED | State::DISABLED);
}

#[test]
fn focus_within_is_the_hosts_bit() {
    let s = css(".form:focus-within { opacity: 0.01 } .form:focus-within .hint { opacity: 0.02 }");
    let (mut t, form) = Tree::root("form");
    let hint = t.view(form, "hint");
    let input = t.view(form, "");
    // The focus is on a child, but the host has not set the bit: nothing.
    t.set(input, State::FOCUSED);
    assert_eq!(applied(&s, &t, form), Vec::<u32>::new());
    assert_eq!(applied(&s, &t, hint), Vec::<u32>::new());
    t.set(form, State::FOCUS_WITHIN);
    assert_eq!(applied(&s, &t, form), [1]);
    assert_eq!(applied(&s, &t, hint), [2]);
}

// ---------------------------------------------------------------------------------------------
// Cascade order.

#[test]
fn rules_come_in_cascade_order() {
    let s = css("
        @layer base, theme;
        .a.b { opacity: 0.01 }
        @layer theme { .a { opacity: 0.02 } }
        @layer base { .a.b.c { opacity: 0.03 } }
        .a { opacity: 0.04 }
        @layer theme { .b { opacity: 0.05 } }
        :where(.a) { opacity: 0.06 }
    ");
    let (t, r) = Tree::root("a b c");
    // `base` below `theme` below unlayered; in a layer by specificity, then source order.
    assert_eq!(applied(&s, &t, r), [3, 2, 5, 6, 4, 1]);
    let key = |tg: u32| {
        let i = (0..s.stylesheet().rules.len() as u32)
            .find(|i| tag(&s, *i) == tg)
            .unwrap();
        s.cascade_key(i)
    };
    assert_eq!(key(1).0, u32::MAX);
    assert!(key(3).0 < key(2).0);
}

#[test]
fn important_rules_are_carried_in_the_same_order() {
    let s = css("
        @layer base { .a { opacity: 0.01 !important; color: red } }
        .a { opacity: 0.02 !important }
        .a { opacity: 0.03 }
    ");
    let rules = &s.stylesheet().rules;
    // The base rule is two: its normal declarations, then its important ones.
    assert_eq!(
        rules.iter().map(|r| r.important).collect::<Vec<_>>(),
        [false, true, true, false]
    );
    let (t, r) = Tree::root("a");
    let mut cache = MatchCache::new();
    let got = s.match_node(&mut cache, &t, r, &[]);
    // Plain cascade-key order, important or not: layer, specificity, source.
    assert_eq!(got, [0, 1, 2, 3]);
    let m = s.kind_match(&mut cache, BOX, &["a".into()]).unwrap();
    assert!(m.important);
}

#[test]
fn classes_read_on_other_nodes() {
    let s = css("
        .a { opacity: 0.01 }
        .b .c { opacity: 0.02 }
        .d ~ .e { opacity: 0.03 }
        .f:has(.g) { opacity: 0.04 }
        .h:not(.i) { opacity: 0.05 }
        :nth-child(2 of .j) { opacity: 0.06 }
    ");
    let others = ["b", "d", "g", "i", "j"];
    for c in ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"] {
        assert_eq!(s.class_read_by_others(c), others.contains(&c), "{c}");
    }
}

#[test]
fn states_a_kind_of_node_can_need() {
    let s = css("
        .btn:active { opacity: 0.01 }
        .group:hover .x { opacity: 0.02 }
        .card:not(:active) { opacity: 0.03 }
        .plain { opacity: 0.04 }
    ");
    let classes = |c: &[&str]| c.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let pressed = State::PRESSED;
    let hover = State::HOVER;
    assert_eq!(s.states_of(BOX, &classes(&["btn", "big"])), pressed);
    assert_eq!(s.states_of(BOX, &classes(&["group"])), hover);
    // `.x` itself reads no state; `:not(:active)` reads it on a `.card`.
    assert_eq!(s.states_of(BOX, &classes(&["x"])), 0);
    assert_eq!(s.states_of(BOX, &classes(&["card"])), pressed);
    assert_eq!(s.states_of(BOX, &classes(&["plain"])), 0);
    // A state in `:has()` is read on other nodes: any node could be one.
    let s = css(".a:has(:hover) { opacity: 0.01 }");
    assert_eq!(s.states_of(BOX, &[]), hover);
    let s = css(".btn:active { opacity: 0.01 } .group:hover .x { opacity: 0.02 }");
    assert_eq!(s.states_of(BOX, &classes(&["x"])), 0);
    assert_eq!(s.states_of(BOX, &[]), 0);
}

#[test]
fn a_state_beside_is_or_where_needs_the_classes_inside() {
    let classes = |c: &[&str]| c.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let pressed = State::PRESSED;
    let hover = State::HOVER;
    // Tailwind 4's `group-active:` variant: the `.group` whose `:active` it reads is inside `:where()`. Before, the
    // compound `:where(.group):active` counted as one with no class, so every node read `:active` (and got a touch
    // observer in the app).
    let s = css(r"
        .group-active\:w-full:is(:where(.group):active *) { opacity: 0.01 }
        :is(.a, .b):hover { opacity: 0.02 }
        :where(.c .d):active { opacity: 0.03 }
        .e:not(.f):active { opacity: 0.04 }
    ");
    assert_eq!(s.states_of(BOX, &[]), 0);
    assert_eq!(s.states_of(BOX, &classes(&["bn-card"])), 0);
    assert_eq!(s.states_of(BOX, &classes(&["group-active:w-full"])), 0);
    assert_eq!(s.states_of(BOX, &classes(&["group"])), pressed);
    assert_eq!(s.states_of(BOX, &classes(&["a"])), hover);
    assert_eq!(s.states_of(BOX, &classes(&["b", "x"])), hover);
    // The subject of `.c .d` is the `.d`.
    assert_eq!(s.states_of(BOX, &classes(&["d"])), pressed);
    assert_eq!(s.states_of(BOX, &classes(&["c"])), 0);
    // A class inside `:not()` is not needed; the compound's own are.
    assert_eq!(s.states_of(BOX, &classes(&["e"])), pressed);
    assert_eq!(s.states_of(BOX, &classes(&["f"])), 0);
    // An alternative without a class of its own can be any node.
    let s = css(":is(.a, *):hover { opacity: 0.01 }");
    assert_eq!(s.states_of(BOX, &[]), hover);
    // Two lists: every pair of alternatives.
    let s = css(":is(.a, .b):where(.c, .d):active { opacity: 0.01 }");
    assert_eq!(s.states_of(BOX, &classes(&["a", "d"])), pressed);
    assert_eq!(s.states_of(BOX, &classes(&["b", "c"])), pressed);
    assert_eq!(s.states_of(BOX, &classes(&["a", "b"])), 0);
}

#[test]
fn match_node_into_reports_whole_match_id_or_subset() {
    let s = css("
        .card { opacity: 0.01 }
        .card:hover { opacity: 0.02 }
        .plain { opacity: 0.03 }
    ");
    let (mut t, r) = Tree::root("");
    let c1 = t.view(r, "card");
    let c2 = t.view(r, "card");
    t.set(c2, State::HOVER);
    let p1 = t.view(r, "plain");
    let p2 = t.view(r, "plain unused");
    let empty = t.view(r, "nope");

    let mut cache = MatchCache::new();
    let mut buf = Vec::new();

    // Unmatched node: empty output, whole id 0.
    assert_eq!(s.match_node_into(&mut cache, &t, empty, &[], &mut buf), Some(0));
    assert!(buf.is_empty());

    // `.plain` and `.plain.unused` match the same rule set and share one non-zero id.
    let id_p1 = s.match_node_into(&mut cache, &t, p1, &[], &mut buf);
    assert!(id_p1.is_some_and(|id| id > 0));
    assert_eq!(buf.len(), 1);
    let id_p2 = s.match_node_into(&mut cache, &t, p2, &[], &mut buf);
    assert_eq!(id_p1, id_p2);
    assert_eq!(buf.len(), 1);

    // `.card` without :hover gets a proper subset -> None.
    assert_eq!(s.match_node_into(&mut cache, &t, c1, &[], &mut buf), None);
    assert_eq!(buf.len(), 1);

    // `.card` with :hover keeps every rule -> Some(id) distinct from `.plain`.
    let id_c2 = s.match_node_into(&mut cache, &t, c2, &[], &mut buf);
    assert!(id_c2.is_some_and(|id| id > 0));
    assert_ne!(id_c2, id_p1);
    assert_eq!(buf.len(), 2);
}

#[test]
fn kind_match_by_id_reuses_one_entry_and_same_arc() {
    let s = css(".a { opacity: 0.01 } .b { opacity: 0.02 }");
    let mut cache = MatchCache::new();
    let ab = vec!["a".to_string(), "b".to_string()];
    let ba = vec!["b".to_string(), "a".to_string(), "a".to_string()];
    let none = vec!["unmatched".to_string()];

    // First node populates both `kinds` and `by_kind_id[1]`.
    let first = s.kind_match_by_id(&mut cache, 1, BOX, &ab).unwrap();
    assert_eq!(cache.stats.kind_matchings, 1);

    // Second node with the same kind_id hits `by_kind_id` without matching again and shares Arc.
    let second = s.kind_match_by_id(&mut cache, 1, BOX, &ab).unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &second));
    assert_eq!(cache.stats.kind_matchings, 1);

    // Another kind_id with the same classes (unsorted/duplicated) hits `kinds` and shares Arc.
    let alias = s.kind_match_by_id(&mut cache, 2, BOX, &ba).unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &alias));
    assert_eq!(cache.stats.kind_matchings, 1);

    // An unmatched kind is also cached in `by_kind_id` without matching again.
    assert!(s.kind_match_by_id(&mut cache, 3, BOX, &none).is_none());
    assert_eq!(cache.stats.kind_matchings, 2);
    assert!(s.kind_match_by_id(&mut cache, 3, BOX, &none).is_none());
    assert_eq!(cache.stats.kind_matchings, 2);
}

#[test]
fn appended_extends_sibling_index_without_rebuilding() {
    let mut t = Tree {
        siblings: Some(Siblings::new()),
        ..Tree::default()
    };
    let r = t.add(None, BOX, "");
    let mut kids: Vec<usize> = (0..50)
        .map(|i| t.add(Some(r), if i % 3 == 0 { TEXT } else { BOX }, ""))
        .collect();
    // Build the index once.
    for &k in &kids {
        let _ = t.position(k);
    }

    // Append a child without `forget`, signalling `appended` instead.
    let push_appended = |t: &mut Tree, component: ComponentId| -> usize {
        let id = t.nodes.len();
        t.nodes.push(N {
            component,
            classes: Vec::new(),
            attrs: Vec::new(),
            parent: Some(r),
            children: Vec::new(),
            states: 0,
            text: false,
            has_text: false,
        });
        t.nodes[r].children.push(id);
        t.siblings.as_ref().unwrap().appended(r);
        id
    };

    t.steps.set(0);
    let late = push_appended(&mut t, TEXT);
    kids.push(late);
    // Extending indexes only the 1 appended child.
    let pos_late = t.position(late);
    assert_eq!(t.steps.get(), 1);
    assert_eq!(pos_late.index, 51);
    assert_eq!(t.position(kids[0]).count, 51);
    assert_eq!(t.steps.get(), 1);

    // Second walk over every child costs 0 steps.
    t.steps.set(0);
    let cached: Vec<Position> = kids.iter().map(|&k| t.position(k)).collect();
    assert_eq!(t.steps.get(), 0);
    for (&k, got) in kids.iter().zip(cached) {
        assert_eq!(got, scan_position(&t, k));
    }

    // Multiple appends before the next query extend once for the tail only.
    for i in 0..5 {
        let c = push_appended(&mut t, if i % 2 == 0 { BOX } else { TEXT });
        kids.push(c);
    }
    t.steps.set(0);
    let cached: Vec<Position> = kids.iter().map(|&k| t.position(k)).collect();
    assert_eq!(t.steps.get(), 5);
    for (&k, got) in kids.iter().zip(cached) {
        assert_eq!(got, scan_position(&t, k));
    }

    // Second walk after multi-append costs 0 steps.
    t.steps.set(0);
    for &k in &kids {
        let _ = t.position(k);
    }
    assert_eq!(t.steps.get(), 0);

    // Middle insert and removal with `forget` match `scan_position`.
    let mid = t.nodes.len();
    t.nodes.push(N {
        component: BOX,
        classes: Vec::new(),
        attrs: Vec::new(),
        parent: Some(r),
        children: Vec::new(),
        states: 0,
        text: false,
        has_text: false,
    });
    t.nodes[r].children.insert(10, mid);
    kids.insert(10, mid);
    t.siblings.as_ref().unwrap().forget(r);
    for &k in &kids {
        assert_eq!(t.position(k), scan_position(&t, k));
    }

    let removed = t.nodes[r].children.remove(20);
    kids.remove(20);
    t.nodes[removed].parent = None;
    t.siblings.as_ref().unwrap().forget(r);
    for &k in &kids {
        assert_eq!(t.position(k), scan_position(&t, k));
    }
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a sibling index outlived its list")]
fn unannounced_append_still_triggers_stale_debug_assert() {
    let mut t = Tree {
        siblings: Some(Siblings::new()),
        ..Tree::default()
    };
    let r = t.add(None, BOX, "");
    let a = t.add(Some(r), BOX, "");
    let _ = t.position(a);
    let b = t.nodes.len();
    t.nodes.push(N {
        component: BOX,
        classes: Vec::new(),
        attrs: Vec::new(),
        parent: Some(r),
        children: Vec::new(),
        states: 0,
        text: false,
        has_text: false,
    });
    t.nodes[r].children.push(b);
    let _ = t.position(b);
}

#[test]
fn dir_ltr_matches_with_pseudo_specificity_and_beats_plain_class() {
    let s = css("
        .a:dir(ltr) { opacity: 0.01 }
        .a { opacity: 0.02 }
    ");
    let (t, r) = Tree::root("a");
    // `.a` has specificity (1, 0), `.a:dir(ltr)` has (2, 0), so `.a:dir(ltr)` wins in cascade order.
    assert_eq!(applied(&s, &t, r), [2, 1]);
}

#[test]
fn role_attribute_matches_and_indexes_ancestors() {
    let s = css("
        [role=\"button\"] { opacity: 0.01 }
        [role=\"tablist\"] [role=\"tab\"] { opacity: 0.02 }
    ");
    assert!(s.attribute_read_by_others("role"));
    let (mut t, root) = Tree::root("");
    let list = t.view(root, "");
    let tab = t.view(list, "");
    let btn = t.view(root, "");
    t.set_attr(list, "role", "tablist");
    t.set_attr(tab, "role", "tab");
    t.set_attr(btn, "role", "button");
    assert_eq!(applied(&s, &t, btn), [1]);
    assert_eq!(applied(&s, &t, tab), [2]);
    // Without the tablist ancestor, the descendant rule must not match.
    let lone_tab = t.view(root, "");
    t.set_attr(lone_tab, "role", "tab");
    assert_eq!(applied(&s, &t, lone_tab), Vec::<u32>::new());
}

#[test]
fn dir_pseudo_inherits_overrides_and_invalidates() {
    let s = css("
        .x:dir(ltr) { opacity: 0.01 }
        .x:dir(rtl) { opacity: 0.02 }
        .tw:where(:dir(rtl), [dir=\"rtl\"], [dir=\"rtl\"] *) { opacity: 0.03 }
        .a:dir(rtl) + .b { opacity: 0.04 }
        .host:has(:dir(rtl)) { opacity: 0.05 }
    ");
    assert!(s.attribute_read_by_others("dir"));
    assert!(!s.invalidation().attribute("dir").is_empty());

    let (mut t, root) = Tree::root("");
    let rtl_wrap = t.view(root, "x tw");
    t.set_attr(rtl_wrap, "dir", "rtl");
    let inherited = t.view(rtl_wrap, "x tw");
    let ltr_override = t.view(inherited, "x tw");
    t.set_attr(ltr_override, "dir", "ltr");
    let nested_rtl = t.view(ltr_override, "x");
    t.set_attr(nested_rtl, "dir", "rtl");

    // `:where()` adds 0 specificity, so `.tw:where(...)` (1,0) comes before `.x:dir(...)` (2,0).
    assert_eq!(applied(&s, &t, rtl_wrap), [3, 2]);
    assert_eq!(applied(&s, &t, inherited), [3, 2]);
    // Inside a `[dir="rtl"]` ancestor, `:dir(rtl)` is false on `ltr_override`, while Tailwind's
    // `[dir="rtl"] *` still matches it (just as in Chrome!).
    assert_eq!(applied(&s, &t, ltr_override), [3, 1]);
    assert_eq!(applied(&s, &t, nested_rtl), [2]);

    // Sibling `.a:dir(rtl) + .b` and `:has(:dir(rtl))`.
    let host = t.view(root, "host");
    let a = t.view(host, "a");
    let b = t.view(host, "b");
    assert_eq!(applied(&s, &t, b), Vec::<u32>::new());
    assert_eq!(applied(&s, &t, host), Vec::<u32>::new());
    t.set_attr(a, "dir", "rtl");
    assert_eq!(applied(&s, &t, b), [4]);
    assert_eq!(applied(&s, &t, host), [5]);
}

#[test]
fn sheet_from_owned_matches_sheet_new_diagnostics_and_rules() {
    let empty_rule = || StyleRule {
        selector: Selector::default(),
        decls: Vec::new(),
        custom: Vec::new(),
        media: None,
        container: None,
        layer: None,
        important: false,
        starting: false,
        exit: false,
    };
    let mut raw = StyleSheet::default();
    // Deeply nested media query -> condition 0 replaced by Any([]).
    let mut q = MediaQuery::Feature(Ext::Known(MediaFeature::ReducedMotion(true)));
    for _ in 0..=MAX_MEDIA_DEPTH {
        q = MediaQuery::Not(Box::new(q));
    }
    raw.media.push(q);
    // Valid rule with unsorted duplicate classes and an unknown declaration.
    raw.rules.push(StyleRule {
        selector: Selector {
            subject: Compound {
                classes: vec!["z".into(), "a".into(), "z".into()],
                ..Compound::default()
            },
            rest: Vec::new(),
        },
        decls: vec![Ext::Known(Style::Opacity(0.5)), Ext::Unknown(Vec::new())],
        media: Some(0),
        ..empty_rule()
    });
    // Rule with out-of-range media condition.
    raw.rules.push(StyleRule {
        decls: vec![Ext::Known(Style::Opacity(0.2))],
        media: Some(9),
        ..empty_rule()
    });
    // Rule with out-of-range container condition.
    raw.rules.push(StyleRule {
        decls: vec![Ext::Known(Style::Opacity(0.3))],
        container: Some(4),
        ..empty_rule()
    });

    let (s_ref, d_ref) = Sheet::new(&raw);
    let (s_owned, d_owned) = Sheet::from_owned(raw.clone());
    assert_eq!(d_ref, d_owned);
    assert_eq!(s_ref.stylesheet(), s_owned.stylesheet());
    assert_eq!(d_owned.len(), 4);

    // Over MAX_RULES limit.
    let mut huge = StyleSheet::default();
    huge.rules
        .resize_with(StyleSheet::MAX_RULES + 1, empty_rule);
    let (h_ref, hd_ref) = Sheet::new(&huge);
    let (h_owned, hd_owned) = Sheet::from_owned(huge);
    assert_eq!(hd_ref, hd_owned);
    assert_eq!(h_ref.stylesheet(), h_owned.stylesheet());
}
