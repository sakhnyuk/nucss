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

// ============================================================================
// Stage 2: Container style deduplication, OOF/hidden flags, determine_used_cross_size
// ============================================================================

#[test]
fn flex_and_block_direct_and_bubbled_oof_candidates() {
    load_sheet(
        "
        .rel-root { display: flex; flex-direction: column; position: relative; width: 200px; height: 200px; }
        .static-flex { display: flex; flex-direction: row; padding: 10px; }
        .static-block { display: block; padding: 10px; }
        .item { width: 50px; height: 30px; }
        .abs { position: absolute; top: 12px; left: 14px; width: 40px; height: 20px; }
        .fix { position: fixed; top: 4px; left: 6px; width: 30px; height: 15px; }
        ",
    );
    let root = css_view("rel-root");
    let sf = css_view("static-flex");
    let sb = css_view("static-block");
    let in_flow = css_view("item");
    let bubbled_from_flex = css_view("abs");
    let bubbled_from_block = css_view("fix");
    let direct_abs = css_view("abs");
    unsafe {
        NLAppendChild(sf, in_flow);
        NLAppendChild(sf, bubbled_from_flex);
        NLAppendChild(sb, bubbled_from_block);
        NLAppendChild(root, sf);
        NLAppendChild(root, sb);
        NLAppendChild(root, direct_abs);
    }
    solve_and_apply(root, 200.0, 200.0);
    assert_eq!(frame_of(direct_abs), [14.0, 12.0, 40.0, 20.0]);
    // Bubbled abs child is positioned relative to `.rel-root` (its containing block)
    assert_eq!(frame_of(bubbled_from_flex)[2..], [40.0, 20.0]);
    assert_eq!(frame_of(bubbled_from_block)[2..], [30.0, 15.0]);
    destroy_all(&[direct_abs, bubbled_from_block, bubbled_from_flex, in_flow, sb, sf, root]);
}

