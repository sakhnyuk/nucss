//! The cascade end to end: CSS compiled by the compiler, loaded through the C API, nodes given
//! elements, classes and states through it, laid out, frames read back.

use std::ffi::c_int;

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

const POINT: c_int = 0;
const VIEW: u16 = 1;

fn load(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(
        unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
        0
    );
}

fn view(class: &str) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(n, VIEW);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
    }
    n
}

/// One of NitroUI's own views: no element, no class.
fn plain() -> *mut Node {
    NLCreate(1.0)
}

fn add(parent: *mut Node, children: &[*mut Node]) {
    for c in children {
        unsafe { NLAppendChild(parent, *c) };
    }
}

fn solve(root: *mut Node, w: f32, h: f32) {
    unsafe {
        NLSolve(root, w, h);
        NLApplyLayout(root);
    }
}

fn frame(n: *mut Node) -> [f32; 4] {
    let f = unsafe { NLGetFrame(n) };
    [f.x, f.y, f.width, f.height]
}

fn insets(n: *mut Node) -> [f32; 4] {
    let i = unsafe { NLGetInsets(n) };
    [i.top, i.right, i.bottom, i.left]
}

#[test]
fn calc_size_auto_flex_row_follows_alignment_and_resize() {
    load(
        ".row { display: flex } .start { align-items: flex-start }
         .item { width: 70px; height: calc-size(auto, size / 2) } .short { height: 24px }",
    );
    let row = view("row start");
    let item = view("item");
    add(row, &[item]);
    add(item, &[view("short")]);
    solve(row, 300.0, 120.0);
    assert_eq!(frame(item)[3], 12.0);
    set_class(row, "row");
    for height in [120.0, 180.0, 180.0, 120.0] {
        solve(row, 300.0, height);
        assert_eq!(frame(item)[3], height / 2.0);
    }
    set_class(row, "row start");
    solve(row, 300.0, 120.0);
    assert_eq!(frame(item)[3], 12.0);
}

#[test]
fn calc_size_auto_flex_column_excludes_margins() {
    load(
        ".col { display: flex; flex-direction: column; align-items: stretch }
         .item { height: 20px; margin: 0 30px 0 10px } .same { width: calc-size(auto, size) }
         .half { width: calc-size(auto, size / 2) } .small { width: 36px }",
    );
    let col = view("col");
    let (control, same, half) = (view("item"), view("item same"), view("item half"));
    add(col, &[control, same, half]);
    add(half, &[view("small")]);
    solve(col, 240.0, 100.0);
    assert_eq!(frame(control)[2], 200.0);
    assert_eq!(frame(same)[2], frame(control)[2]);
    assert_eq!(frame(half)[2], 100.0);
}

#[test]
fn calc_size_auto_uses_the_line_for_size_and_the_container_for_percentages() {
    load(
        ".row { display: flex; flex-wrap: wrap; align-content: flex-start; row-gap: 10px }
         .a, .b, .item { width: 100px } .a { height: 64px } .b { height: 112px }
         .item { height: calc-size(auto, size / 2 + 10%) } .child { height: 50% }",
    );
    let row = view("row");
    let (a, b, first, second) = (view("a"), view("b"), view("item"), view("item"));
    let child = view("child");
    add(row, &[a, first, b, second]);
    add(second, &[child]);
    solve(row, 200.0, 200.0);
    assert_eq!(frame(first)[3], 52.0);
    assert_eq!(frame(second), [100.0, 74.0, 100.0, 76.0]);
    assert_eq!(frame(child)[3], 38.0);
    // Both items now share a line and a new percentage basis.
    solve(row, 400.0, 240.0);
    assert_eq!(frame(first)[3], 80.0);
    assert_eq!(frame(second)[3], 80.0);
    assert_eq!(frame(child)[3], 40.0);
}

#[test]
fn calc_size_auto_grid_uses_each_area_on_both_axes() {
    load(
        ".grid { display: grid; grid-template-columns: 100px 180px; grid-template-rows: 80px 120px; gap: 12px }
         .item { width: calc-size(auto, size / 2); height: calc-size(auto, size / 2) }
         .k { width: 36px; height: 24px }",
    );
    let grid = view("grid");
    let items = [view("item"), view("item"), view("item"), view("item")];
    add(grid, &items);
    add(items[1], &[view("k")]);
    solve(grid, 500.0, 300.0);
    assert_eq!(
        items.map(frame),
        [
            [0.0, 0.0, 50.0, 40.0],
            [112.0, 0.0, 90.0, 40.0],
            [0.0, 92.0, 50.0, 60.0],
            [112.0, 92.0, 90.0, 60.0],
        ]
    );
}

#[test]
fn a_grid_from_css() {
    load(
        ".grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; } .cell { height: 40px; }",
    );
    let root = plain();
    let grid = view("grid");
    let cells: Vec<_> = (0..4).map(|_| view("cell")).collect();
    add(root, &[grid]);
    add(grid, &cells);
    solve(root, 320.0, 600.0);
    assert_eq!(frame(cells[0]), [0.0, 0.0, 100.0, 40.0]);
    assert_eq!(frame(cells[1]), [110.0, 0.0, 100.0, 40.0]);
    assert_eq!(frame(cells[2]), [220.0, 0.0, 100.0, 40.0]);
    assert_eq!(frame(cells[3]), [0.0, 50.0, 100.0, 40.0]);
    assert_eq!(frame(grid), [0.0, 0.0, 320.0, 90.0]);
}

#[test]
fn a_class_starts_from_css_initial_values_a_plain_view_from_nitro_ui() {
    // `.box` matches nothing, but a node with a class is a CSS block; its children stack.
    load(".other { width: 1px; }");
    let root = plain();
    let block = view("box");
    let (a, b) = (view("a"), view("b"));
    for n in [a, b] {
        unsafe { NLSetHeight(n, 10.0, POINT) };
    }
    add(root, &[block]);
    add(block, &[a, b]);
    // A plain row of NitroUI's: untouched by CSS.
    let row = plain();
    let (c, d) = (plain(), plain());
    unsafe {
        NLSetFlexDirection(row, 1);
        NLSetWidth(c, 30.0, POINT);
        NLSetWidth(d, 30.0, POINT);
    }
    add(root, &[row]);
    add(row, &[c, d]);
    solve(root, 200.0, 400.0);
    assert_eq!(frame(a), [0.0, 0.0, 200.0, 10.0]);
    assert_eq!(frame(b), [0.0, 10.0, 200.0, 10.0]);
    assert_eq!(frame(c)[0], 0.0);
    assert_eq!(frame(d)[0], 30.0);
}

#[test]
fn specificity_important_and_layers() {
    load(
        "@layer base, theme;\n\
         @layer theme { .x { width: 30px; } }\n\
         @layer base { .x { width: 20px !important; } }\n\
         .x.y { width: 50px; }\n\
         .x { width: 40px; }\n\
         .z { width: 60px; } .z { width: 70px !important; } .z.z2 { width: 80px; }",
    );
    let root = plain();
    let x = view("x y");
    let z = view("z z2");
    add(root, &[x, z]);
    solve(root, 300.0, 300.0);
    // An important declaration in an earlier layer beats every normal one.
    assert_eq!(frame(x)[2], 20.0);
    // An important declaration beats a more specific normal one.
    assert_eq!(frame(z)[2], 70.0);
}

#[test]
fn custom_properties_and_calc() {
    load(
        ":root { --gap: 12px; } .row { display: flex; gap: var(--gap); }\n\
         .row > .cell { width: calc(50% - var(--gap) / 2); height: 10px; }",
    );
    let root = view("root");
    let row = view("row");
    let (a, b) = (view("cell"), view("cell"));
    add(root, &[row]);
    add(row, &[a, b]);
    solve(root, 212.0, 100.0);
    assert_eq!(frame(a), [0.0, 0.0, 100.0, 10.0]);
    assert_eq!(frame(b), [112.0, 0.0, 100.0, 10.0]);
}

/// `!important` custom properties (CSS Cascade 5 §6.4): an important declaration beats every
/// normal one, among important ones an earlier layer wins, and `revert-layer !important` rolls
/// back to the earlier layers.
#[test]
fn important_custom_properties() {
    load(
        "@layer one, two;\n\
         .k { width: var(--w); height: 10px; }\n\
         .a { --w: 10px !important; } .a.b { --w: 20px; }\n\
         @layer one { .l { --w: 30px !important; } } @layer two { .l { --w: 40px !important; } } .l { --w: 50px; }\n\
         @layer one { .r { --w: 60px; } } @layer two { .r { --w: revert-layer !important; } } .r { --w: 70px; }",
    );
    let root = plain();
    let (a, l, r) = (view("k a b"), view("k l"), view("k r"));
    add(root, &[a, l, r]);
    solve(root, 300.0, 300.0);
    assert_eq!(frame(a)[2], 10.0);
    assert_eq!(frame(l)[2], 30.0);
    assert_eq!(frame(r)[2], 60.0);
}

/// A registered custom property that nothing declares has its initial value from the root on
/// (CSS Properties and Values API 1 §2.4), inheriting or not.
#[test]
fn registered_properties_start_at_their_initial_value() {
    load(
        "@property --w { syntax: '<length>'; inherits: true; initial-value: 40px; }\n\
         @property --h { syntax: '<length>'; inherits: false; initial-value: 15px; }\n\
         .k { width: var(--w); height: var(--h); } .p { --w: 60px; --h: 30px; }",
    );
    let root = plain();
    let (k, p, below) = (view("k"), view("p k"), view("k"));
    add(root, &[k, p]);
    add(p, &[below]);
    solve(root, 300.0, 300.0);
    assert_eq!(frame(k)[2..], [40.0, 15.0]);
    assert_eq!(frame(p)[2..], [60.0, 30.0]);
    assert_eq!(frame(below)[2..], [60.0, 15.0]);
}

