//! The oracle of the incremental restyle: after any change to a live tree (states, classes, children), every node's
//! frame and insets must equal those of a tree built afresh in the final state. Random trees, random rules over the
//! selector forms the engine reads, random changes, from a fixed seed; `ORACLE_CASES=<n>` runs more, and a failure
//! prints its seed, stylesheet and steps (`ORACLE_SEED=<seed>` runs that one alone).
//!
//! Each rule sets one length to a value of its own, so which rules apply to a node shows in its frame or insets.

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

const VIEW: u16 = 1;
const CLASSES: &[&str] = &["a", "b", "c", "d"];
/// NUCState bits a host sets.
const PRESSED: u8 = 1;
const FOCUSED: u8 = 2;
const HOVER: u16 = 16;

/// xorshift64*: deterministic, no dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len())]
    }
}

fn class_list(r: &mut Rng) -> String {
    let picked: Vec<&str> = CLASSES.iter().copied().filter(|_| r.chance(40)).collect();
    picked.join(" ")
}

fn simple(r: &mut Rng) -> String {
    let mut s = match r.below(6) {
        0 => "*".to_owned(),
        1 => r.pick(&["[data-s]", "[data-s=x]", "[aria-v~=y]", "[data-s^=x i]", "[disabled]"]).to_string(),
        _ => format!(".{}", r.pick(CLASSES)),
    };
    if r.chance(25) {
        s.push_str(r.pick(&[":active", ":hover", ":focus", ":focus-within", ":enabled", ":disabled", ":read-only"]));
    }
    s
}

fn compound(r: &mut Rng, depth: u32) -> String {
    let mut s = simple(r);
    if r.chance(35) {
        let extra = match r.below(if depth == 0 { 14 } else { 7 }) {
            10 => format!(":is(:where(.{}){} *)", r.pick(CLASSES), r.pick(&[":active", ":hover", "[data-s]", ""])),
            11 => format!(":is(:where(.{}){} {} *)", r.pick(CLASSES), r.pick(&[":focus", "[aria-v~=y]", ""]), r.pick(&["~", "+"])),
            12 => format!(":not({} {})", simple(r), simple(r)),
            13 => format!(":where(.{}.{}){}", r.pick(CLASSES), r.pick(CLASSES), r.pick(&[":active", ":hover"])),
            0 => format!(":not({})", simple(r)),
            1 => format!(":is({}, {})", simple(r), simple(r)),
            2 => ":first-child".to_owned(),
            3 => ":last-child".to_owned(),
            4 => ":nth-child(2n)".to_owned(),
            5 => ":empty".to_owned(),
            6 => format!(":nth-child(odd of {})", simple(r)),
            7 => format!(":has({})", simple(r)),
            8 => format!(":has(> {})", simple(r)),
            _ => format!(":has({} {})", r.pick(&["+", "~"]), simple(r)),
        };
        s.push_str(&extra);
    }
    s
}

fn selector(r: &mut Rng) -> String {
    let mut s = compound(r, 0);
    for _ in 0..r.below(3) {
        let comb = r.pick(&[" ", " > ", " + ", " ~ "]);
        s = format!("{}{comb}{s}", compound(r, 0));
    }
    s
}

const PROPS: &[&str] = &[
    "width",
    "height",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "margin-top",
    "margin-left",
    "min-height",
];

fn stylesheet(r: &mut Rng) -> String {
    let mut css = String::new();
    for i in 0..(2 + r.below(6)) {
        css.push_str(&format!(
            "{} {{ {}: {}px; }}\n",
            selector(r),
            r.pick(PROPS),
            i + 1
        ));
    }
    if r.chance(50) {
        css.push_str(&format!(
            "{} {{ {}: var(--v, 3px); }}\n",
            selector(r),
            r.pick(PROPS)
        ));
    }
    if r.chance(40) {
        css.push_str(&format!(
            "@container style(--v: 11px) {{ {} {{ {}: 17px; }} }}\n",
            selector(r),
            r.pick(PROPS)
        ));
    }
    css
}

/// The tree as the test sees it.
#[derive(Clone, Debug)]
struct M {
    classes: String,
    states: u8,
    flags: u8,
    attrs: Vec<(&'static str, &'static str)>,
    vars: Vec<(&'static str, &'static str)>,
    children: Vec<M>,
}