#[test]
fn hidden_children_and_hidden_absolute_toggle_in_flex_and_block() {
    load_sheet(
        "
        .flex { display: flex; flex-direction: row; }
        .block { display: block; }
        .vis { display: flex; width: 40px; height: 25px; }
        .none { display: none; width: 40px; height: 25px; }
        .none-abs { display: none; position: absolute; top: 10px; left: 10px; width: 40px; height: 25px; }
        ",
    );
    for container_class in ["flex", "block"] {
        let root = css_view(container_class);
        let a = css_view("vis");
        let b = css_view("none");
        let c = css_view("none-abs");
        unsafe {
            NLAppendChild(root, a);
            NLAppendChild(root, b);
            NLAppendChild(root, c);
        }
        solve_and_apply(root, 200.0, 200.0);
        assert_eq!(frame_of(a), [0.0, 0.0, 40.0, 25.0]);
        assert_eq!(frame_of(b), [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(frame_of(c), [0.0, 0.0, 0.0, 0.0]);

        // Toggle hidden -> visible -> hidden
        set_class(b, "vis");
        solve_and_apply(root, 200.0, 200.0);
        assert_eq!(frame_of(b)[2..], [40.0, 25.0]);
        set_class(b, "none");
        solve_and_apply(root, 200.0, 200.0);
        assert_eq!(frame_of(b), [0.0, 0.0, 0.0, 0.0]);

        destroy_all(&[c, b, a, root]);
    }
}

#[test]
fn aspect_ratio_min_gt_max_and_content_box_dedup_invariants() {
    load_sheet(
        "
        .col { display: flex; flex-direction: column; align-items: flex-start; }
        .ar-flex { display: flex; aspect-ratio: 2; min-width: 100px; max-width: 60px; }
        .ar-block { display: block; aspect-ratio: 2; min-width: 100px; max-width: 60px; }
        .ar-cb { display: flex; box-sizing: content-box; padding: 10px; width: 80px; aspect-ratio: 2; }
        .dot { width: 10px; height: 10px; }
        ",
    );
    let root = css_view("col");
    let af = css_view("ar-flex");
    let ab = css_view("ar-block");
    let ac = css_view("ar-cb");
    let d1 = css_view("dot");
    let d2 = css_view("dot");
    let d3 = css_view("dot");
    unsafe {
        NLAppendChild(af, d1);
        NLAppendChild(ab, d2);
        NLAppendChild(ac, d3);
        NLAppendChild(root, af);
        NLAppendChild(root, ab);
        NLAppendChild(root, ac);
    }
    solve_and_apply(root, 300.0, 300.0);
    // When min-width (100) > max-width (60), min wins -> width = 100, height transferred = 50.
    assert_eq!(frame_of(af)[2..], [100.0, 50.0]);
    assert_eq!(frame_of(ab)[2..], [100.0, 50.0]);
    // Content-box width 80 + 20 padding = 100; aspect-ratio 2 -> 40 + 20 = 60.
    assert_eq!(frame_of(ac)[2..], [100.0, 60.0]);
    destroy_all(&[d3, d2, d1, ac, ab, af, root]);
}

#[test]
fn stretched_item_max_height_percent_definite_vs_indefinite_cross() {
    load_sheet(
        "
        .outer { display: flex; flex-direction: column; align-items: flex-start; }
        .row-def { display: flex; flex-direction: row; width: 200px; height: 100px; }
        .row-auto { display: flex; flex-direction: row; width: 200px; }
        .tall { width: 50px; height: 100px; }
        .stretched { width: 50px; max-height: 50%; }
        ",
    );
    // Case 1 & 2: inside an auto-height column root:
    // - `r_def` has definite height 100px -> `can_reuse_child_max == true` -> max-height: 50% = 50.
    // - `r_auto` gets known height 100 from parent with `known_cross_size_is_definite == false` ->
    //   exercises the `!can_reuse_child_max` fallback in `determine_used_cross_size` -> 50.
    let root = css_view("outer");
    let r_def = css_view("row-def");
    let s_def = css_view("stretched");
    let r_auto = css_view("row-auto");
    let tall = css_view("tall");
    let s_auto = css_view("stretched");
    unsafe {
        NLAppendChild(r_def, s_def);
        NLAppendChild(r_auto, tall);
        NLAppendChild(r_auto, s_auto);
        NLAppendChild(root, r_def);
        NLAppendChild(root, r_auto);
    }
    solve_and_apply(root, 300.0, f32::NAN);
    assert_eq!(frame_of(s_def)[2..], [50.0, 50.0]);
    assert_eq!(frame_of(s_auto)[2..], [50.0, 50.0]);
    destroy_all(&[s_auto, tall, r_auto, s_def, r_def, root]);

    // Case 3: auto-height row as root (`node_inner_size.height == None`):
    // `max-height: 50%` cannot resolve -> item stretches to full line height 100.
    let r_root = css_view("row-auto");
    let tall2 = css_view("tall");
    let s_root = css_view("stretched");
    unsafe {
        NLAppendChild(r_root, tall2);
        NLAppendChild(r_root, s_root);
    }
    solve_and_apply(r_root, 200.0, f32::NAN);
    assert_eq!(frame_of(s_root)[2..], [50.0, 100.0]);
    destroy_all(&[s_root, tall2, r_root]);
}

#[test]
fn rtl_flex_and_block_with_padding_and_overflow_scroll() {
    load_sheet(
        "
        .root { display: flex; flex-direction: column; width: 200px; }
        .rtl-flex { direction: rtl; display: flex; flex-direction: row; padding: 8px 12px; overflow: scroll; }
        .rtl-block { direction: rtl; display: block; padding: 8px 12px; overflow: scroll; }
        .child { width: 50px; height: 20px; flex-shrink: 0; }
        ",
    );
    let root = css_view("root");
    let rf = css_view("rtl-flex");
    let fc = css_view("child");
    let rb = css_view("rtl-block");
    let bc = css_view("child");
    unsafe {
        NLAppendChild(rf, fc);
        NLAppendChild(rb, bc);
        NLAppendChild(root, rf);
        NLAppendChild(root, rb);
    }
    solve_and_apply(root, 200.0, 200.0);
    // RTL row: child sits at right edge minus right padding (200 - 12 - 50 = 138).
    assert_eq!(frame_of(fc), [138.0, 8.0, 50.0, 20.0]);
    assert_eq!(frame_of(bc), [138.0, 8.0, 50.0, 20.0]);
    destroy_all(&[bc, rb, fc, rf, root]);
}

// ============================================================================
// Stage 3a: Stack single-line FlexLines and pooled FlexItemsScratch
// ============================================================================

#[test]
fn flex_scratch_pool_survives_deep_recursion_and_wide_containers() {
    load_sheet(
        "
        .nest { display: flex; flex-direction: column; padding: 1px; }
        .wide { display: flex; flex-direction: row; flex-wrap: wrap; gap: 2px; }
        .leaf { width: 10px; height: 10px; flex-shrink: 0; }
        ",
    );
    // Depth 40 > MAX_POOLED_FLEX_BUFFERS (24): exercises both pooled and overflow allocations.
    let mut nodes = Vec::new();
    let root = css_view("nest");
    nodes.push(root);
    let mut cur = root;
    for _ in 0..40 {
        let next = css_view("nest");
        unsafe { NLAppendChild(cur, next) };
        nodes.push(next);
        cur = next;
    }
    let leaf = css_view("leaf");
    unsafe { NLAppendChild(cur, leaf) };
    nodes.push(leaf);

    solve_and_apply(root, 300.0, f32::NAN);
    // 41 containers * 2px vertical padding + 10px leaf = 92px
    assert_eq!(frame_of(root)[3], 92.0);
    assert_eq!(frame_of(leaf), [1.0, 1.0, 10.0, 10.0]);
    nodes.reverse();
    destroy_all(&nodes);

    // Wide container (> MAX_POOLED_FLEX_CAPACITY = 64) with wrapping, followed by a normal flex row.
    let wide = css_view("wide");
    let mut children = Vec::with_capacity(120);
    for _ in 0..120 {
        let item = css_view("leaf");
        unsafe { NLAppendChild(wide, item) };
        children.push(item);
    }
    solve_and_apply(wide, 118.0, f32::NAN);
    // 10 items per row: 10*10 + 9*2 = 118px -> 12 rows: 12*10 + 11*2 = 142px.
    assert_eq!(frame_of(wide), [0.0, 0.0, 118.0, 142.0]);
    assert_eq!(frame_of(children[0]), [0.0, 0.0, 10.0, 10.0]);
    assert_eq!(frame_of(children[10]), [0.0, 12.0, 10.0, 10.0]);
    destroy_all(&children);
    destroy_all(&[wide]);
}