#[test]
fn has_updates_when_a_child_is_inserted() {
    load(".card:has(> .badge) { padding: 10px; } .badge { height: 5px; }");
    let root = plain();
    let card = view("card");
    add(root, &[card]);
    solve(root, 100.0, 100.0);
    assert_eq!(insets(card), [0.0; 4]);
    // The first child into an empty parent.
    let badge = view("badge");
    add(card, &[badge]);
    solve(root, 100.0, 100.0);
    assert_eq!(insets(card), [10.0; 4]);
    assert_eq!(frame(badge), [10.0, 10.0, 80.0, 5.0]);
    unsafe { NLRemoveChild(card, badge) };
    solve(root, 100.0, 100.0);
    assert_eq!(insets(card), [0.0; 4]);
}

#[test]
fn states_on_the_subject_and_on_an_ancestor() {
    load(
        ".btn { padding: 2px; } .btn:active { padding: 8px; }\n\
         .group:hover .label { width: 40px; } .label { width: 10px; height: 10px; }",
    );
    let root = plain();
    let btn = view("btn");
    let group = view("group");
    let label = view("label");
    add(root, &[btn, group]);
    add(group, &[label]);
    solve(root, 100.0, 100.0);
    assert_eq!(insets(btn), [2.0; 4]);
    assert_eq!(frame(label)[2], 10.0);
    unsafe {
        nuc_node_set_states(btn, 1); // pressed
        nuc_node_set_states(group, 16); // hover
    }
    solve(root, 100.0, 100.0);
    assert_eq!(insets(btn), [8.0; 4]);
    assert_eq!(frame(label)[2], 40.0);
}

#[test]
fn focus_within() {
    load(".form:focus-within { padding: 4px; }");
    let root = plain();
    let form = view("form");
    let field = view("field");
    add(root, &[form]);
    add(form, &[field]);
    solve(root, 100.0, 100.0);
    assert_eq!(insets(form), [0.0; 4]);
    unsafe { nuc_node_set_states(field, 2) }; // focused
    solve(root, 100.0, 100.0);
    assert_eq!(insets(form), [4.0; 4]);
    unsafe { nuc_node_set_states(field, 0) };
    solve(root, 100.0, 100.0);
    assert_eq!(insets(form), [0.0; 4]);
}

#[test]
fn media_queries_follow_the_environment() {
    load(".x { width: 10px; } @media (min-width: 500px) { .x { width: 20px; } }");
    let root = plain();
    let x = view("x");
    add(root, &[x]);
    nuc_set_environment(390.0, 844.0, false, 1.0, 0.0, 0.0, 0.0, 0.0);
    solve(root, 390.0, 844.0);
    assert_eq!(frame(x)[2], 10.0);
    nuc_set_environment(800.0, 600.0, false, 1.0, 0.0, 0.0, 0.0, 0.0);
    solve(root, 800.0, 600.0);
    assert_eq!(frame(x)[2], 20.0);
}

#[test]
fn the_layout_prop_beats_css_and_rules_reach_plain_views() {
    load(".card { width: 100px; padding: 4px; } .card > * { height: 7px; }");
    let root = plain();
    let card = view("card");
    let child = plain();
    add(root, &[card]);
    add(card, &[child]);
    unsafe { NLSetWidth(card, 60.0, POINT) };
    solve(root, 300.0, 300.0);
    // The prop's width wins; a node with a class is `box-sizing: content-box` (CSS's initial
    // value), so the padding is outside it.
    assert_eq!(frame(card)[2], 68.0);
    assert_eq!(insets(card), [4.0; 4]);
    // `.card > *` reaches a view without a class: its declared height applies, its other
    // properties keep NitroUI's defaults.
    assert_eq!(frame(child), [4.0, 4.0, 60.0, 7.0]);
}

#[test]
fn a_class_change_restyles() {
    load(".a { width: 10px; } .b { width: 20px; } .b + .c { width: 30px; } .c { width: 5px; }");
    let root = plain();
    let first = view("a");
    let second = view("c");
    add(root, &[first, second]);
    solve(root, 100.0, 100.0);
    assert_eq!(frame(first)[2], 10.0);
    assert_eq!(frame(second)[2], 5.0);
    let b = "b";
    unsafe { nuc_node_set_class_name(first, b.as_ptr().cast(), b.len()) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(first)[2], 20.0);
    assert_eq!(frame(second)[2], 30.0);
}

#[test]
fn the_color_scheme_reaches_media_and_light_dark() {
    load(
        ":root { --w: light-dark(10px, 20px); } .x { width: var(--w); } .y { width: 5px; } @media (prefers-color-scheme: dark) { .y { width: 30px; } }",
    );
    let root = plain();
    let (x, y) = (view("x"), view("y"));
    add(root, &[x, y]);
    solve(root, 100.0, 100.0);
    assert_eq!(frame(x)[2], 10.0);
    assert_eq!(frame(y)[2], 5.0);
    // The engine lays the root out again by itself: no solve from the renderer.
    nuc_set_dark(true);
    assert_eq!(frame(x)[2], 20.0);
    assert_eq!(frame(y)[2], 30.0);
}

#[test]
fn only_the_main_root_sets_the_viewport() {
    load(".x { width: 10px; } @media (min-width: 500px) { .x { width: 20px; } }");
    let root = plain();
    let x = view("x");
    add(root, &[x]);
    solve(root, 800.0, 600.0);
    assert_eq!(frame(x)[2], 20.0);
    // A sheet solved at another size does not change the media conditions.
    let sheet = plain();
    let y = view("x");
    add(sheet, &[y]);
    solve(sheet, 300.0, 300.0);
    assert_eq!(frame(y)[2], 20.0);
}

#[test]
fn a_state_bit_from_a_native_observer_lays_out_by_itself() {
    load(".btn { padding: 2px; } .btn:active { padding: 6px; }");
    let root = plain();
    let btn = view("btn");
    add(root, &[btn]);
    solve(root, 100.0, 100.0);
    unsafe { nuc_node_set_state(btn, 1, true) };
    assert_eq!(insets(btn), [6.0; 4]);
    unsafe { nuc_node_set_state(btn, 1, false) };
    assert_eq!(insets(btn), [2.0; 4]);
}

#[test]
fn nth_child_after_an_insertion_in_the_middle() {
    load(
        ".row { height: 10px; } .row:nth-child(odd) { width: 20px; } .row:nth-child(even) { width: 40px; }",
    );
    let root = plain();
    let list = view("list");
    let rows: Vec<_> = (0..4).map(|_| view("row")).collect();
    add(root, &[list]);
    add(list, &rows);
    solve(root, 100.0, 100.0);
    let widths = |ns: &[*mut Node]| ns.iter().map(|n| frame(*n)[2]).collect::<Vec<_>>();
    assert_eq!(widths(&rows), [20.0, 40.0, 20.0, 40.0]);
    let new = view("row");
    unsafe { NLInsertBefore(list, new, rows[1]) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(new)[2], 40.0);
    // Before the insertion point nothing moved; after it every position shifted by one.
    assert_eq!(widths(&rows), [20.0, 20.0, 40.0, 20.0]);
}

#[test]
fn has_a_next_sibling() {
    load(".a { width: 10px; height: 5px; } .a:has(+ .b) { width: 30px; } .b { height: 5px; }");
    let root = plain();
    let list = view("list");
    let a = view("a");
    add(root, &[list]);
    add(list, &[a]);
    solve(root, 100.0, 100.0);
    assert_eq!(frame(a)[2], 10.0);
    let b = view("b");
    add(list, &[b]);
    solve(root, 100.0, 100.0);
    assert_eq!(frame(a)[2], 30.0);
}

#[test]
fn a_class_no_rule_reads_elsewhere_still_reaches_the_children_through_inheritance() {
    // `.roomy` and `.big` are read on their own node only: the class change matches the list
    // alone, and what it hands down (a variable, a font size) restyles the children.
    load(
        ".list { --pad: 2px; } .roomy { --pad: 6px; } .big { font-size: 20px; }
         .t { height: 5px; width: 1em; padding-left: var(--pad); }
         .wide .t { height: 7px; }",
    );
    let root = plain();
    let list = view("list");
    let ts: Vec<_> = (0..3).map(|_| view("t")).collect();
    add(root, &[list]);
    add(list, &ts);
    solve(root, 200.0, 100.0);
    assert_eq!(frame(ts[2])[2], 16.0 + 2.0);
    let set =
        |n: *mut Node, c: &str| unsafe { nuc_node_set_class_name(n, c.as_ptr().cast(), c.len()) };
    set(list, "list roomy big");
    solve(root, 200.0, 100.0);
    assert_eq!(frame(ts[2])[2], 20.0 + 6.0);
    // `.wide` is read on an ancestor: the children are matched again.
    set(list, "list wide");
    solve(root, 200.0, 100.0);
    assert_eq!([frame(ts[2])[2], frame(ts[2])[3]], [16.0 + 2.0, 7.0]);
}

#[test]
fn a_sibling_combinator_follows_a_class_change() {
    load(".x { width: 10px; height: 5px; } .on ~ .x { width: 50px; }");
    let root = plain();
    let list = view("list");
    let (a, b, c) = (view("first"), view("x"), view("x"));
    add(root, &[list]);
    add(list, &[a, b, c]);
    solve(root, 100.0, 100.0);
    assert_eq!(frame(c)[2], 10.0);
    let on = "first on";
    unsafe { nuc_node_set_class_name(a, on.as_ptr().cast(), on.len()) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(b)[2], 50.0);
    assert_eq!(frame(c)[2], 50.0);
}

#[test]
fn a_next_sibling_combinator_after_an_insertion_and_a_removal_in_the_middle() {
    load(".x { width: 10px; height: 5px; } .on + .x { width: 50px; }");
    let root = plain();
    let list = view("list");
    let (on, x1, x2) = (view("on"), view("x"), view("x"));
    add(root, &[list]);
    add(list, &[on, x1, x2]);
    solve(root, 100.0, 100.0);
    assert_eq!([frame(x1)[2], frame(x2)[2]], [50.0, 10.0]);
    let new = view("x");
    unsafe { NLInsertBefore(list, new, x1) };
    solve(root, 100.0, 100.0);
    assert_eq!(
        [frame(new)[2], frame(x1)[2], frame(x2)[2]],
        [50.0, 10.0, 10.0]
    );
    unsafe { NLRemoveChild(list, new) };
    solve(root, 100.0, 100.0);
    assert_eq!([frame(x1)[2], frame(x2)[2]], [50.0, 10.0]);
}