fn tree(r: &mut Rng, depth: u32) -> M {
    let n = if depth >= 3 { 0 } else { r.below(4) };
    M {
        classes: class_list(r),
        states: 0,
        flags: 0,
        attrs: Vec::new(),
        vars: Vec::new(),
        children: (0..n).map(|_| tree(r, depth + 1)).collect(),
    }
}

/// A path from the root: child indices.
fn paths(m: &M, at: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    out.push(at.clone());
    for (i, c) in m.children.iter().enumerate() {
        at.push(i);
        paths(c, at, out);
        at.pop();
    }
}

fn at_mut<'a>(m: &'a mut M, p: &[usize]) -> &'a mut M {
    p.iter().fold(m, |m, i| &mut m.children[*i])
}

/// The engine's nodes, in the model's shape.
struct E {
    node: *mut Node,
    children: Vec<E>,
}

fn at_e<'a>(e: &'a mut E, p: &[usize]) -> &'a mut E {
    p.iter().fold(e, |e, i| &mut e.children[*i])
}

fn set_class(n: *mut Node, class: &str) {
    unsafe { nuc_node_set_class_name(n, class.as_ptr().cast(), class.len()) };
}

/// Builds the engine's tree of `m` under `parent` (classes first, states once the whole tree is there).
fn build(m: &M) -> E {
    let n = NLCreate(1.0);
    unsafe { nuc_node_set_element(n, VIEW) };
    set_class(n, &m.classes);
    let children: Vec<E> = m.children.iter().map(build).collect();
    for c in &children {
        unsafe { NLAppendChild(n, c.node) };
    }
    E { node: n, children }
}

fn set_attr(n: *mut Node, name: &str, value: Option<&str>) {
    unsafe {
        match value {
            Some(v) => nuc_node_set_attribute(n, name.as_ptr().cast(), name.len(), v.as_ptr().cast(), v.len()),
            None => nuc_node_set_attribute(n, name.as_ptr().cast(), name.len(), std::ptr::null(), 0),
        }
    }
}

fn set_var(n: *mut Node, name: &str, value: Option<&str>) {
    unsafe {
        match value {
            Some(v) => nuc_node_set_var(n, name.as_ptr().cast(), name.len(), v.as_ptr().cast(), v.len()),
            None => nuc_node_set_var(n, name.as_ptr().cast(), name.len(), std::ptr::null(), 0),
        };
    }
}

fn set_states(e: &E, m: &M) {
    if m.states != 0 {
        unsafe { nuc_node_set_states(e.node, m.states) };
    }
    if m.flags != 0 {
        unsafe { nuc_node_set_flags(e.node, m.flags) };
    }
    for (k, v) in &m.attrs {
        set_attr(e.node, k, Some(v));
    }
    for (k, v) in &m.vars {
        set_var(e.node, k, Some(v));
    }
    for (ce, cm) in e.children.iter().zip(&m.children) {
        set_states(ce, cm);
    }
}

fn solve(e: &E) {
    unsafe {
        NLSolve(e.node, 400.0, 2000.0);
        NLApplyLayout(e.node);
    }
}

fn snapshot(e: &E, path: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, [f32; 8])>) {
    let f = unsafe { NLGetFrame(e.node) };
    let i = unsafe { NLGetInsets(e.node) };
    out.push((
        path.clone(),
        [
            f.x, f.y, f.width, f.height, i.top, i.right, i.bottom, i.left,
        ],
    ));
    for (k, c) in e.children.iter().enumerate() {
        path.push(k);
        snapshot(c, path, out);
        path.pop();
    }
}

fn destroy(e: E) {
    for c in e.children {
        destroy(c);
    }
    unsafe { NLDestroy(e.node) };
}

fn load(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(
        unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
        0
    );
}

