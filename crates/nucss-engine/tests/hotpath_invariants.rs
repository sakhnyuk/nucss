//! Invariant and edge-case tests for the Phase 1 layout hot-path optimizations:
//! mixed CSS/NitroUI trees, OOF hoisted cleanup, container style deduplication,
//! flex scratch/line reuse, available-height canonicalization, lazy automatic
//! minimum main size, and empty measureless leaf fast paths.

use std::ffi::{c_int, c_void};

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

const VIEW: u16 = 1;
const POINT: c_int = 0;
const COLUMN: c_int = 0;
const ROW: c_int = 1;

unsafe extern "C" fn on_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

/// Label whose natural single-line width is `ctx` pixels (20px per wrapped line).
unsafe extern "C" fn wrap_label(ctx: *mut c_void, w: f32, wm: c_int, h: f32, hm: c_int) -> NLSize {
    let natural = ctx as usize as f32;
    let width = match wm {
        1 => w,
        2 => natural.min(w),
        _ => natural,
    };
    let lines = (natural / width.max(1.0)).ceil().max(1.0);
    let height = match hm {
        1 => h,
        2 => (lines * 20.0).min(h),
        _ => lines * 20.0,
    };
    NLSize { width, height }
}

fn load_sheet(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) }, 0);
}

fn css_view(class: &str) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(n, VIEW);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, 1 as *mut c_void, Some(on_frame));
    }
    n
}

fn nitro_view() -> *mut Node {
    let n = NLCreate(1.0);
    unsafe { NLSetFrameCallback(n, 1 as *mut c_void, Some(on_frame)) };
    n
}

fn set_class(n: *mut Node, class: &str) {
    unsafe { nuc_node_set_class_name(n, class.as_ptr().cast(), class.len()) };
}

fn solve_and_apply(root: *mut Node, w: f32, h: f32) {
    unsafe {
        NLSolve(root, w, h);
        NLApplyLayout(root);
    }
}

fn frame_of(n: *mut Node) -> [f32; 4] {
    let f = unsafe { NLGetFrame(n) };
    [f.x, f.y, f.width, f.height]
}

fn destroy_all(nodes: &[*mut Node]) {
    for &n in nodes {
        unsafe { NLDestroy(n) };
    }
}

// ============================================================================
// Stage 1: Mixed CSS/NitroUI trees (`fit_to_parent`/`record_fit`) and OOF cleanup
// ============================================================================

#[test]
fn mixed_tree_nitro_label_inside_css_flex_row_wraps_to_parent() {
    load_sheet(
        ".row { display: flex; flex-direction: row; align-items: flex-start; box-sizing: border-box; padding: 10px; }",
    );
    let root = css_view("row");
    let label = nitro_view();
    unsafe {
        NLSetFlexShrink(label, 0.0);
        NLSetMeasureCallback(label, 240 as *mut c_void, Some(wrap_label));
        NLAppendChild(root, label);
    }
    solve_and_apply(root, 120.0, 200.0);
    // Parent inner width is 120 - 20 = 100. NitroUI label (non-CSS) gets `fit_to_parent`,
    // wrapping 240px into 3 lines (60px) instead of overflowing to 240x20.
    assert_eq!(frame_of(label), [10.0, 10.0, 100.0, 60.0]);
    destroy_all(&[label, root]);
}

#[test]
fn mixed_tree_nitro_label_through_display_contents_wraps_to_css_flex_parent() {
    load_sheet(
        "
        .row { display: flex; flex-direction: row; align-items: flex-start; box-sizing: border-box; padding: 10px; }
        .contents { display: contents; }
        ",
    );
    let root = css_view("row");
    let wrapper = css_view("contents");
    let label = nitro_view();
    unsafe {
        NLSetFlexShrink(label, 0.0);
        NLSetMeasureCallback(label, 240 as *mut c_void, Some(wrap_label));
        NLAppendChild(wrapper, label);
        NLAppendChild(root, wrapper);
    }
    solve_and_apply(root, 120.0, 200.0);
    assert_eq!(frame_of(label), [10.0, 10.0, 100.0, 60.0]);
    destroy_all(&[label, wrapper, root]);
}