#[test]
fn a_class_change_reaches_the_siblings_after_it_and_those_before_through_has() {
    load(
        ".x { width: 10px; height: 5px; } .on ~ .x { width: 50px; } .x:has(+ .on) { height: 9px; }",
    );
    let root = plain();
    let list = view("list");
    let xs: Vec<_> = (0..4).map(|_| view("x")).collect();
    add(root, &[list]);
    add(list, &xs);
    solve(root, 100.0, 100.0);
    let on = "x on";
    unsafe { nuc_node_set_class_name(xs[1], on.as_ptr().cast(), on.len()) };
    solve(root, 100.0, 100.0);
    let sizes = xs
        .iter()
        .map(|n| [frame(*n)[2], frame(*n)[3]])
        .collect::<Vec<_>>();
    // `~` reaches the ones after `.on`; `:has(+ .on)` the one before it.
    assert_eq!(sizes, [[10.0, 9.0], [10.0, 5.0], [50.0, 5.0], [50.0, 5.0]]);
}

#[test]
fn last_child_and_nth_last_child_follow_appends_and_removals() {
    load(
        ".r { width: 10px; height: 5px; } .r:last-child { width: 30px; }
         .r:nth-last-child(3) { height: 9px; } .r:has(~ .tail) { opacity: 0.5; width: 20px; }",
    );
    let root = plain();
    let list = view("list");
    let rs: Vec<_> = (0..3).map(|_| view("r")).collect();
    add(root, &[list]);
    add(list, &rs);
    solve(root, 100.0, 100.0);
    let sizes = |ns: &[*mut Node]| {
        ns.iter()
            .map(|n| [frame(*n)[2], frame(*n)[3]])
            .collect::<Vec<_>>()
    };
    assert_eq!(sizes(&rs), [[10.0, 9.0], [10.0, 5.0], [30.0, 5.0]]);
    // An append: the old last child loses `:last-child` (the one just before), and every
    // position from the end moved (all before).
    let new = view("r");
    add(list, &[new]);
    solve(root, 100.0, 100.0);
    assert_eq!(sizes(&rs), [[10.0, 5.0], [10.0, 9.0], [10.0, 5.0]]);
    assert_eq!(frame(new)[2], 30.0);
    // `:has(~ .tail)` reaches every sibling before the new one.
    let tail = view("tail");
    add(list, &[tail]);
    solve(root, 100.0, 100.0);
    assert_eq!(frame(rs[0])[2], 20.0);
    unsafe { NLRemoveChild(list, tail) };
    unsafe { NLRemoveChild(list, new) };
    solve(root, 100.0, 100.0);
    assert_eq!(sizes(&rs), [[10.0, 9.0], [10.0, 5.0], [30.0, 5.0]]);
}

#[test]
fn last_and_only_of_type_follow_insertions_of_their_element() {
    load(
        ".r { width: 10px; height: 5px; } .r:last-of-type { width: 30px; } .r:only-of-type { height: 9px; }",
    );
    let text = |class: &str| {
        let n = view(class);
        unsafe { nuc_node_set_element(n, 2) };
        n
    };
    let root = plain();
    let list = view("list");
    let (v1, t1, v2) = (view("r"), text("r"), view("r"));
    add(root, &[list]);
    add(list, &[v1, t1, v2]);
    solve(root, 100.0, 100.0);
    let size = |n: *mut Node| [frame(n)[2], frame(n)[3]];
    assert_eq!(
        [size(v1), size(t1), size(v2)],
        [[10.0, 5.0], [30.0, 9.0], [30.0, 5.0]]
    );
    // A view at the end: the last view before it loses `:last-of-type`; the text keeps it.
    let v3 = view("r");
    add(list, &[v3]);
    solve(root, 100.0, 100.0);
    assert_eq!(
        [size(t1), size(v2), size(v3)],
        [[30.0, 9.0], [10.0, 5.0], [30.0, 5.0]]
    );
    // A text at the start: the other text is no longer the only one of its element.
    let t0 = text("r");
    unsafe { NLInsertBefore(list, t0, v1) };
    solve(root, 100.0, 100.0);
    assert_eq!([size(t0), size(t1)], [[10.0, 5.0], [30.0, 5.0]]);
    unsafe { NLRemoveChild(list, v3) };
    solve(root, 100.0, 100.0);
    assert_eq!(size(v2), [30.0, 5.0]);
}

#[test]
fn the_window_sets_safe_area_and_rem() {
    load(".x { height: 10px; padding-top: env(safe-area-inset-top); width: 2rem; }");
    let root = plain();
    let x = view("x");
    add(root, &[x]);
    solve(root, 390.0, 844.0);
    assert_eq!(insets(x)[0], 0.0);
    assert_eq!(frame(x)[2], 32.0);
    // The window says 59 pt of safe area on top and a larger text size; the engine lays out by itself.
    nuc_set_window(390.0, 844.0, 1.25, 59.0, 0.0, 34.0, 0.0);
    assert_eq!(insets(x)[0], 59.0);
    assert_eq!(frame(x)[2], 40.0);
}

#[test]
fn an_ancestor_state_reaches_every_level_below() {
    load(".bar { height: 4px; width: 10px; } .card:active .bar { width: 90px; }");
    let root = plain();
    let card = view("card");
    let (row, track) = (view("row"), view("track"));
    let bar = view("bar");
    add(root, &[card]);
    add(card, &[row]);
    add(row, &[track]);
    add(track, &[bar]);
    solve(root, 100.0, 100.0);
    assert_eq!(frame(bar)[2], 10.0);
    unsafe { nuc_node_set_state(card, 1, true) };
    assert_eq!(frame(bar)[2], 90.0);
    unsafe { nuc_node_set_state(card, 1, false) };
    assert_eq!(frame(bar)[2], 10.0);
}

/// A custom property a state rule declares reaches layout, on the node and below it.
#[test]
fn a_state_rules_custom_property_is_laid_out() {
    load(
        ".btn { padding: var(--lift, 2px); } .btn:active { --lift: 6px; } \
         .bar { height: 4px; width: var(--w, 10px); } .card:active { --w: 90px; }",
    );
    let root = plain();
    let btn = view("btn");
    let card = view("card");
    let bar = view("bar");
    add(root, &[btn, card]);
    add(card, &[bar]);
    solve(root, 100.0, 100.0);
    assert_eq!(insets(btn), [2.0; 4]);
    unsafe { nuc_node_set_state(btn, 1, true) };
    assert_eq!(insets(btn), [6.0; 4]);
    unsafe { nuc_node_set_state(btn, 1, false) };
    assert_eq!(insets(btn), [2.0; 4]);
    assert_eq!(frame(bar)[2], 10.0);
    unsafe { nuc_node_set_state(card, 1, true) };
    assert_eq!(frame(bar)[2], 90.0);
    unsafe { nuc_node_set_state(card, 1, false) };
    assert_eq!(frame(bar)[2], 10.0);
}

const SCROLL: u16 = 3;
const SCROLL_CONTENT: u16 = 6;

/// A scroll view with a class and its anonymous content, as the package's `ScrollView` makes it.
fn scroller(class: &str, children: &[*mut Node]) -> (*mut Node, *mut Node) {
    let s = view(class);
    unsafe { nuc_node_set_element(s, SCROLL) };
    let c = NLCreate(1.0);
    unsafe { nuc_node_set_element(c, SCROLL_CONTENT) };
    add(s, &[c]);
    add(c, children);
    (s, c)
}

#[test]
fn a_scroll_view_lays_out_its_children_inside_its_content() {
    load(
        ".feed { height: 100px; display: flex; flex-direction: column; gap: 10px; padding: 8px; }\n\
         .card { height: 40px; flex-shrink: 0; }",
    );
    let root = plain();
    // Without `flex-shrink: 0` the cards would shrink to fit, as in a browser.
    let cards: Vec<_> = (0..5).map(|_| view("card")).collect();
    let (feed, content) = scroller("feed", &cards);
    add(root, &[feed]);
    solve(root, 200.0, 400.0);
    // `height` is the content box's (content-box sizing), as in Chrome; the content spans the
    // scrollable overflow: the children and the padding around them.
    assert_eq!(frame(feed), [0.0, 0.0, 200.0, 116.0]);
    assert_eq!(
        frame(content),
        [0.0, 0.0, 200.0, 8.0 + 5.0 * 40.0 + 4.0 * 10.0 + 8.0]
    );
    assert_eq!(frame(cards[0]), [8.0, 8.0, 184.0, 40.0]);
    assert_eq!(frame(cards[1]), [8.0, 58.0, 184.0, 40.0]);
}

#[test]
fn selectors_see_through_a_scroll_views_content() {
    load(
        ".feed { height: 100px; }\n\
         .feed > .card { height: 30px; }\n\
         .card:nth-child(2) { height: 50px; }\n\
         .feed:has(> .wide) { width: 120px; }",
    );
    let root = plain();
    let cards: Vec<_> = (0..3)
        .map(|i| view(if i == 2 { "card wide" } else { "card" }))
        .collect();
    let (feed, _) = scroller("feed", &cards);
    add(root, &[feed]);
    solve(root, 200.0, 400.0);
    assert_eq!(frame(cards[0])[3], 30.0);
    assert_eq!(frame(cards[1])[3], 50.0);
    assert_eq!(frame(feed)[2], 120.0);
}

#[test]
fn short_content_fills_the_scroll_view_so_justify_content_works() {
    load(
        ".feed { height: 100px; display: flex; flex-direction: column; justify-content: center; }\n\
         .card { height: 20px; }",
    );
    let root = plain();
    let card = view("card");
    let (feed, content) = scroller("feed", &[card]);
    add(root, &[feed]);
    solve(root, 200.0, 400.0);
    assert_eq!(frame(content)[3], 100.0);
    assert_eq!(frame(card)[1], 40.0);
}

