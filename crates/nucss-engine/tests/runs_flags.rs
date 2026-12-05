//! A text with runs is flagged for layout (it is a leaf whatever its children) only while it has them; a run under
//! a view flags nothing. One test in its own file: the count is the process's.

use std::ffi::{c_int, c_void};

use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::{layout_flagged_nodes, texts_with_runs};

unsafe extern "C" fn measure(_: *mut c_void, _: f32, _: c_int, _: f32, _: c_int) -> NLSize {
    NLSize { width: 50.0, height: 10.0 }
}

#[test]
fn only_a_text_with_runs_is_flagged() {
    let root = NLCreate(1.0);
    let view = NLCreate(1.0);
    let text = NLCreate(1.0);
    let (a, b, stray) = (NLCreate(1.0), NLCreate(1.0), NLCreate(1.0));
    unsafe {
        nuc_node_set_element(view, 1);
        nuc_node_set_element(text, 2);
        NLSetMeasureCallback(text, std::ptr::null_mut(), Some(measure));
        for run in [a, b, stray] {
            nuc_node_set_element(run, 7);
        }
        NLAppendChild(root, view);
        NLAppendChild(view, text);
        assert_eq!(layout_flagged_nodes(), 0);
        // A run under a view: no text, nothing flagged, the view's layout untouched.
        NLAppendChild(view, stray);
        assert_eq!(layout_flagged_nodes(), 0);
        assert_eq!(texts_with_runs(), 0);
        NLAppendChild(text, a);
        NLAppendChild(a, b);
        assert_eq!(layout_flagged_nodes(), 1, "the text, once");
        assert_eq!(texts_with_runs(), 1, "the text, once");
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
        assert_eq!(NLGetFrame(text).height, 10.0);
        for n in [b, a, stray, text, view, root] {
            NLDestroy(n);
        }
    }
    assert_eq!(layout_flagged_nodes(), 0);
    assert_eq!(texts_with_runs(), 0);
}
