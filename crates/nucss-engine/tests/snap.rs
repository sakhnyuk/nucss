//! Frames on the pixel grid, where CSS styling changes what a node gets (`apply.rs`).

use std::ffi::{c_int, c_void};

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

const VIEW: u16 = 1;
const POINT: c_int = 0;

fn load(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(
        unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
        0
    );
}

fn view(class: &str, scale: f32) -> *mut Node {
    let n = NLCreate(scale);
    unsafe {
        nuc_node_set_element(n, VIEW);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
    }
    n
}

/// A text of one line, 100 pt wide and 16.7 pt high (a 14 px system font's line is 16.707).
unsafe extern "C" fn line(_: *mut c_void, _: f32, _: c_int, _: f32, _: c_int) -> NLSize {
    NLSize {
        width: 100.0,
        height: 16.7,
    }
}

fn text(n: *mut Node) -> *mut Node {
    unsafe { NLSetMeasureCallback(n, std::ptr::null_mut(), Some(line)) };
    n
}

fn add(parent: *mut Node, children: &[*mut Node]) {
    for c in children {
        unsafe { NLAppendChild(parent, *c) };
    }
}

fn frame(n: *mut Node) -> [f32; 4] {
    let f = unsafe { NLGetFrame(n) };
    [f.x, f.y, f.width, f.height]
}

/// A column of a spacer and two texts under it, the first with a class and the second with
/// none; the frames of the two texts with the spacer `shift` pt high.
fn under_a_spacer(scale: f32, shift: f32) -> ([f32; 4], [f32; 4]) {
    load(
        ".col { display: flex; flex-direction: column; width: 200px; align-items: flex-start; } .t { }",
    );
    let root = NLCreate(scale);
    let col = view("col", scale);
    let spacer = NLCreate(scale);
    let styled = text(view("t", scale));
    let plain = text(NLCreate(scale));
    unsafe { NLSetHeight(spacer, shift, POINT) };
    add(root, &[col]);
    add(col, &[spacer, styled, plain]);
    unsafe {
        NLSolve(root, 300.0, 600.0);
        NLApplyLayout(root);
    }
    (frame(styled), frame(plain))
}

#[test]
fn a_text_with_a_class_keeps_its_size_when_it_moves_by_a_fraction() {
    for scale in [1.0f32, 2.0, 3.0] {
        // Its height on the grid: 16.7 pt rounded up to the pixel.
        let own = (16.7 * scale).ceil() / scale;
        for shift in [10.0f32, 10.2, 10.4, 10.5, 10.9] {
            let (styled, _) = under_a_spacer(scale, shift);
            assert_eq!(
                [styled[2], styled[3]],
                [100.0, own],
                "scale {scale}, shifted by {shift}"
            );
            // It starts where Yoga's rule puts a text: never after its unrounded position.
            assert_eq!(styled[1], (shift * scale).floor() / scale);
        }
    }
}

#[test]
fn a_text_without_a_class_follows_yogas_rule() {
    // Yoga: a text's size is its end rounded up minus its start rounded down, so it changes
    // with the position. At one pixel per pt, under a spacer and a 16.7 pt text:
    let (_, plain) = under_a_spacer(1.0, 10.0);
    // from 26.7 to 43.4: 26 to 44.
    assert_eq!(plain, [0.0, 26.0, 100.0, 18.0]);
    let (_, plain) = under_a_spacer(1.0, 10.4);
    // from 27.1 to 43.8: 27 to 44.
    assert_eq!(plain, [0.0, 27.0, 100.0, 17.0]);
}
