//! The provider through NitroUI's C contract, as the renderer and the views call it.

use std::cell::RefCell;
use std::ffi::{c_int, c_void};

use nucss_engine::Node;
use nucss_engine::ffi::*;

const POINT: c_int = 0;
const PERCENT: c_int = 1;
const ROW: c_int = 1;
const EDGES: [c_int; 4] = [0, 1, 2, 3];

thread_local! {
    static FRAMES: RefCell<Vec<(usize, [f32; 4])>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn record(ctx: *mut c_void, x: f32, y: f32, w: f32, h: f32) {
    FRAMES.with(|f| f.borrow_mut().push((ctx as usize, [x, y, w, h])));
}

fn take_frames() -> Vec<(usize, [f32; 4])> {
    FRAMES.with(|f| std::mem::take(&mut *f.borrow_mut()))
}

/// A label: 20.33 pt per line, words of 30 pt, wrapped to an upper bound.
unsafe extern "C" fn label(ctx: *mut c_void, w: f32, wm: c_int, h: f32, hm: c_int) -> NLSize {
    let words = ctx as usize as f32;
    let natural = words * 30.0;
    let width = match wm {
        1 => w,
        2 => natural.min(w),
        _ => natural,
    };
    let per_line = (width / 30.0).floor().max(1.0);
    let lines = (words / per_line).ceil().max(1.0);
    let height = lines * 20.33;
    let height = match hm {
        1 => h,
        2 => height.min(h),
        _ => height,
    };
    NLSize { width, height }
}

fn node(tag: usize) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe { NLSetFrameCallback(n, tag as *mut c_void, Some(record)) };
    n
}

fn text(tag: usize, words: usize) -> *mut Node {
    let n = node(tag);
    unsafe { NLSetMeasureCallback(n, words as *mut c_void, Some(label)) };
    n
}

fn frame(n: *mut Node) -> [f32; 4] {
    let f = unsafe { NLGetFrame(n) };
    [f.x, f.y, f.width, f.height]
}

fn layout(root: *mut Node, w: f32, h: f32) {
    unsafe {
        NLSolve(root, w, h);
        NLApplyLayout(root);
    }
}

#[test]
fn a_column_fills_the_viewport_and_stretches_its_children() {
    let root = node(1);
    let a = node(2);
    let b = node(3);
    unsafe {
        NLSetHeight(a, 50.0, POINT);
        NLSetHeight(b, 25.0, PERCENT);
        NLAppendChild(root, a);
        NLAppendChild(root, b);
    }
    layout(root, 390.0, 800.0);
    assert_eq!(frame(root), [0.0, 0.0, 390.0, 800.0]);
    assert_eq!(frame(a), [0.0, 0.0, 390.0, 50.0]);
    assert_eq!(frame(b), [0.0, 50.0, 390.0, 200.0]);
    assert_eq!(take_frames().len(), 3);
    unsafe { NLDestroy(root) };
    unsafe { NLDestroy(a) };
    unsafe { NLDestroy(b) };
}

#[test]
fn only_changed_frames_are_delivered() {
    let root = node(1);
    let a = node(2);
    let b = node(3);
    unsafe {
        NLSetFlexDirection(root, ROW);
        NLSetWidth(a, 100.0, POINT);
        NLSetWidth(b, 100.0, POINT);
        NLAppendChild(root, a);
        NLAppendChild(root, b);
    }
    layout(root, 390.0, 100.0);
    take_frames();
    // The same layout again delivers nothing.
    layout(root, 390.0, 100.0);
    assert!(take_frames().is_empty());
    // A wider `a` moves `b`; the root keeps its frame.
    unsafe { NLSetWidth(a, 150.0, POINT) };
    assert!(unsafe { NLIsDirty(root) });
    layout(root, 390.0, 100.0);
    assert!(!unsafe { NLIsDirty(root) });
    let delivered: Vec<usize> = take_frames().into_iter().map(|(t, _)| t).collect();
    assert_eq!(delivered, vec![2, 3]);
    assert_eq!(frame(b), [150.0, 0.0, 100.0, 100.0]);
}

#[test]
fn insert_before_and_remove() {
    let root = node(1);
    let (a, b, c) = (node(2), node(3), node(4));
    unsafe {
        for n in [a, b, c] {
            NLSetHeight(n, 10.0, POINT);
        }
        NLAppendChild(root, a);
        NLAppendChild(root, c);
        NLInsertBefore(root, b, c);
        assert_eq!(NLChildCount(root), 3);
        assert_eq!(NLFirstChild(root), a);
        assert_eq!(NLNextSibling(a), b);
        assert_eq!(NLNextSibling(b), c);
        assert_eq!(NLParent(b), root);
    }
    layout(root, 100.0, 100.0);
    assert_eq!(frame(c)[1], 20.0);
    unsafe { NLRemoveChild(root, a) };
    layout(root, 100.0, 100.0);
    assert_eq!(frame(b)[1], 0.0);
    assert_eq!(frame(c)[1], 10.0);
    assert!(unsafe { NLParent(a) }.is_null());
    // Appending a child of another parent moves it.
    let other = node(5);
    unsafe { NLAppendChild(other, c) };
    assert_eq!(unsafe { NLChildCount(root) }, 1);
    assert_eq!(unsafe { NLParent(c) }, other);
}