#[test]
fn a_horizontal_scroll_view() {
    load(
        ".row { overflow-x: auto; overflow-y: hidden; height: 60px; display: flex; gap: 10px; }\n\
         .item { width: 80px; flex-shrink: 0; }",
    );
    let root = plain();
    let items: Vec<_> = (0..4).map(|_| view("item")).collect();
    let (row, content) = scroller("row", &items);
    add(root, &[row]);
    solve(root, 200.0, 400.0);
    assert_eq!(frame(row), [0.0, 0.0, 200.0, 60.0]);
    assert_eq!(frame(content), [0.0, 0.0, 4.0 * 80.0 + 3.0 * 10.0, 60.0]);
    assert_eq!(frame(items[3]), [270.0, 0.0, 80.0, 60.0]);
}

/// The content of a scroll view spans its scrollable overflow only along the axes the user can
/// scroll: `overflow` `scroll` / `auto`, or `visible` beside a scrolling or hidden axis (it
/// computes to `auto`, CSS Overflow 3 §3.1). Along a `hidden` or `clip` axis the content is as
/// large as the scrollport, so the platform's scroll view has nothing to pan there.
#[test]
fn a_scroll_views_content_takes_no_overflow_along_a_locked_axis() {
    load(
        ".s { height: 100px; }\n\
         .lock-x { overflow-x: hidden; }\n\
         .lock-y { overflow-y: hidden; }\n\
         .clip-x { overflow-x: clip; }\n\
         .open-y { overflow-y: visible; }\n\
         .none { overflow: hidden; }\n\
         .big { width: 500px; height: 300px; }",
    );
    let root = plain();
    let content_of = |class: &str| {
        let (s, content) = scroller(class, &[view("big")]);
        add(root, &[s]);
        content
    };
    // The element's default: both axes scroll.
    let both = content_of("s");
    let lock_x = content_of("s lock-x");
    let lock_y = content_of("s lock-y");
    let clip_x = content_of("s clip-x");
    // `visible` beside a scrolling axis is `auto`: it scrolls.
    let open_y = content_of("s open-y");
    // `visible` beside a hidden axis is `auto` too.
    let open_y_lock_x = content_of("s open-y lock-x");
    let none = content_of("s none");
    solve(root, 200.0, 2000.0);
    assert_eq!(frame(both)[2..], [500.0, 300.0]);
    assert_eq!(frame(lock_x)[2..], [200.0, 300.0]);
    assert_eq!(frame(lock_y)[2..], [500.0, 100.0]);
    assert_eq!(frame(clip_x)[2..], [200.0, 300.0]);
    assert_eq!(frame(open_y)[2..], [500.0, 300.0]);
    assert_eq!(frame(open_y_lock_x)[2..], [200.0, 300.0]);
    assert_eq!(frame(none)[2..], [200.0, 100.0]);
}

/// A class that locks an axis without changing the layout (`visible` beside a scrolling axis and
/// `hidden` are the same to the layout) still gives the content its new frame, and back.
#[test]
fn locking_an_axis_by_a_class_gives_the_content_its_frame_again() {
    load(
        ".s { height: 100px; overflow-y: visible; }\n\
         .lock-y { overflow-y: hidden; }\n\
         .big { width: 500px; height: 300px; }",
    );
    let root = plain();
    let (s, content) = scroller("s", &[view("big")]);
    add(root, &[s]);
    solve(root, 200.0, 400.0);
    assert_eq!(frame(content)[2..], [500.0, 300.0]);
    let set = |c: &str| unsafe { nuc_node_set_class_name(s, c.as_ptr().cast(), c.len()) };
    set("s lock-y");
    solve(root, 200.0, 400.0);
    assert_eq!(frame(content)[2..], [500.0, 100.0]);
    set("s");
    solve(root, 200.0, 400.0);
    assert_eq!(frame(content)[2..], [500.0, 300.0]);
}

/// The `layout` prop of the package's `ScrollView` is its inline style: `overflow: 'hidden'`
/// there locks both axes, whatever its rules say; NitroUI's own scroll view (no element) keeps
/// NitroUI's frames.
#[test]
fn the_layout_props_overflow_locks_the_packages_scroll_view_only() {
    load(".s { height: 100px; } .big { width: 500px; height: 300px; }");
    const OVERFLOW_BIT: u64 = 1 << 31;
    const HIDDEN: i32 = 1;
    let root = plain();
    let (ours, ours_content) = scroller("s", &[view("big")]);
    unsafe {
        NLSetOverflow(ours, HIDDEN);
        nuc_node_set_inline_mask(ours, OVERFLOW_BIT);
    }
    // NitroUI's own: no element, a fixed height, `overflow: 'hidden'` through its `layout` prop.
    let theirs = NLCreate(1.0);
    let theirs_content = NLCreate(1.0);
    let tall = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(theirs_content, SCROLL_CONTENT);
        NLSetHeight(theirs, 100.0, POINT);
        NLSetHeight(tall, 300.0, POINT);
        NLSetFlexShrink(tall, 0.0);
        NLSetOverflow(theirs, HIDDEN);
    }
    add(theirs, &[theirs_content]);
    add(theirs_content, &[tall]);
    add(root, &[ours, theirs]);
    solve(root, 200.0, 2000.0);
    assert_eq!(frame(ours_content)[2..], [200.0, 100.0]);
    assert_eq!(frame(theirs_content)[3], 300.0);
}

#[test]
fn a_part_rule_does_not_style_the_node() {
    // `::placeholder` styles a field's placeholder, not the field; the engine draws no parts
    // yet, so the rule applies to nothing (the compiler warns).
    load(".f { font-size: 10px; width: 2em; height: 5px; } .f::placeholder { font-size: 30px; }");
    let root = plain();
    let f = view("f");
    add(root, &[f]);
    solve(root, 300.0, 300.0);
    assert_eq!(frame(f), [0.0, 0.0, 20.0, 5.0]);
}

#[test]
fn calc_in_grid_tracks() {
    // 300 wide: `calc(50% - 5px)` is 145; `minmax(calc(10px + 10%), 60px)` grows from 40 to
    // 60; the `fr` track takes the 95 left. Rows: `clamp()` of a percentage of the grid's
    // definite height.
    load(
        ".g { display: grid; width: 300px; height: 200px; \
         grid-template-columns: calc(50% - 5px) 1fr minmax(calc(10px + 10%), 60px); \
         grid-template-rows: clamp(10px, 10%, 40px) calc(100% / (2 + 2)); }",
    );
    let root = plain();
    let g = view("g");
    let cells: Vec<_> = (0..6).map(|_| view("c")).collect();
    add(root, &[g]);
    add(g, &cells);
    solve(root, 400.0, 400.0);
    assert_eq!(frame(cells[0]), [0.0, 0.0, 145.0, 20.0]);
    assert_eq!(frame(cells[1]), [145.0, 0.0, 95.0, 20.0]);
    assert_eq!(frame(cells[2]), [240.0, 0.0, 60.0, 20.0]);
    assert_eq!(frame(cells[3]), [0.0, 20.0, 145.0, 50.0]);
}

#[test]
fn calc_number_terms() {
    load(".a { width: calc((3 + 4) * 10px); height: calc(90px / (2 + 1)); }");
    let root = plain();
    let a = view("a");
    add(root, &[a]);
    solve(root, 300.0, 300.0);
    assert_eq!(frame(a), [0.0, 0.0, 70.0, 30.0]);
}

/// A text of words 30 wide and 20 tall that wrap at the width it is given, as a label measures.
unsafe extern "C" fn words_measure(
    context: *mut std::ffi::c_void,
    width: f32,
    width_mode: c_int,
    _: f32,
    _: c_int,
) -> NLSize {
    let words = context as usize as f32;
    let max = words * 30.0;
    let w = if width_mode == 0 { max } else { width.min(max) };
    let per_line = (w / 30.0).floor().max(1.0);
    NLSize {
        width: w,
        height: (words / per_line).ceil() * 20.0,
    }
}

unsafe extern "C" fn one_word(_: *mut std::ffi::c_void) -> f32 {
    30.0
}

#[test]
fn a_text_doesnt_shrink_below_its_widest_word() {
    // `min-width: auto` of a flex item is its min-content width: the text's widest word, which
    // its view tells the engine (`nuc_node_set_min_content`).
    load(".r { display: flex; width: 100px; } .a { flex: 1; } .b { width: 80px; flex-shrink: 0; }");
    let root = plain();
    let row = view("r");
    let a = view("a");
    let b = view("b");
    unsafe {
        NLSetMeasureCallback(a, 5usize as *mut std::ffi::c_void, Some(words_measure));
        nuc_node_set_min_content(a, 5usize as *mut std::ffi::c_void, Some(one_word));
    }
    add(root, &[row]);
    add(row, &[a, b]);
    solve(root, 300.0, 300.0);
    assert_eq!(frame(a), [0.0, 0.0, 30.0, 100.0]);
    // Without it the text could shrink to nothing, as NitroUI's own label does.
    unsafe { nuc_node_set_min_content(a, std::ptr::null_mut(), None) };
    solve(root, 300.0, 300.0);
    assert_eq!(frame(a)[2], 20.0);
}

#[test]
fn a_change_inside_a_scroll_view_lays_out_again() {
    // The scroll view's content node is never laid out by Taffy (its cache stays empty): marking
    // a node dirty must still reach the root through it, or NitroUI skips the next layout.
    load(".feed { height: 100px; } .a { height: 10px; } .b { height: 30px; }");
    let root = plain();
    let card = view("a");
    let (feed, _) = scroller("feed", &[card]);
    add(root, &[feed]);
    solve(root, 200.0, 400.0);
    assert!(!unsafe { NLIsDirty(root) });
    // A class change restyles at the next solve (NitroUI solves after every commit), which
    // marks the card dirty there.
    unsafe { nuc_node_set_class_name(card, "b".as_ptr().cast(), 1) };
    solve(root, 200.0, 400.0);
    assert_eq!(frame(card)[3], 30.0);
    // A measured leaf's own change (NitroUI's NLMarkDirty) too.
    unsafe { NLMarkDirty(card) };
    assert!(unsafe { NLIsDirty(root) });
}