/// One change of the live tree, applied to the model and the engine; its description.
fn change(r: &mut Rng, m: &mut M, e: &mut E) -> String {
    let mut all = Vec::new();
    paths(m, &mut Vec::new(), &mut all);
    let p = r.pick(&all).clone();
    match r.below(7) {
        6 => {
            let name = *r.pick(&["--v", "--other"]);
            let value = *r.pick(&[None, Some("7px"), Some("11px"), Some("19px")]);
            let node = at_mut(m, &p);
            node.vars.retain(|(k, _)| *k != name);
            if let Some(v) = value {
                node.vars.push((name, v));
            }
            set_var(at_e(e, &p).node, name, value);
            format!("var {p:?} {name} = {value:?}")
        }
        4 => {
            let flags = *r.pick(&[0u8, 1, 3, 2, 8]);
            at_mut(m, &p).flags = flags;
            unsafe { nuc_node_set_flags(at_e(e, &p).node, flags) };
            format!("flags {p:?} = {flags}")
        }
        5 => {
            let name = *r.pick(&["data-s", "aria-v"]);
            let value = r.pick(&[None, Some("x"), Some("xy"), Some("X"), Some("y z")]).clone();
            let node = at_mut(m, &p);
            node.attrs.retain(|(k, _)| *k != name);
            if let Some(v) = value {
                node.attrs.push((name, v));
            }
            set_attr(at_e(e, &p).node, name, value);
            format!("attr {p:?} {name} = {value:?}")
        }
        0 => {
            let bit = *r.pick(&[PRESSED, FOCUSED, HOVER as u8]);
            let node = at_mut(m, &p);
            node.states ^= bit;
            let states = node.states;
            unsafe { nuc_node_set_states(at_e(e, &p).node, states) };
            format!("states {p:?} = {states}")
        }
        1 => {
            let classes = class_list(r);
            at_mut(m, &p).classes = classes.clone();
            set_class(at_e(e, &p).node, &classes);
            format!("class {p:?} = {classes:?}")
        }
        2 if p.len() < 4 => {
            let new = M {
                classes: class_list(r),
                states: 0,
                flags: 0,
                attrs: Vec::new(),
                vars: Vec::new(),
                children: Vec::new(),
            };
            let parent = at_mut(m, &p);
            let at = r.below(parent.children.len() + 1);
            parent.children.insert(at, new.clone());
            let pe = at_e(e, &p);
            let ne = build(&new);
            if at == pe.children.len() {
                unsafe { NLAppendChild(pe.node, ne.node) };
            } else {
                unsafe { NLInsertBefore(pe.node, ne.node, pe.children[at].node) };
            }
            pe.children.insert(at, ne);
            format!("insert {p:?}[{at}] {:?}", new.classes)
        }
        _ if !p.is_empty() => {
            let (last, parent) = p.split_last().unwrap();
            at_mut(m, parent).children.remove(*last);
            let pe = at_e(e, parent);
            let gone = pe.children.remove(*last);
            unsafe { NLRemoveChild(pe.node, gone.node) };
            destroy(gone);
            format!("remove {p:?}")
        }
        _ => "nothing".to_owned(),
    }
}

/// Runs one case; `Err` with what differed.
fn case(seed: u64) -> Result<(), String> {
    let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let css = stylesheet(&mut r);
    load(&css);
    let mut m = tree(&mut r, 0);
    let mut live = build(&m);
    set_states(&live, &m);
    solve(&live);
    let mut steps = Vec::new();
    for _ in 0..(1 + r.below(5)) {
        for _ in 0..(1 + r.below(2)) {
            steps.push(change(&mut r, &mut m, &mut live));
        }
        solve(&live);
        steps.push("solve".to_owned());
        let fresh = build(&m);
        set_states(&fresh, &m);
        solve(&fresh);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        snapshot(&live, &mut Vec::new(), &mut a);
        snapshot(&fresh, &mut Vec::new(), &mut b);
        destroy(fresh);
        if let Some(((p, x), (_, y))) = a.iter().zip(&b).find(|(x, y)| x.1 != y.1) {
            destroy(live);
            return Err(format!(
                "seed {seed}\n--- css\n{css}--- tree (final)\n{m:#?}\n--- steps\n{}\n--- node {p:?}: incremental {x:?}, fresh {y:?}",
                steps.join("\n")
            ));
        }
    }
    destroy(live);
    Ok(())
}

