//! `nuc_node_measure`: a view's own measure function, called directly (what the probe's canary of the
//! text rule reads, docs/internals/TAFFY-PERF.md).

use std::cell::Cell;
use std::ffi::{c_int, c_void};

use nucss_engine::css_ffi::nuc_node_measure;
use nucss_engine::ffi::*;

thread_local! {
    static CALLS: Cell<u32> = const { Cell::new(0) };
}

unsafe extern "C" fn label(_: *mut c_void, w: f32, wm: c_int, h: f32, hm: c_int) -> NLSize {
    CALLS.with(|c| c.set(c.get() + 1));
    NLSize {
        width: if wm == 0 { 90.0 } else { w },
        height: if hm == 1 { h } else { 20.0 },
    }
}

#[test]
fn a_node_s_measure_function_is_called_as_asked_and_nothing_is_kept() {
    let n = NLCreate(1.0);
    let (mut w, mut h) = (0.0f32, 0.0f32);
    unsafe {
        assert!(!nuc_node_measure(n, 100.0, 1, f32::NAN, 0, &mut w, &mut h));
        NLSetMeasureCallback(n, std::ptr::null_mut(), Some(label));
        assert!(nuc_node_measure(n, 100.0, 1, f32::NAN, 0, &mut w, &mut h));
        assert_eq!((w, h), (100.0, 20.0));
        assert!(nuc_node_measure(n, 100.0, 1, f32::NAN, 0, &mut w, &mut h));
        assert!(nuc_node_measure(n, f32::NAN, 0, 33.0, 1, &mut w, &mut h));
        assert_eq!((w, h), (90.0, 33.0));
    }
    // Every call reached the function: nothing was reused.
    assert_eq!(CALLS.with(Cell::get), 3);
    // A layout afterwards measures for itself (the direct calls left nothing behind).
    unsafe {
        NLSolve(n, 100.0, f32::NAN);
    }
    assert!(CALLS.with(Cell::get) > 3);
    unsafe { NLDestroy(n) };
}
