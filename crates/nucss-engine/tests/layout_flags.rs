//! The count of nodes carrying a flag layout reads (`display: contents`, a containing block by `transform`, `nowrap`):
//! while it is 0, layout reads no node's flags. It must follow every way a flag comes and goes, and never stay above 0
//! once no node has one, or a tree without these properties would pay for them for good. One test in its own binary:
//! the count is the process's.

use std::ffi::{c_int, c_void};

use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::{Node, layout_flagged_nodes};

const VIEW: u16 = 1;

unsafe extern "C" fn on_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}
unsafe extern "C" fn measure(_: *mut c_void, _: f32, _: c_int, _: f32, _: c_int) -> NLSize {
    NLSize { width: 40.0, height: 16.0 }
}

fn sheet(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) }, 0);
}

fn node(class: &str) -> *mut Node {
    let n = NLCreate(0.0);
    unsafe {
        nuc_node_set_element(n, VIEW);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, 1 as *mut c_void, Some(on_frame));
    }
    n
}

fn text(class: &str) -> *mut Node {
    let n = node(class);
    unsafe { NLSetMeasureCallback(n, 1 as *mut c_void, Some(measure)) };
    n
}

fn set_class(n: *mut Node, class: &str) {
    unsafe { nuc_node_set_class_name(n, class.as_ptr().cast(), class.len()) };
}

fn solve(root: *mut Node) {
    unsafe {
        NLSolve(root, 300.0, 200.0);
        NLApplyLayout(root);
    }
}

fn frames(nodes: &[*mut Node]) -> Vec<[f32; 4]> {
    nodes
        .iter()
        .map(|n| {
            let f = unsafe { NLGetFrame(*n) };
            [f.x, f.y, f.width, f.height]
        })
        .collect()
}

const CSS: &str = ".row { display: flex; gap: 5px } .c { display: contents } .t { transform: translateX(0) }
                   .n { white-space: nowrap } .i { width: 30px; height: 20px }
                   .f { position: fixed; top: 0; left: 0; width: 10px; height: 10px }";

#[test]
fn the_count_follows_every_way_a_flag_comes_and_goes() {
    assert_eq!(layout_flagged_nodes(), 0);
    sheet(CSS);
    let root = node("row");
    let a = node("i");
    let box_ = node("c");
    let b = node("i");
    let label = text("i");
    unsafe {
        NLAppendChild(root, a);
        NLAppendChild(root, box_);
        NLAppendChild(box_, b);
        NLAppendChild(root, label);
    }
    solve(root);
    assert_eq!(layout_flagged_nodes(), 1, "the contents box");

    // A class takes the flag away, another gives two.
    set_class(box_, "i");
    solve(root);
    assert_eq!(layout_flagged_nodes(), 0);
    set_class(box_, "c t");
    set_class(label, "i n");
    solve(root);
    assert_eq!(layout_flagged_nodes(), 2);

    // The flagged text removed and destroyed.
    unsafe {
        NLRemoveChild(root, label);
        NLDestroy(label);
    }
    solve(root);
    assert_eq!(layout_flagged_nodes(), 1);

    // A whole flagged subtree destroyed (the contents box and its child, leaves first and root last).
    let inner = node("t");
    let leaf = node("i n");
    unsafe {
        NLAppendChild(b, inner);
        NLAppendChild(inner, leaf);
    }
    solve(root);
    assert_eq!(layout_flagged_nodes(), 3);
    unsafe {
        NLRemoveChild(root, box_);
        for n in [leaf, inner, b, box_] {
            NLDestroy(n);
        }
    }
    solve(root);
    assert_eq!(layout_flagged_nodes(), 0, "nothing flagged is left");

    // A stylesheet replaced (hot reload): the flags follow the new rules, and back.
    let c2 = node("c");
    let d = node("i");
    unsafe {
        NLAppendChild(root, c2);
        NLAppendChild(c2, d);
    }
    solve(root);
    assert_eq!(layout_flagged_nodes(), 1);
    sheet(".row { display: flex; gap: 5px } .i { width: 30px; height: 20px }");
    solve(root);
    assert_eq!(layout_flagged_nodes(), 0);
    sheet(CSS);
    solve(root);
    assert_eq!(layout_flagged_nodes(), 1);

    // The frames after all of it equal a tree built at once.
    let now = frames(&[root, a, c2, d]);
    let root2 = node("row");
    let a2 = node("i");
    let c3 = node("c");
    let d2 = node("i");
    unsafe {
        NLAppendChild(root2, a2);
        NLAppendChild(root2, c3);
        NLAppendChild(c3, d2);
    }
    solve(root2);
    assert_eq!(frames(&[root2, a2, c3, d2]), now);

    // Every node destroyed: 0.
    for n in [d2, c3, a2, root2, d, c2, a, root] {
        unsafe { NLDestroy(n) };
    }
    let probe = node("i");
    solve(probe);
    assert_eq!(layout_flagged_nodes(), 0);
}