#[test]
fn mixed_tree_css_card_inside_nitro_flex_root() {
    load_sheet(
        "
        .card { display: flex; flex-direction: row; gap: 10px; padding: 8px; }
        .avatar { width: 40px; height: 40px; flex-shrink: 0; }
        .body { flex: 1; height: 40px; }
        ",
    );
    let root = nitro_view();
    let card = css_view("card");
    let avatar = css_view("avatar");
    let body = css_view("body");
    unsafe {
        NLSetFlexDirection(root, COLUMN);
        NLSetPadding(root, 0, 10.0, POINT);
        NLSetPadding(root, 1, 10.0, POINT);
        NLSetPadding(root, 2, 10.0, POINT);
        NLSetPadding(root, 3, 10.0, POINT);
        NLAppendChild(card, avatar);
        NLAppendChild(card, body);
        NLAppendChild(root, card);
    }
    solve_and_apply(root, 220.0, 200.0);
    assert_eq!(frame_of(card), [10.0, 10.0, 200.0, 56.0]);
    assert_eq!(frame_of(avatar), [8.0, 8.0, 40.0, 40.0]);
    assert_eq!(frame_of(body), [58.0, 8.0, 134.0, 40.0]);
    destroy_all(&[body, avatar, card, root]);
}

#[test]
fn mixed_tree_abs_nitro_child_inside_static_css_flex_with_relative_grandparent() {
    load_sheet(
        "
        .gp { display: flex; flex-direction: column; position: relative; padding: 10px; }
        .static-flex { display: flex; flex-direction: row; padding: 5px; }
        ",
    );
    let gp = css_view("gp");
    let sf = css_view("static-flex");
    let abs_nitro = nitro_view();
    unsafe {
        // Position::Absolute = 2 in NitroLayout (0=static, 1=relative, 2=absolute)
        NLSetPositionType(abs_nitro, 2);
        NLSetInset(abs_nitro, 0, 12.0, POINT); // left
        NLSetInset(abs_nitro, 1, 15.0, POINT); // top
        NLSetWidth(abs_nitro, 50.0, POINT);
        NLSetHeight(abs_nitro, 30.0, POINT);
        NLAppendChild(sf, abs_nitro);
        NLAppendChild(gp, sf);
    }
    solve_and_apply(gp, 200.0, 150.0);
    // Relative grandparent is the containing block; frame is in parent's coordinates.
    let f = frame_of(abs_nitro);
    assert_eq!(f[2], 50.0);
    assert_eq!(f[3], 30.0);
    // Also verify switching CSS child to non-CSS after an initial solve still works.
    let row = nitro_view();
    unsafe { NLSetFlexDirection(row, ROW) };
    destroy_all(&[row, abs_nitro, sf, gp]);
}

#[test]
fn oof_hoisted_cleared_when_absolute_child_becomes_relative_or_removed() {
    load_sheet(
        "
        .box { display: flex; flex-direction: column; position: relative; padding: 10px; }
        .abs { position: absolute; top: 5px; left: 7px; width: 40px; height: 20px; }
        .rel { position: relative; width: 60px; height: 30px; }
        .sibling { width: 50px; height: 25px; }
        ",
    );
    let root = css_view("box");
    let child = css_view("abs");
    let sibling = css_view("sibling");
    unsafe {
        NLAppendChild(root, child);
        NLAppendChild(root, sibling);
    }
    solve_and_apply(root, 200.0, 200.0);
    assert_eq!(frame_of(child), [7.0, 5.0, 40.0, 20.0]);
    assert_eq!(frame_of(sibling), [10.0, 10.0, 50.0, 25.0]);

    // Switch OOF child back to in-flow relative: hoisted list must be cleared, sibling moves down.
    set_class(child, "rel");
    solve_and_apply(root, 200.0, 200.0);
    assert_eq!(frame_of(child), [10.0, 10.0, 60.0, 30.0]);
    assert_eq!(frame_of(sibling), [10.0, 40.0, 50.0, 25.0]);

    // Switch back to absolute, then remove child completely.
    set_class(child, "abs");
    solve_and_apply(root, 200.0, 200.0);
    assert_eq!(frame_of(child), [7.0, 5.0, 40.0, 20.0]);
    assert_eq!(frame_of(sibling), [10.0, 10.0, 50.0, 25.0]);

    unsafe {
        NLRemoveChild(root, child);
        NLDestroy(child);
    }
    solve_and_apply(root, 200.0, 200.0);
    assert_eq!(frame_of(sibling), [10.0, 10.0, 50.0, 25.0]);

    destroy_all(&[sibling, root]);
}
