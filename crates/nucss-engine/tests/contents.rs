//! `display: contents` (CSS Display 3 §2.5): the box is gone, its children are laid out as its parent's — also when
//! children come and go after the first layout, and when a box becomes or stops being `contents`.

use std::ffi::c_void;

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

const VIEW: u16 = 1;

unsafe extern "C" fn on_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

fn setup(css: &str) {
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

fn solve(root: *mut Node) {
    unsafe {
        NLSolve(root, 400.0, 300.0);
        NLApplyLayout(root);
    }
}

fn frame(n: *mut Node) -> [f32; 4] {
    let f = unsafe { NLGetFrame(n) };
    [f.x, f.y, f.width, f.height]
}

#[test]
fn children_of_a_contents_box_are_its_parents_items_as_they_come_and_go() {
    setup(".row { display: flex; gap: 10px; padding: 5px } .c { display: contents } .i { width: 50px; height: 20px }");
    let root = node("row");
    let a = node("i");
    let c = node("c");
    let b = node("i");
    unsafe {
        NLAppendChild(root, a);
        NLAppendChild(root, c);
        NLAppendChild(c, b);
    }
    solve(root);
    // `b` is the row's second item; the contents view spans the row from its corner.
    assert_eq!(frame(a), [5.0, 5.0, 50.0, 20.0]);
    assert_eq!(frame(b), [65.0, 5.0, 50.0, 20.0]);
    assert_eq!(frame(c), [0.0, 0.0, 410.0, 310.0]);
    // A child put into the contents box after the first layout: the row's third item.
    let d = node("i");
    unsafe { NLAppendChild(c, d) };
    solve(root);
    assert_eq!(frame(d), [125.0, 5.0, 50.0, 20.0]);
    // Taken out again.
    unsafe { NLRemoveChild(c, b) };
    solve(root);
    assert_eq!(frame(d), [65.0, 5.0, 50.0, 20.0]);
    // The box stops being `contents`: a block item holding `d`.
    unsafe { nuc_node_set_class_name(c, "i".as_ptr().cast(), 1) };
    solve(root);
    assert_eq!(frame(c), [65.0, 5.0, 50.0, 20.0]);
    assert_eq!(frame(d), [0.0, 0.0, 50.0, 20.0]);
    // And `contents` again.
    unsafe { nuc_node_set_class_name(c, "c".as_ptr().cast(), 1) };
    solve(root);
    assert_eq!(frame(d), [65.0, 5.0, 50.0, 20.0]);
}

#[test]
fn order_sorts_a_contents_boxs_children_among_the_items() {
    setup(".row { display: flex } .c { display: contents } .i { width: 50px; height: 20px } .first { order: -1 }");
    let root = node("row");
    let a = node("i");
    let c = node("c");
    let b = node("i first");
    unsafe {
        NLAppendChild(root, a);
        NLAppendChild(root, c);
        NLAppendChild(c, b);
    }
    solve(root);
    assert_eq!(frame(b), [0.0, 0.0, 50.0, 20.0]);
    assert_eq!(frame(a), [50.0, 0.0, 50.0, 20.0]);
}