#[test]
fn viewport_units_follow_a_new_window_size() {
    // A new window size restyles only when a style read it (here `vw`, and `env()` in a calc);
    // a node that doesn't read it keeps its style.
    load(
        ".a { width: 50vw; height: 10px; } .b { width: calc(10px + env(safe-area-inset-left)); height: 10px; } .c { width: 30px; height: 10px; }",
    );
    let root = plain();
    let (a, b, c) = (view("a"), view("b"), view("c"));
    add(root, &[a, b, c]);
    nuc_set_window(400.0, 800.0, 1.0, 0.0, 0.0, 0.0, 0.0);
    solve(root, 400.0, 800.0);
    assert_eq!(frame(a)[2], 200.0);
    assert_eq!(frame(b)[2], 10.0);
    nuc_set_window(600.0, 800.0, 1.0, 0.0, 0.0, 0.0, 20.0);
    solve(root, 600.0, 800.0);
    assert_eq!(frame(a)[2], 300.0);
    assert_eq!(frame(b)[2], 30.0);
    assert_eq!(frame(c)[2], 30.0);
}

#[test]
fn a_node_needs_the_states_rules_read_on_it() {
    load(".btn:active { opacity: 0.5 } .group:hover .x { opacity: 0.5 }");
    let states = |n: *mut Node| unsafe { nuc_node_states(n) };
    let (btn, group, x, other) = (view("btn"), view("group"), view("x"), view("other"));
    assert_eq!(
        [states(btn), states(group), states(x), states(other)],
        [1, 16, 0, 0]
    );
    // Its classes change: so do its states.
    let c = "other btn";
    unsafe { nuc_node_set_class_name(other, c.as_ptr().cast(), c.len()) };
    assert_eq!(states(other), 1);
}

/// A state switched by a native observer lays out the tree it is in, not every root: another
/// root NitroUI changed but hasn't solved yet keeps its frames until its own solve.
#[test]
fn a_state_change_lays_out_only_its_own_root() {
    load(".btn { padding: 2px; } .btn:active { padding: 6px; } .box { height: 10px; }");
    let (a, b) = (plain(), plain());
    let btn = view("btn");
    let other = view("box");
    add(a, &[btn]);
    add(b, &[other]);
    solve(a, 100.0, 100.0);
    solve(b, 100.0, 100.0);
    assert_eq!(frame(other), [0.0, 0.0, 100.0, 10.0]);
    // NitroUI's renderer changes root B; its solve comes with its commit.
    unsafe { NLSetWidth(other, 40.0, POINT) };
    unsafe { nuc_node_set_state(btn, 1, true) };
    assert_eq!(insets(btn), [6.0; 4]);
    assert_eq!(frame(other), [0.0, 0.0, 100.0, 10.0]);
    solve(b, 100.0, 100.0);
    assert_eq!(frame(other), [0.0, 0.0, 40.0, 10.0]);
}

/// `inherit` on a property that doesn't inherit takes the parent's value again when the parent's
/// style changes, though no rule reads the parent's class elsewhere.
#[test]
fn inherit_follows_a_new_style_of_the_parent() {
    load(".p { width: 100px; } .p.w { width: 160px; } .c { width: inherit; height: 10px; }");
    let root = plain();
    let p = view("p");
    let c = view("c");
    add(root, &[p]);
    add(p, &[c]);
    solve(root, 300.0, 300.0);
    assert_eq!(frame(c)[2], 100.0);
    let cls = "p w";
    unsafe { nuc_node_set_class_name(p, cls.as_ptr().cast(), cls.len()) };
    solve(root, 300.0, 300.0);
    assert_eq!(frame(p)[2], 160.0);
    assert_eq!(frame(c)[2], 160.0);
}

/// An inherited `calc()` is the child's own: it resolves against the child's containing block,
/// and stays right when the parent's own `calc()` goes.
#[test]
fn an_inherited_calc_is_the_childs_own() {
    load(
        ".p { width: calc(50% + 10px); } .p.w { width: 120px; }\n\
         .c { width: inherit; height: 10px; } .k { height: 10px; width: calc(100% - 1px); }",
    );
    let root = plain();
    let p = view("p");
    let c = view("c");
    add(root, &[p]);
    add(p, &[c]);
    solve(root, 200.0, 300.0);
    assert_eq!(frame(p)[2], 110.0);
    assert_eq!(frame(c)[2], 65.0);
    // The parent drops its calc(); a new node takes a calc() handle (maybe the freed one).
    let cls = "p w";
    unsafe { nuc_node_set_class_name(p, cls.as_ptr().cast(), cls.len()) };
    let k = view("k");
    add(root, &[k]);
    solve(root, 200.0, 300.0);
    assert_eq!(frame(c)[2], 120.0);
    assert_eq!(frame(k)[2], 199.0);
}

/// `revert` goes back to the element's own defaults (a scroll view scrolls), not to nothing.
#[test]
fn revert_keeps_the_elements_own_defaults() {
    load(
        ".col { display: flex; flex-direction: column; height: 100px; }\n\
         .feed { overflow: revert; } .card { height: 40px; flex-shrink: 0; }",
    );
    let root = plain();
    let col = view("col");
    let cards: Vec<_> = (0..5).map(|_| view("card")).collect();
    let (feed, _) = scroller("feed", &cards);
    add(root, &[col]);
    add(col, &[feed]);
    solve(root, 200.0, 400.0);
    // A scroll container's automatic minimum is 0: it shrinks to the column.
    assert_eq!(frame(feed)[3], 100.0);
}

/// A child of a scroll view's content inherits from the scroll view, its parent element.
#[test]
fn inherit_through_a_scroll_views_content() {
    load(
        ".feed { padding-left: 7px; height: 50px; } .card { padding-left: inherit; height: 10px; }",
    );
    let root = plain();
    let card = view("card");
    let (feed, _) = scroller("feed", &[card]);
    add(root, &[feed]);
    solve(root, 200.0, 400.0);
    assert_eq!(insets(card)[3], 7.0);
}

/// `revert-layer` on a custom property rolls back to the declaration of an earlier layer.
#[test]
fn revert_layer_on_a_custom_property() {
    load(
        "@layer base, top;\n\
         @layer base { .a { --w: 40px; } }\n\
         @layer top { .a { --w: 90px; } .a.b { --w: revert-layer; } }\n\
         .a { width: var(--w); height: 10px; }",
    );
    let root = plain();
    let (a, ab) = (view("a"), view("a b"));
    add(root, &[a, ab]);
    solve(root, 300.0, 300.0);
    assert_eq!(frame(a)[2], 90.0);
    assert_eq!(frame(ab)[2], 40.0);
}

/// `order` places flex and grid items; a block's children stay in document order, and take their
/// order when the block becomes a flex container.
#[test]
fn order_applies_to_flex_and_grid_items_only() {
    load(
        ".p { width: 100px; } .p.f { display: flex; }\n\
         .i { height: 10px; width: 20px; } .a { order: 1; }",
    );
    let root = plain();
    let p = view("p");
    let (a, b) = (view("i a"), view("i"));
    add(root, &[p]);
    add(p, &[a, b]);
    solve(root, 300.0, 300.0);
    assert_eq!(frame(a), [0.0, 0.0, 20.0, 10.0]);
    assert_eq!(frame(b), [0.0, 10.0, 20.0, 10.0]);
    let cls = "p f";
    unsafe { nuc_node_set_class_name(p, cls.as_ptr().cast(), cls.len()) };
    solve(root, 300.0, 300.0);
    assert_eq!(frame(b), [0.0, 0.0, 20.0, 10.0]);
    assert_eq!(frame(a), [20.0, 0.0, 20.0, 10.0]);
}

/// A text leaf of `words` words, each 30 wide and 20 high, wrapping between words (the Chrome
/// harness's text).
fn words(class: &str, words: u32) -> *mut Node {
    unsafe extern "C" fn measure(
        ctx: *mut std::ffi::c_void,
        width: f32,
        width_mode: c_int,
        _: f32,
        _: c_int,
    ) -> NLSize {
        let n = ctx as usize as f32;
        let max = n * 30.0;
        // NLMeasureMode: 0 undefined, 1 exactly, 2 at most.
        let w = if width_mode == 0 {
            max
        } else {
            width.clamp(30.0, max)
        };
        let per_line = (w / 30.0).floor().max(1.0);
        NLSize {
            width: w,
            height: (n / per_line).ceil() * 20.0,
        }
    }
    let n = view(class);
    unsafe { NLSetMeasureCallback(n, words as usize as *mut std::ffi::c_void, Some(measure)) };
    n
}

/// `fit-content(<length-percentage>)` in a size (CSS Sizing 3 §3.2): the given size instead of
/// the available space, clamped by the min- and max-content sizes. Chrome 158 doesn't take it
/// outside grid tracks, so the Chrome harness can't check it.
#[test]
fn fit_content_of_a_length_in_a_size() {
    load(
        ".w { width: 300px; } .d { width: fit-content(70px); } .e { width: fit-content(50%); }\n\
         .f { width: fit-content(10px); } .g { width: fit-content(400px); }",
    );
    let root = plain();
    let w = view("w");
    let (d, e, f, g) = (words("d", 5), words("e", 20), words("f", 5), words("g", 5));
    add(root, &[w]);
    add(w, &[d, e, f, g]);
    solve(root, 500.0, 500.0);
    assert_eq!(frame(d)[2], 70.0);
    assert_eq!(frame(e)[2], 150.0);
    // Floored by the min-content size (one word), capped by the max-content size (all words).
    assert_eq!(frame(f)[2], 30.0);
    assert_eq!(frame(g)[2], 150.0);
}

/// `fit-content(calc())` in a size: the expression, of the containing block, instead of the
/// available space, clamped by the min- and max-content sizes. No Chrome oracle (see above).
#[test]
fn fit_content_of_an_expression_in_a_size() {
    load(
        ".w { width: 300px; } .d { width: fit-content(calc(50% - 10px)); }\n\
         .f { width: fit-content(calc(10% - 20px)); } .g { width: fit-content(calc(100% + 1em)); }",
    );
    let root = plain();
    let w = view("w");
    let (d, f, g) = (words("d", 20), words("f", 5), words("g", 5));
    add(root, &[w]);
    add(w, &[d, f, g]);
    solve(root, 500.0, 500.0);
    // 150 - 10.
    assert_eq!(frame(d)[2], 140.0);
    // 10 below 0 is 0: floored by the min-content size (one word).
    assert_eq!(frame(f)[2], 30.0);
    // Capped by the max-content size (all words).
    assert_eq!(frame(g)[2], 150.0);
}