#[test]
fn an_intrinsic_root_takes_its_content_size() {
    let root = node(1);
    let t = text(2, 3);
    unsafe {
        NLSetPadding(root, 0, 8.0, POINT);
        NLAppendChild(root, t);
        NLSolve(root, f32::NAN, f32::NAN);
        NLApplyLayout(root);
    }
    // 3 words × 30 pt + 8 pt of left padding; one line of 20.33. Only the text frame is never
    // rounded down; the root is rounded to nearest, as in Yoga.
    assert_eq!(frame(root), [0.0, 0.0, 98.0, 20.0]);
    assert_eq!(frame(t), [8.0, 0.0, 90.0, 21.0]);
}

#[test]
fn text_wraps_to_its_parent_and_is_measured_again_when_dirty() {
    let root = node(1);
    let t = text(2, 10);
    unsafe { NLAppendChild(root, t) };
    layout(root, 100.0, 500.0);
    // 3 words per line, 4 lines: 81.32 → 82 (a text frame is not rounded down).
    assert_eq!(frame(t), [0.0, 0.0, 100.0, 82.0]);
    // The view's text changes: it says so with NLMarkDirty.
    unsafe {
        NLSetMeasureCallback(t, 4 as *mut c_void, Some(label));
        NLMarkDirty(t);
    }
    layout(root, 100.0, 500.0);
    assert_eq!(frame(t), [0.0, 0.0, 100.0, 41.0]);
}

#[test]
fn insets_are_padding_and_border() {
    let n = node(1);
    unsafe {
        for e in EDGES {
            NLSetPadding(n, e, 4.0, POINT);
        }
        NLSetBorder(n, 2, 1.0);
    }
    layout(n, 100.0, 100.0);
    let i = unsafe { NLGetInsets(n) };
    assert_eq!((i.top, i.right, i.bottom, i.left), (5.0, 4.0, 4.0, 4.0));
    // A padding change alone delivers the frame again (text views refresh their insets).
    take_frames();
    unsafe { NLSetPadding(n, 0, 6.0, POINT) };
    layout(n, 100.0, 100.0);
    assert_eq!(take_frames().len(), 1);
}

#[test]
fn rows_of_padded_labels_snap_like_yoga() {
    // The example app's Home list: each row a label with padding 12/10 and margin 10.
    let root = node(100);
    let rows: Vec<_> = (0..6).map(|i| text(i, 1)).collect();
    for r in &rows {
        unsafe {
            NLSetPadding(*r, 0, 10.0, POINT);
            NLSetPadding(*r, 1, 10.0, POINT);
            NLSetPadding(*r, 2, 12.0, POINT);
            NLSetPadding(*r, 3, 12.0, POINT);
            for e in EDGES {
                NLSetMargin(*r, e, 10.0, POINT);
            }
            NLAppendChild(root, *r);
        }
    }
    layout(root, 440.0, 900.0);
    let ys: Vec<f32> = rows.iter().map(|r| frame(*r)[1]).collect();
    let hs: Vec<f32> = rows.iter().map(|r| frame(*r)[3]).collect();
    // Unrounded rows are 44.33 high and 64.33 apart (10, 74.33, 138.66, ...). Yoga floors the
    // position of a text node (`roundValueToPixelGrid(nodeTop, scale, false, textRounding)`) and
    // never rounds its size down. Checked against Yoga itself by the conformance harness.
    assert_eq!(ys, vec![10.0, 74.0, 138.0, 202.0, 267.0, 331.0]);
    // Never below the unrounded 44.33: the top edge is floored and the bottom ceiled.
    assert!(hs.iter().all(|h| *h >= 45.0), "{hs:?}");
}

#[test]
fn native_layout_requests_use_the_last_root_viewport_only_when_dirty() {
    let root = node(1);
    let child = node(2);
    unsafe {
        NLAppendChild(root, child);
        NLSetHeight(child, 20.0, POINT);
        NLLayoutIfNeeded(child);
        assert!(NLIsDirty(root));
        assert!(take_frames().is_empty());

        layout(root, 100.0, 200.0);
        take_frames();
        NLSolve(root, 150.0, f32::NAN);
        // A clean root must not deliver even pending frames from a renderer pass.
        NLLayoutIfNeeded(child);
        assert!(take_frames().is_empty());
        NLApplyLayout(root);
        assert!(!take_frames().is_empty());

        NLSetHeight(child, 40.0, POINT);
        NLLayoutIfNeeded(child);
        assert_eq!(frame(root), [0.0, 0.0, 150.0, 40.0]);
        assert_eq!(take_frames().len(), 2);
        assert!(!NLIsDirty(root));
        NLDestroy(child);
        NLDestroy(root);
    }
}