#[test]
fn the_incremental_restyle_equals_a_fresh_one() {
    if let Ok(seed) = std::env::var("ORACLE_SEED") {
        let seed: u64 = seed.parse().unwrap();
        if let Err(e) = case(seed) {
            panic!("{e}");
        }
        return;
    }
    let cases: u64 = std::env::var("ORACLE_CASES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(3000);
    let failures: Vec<String> = (1..=cases).filter_map(|s| case(s).err()).collect();
    if let Some(first) = failures.first() {
        panic!(
            "{} of {cases} cases differ; the first:\n{first}",
            failures.len()
        );
    }
}

/// `:has()` on a compound that is not the subject: a change inside the card reaches its `.title`.
#[test]
fn has_on_an_ancestor_compound_reaches_the_subject() {
    load(".card:has(.on) .title { width: 30px; } .title { width: 10px; height: 10px; }");
    let root = NLCreate(1.0);
    let card = NLCreate(1.0);
    let title = NLCreate(1.0);
    let field = NLCreate(1.0);
    for (n, c) in [(card, "card"), (title, "title"), (field, "field")] {
        unsafe { nuc_node_set_element(n, VIEW) };
        set_class(n, c);
    }
    unsafe {
        NLAppendChild(root, card);
        NLAppendChild(card, title);
        NLAppendChild(card, field);
    }
    let e = E {
        node: root,
        children: Vec::new(),
    };
    solve(&e);
    assert_eq!(unsafe { NLGetFrame(title) }.width, 10.0);
    set_class(field, "field on");
    solve(&e);
    assert_eq!(
        unsafe { NLGetFrame(title) }.width,
        30.0,
        "a class inside the card"
    );
    set_class(field, "field");
    load(".card:has(:focus) .title { width: 30px; } .title { width: 10px; height: 10px; }");
    solve(&e);
    assert_eq!(unsafe { NLGetFrame(title) }.width, 10.0);
    unsafe { nuc_node_set_states(field, FOCUSED) };
    solve(&e);
    assert_eq!(
        unsafe { NLGetFrame(title) }.width,
        30.0,
        "a state inside the card"
    );
}

/// `:has(+ …)` reading a state: the node before the one whose state changed is its anchor.
#[test]
fn has_next_sibling_state_reaches_the_anchor() {
    load(".b:has(+ .a:focus) { height: 2px; }");
    let root = NLCreate(1.0);
    let b = NLCreate(1.0);
    let a = NLCreate(1.0);
    for (n, c) in [(b, "b"), (a, "a")] {
        unsafe { nuc_node_set_element(n, VIEW) };
        set_class(n, c);
    }
    let parent = NLCreate(1.0);
    unsafe {
        NLAppendChild(root, parent);
        NLAppendChild(parent, b);
        NLAppendChild(parent, a);
    }
    let e = E {
        node: root,
        children: Vec::new(),
    };
    solve(&e);
    assert_eq!(unsafe { NLGetFrame(b) }.height, 0.0);
    unsafe { nuc_node_set_states(a, FOCUSED) };
    solve(&e);
    assert_eq!(unsafe { NLGetFrame(b) }.height, 2.0);
}

#[test]
fn role_attribute_matches_invalidates_descendants_and_clears() {
    load(
        "View { width: 5px; height: 10px; }\n\
         [role=\"button\"] { width: 40px; }\n\
         [role=\"tab\"] { width: 10px; }\n\
         [role=\"tablist\"] [role=\"tab\"] { width: 25px; }",
    );
    let root = NLCreate(1.0);
    let list = NLCreate(1.0);
    let tab = NLCreate(1.0);
    let btn = NLCreate(1.0);
    for n in [list, tab, btn] {
        unsafe { nuc_node_set_element(n, VIEW) };
    }
    unsafe {
        NLAppendChild(root, list);
        NLAppendChild(list, tab);
        NLAppendChild(root, btn);
    }
    let e = E {
        node: root,
        children: Vec::new(),
    };
    let set_role = |n: *mut Node, v: Option<&str>| unsafe {
        let name = b"role";
        match v {
            Some(s) => nuc_node_set_attribute(n, name.as_ptr().cast(), name.len(), s.as_ptr().cast(), s.len()),
            None => nuc_node_set_attribute(n, name.as_ptr().cast(), name.len(), std::ptr::null(), 0),
        }
    };

    solve(&e);
    assert_eq!(unsafe { NLGetFrame(btn) }.width, 5.0);
    assert_eq!(unsafe { NLGetFrame(tab) }.width, 5.0);

    set_role(btn, Some("button"));
    set_role(tab, Some("tab"));
    solve(&e);
    assert_eq!(unsafe { NLGetFrame(btn) }.width, 40.0);
    assert_eq!(unsafe { NLGetFrame(tab) }.width, 10.0);

    // Setting role on ancestor invalidates descendant `[role="tablist"] [role="tab"]`.
    set_role(list, Some("tablist"));
    solve(&e);
    assert_eq!(unsafe { NLGetFrame(tab) }.width, 25.0);

    // Clearing role reverts styles on both self and descendant.
    set_role(list, None);
    set_role(btn, None);
    solve(&e);
    assert_eq!(unsafe { NLGetFrame(tab) }.width, 10.0);
    assert_eq!(unsafe { NLGetFrame(btn) }.width, 5.0);
}