/// An `!important` rule beats the `layout` prop, a normal inline style (CSS Cascade 5 §6.1:
/// importance comes before element-attached styles); a normal rule still loses to it. Both for
/// a component that says which fields its prop has and for one of NitroUI's own (guessed).
#[test]
fn an_important_rule_beats_the_layout_prop() {
    load(
        ".x { width: 10px !important; height: 20px; padding: 2px; padding-left: 6px !important; }",
    );
    let root = plain();
    let (masked, guessed) = (view("x"), view("x"));
    add(root, &[masked, guessed]);
    for n in [masked, guessed] {
        unsafe {
            NLSetWidth(n, 60.0, POINT);
            NLSetHeight(n, 30.0, POINT);
            NLSetPadding(n, 2, 9.0, POINT);
            NLSetPadding(n, 0, 9.0, POINT);
        }
    }
    // The package's components: width, height and the padding fields are in the object.
    let (w, h, pl, pt) = (1u64 << 0, 1u64 << 1, 1u64 << 26, 1u64 << 28);
    unsafe { nuc_node_set_inline_mask(masked, w | h | pl | pt) };
    solve(root, 300.0, 300.0);
    for n in [masked, guessed] {
        let f = frame(n);
        // content-box: width 10 (important) + padding 6 + 2; height 30 (prop) + 9 + 2.
        assert_eq!(f[2], 10.0 + 6.0 + 2.0, "{n:?}");
        assert_eq!(f[3], 30.0 + 9.0 + 2.0, "{n:?}");
        assert_eq!(insets(n), [9.0, 2.0, 2.0, 6.0], "{n:?}");
    }
}

/// A container query follows a new box of its container: a new window size crosses the
/// condition, and the rule applies or stops applying in the same solve.
#[test]
fn a_container_query_follows_its_containers_box() {
    load(
        ".c { container-type: inline-size; } .k { width: 10px; height: 10px; }\n\
         @container (min-width: 300px) { .k { width: 50px; } }",
    );
    let root = plain();
    let c = view("c");
    let k = view("k");
    add(root, &[c]);
    add(c, &[k]);
    solve(root, 400.0, 300.0);
    assert_eq!(frame(k)[2], 50.0);
    solve(root, 200.0, 300.0);
    assert_eq!(frame(k)[2], 10.0);
    solve(root, 350.0, 300.0);
    assert_eq!(frame(k)[2], 50.0);
}

/// Viewport units in a container condition are of the viewport (CSS Contain 3 §6), and a new
/// viewport evaluates the condition again even when the container's box stays the same.
#[test]
fn viewport_units_in_a_container_query_follow_the_viewport() {
    load(
        ".c { container-type: inline-size; width: 300px; } .k { width: 10px; height: 10px; }\n\
         @container (min-width: 50vw) { .k { width: 50px; } }",
    );
    let root = plain();
    let c = view("c");
    let k = view("k");
    add(root, &[c]);
    add(c, &[k]);
    nuc_set_environment(500.0, 300.0, false, 1.0, 0.0, 0.0, 0.0, 0.0);
    solve(root, 500.0, 300.0);
    assert_eq!(frame(c)[2], 300.0);
    // 50vw = 250.
    assert_eq!(frame(k)[2], 50.0);
    nuc_set_environment(800.0, 300.0, false, 1.0, 0.0, 0.0, 0.0, 0.0);
    solve(root, 800.0, 300.0);
    // 50vw = 400: the 300 wide container is narrower.
    assert_eq!(frame(k)[2], 10.0);
    nuc_set_environment(600.0, 300.0, false, 1.0, 0.0, 0.0, 0.0, 0.0);
    solve(root, 600.0, 300.0);
    assert_eq!(frame(k)[2], 50.0);
}

/// `@container style()` (CSS Contain 3 §5.2): every element is a style container; an unnamed
/// query reads the parent, a named one the nearest ancestor of that name, whatever their
/// `container-type`. A class change of a container restyles the nodes below that read it, even
/// past a node whose own custom properties don't change.
#[test]
fn style_queries_read_the_containers_custom_properties() {
    load(
        ".k { width: 10px; height: 10px; } .dense { --mode: dense; } .card { container-name: card; }\n\
         .mid { --mode: roomy; }\n\
         @container style(--mode: dense) { .k { width: 50px; } }\n\
         @container card style(--mode: dense) { .k { height: 30px; } }\n\
         @container style(--mode) { .k { margin-left: 1px; } }",
    );
    let root = plain();
    let card = view("card dense");
    let (mid, deep, near) = (view("mid"), view("k"), view("k"));
    add(root, &[card]);
    add(card, &[mid, near]);
    add(mid, &[deep]);
    solve(root, 300.0, 300.0);
    // Under `.mid` (roomy): the unnamed query reads `.mid`, the named one `.card`.
    assert_eq!(frame(deep), [1.0, 0.0, 10.0, 30.0]);
    // Below `.mid`, 30 tall.
    assert_eq!(frame(near), [1.0, 30.0, 50.0, 30.0]);
    let set =
        |n: *mut Node, c: &str| unsafe { nuc_node_set_class_name(n, c.as_ptr().cast(), c.len()) };
    set(card, "card");
    solve(root, 300.0, 300.0);
    assert_eq!(frame(deep), [1.0, 0.0, 10.0, 10.0]);
    // `--mode` has no value on `.card` now.
    assert_eq!(frame(near), [0.0, 10.0, 10.0, 10.0]);
    set(card, "card dense");
    solve(root, 300.0, 300.0);
    assert_eq!(frame(deep), [1.0, 0.0, 10.0, 30.0]);
    assert_eq!(frame(near), [1.0, 30.0, 50.0, 30.0]);
}

/// A container inside a container whose query sizes it answers its own queries in the same
/// solve.
#[test]
fn nested_containers_settle_in_one_solve() {
    load(
        ".o { container-type: inline-size; } .i { container-type: inline-size; width: 100px; }\n\
         @container (min-width: 300px) { .i { width: 320px; } }\n\
         .k { width: 10px; height: 10px; } @container (min-width: 250px) { .i > .k { width: 60px; } }",
    );
    let root = plain();
    let (o, i, k) = (view("o"), view("i"), view("k"));
    add(root, &[o]);
    add(o, &[i]);
    add(i, &[k]);
    solve(root, 400.0, 300.0);
    assert_eq!(frame(i)[2], 320.0);
    assert_eq!(frame(k)[2], 60.0);
}

/// Nodes of one style share it, but `cq*` units are of each node's own container.
#[test]
fn cq_units_are_of_each_nodes_container() {
    load(
        ".c { container-type: inline-size; } .a { width: 100px; } .b { width: 200px; }\n\
         .k { width: 50cqw; height: 10px; }",
    );
    let root = plain();
    let (a, b) = (view("c a"), view("c b"));
    let (ka, kb) = (view("k"), view("k"));
    add(root, &[a, b]);
    add(a, &[ka]);
    add(b, &[kb]);
    solve(root, 400.0, 300.0);
    assert_eq!(frame(ka)[2], 50.0);
    assert_eq!(frame(kb)[2], 100.0);
}

/// A node that stops being a container leaves its descendants' queries without it.
#[test]
fn a_container_type_change_restyles_the_queries() {
    load(
        ".c { width: 300px; } .c.q { container-type: inline-size; }\n\
         .k { width: 10px; height: 10px; } @container (min-width: 200px) { .k { width: 40px; } }",
    );
    let root = plain();
    let c = view("c q");
    let k = view("k");
    add(root, &[c]);
    add(c, &[k]);
    solve(root, 400.0, 300.0);
    assert_eq!(frame(k)[2], 40.0);
    let cls = "c";
    unsafe { nuc_node_set_class_name(c, cls.as_ptr().cast(), cls.len()) };
    solve(root, 400.0, 300.0);
    assert_eq!(frame(k)[2], 10.0);
}

/// `@media (platform: …)` is the platform the engine is built for: on the machine the tests run
/// on, its own (the engine used to say `ios` whatever it was built for, so on Android
/// `(platform: ios)` held and `(platform: android)` did not).
#[test]
fn the_platform_is_the_one_the_engine_is_built_for() {
    use css_schema::Platform;
    load(
        ".a { width: 10px; height: 10px; }
         @media (platform: ios) { .a { width: 20px; } }
         @media (platform: android) { .a { width: 30px; } }
         @media (platform: macos) { .a { width: 40px; } }
         @media (platform: linux) { .a { width: 50px; } }
         @media (platform: windows) { .a { width: 60px; } }",
    );
    let width = || {
        let root = view("a");
        solve(root, 400.0, 400.0);
        let w = frame(root)[2];
        unsafe { NLDestroy(root) };
        w
    };
    let own = if cfg!(target_os = "macos") {
        40.0
    } else if cfg!(target_os = "linux") {
        50.0
    } else if cfg!(target_os = "windows") {
        60.0
    } else {
        return;
    };
    assert_eq!(width(), own);
    // On a phone: each platform answers to its own name and to no other.
    set_platform_for_tests(Platform::Android);
    assert_eq!(width(), 30.0);
    set_platform_for_tests(Platform::Ios);
    assert_eq!(width(), 20.0);
    set_platform_for_tests(target_platform());
    assert_eq!(width(), own);
}

