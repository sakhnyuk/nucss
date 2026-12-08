//! The count of live attached nodes that do not follow CSS (`!follows_css() && !parent.is_null()`):
//! while it is 0, layout skips Yoga's `fit_to_parent` and `record_fit`. One test in its own binary:
//! the count is process-wide.

use std::ffi::{c_int, c_void};
use std::thread;

use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::{Node, non_css_attached_nodes};

const NONE: u16 = 0;
const VIEW: u16 = 1;
const SCROLL_CONTENT: u16 = 6;

unsafe extern "C" fn on_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}
unsafe extern "C" fn wrap_label(_: *mut c_void, w: f32, wm: c_int, _h: f32, _hm: c_int) -> NLSize {
    let natural = 300.0_f32;
    let width = match wm {
        1 => w,
        2 => natural.min(w),
        _ => natural,
    };
    let lines = (natural / width.max(1.0)).ceil().max(1.0);
    NLSize { width, height: lines * 20.0 }
}

fn load_sheet(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) }, 0);
}

fn css_node(element: u16, class: &str) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(n, element);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, 1 as *mut c_void, Some(on_frame));
    }
    n
}

fn prop_node() -> *mut Node {
    let n = NLCreate(1.0);
    unsafe { NLSetFrameCallback(n, 1 as *mut c_void, Some(on_frame)) };
    n
}

#[test]
fn tracks_attached_non_css_nodes_across_full_lifecycle() {
    assert_eq!(non_css_attached_nodes(), 0);
    load_sheet(
        "
        .row { display: flex; flex-direction: row; width: 120px; position: relative; }
        .box { width: 40px; height: 20px; }
        .abs { position: absolute; top: 0; left: 0; }
        ",
    );

    // Pure CSS tree + internal document_root (which has !follows_css() but parent == null).
    let root = css_node(VIEW, "row");
    let child = css_node(VIEW, "box");
    unsafe {
        NLAppendChild(root, child);
        NLSolve(root, 120.0, 200.0);
    }
    assert_eq!(
        non_css_attached_nodes(),
        0,
        "document_root and pure CSS nodes must keep count at 0"
    );

    // Detached non-CSS node does not count until attached.
    let nitro = prop_node();
    assert_eq!(non_css_attached_nodes(), 0);

    unsafe { NLAppendChild(root, nitro) };
    assert_eq!(non_css_attached_nodes(), 1);

    // Re-inserting an already-attached non-CSS node must not double-count.
    unsafe { NLAppendChild(root, nitro) };
    assert_eq!(non_css_attached_nodes(), 1);

    // Removing decrements back to 0.
    unsafe { NLRemoveChild(root, nitro) };
    assert_eq!(non_css_attached_nodes(), 0);

    // Re-attach and toggle element: NONE -> VIEW -> SCROLL_CONTENT -> NONE.
    unsafe {
        NLAppendChild(root, nitro);
        assert_eq!(non_css_attached_nodes(), 1);
        nuc_node_set_element(nitro, VIEW);
        assert_eq!(non_css_attached_nodes(), 0);
        nuc_node_set_element(nitro, SCROLL_CONTENT);
        assert_eq!(non_css_attached_nodes(), 0);
        nuc_node_set_element(nitro, NONE);
        assert_eq!(non_css_attached_nodes(), 1);
    }

    // Switching an attached CSS child (even OOF / after cached solve) to non-CSS marks ancestors
    // dirty so `parent.fit` is populated on the next solve.
    let oof_child = css_node(VIEW, "abs");
    unsafe {
        NLSetMeasureCallback(oof_child, std::ptr::null_mut(), Some(wrap_label));
        NLRemoveChild(root, nitro);
        assert_eq!(non_css_attached_nodes(), 0);
        NLAppendChild(root, oof_child);
        NLSolve(root, 120.0, 200.0);
        NLApplyLayout(root);
        let css_frame = NLGetFrame(oof_child);
        // Under CSS, abs child wraps to containing block width 120.
        assert_eq!(css_frame.width, 120.0);

        // Toggle to non-CSS while attached and re-solve; count becomes 1 and layout stays valid.
        nuc_node_set_element(oof_child, NONE);
        assert_eq!(non_css_attached_nodes(), 1);
        NLSolve(root, 120.0, 200.0);
        NLApplyLayout(root);
        let nitro_frame = NLGetFrame(oof_child);
        assert_eq!(nitro_frame.width, 120.0);

        NLRemoveChild(root, oof_child);
        NLDestroy(oof_child);
        assert_eq!(non_css_attached_nodes(), 0);
    }

    // Destroying a parent with non-CSS children still attached must decrement for every child.
    let parent = css_node(VIEW, "row");
    let c1 = prop_node();
    let c2 = prop_node();
    unsafe {
        NLAppendChild(parent, c1);
        NLAppendChild(parent, c2);
        assert_eq!(non_css_attached_nodes(), 2);
        NLDestroy(parent);
        assert_eq!(non_css_attached_nodes(), 0);
        NLDestroy(c1);
        NLDestroy(c2);
        assert_eq!(non_css_attached_nodes(), 0);
    }

    // Destroying an attached non-CSS node from another thread defers until drain on owner thread.
    let bg_child = prop_node();
    unsafe { NLAppendChild(root, bg_child) };
    assert_eq!(non_css_attached_nodes(), 1);
    let addr = bg_child as usize;
    thread::spawn(move || unsafe { NLDestroy(addr as *mut Node) })
        .join()
        .unwrap();
    // Still 1 until owner thread drains pending destroys.
    assert_eq!(non_css_attached_nodes(), 1);
    unsafe { NLSolve(root, 120.0, 200.0) };
    assert_eq!(non_css_attached_nodes(), 0);

    unsafe {
        NLDestroy(nitro);
        NLDestroy(child);
        NLDestroy(root);
    }
    assert_eq!(non_css_attached_nodes(), 0);
}