/// `nuc_node_set_flags`: `:disabled` holds on a control that is disabled, and only then; the host
/// can't set it through `nuc_node_set_states`.
#[test]
fn disabled_comes_from_the_flags() {
    const CONTROL: u8 = 1;
    const DISABLED: u8 = 2;
    load(".b { width: 10px; height: 1px; } .b:disabled { width: 20px; }");
    let root = plain();
    let b = view("b");
    add(root, &[b]);
    solve(root, 100.0, 100.0);
    assert_eq!(frame(b)[2], 10.0);
    unsafe { nuc_node_set_states(b, 8) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(b)[2], 10.0, "not a host's state");
    unsafe { nuc_node_set_flags(b, DISABLED) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(b)[2], 10.0, "a View without the prop is no control");
    unsafe { nuc_node_set_flags(b, CONTROL | DISABLED) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(b)[2], 20.0);
    unsafe { nuc_node_set_flags(b, CONTROL) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(b)[2], 10.0);
}

/// `nuc_node_set_attribute` keeps `data-*` / `aria-*` names only, any case, and a NULL value
/// removes one (matching is checked with the compiler's attribute selectors).
#[test]
fn attributes_are_set_and_removed() {
    load(".b { width: 10px; }");
    let b = view("b");
    let set = |name: &str, value: Option<&str>| unsafe {
        match value {
            Some(v) => nuc_node_set_attribute(b, name.as_ptr().cast(), name.len(), v.as_ptr().cast(), v.len()),
            None => nuc_node_set_attribute(b, name.as_ptr().cast(), name.len(), std::ptr::null(), 0),
        }
    };
    set("data-State", Some("open"));
    set("aria-checked", Some("true"));
    set("title", Some("x"));
    set("data-state", None);
    set("aria-checked", None);
    unsafe { NLDestroy(b) };
}

fn set_attr(n: *mut Node, name: &str, value: Option<&str>) {
    unsafe {
        match value {
            Some(v) => nuc_node_set_attribute(n, name.as_ptr().cast(), name.len(), v.as_ptr().cast(), v.len()),
            None => nuc_node_set_attribute(n, name.as_ptr().cast(), name.len(), std::ptr::null(), 0),
        }
    }
}

/// Every form of attribute selector, on a node's own attributes, its reflected ones and its class.
#[test]
fn attribute_selectors_match() {
    load(
        ".n { height: 1px; width: 1px; }\n\
         [data-state] { width: 2px; }\n\
         .n[data-state=open] { width: 3px; }\n\
         .n[data-state=OPEN i] { width: 4px; }\n\
         [aria-x~=b] { width: 5px; }\n\
         [aria-x|=en] { width: 6px; }\n\
         [aria-x^=pre] { width: 7px; }\n\
         [aria-x$=post] { width: 8px; }\n\
         [aria-x*=mid] { width: 9px; }\n\
         .n:not([data-y]) { height: 2px; }\n\
         [class~=m] { width: 10px; }\n\
         [disabled] { width: 11px; }\n\
         .n[inert] { width: 12px; }",
    );
    let root = plain();
    let n = view("n");
    add(root, &[n]);
    let width = |attr: &str, value: Option<&str>| {
        set_attr(n, attr, value);
        solve(root, 100.0, 100.0);
        let w = frame(n)[2];
        set_attr(n, attr, None);
        w
    };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(n), [0.0, 0.0, 1.0, 2.0], "no attribute: :not([data-y]) holds");
    assert_eq!(width("data-state", Some("x")), 2.0);
    assert_eq!(width("data-state", Some("open")), 4.0, "later and as specific");
    assert_eq!(width("data-state", Some("Open")), 4.0);
    assert_eq!(width("aria-x", Some("a b c")), 5.0);
    assert_eq!(width("aria-x", Some("en-US")), 6.0);
    assert_eq!(width("aria-x", Some("prefix")), 7.0);
    assert_eq!(width("aria-x", Some("a-post")), 8.0);
    assert_eq!(width("aria-x", Some("amidst")), 9.0);
    assert_eq!(width("aria-x", Some("nothing")), 1.0);
    // Names in any case.
    assert_eq!(width("DATA-State", Some("y")), 2.0);
    set_attr(n, "data-y", Some(""));
    solve(root, 100.0, 100.0);
    assert_eq!(frame(n)[3], 1.0, "[data-y] present");
    set_attr(n, "data-y", None);
    // `class` is the classes.
    set_class(n, "n m");
    solve(root, 100.0, 100.0);
    assert_eq!(frame(n)[2], 10.0);
    set_class(n, "n");
    // Reflected from the flags.
    unsafe { nuc_node_set_flags(n, 1 | 2) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(n)[2], 11.0);
    unsafe { nuc_node_set_flags(n, 8) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(n)[2], 12.0);
    unsafe { nuc_node_set_flags(n, 0) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(n)[2], 1.0);
}

fn set_class(n: *mut Node, class: &str) {
    unsafe { nuc_node_set_class_name(n, class.as_ptr().cast(), class.len()) };
}

/// An attribute read on another node: an ancestor (Tailwind's `group-data-[…]:`), a sibling, inside
/// `:has()` and `:nth-child(of S)`.
#[test]
fn attributes_on_other_nodes() {
    load(
        ".x { width: 1px; height: 1px; }\n\
         :where(.group)[data-state=open] .x { width: 2px; }\n\
         [data-on] + .x { height: 3px; }\n\
         .card:has([aria-invalid=true]) { padding: 4px; }\n\
         .x:nth-child(1 of [data-on]) { margin-left: 5px; }",
    );
    let root = plain();
    let group = view("group");
    let card = view("card");
    add(root, &[group]);
    let a = view("x");
    let b = view("x");
    add(group, &[card]);
    add(card, &[a, b]);
    solve(root, 100.0, 100.0);
    assert_eq!(frame(b), [0.0, 1.0, 1.0, 1.0]);
    set_attr(group, "data-state", Some("open"));
    solve(root, 100.0, 100.0);
    assert_eq!(frame(a)[2], 2.0);
    assert_eq!(frame(b)[2], 2.0);
    set_attr(a, "data-on", Some(""));
    solve(root, 100.0, 100.0);
    assert_eq!(frame(b)[3], 3.0);
    assert_eq!(frame(a)[0], 5.0);
    set_attr(b, "aria-invalid", Some("true"));
    solve(root, 100.0, 100.0);
    assert_eq!(insets(card), [4.0; 4]);
    set_attr(b, "aria-invalid", Some("false"));
    set_attr(group, "data-state", None);
    solve(root, 100.0, 100.0);
    assert_eq!(insets(card), [0.0; 4]);
    assert_eq!(frame(a)[2], 1.0);
}

/// `:enabled` / `:disabled` on controls only; `:read-write` on an editable text field only.
#[test]
fn form_states() {
    const TEXT_INPUT: u16 = 5;
    load(
        ".n { width: 1px; height: 1px; }\n\
         .n:enabled { width: 2px; }\n\
         .n:disabled { width: 3px; }\n\
         .n:read-write { height: 4px; }\n\
         .n:read-only { margin-left: 5px; }",
    );
    let root = plain();
    let v = view("n");
    let f = view("n");
    unsafe { nuc_node_set_element(f, TEXT_INPUT) };
    add(root, &[v, f]);
    solve(root, 100.0, 100.0);
    assert_eq!(frame(v), [5.0, 0.0, 1.0, 1.0], "a View without `disabled`: neither, read-only");
    assert_eq!(frame(f)[2..], [2.0, 4.0], "a field: enabled, read-write");
    unsafe { nuc_node_set_flags(v, 1) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(v)[2], 2.0, "a View with `disabled` false: enabled");
    unsafe {
        nuc_node_set_flags(v, 1 | 2);
        nuc_node_set_flags(f, 4);
    }
    solve(root, 100.0, 100.0);
    assert_eq!(frame(v)[2], 3.0);
    assert_eq!(frame(f), [5.0, 1.0, 2.0, 1.0], "a read-only field: enabled, read-only");
    unsafe { nuc_node_set_flags(f, 2) };
    solve(root, 100.0, 100.0);
    assert_eq!(frame(f)[2..], [3.0, 1.0], "a disabled field: disabled, read-only");
}

/// One of nucss's `View`s without a `className` (it has its element).
fn our_view() -> *mut Node {
    let n = NLCreate(1.0);
    unsafe { nuc_node_set_element(n, VIEW) };
    n
}

/// `style::field` bits of the `layout` prop, as `src/layoutMask.ts` sends them.
const DIRECTION_BIT: u64 = 1 << 10;
const HEIGHT_BIT: u64 = 1 << 1;
const WIDTH_BIT: u64 = 1 << 0;
const PADDING_BITS: u64 = 0b1111 << 26;

#[test]
fn our_view_without_a_class_is_a_css_block_and_its_layout_prop_an_inline_style() {
    // No rule reaches these views. A `View` of ours is a `div`: `display: block`, so a
    // `flexDirection: 'row'` of its `layout` prop does nothing; its children stack as blocks and
    // stretch to its width.
    load(".other { width: 1px; }");
    let root = plain();
    let list = our_view();
    let (a, b) = (our_view(), our_view());
    unsafe {
        NLSetFlexDirection(list, 1);
        nuc_node_set_inline_mask(list, DIRECTION_BIT);
        for n in [a, b] {
            NLSetHeight(n, 10.0, POINT);
            nuc_node_set_inline_mask(n, HEIGHT_BIT);
        }
    }
    add(root, &[list]);
    add(list, &[a, b]);
    solve(root, 200.0, 400.0);
    assert_eq!(frame(a), [0.0, 0.0, 200.0, 10.0]);
    assert_eq!(frame(b), [0.0, 10.0, 200.0, 10.0]);
    assert_eq!(frame(list), [0.0, 0.0, 200.0, 20.0]);
}

#[test]
fn the_layout_props_display_makes_our_view_a_flex_container_with_css_defaults() {
    load(".other { width: 1px; }");
    let root = plain();
    let row = our_view();
    let (a, b) = (our_view(), our_view());
    unsafe {
        nuc_node_set_display(row, 2);
        nuc_node_set_inline_mask(row, 0);
        // CSS's `flex-shrink: 1`: two 150 pt items in 200 pt share the overflow.
        for n in [a, b] {
            NLSetWidth(n, 150.0, POINT);
            NLSetHeight(n, 10.0, POINT);
            nuc_node_set_inline_mask(n, WIDTH_BIT | HEIGHT_BIT);
        }
    }
    add(root, &[row]);
    add(row, &[a, b]);
    solve(root, 200.0, 400.0);
    // `display: flex` with CSS's `flex-direction: row`.
    assert_eq!(frame(a), [0.0, 0.0, 100.0, 10.0]);
    assert_eq!(frame(b), [100.0, 0.0, 100.0, 10.0]);
    // Unset again: a block.
    unsafe { nuc_node_set_display(row, 0) };
    solve(root, 200.0, 400.0);
    assert_eq!(frame(b), [0.0, 10.0, 150.0, 10.0]);
    // Hidden (NitroUI's `hideInstance`) beats it.
    unsafe {
        nuc_node_set_display(row, 2);
        NLSetHidden(row, true);
    }
    solve(root, 200.0, 400.0);
    assert_eq!(frame(row), [0.0, 0.0, 0.0, 0.0]);
}

#[test]
fn an_important_display_beats_the_layout_props() {
    load(".grid { display: grid !important; grid-template-columns: 50px 50px; }");
    let root = plain();
    let g = view("grid");
    let (a, b) = (our_view(), our_view());
    unsafe {
        nuc_node_set_display(g, 2);
        for n in [a, b] {
            NLSetHeight(n, 10.0, POINT);
            nuc_node_set_inline_mask(n, HEIGHT_BIT);
        }
    }
    add(root, &[g]);
    add(g, &[a, b]);
    solve(root, 200.0, 400.0);
    assert_eq!(frame(b), [50.0, 0.0, 50.0, 10.0]);
}

#[test]
fn our_view_is_a_css_box_without_any_stylesheet() {
    // No stylesheet loaded at all: still `display: block` and CSS's `box-sizing: content-box`.
    let root = plain();
    let block = our_view();
    let (a, b) = (our_view(), our_view());
    unsafe {
        NLSetFlexDirection(block, 1);
        for e in 0..4 {
            NLSetPadding(block, e, 5.0, POINT);
        }
        NLSetWidth(block, 100.0, POINT);
        nuc_node_set_inline_mask(block, DIRECTION_BIT | PADDING_BITS | WIDTH_BIT);
        for n in [a, b] {
            NLSetHeight(n, 10.0, POINT);
            nuc_node_set_inline_mask(n, HEIGHT_BIT);
        }
    }
    add(root, &[block]);
    add(block, &[a, b]);
    solve(root, 300.0, 400.0);
    assert_eq!(frame(block), [0.0, 0.0, 110.0, 30.0]);
    assert_eq!(frame(a), [5.0, 5.0, 100.0, 10.0]);
    assert_eq!(frame(b), [5.0, 15.0, 100.0, 10.0]);
}

#[test]
fn nitro_uis_own_views_keep_nitro_uis_semantics_without_a_stylesheet() {
    // A tree of NitroUI's components alone: a column with `flex-shrink: 0`, as Yoga.
    let root = plain();
    let col = plain();
    let (a, b) = (plain(), plain());
    unsafe {
        for n in [a, b] {
            NLSetHeight(n, 300.0, POINT);
        }
    }
    add(root, &[col]);
    add(col, &[a, b]);
    solve(root, 200.0, 400.0);
    assert_eq!(frame(b), [0.0, 300.0, 200.0, 300.0]);
}

fn set_root_classes(classes: &str) {
    unsafe { nuc_node_set_class_name(nuc_document_root(), classes.as_ptr().cast(), classes.len()) };
}

fn set_root_attribute(name: &str, value: Option<&str>) {
    let v = value.unwrap_or("");
    unsafe {
        nuc_node_set_attribute(
            nuc_document_root(),
            name.as_ptr().cast(),
            name.len(),
            if value.is_some() { v.as_ptr().cast() } else { std::ptr::null() },
            v.len(),
        )
    };
}

#[test]
fn classes_on_the_document_root_reach_every_tree() {
    load(".dark .card { width: 50px } .card { width: 10px; height: 5px }");
    let (r1, r2) = (plain(), plain());
    let (c1, c2) = (view("card"), view("card"));
    add(r1, &[c1]);
    add(r2, &[c2]);
    solve(r1, 300.0, 300.0);
    solve(r2, 300.0, 300.0);
    assert_eq!(frame(c1)[2], 10.0);
    set_root_classes("dark theme-blue");
    solve(r1, 300.0, 300.0);
    solve(r2, 300.0, 300.0);
    assert_eq!(frame(c1)[2], 50.0);
    assert_eq!(frame(c2)[2], 50.0);
    set_root_classes("");
    solve(r1, 300.0, 300.0);
    assert_eq!(frame(c1)[2], 10.0);
}

#[test]
fn root_custom_properties_by_class_attribute_and_tailwinds_dark_variant() {
    load(
        ":root { --w: 10px } :root.theme-blue { --w: 70px } [data-size=big] .card { height: 40px } \
         .card { width: var(--w); height: 5px } .x:where(.dark, .dark *) { width: 33px } .x { height: 1px }",
    );
    let root = plain();
    let (card, x) = (view("card"), view("x"));
    add(root, &[card, x]);
    solve(root, 300.0, 300.0);
    assert_eq!(frame(card)[2..], [10.0, 5.0]);
    assert_eq!(frame(x)[2], 300.0);
    set_root_classes("theme-blue dark");
    set_root_attribute("data-size", Some("big"));
    solve(root, 300.0, 300.0);
    assert_eq!(frame(card)[2..], [70.0, 40.0]);
    assert_eq!(frame(x)[2], 33.0);
    set_root_attribute("data-size", None);
    solve(root, 300.0, 300.0);
    assert_eq!(frame(card)[3], 5.0);
}

#[test]
fn root_matches_the_document_root_alone_not_a_trees_top_view() {
    // On the web `:root` is `<html>`: a tree's top view (`<body>`'s place) is not it.
    load(":root { padding: 7px } .a { height: 10px }");
    let root = plain();
    let a = view("a");
    add(root, &[a]);
    solve(root, 300.0, 300.0);
    assert_eq!(insets(root), [0.0; 4]);
    assert_eq!(frame(a), [0.0, 0.0, 300.0, 10.0]);
}

#[test]
fn rem_is_the_document_roots_font_size() {
    // `rem` follows `:root { font-size }` (CSS Values 4); without one it is 16 pt times the
    // user's text scale.
    load(".a { width: 2rem; height: 1em } .b { width: 3rem; height: 2em; font-size: 10px }");
    let root = plain();
    let (a, b) = (view("a"), view("b"));
    add(root, &[a, b]);
    solve(root, 300.0, 300.0);
    assert_eq!(frame(a)[2..], [32.0, 16.0]);
    load(":root { font-size: 20px } .a { width: 2rem; height: 1em } .b { width: 3rem; height: 2em; font-size: 10px }");
    solve(root, 300.0, 300.0);
    assert_eq!(frame(a)[2..], [40.0, 20.0]);
    assert_eq!(frame(b)[2..], [60.0, 20.0]);
    // The root's own `rem` is the initial one: `font-size: 2rem` there is 32 pt.
    load(":root { font-size: 2rem } .a { width: 1rem; height: 1em }");
    solve(root, 300.0, 300.0);
    assert_eq!(frame(a)[2..], [32.0, 32.0]);
}

#[test]
fn a_padded_text_in_a_column_wraps_at_its_content_width() {
    // 11 words of 30: 330 wide on one line. The column is 342 wide and the text has 16 px of padding on each
    // side, so its content box is 310 wide: two lines, 40 tall (Chrome: the line box is the content box). A text
    // measured at its border box's width (342) would fit on one line, get 20, and be drawn cut at 310.
    load(".col { display: flex; flex-direction: column; width: 342px; } .t { padding: 0 16px; }");
    for min_content in [false, true] {
        let root = plain();
        let col = view("col");
        let t = view("t");
        unsafe {
            nuc_node_set_element(t, 2);
            NLSetMeasureCallback(t, 11usize as *mut std::ffi::c_void, Some(words_measure));
            if min_content {
                nuc_node_set_min_content(t, std::ptr::null_mut(), Some(one_word));
            }
        }
        add(root, &[col]);
        add(col, &[t]);
        solve(root, 400.0, 800.0);
        assert_eq!(frame(t), [0.0, 0.0, 342.0, 40.0], "min-content told: {min_content}");
        assert_eq!(insets(t), [0.0, 16.0, 0.0, 16.0]);
        unsafe {
            NLRemoveChild(col, t);
            NLDestroy(t);
            NLRemoveChild(root, col);
            NLDestroy(col);
            NLDestroy(root);
        }
    }
}

/// Registered custom properties compute on the declaring element (CSS Properties and Values API 1
/// §2.4): `--gap: 2em` on a parent with `font-size: 10px` computes to `20px` and is inherited as
/// `20px` by a child with `font-size: 20px` (whereas an unregistered property stays `2em` and
/// resolves to `40px` on the child).
#[test]
fn registered_custom_property_computes_on_declaring_element() {
    load(
        "@property --gap { syntax: '<length>'; inherits: true; initial-value: 0px; } \
         .parent { font-size: 10px; --gap: 2em; --unreg: 2em; } \
         .child { font-size: 20px; width: var(--gap); height: var(--unreg); } \
         .redecl { font-size: 20px; --gap: 1.5em; width: var(--gap); height: 10px; }",
    );
    let root = plain();
    let parent = view("parent");
    let child = view("child");
    let redecl = view("redecl");
    add(root, &[parent]);
    add(parent, &[child, redecl]);
    solve(root, 300.0, 300.0);
    // Registered `--gap` inherited from `.parent`: 2 * 10px = 20px.
    // Unregistered `--unreg` substituted on `.child`: 2 * 20px = 40px.
    assert_eq!(frame(child)[2..], [20.0, 40.0]);
    // Redeclared on `.redecl`: 1.5 * 20px = 30px.
    assert_eq!(frame(redecl)[2..], [30.0, 10.0]);
    unsafe {
        NLRemoveChild(parent, child);
        NLRemoveChild(parent, redecl);
        NLDestroy(child);
        NLDestroy(redecl);
        NLRemoveChild(root, parent);
        NLDestroy(parent);
        NLDestroy(root);
    }
}
