#![cfg(feature = "full")]
//! Integration tests for `crates/nucss-rn` `--features full`:
//! Taffy islands, CSS Grid / Block / `order` / `calc()` / `display: contents`,
//! `@container` queries, inheritance across island boundaries, pull `CssPaint` wire,
//! pull `CssMotion` wire, `FormsView` flattening, and C ABI round-trip.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use nucss_rn::patch::*;
use nucss_rn::{ComponentKind, NucRnEngine};

fn compile_full(css: &str) -> Vec<u8> {
    let compiled = css_compiler::compile_for(&[("test.css", css)], css_compiler::TargetProfile::RnFull)
        .unwrap_or_else(|errs| panic!("CSS compile failed: {errs:?}"));
    postcard::to_allocvec(&compiled.sheet).expect("postcard encode failed")
}

fn approx(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

fn layout_map(
    engine: &mut NucRnEngine,
    surface_id: i32,
    root_tag: i32,
    w: f32,
    h: f32,
) -> (NucRnIslandResult, HashMap<i32, NucRnLayoutFrame>) {
    let mut frames = HashMap::new();
    let res = engine
        .layout_island(
            surface_id,
            root_tag,
            w,
            h,
            w,
            h,
            NUC_RN_SPACE_DEFINITE,
            NUC_RN_SPACE_DEFINITE,
            2.0,
            NUC_RN_LAYOUT_FLAG_NONE,
            |_, _, _, _, _, _, _| NucRnSize {
                width: 0.0,
                height: 0.0,
            },
            |f| {
                frames.insert(f.tag, *f);
            },
        )
        .expect("layout_island returned None");
    (res, frames)
}

#[test]
fn calc_size_auto_applies_to_ratio_and_content_box_bases() {
    let css = r#"
        .grid { display: grid; grid-template-columns: 200px; grid-auto-rows: 120px;
                justify-items: start; align-items: start }
        .a { width: 100px; aspect-ratio: 2; height: calc-size(auto, size + 10px) }
        .b { height: 50px; aspect-ratio: 2; width: calc-size(auto, size / 2) }
        .row, .column { display: flex }
        .column { flex-direction: column }
        .c, .d { box-sizing: content-box; flex: none; min-width: 0; min-height: 0;
                 padding: 6px 10px; border: 2px solid black }
        .c { width: calc-size(auto, size / 2) }
        .d { height: calc-size(auto, size / 2) }
        .content { width: 80px; height: 40px }
    "#;
    for (parent, item, expected) in [
        ("grid", "a", (100.0, 60.0)),
        ("grid", "b", (50.0, 50.0)),
        ("row", "c", (64.0, 140.0)),
        ("column", "d", (240.0, 36.0)),
    ] {
        let mut engine = NucRnEngine::new();
        engine.set_stylesheet(&compile_full(css)).unwrap();
        let view = ComponentKind::CssView as u32;
        engine.upsert_node(1, 1, 0, view, parent, &[], &[]);
        engine.upsert_node(1, 2, 1, view, item, &[], &[]);
        if parent != "grid" {
            engine.upsert_node(1, 3, 2, view, "content", &[], &[]);
        }
        engine.commit(1, |_| {});
        let (_, frames) = layout_map(&mut engine, 1, 1, 240.0, 140.0);
        assert_eq!((frames[&2].width, frames[&2].height), expected, "{item}");
    }
}

#[test]
fn calc_size_auto_flex_row_recomputes_after_alignment_and_content_changes() {
    let css = r#"
        .row { display: flex }
        .item { width: 80px; height: calc-size(auto, size / 2) }
        .start { align-self: flex-start }
        .short { height: 40px }
        .tall { height: 96px }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    let view = ComponentKind::CssView as u32;
    engine.upsert_node(1, 1, 0, view, "row", &[], &[]);
    for (class, content, expected) in [
        ("item", "short", 80.0),
        ("item start", "short", 20.0),
        ("item start", "tall", 48.0),
        ("item", "tall", 80.0),
    ] {
        engine.upsert_node(1, 2, 1, view, class, &[], &[]);
        engine.upsert_node(1, 3, 2, view, content, &[], &[]);
        engine.commit(1, |_| {});
        let (_, frames) = layout_map(&mut engine, 1, 1, 240.0, 160.0);
        assert_eq!(frames[&2].height, expected, "{class} with {content}");
    }
}

#[test]
fn calc_size_auto_flex_column_measure_and_layout_follow_width() {
    let css = r#"
        .col { display: flex; flex-direction: column }
        .item { width: calc-size(auto, size / 2); margin: 0 30px 0 10px }
        .child { width: 100%; aspect-ratio: 2 }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    let view = ComponentKind::CssView as u32;
    engine.upsert_node(1, 1, 0, view, "col", &[], &[]);
    engine.upsert_node(1, 2, 1, view, "item", &[], &[]);
    engine.upsert_node(1, 3, 2, view, "child", &[], &[]);
    engine.commit(1, |_| {});

    // The child's ratio makes the stretched basis observable in the measured root height.
    for width in [240.0, 320.0, 240.0] {
        let measured = engine
            .layout_island(
                1,
                1,
                width,
                f32::NAN,
                width,
                f32::NAN,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_MAX_CONTENT,
                2.0,
                NUC_RN_LAYOUT_FLAG_MEASURE_ONLY,
                |_, _, _, _, _, _, _| panic!("no foreign leaves"),
                |_| panic!("measurement must not emit frames"),
            )
            .unwrap();
        let (layout, frames) = layout_map(&mut engine, 1, 1, width, f32::NAN);
        let item_width = (width - 40.0) / 2.0;
        let height = item_width / 2.0;
        assert_eq!(
            (
                measured.root_height,
                layout.root_height,
                frames[&2].width,
                frames[&3].height
            ),
            (height, height, item_width, height)
        );
    }
}

#[test]
fn calc_size_auto_grid_span_includes_internal_gaps() {
    let css = r#"
        .grid { display: grid; grid-template-columns: 60px 1fr 2fr; grid-auto-rows: 60px; gap: 10px }
        .item { grid-column: 2 / 4; grid-row: span 2; margin: 4px 20px 6px 10px;
                width: calc-size(auto, size - 12px); height: calc-size(auto, size / 2) }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    let view = ComponentKind::CssView as u32;
    engine.upsert_node(1, 1, 0, view, "grid", &[], &[]);
    engine.upsert_node(1, 2, 1, view, "item", &[], &[]);
    engine.commit(1, |_| {});

    // The area starts after the fixed column and first gap. Both implicit rows contribute.
    for width in [380.0, 440.0, 380.0] {
        let (_, frames) = layout_map(&mut engine, 1, 1, width, f32::NAN);
        let item = frames[&2];
        assert_eq!(
            (item.x, item.y, item.width, item.height),
            (80.0, 4.0, width - 70.0 - 30.0 - 12.0, 60.0)
        );
    }
}

#[test]
fn css_grid_tracks_auto_fill_span_explicit_lines_and_gap() {
    let css = r#"
        .grid-fr {
            display: grid;
            grid-template-columns: 1fr 2fr 1fr;
            column-gap: 10px;
            row-gap: 12px;
            width: 420px;
        }
        .item { height: 40px; }
        .span2 { grid-column: span 2; height: 40px; }
        .explicit { grid-column: 2 / 4; grid-row: 2; height: 50px; }

        .grid-autofill {
            display: grid;
            grid-template-columns: repeat(auto-fill, minmax(80px, 1fr));
            gap: 10px;
            width: 260px;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    // 420px - 2*10px gap = 400px -> columns: 100, 200, 100
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "grid-fr", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "item", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::CssView as u32, "span2", &[], &[]);
    engine.upsert_node(1, 4, 1, ComponentKind::CssView as u32, "explicit", &[], &[]);
    engine.commit(1, |_| {});

    let (res, frames) = layout_map(&mut engine, 1, 1, 420.0, f32::NAN);
    assert!(approx(res.root_width, 420.0));
    assert!(approx(res.root_height, 102.0)); // 40 + 12 + 50

    let f2 = frames[&2];
    assert!(approx(f2.x, 0.0) && approx(f2.y, 0.0) && approx(f2.width, 100.0) && approx(f2.height, 40.0));

    let f3 = frames[&3];
    // Spans col 2 (200) + gap (10) + col 3 (100) = 310, starts at 100 + 10 = 110
    assert!(approx(f3.x, 110.0) && approx(f3.y, 0.0) && approx(f3.width, 310.0));

    let f4 = frames[&4];
    // Explicit lines 2 / 4 on row 2 -> x = 110, y = 52, width = 310, height = 50
    assert!(approx(f4.x, 110.0) && approx(f4.y, 52.0) && approx(f4.width, 310.0) && approx(f4.height, 50.0));

    // repeat(auto-fill, minmax(80px, 1fr)) in 260px with 10px gap -> 3 columns: (260 - 20) / 3 = 80px each
    engine.upsert_node(2, 10, 0, ComponentKind::CssView as u32, "grid-autofill", &[], &[]);
    for tag in 11..=14 {
        engine.upsert_node(2, tag, 10, ComponentKind::CssView as u32, "item", &[], &[]);
    }
    engine.commit(2, |_| {});
    let (_, af) = layout_map(&mut engine, 2, 10, 260.0, f32::NAN);
    assert!(approx(af[&11].x, 0.0) && approx(af[&11].width, 80.0));
    assert!(approx(af[&12].x, 90.0) && approx(af[&12].width, 80.0));
    assert!(approx(af[&13].x, 180.0) && approx(af[&13].width, 80.0));
    assert!(approx(af[&14].x, 0.0) && approx(af[&14].y, 50.0));
}

#[test]
fn css_block_margin_collapse_order_calc_contents_rtl_and_unrounded_floats() {
    let css = r#"
        .block-root { display: block; width: 300px; }
        .b1 { display: block; height: 40px; margin-bottom: 20px; }
        .b2 { display: block; height: 30px; margin-top: 12px; }
        .calc-box {
            display: block;
            box-sizing: border-box;
            width: calc(50% - 16px);
            padding: 8px;
            aspect-ratio: 2 / 1;
        }
        .flex-order { display: flex; flex-direction: row; width: 100px; }
        .o-first { order: -1; width: 30px; height: 20px; }
        .o-third { order: 2; width: 30px; height: 20px; }
        .o-second { width: 30px; height: 20px; }
        .contents-wrap { display: contents; }
        .thirds { display: flex; flex-direction: row; width: 100px; }
        .third { flex: 1; height: 10px; }
        .rtl-row { display: flex; flex-direction: row; direction: rtl; width: 200px; }
        .rtl-a { width: 60px; height: 20px; }
        .rtl-b { width: 40px; height: 20px; }
        .abs-host { position: relative; width: 200px; height: 100px; }
        .abs-child { position: absolute; right: 10px; bottom: 15px; width: 50px; height: 25px; }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    // 1. Block margin collapsing (20px + 12px -> collapsed 20px) + calc() + aspect-ratio
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "block-root", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "b1", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::CssView as u32, "b2", &[], &[]);
    engine.upsert_node(1, 4, 1, ComponentKind::CssView as u32, "calc-box", &[], &[]);
    engine.commit(1, |_| {});

    let (_, f) = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    assert!(approx(f[&2].y, 0.0) && approx(f[&2].height, 40.0));
    // Margin collapse: max(20, 12) = 20 -> y = 40 + 20 = 60
    assert!(approx(f[&3].y, 60.0) && approx(f[&3].height, 30.0));
    // calc(50% - 16px) of 300 = 134, aspect-ratio 2/1 -> height 67
    assert!(approx(f[&4].width, 134.0) && approx(f[&4].height, 67.0));

    // 2. Flex `order` + `display: contents`
    engine.upsert_node(2, 10, 0, ComponentKind::CssView as u32, "flex-order", &[], &[]);
    engine.upsert_node(2, 11, 10, ComponentKind::CssView as u32, "o-third", &[], &[]);
    engine.upsert_node(2, 12, 10, ComponentKind::CssView as u32, "contents-wrap", &[], &[]);
    engine.upsert_node(2, 13, 12, ComponentKind::CssView as u32, "o-first", &[], &[]);
    engine.upsert_node(2, 14, 12, ComponentKind::CssView as u32, "o-second", &[], &[]);
    engine.commit(2, |_| {});

    let (_, fo) = layout_map(&mut engine, 2, 10, 100.0, f32::NAN);
    assert!(approx(fo[&13].x, 0.0)); // order -1
    assert!(approx(fo[&14].x, 30.0)); // order 0
    assert!(approx(fo[&11].x, 60.0)); // order 2
    assert_ne!(fo[&12].flags & NUC_RN_FRAME_FLAG_CONTENTS, 0);

    // 3. Unrounded raw f32 (no Taffy integer rounding): 100 / 3 = 33.3333...
    engine.upsert_node(3, 20, 0, ComponentKind::CssView as u32, "thirds", &[], &[]);
    engine.upsert_node(3, 21, 20, ComponentKind::CssView as u32, "third", &[], &[]);
    engine.upsert_node(3, 22, 20, ComponentKind::CssView as u32, "third", &[], &[]);
    engine.upsert_node(3, 23, 20, ComponentKind::CssView as u32, "third", &[], &[]);
    engine.commit(3, |_| {});

    let (_, ft) = layout_map(&mut engine, 3, 20, 100.0, f32::NAN);
    assert!(
        (ft[&21].width - 100.0 / 3.0).abs() < 0.01,
        "expected unrounded 33.333..., got {}",
        ft[&21].width
    );
    assert!(
        (ft[&21].width - 33.0).abs() > 0.2,
        "Taffy rounding must be disabled"
    );

    // 4. RTL flex row
    engine.upsert_node(4, 30, 0, ComponentKind::CssView as u32, "rtl-row", &[], &[]);
    engine.upsert_node(4, 31, 30, ComponentKind::CssView as u32, "rtl-a", &[], &[]);
    engine.upsert_node(4, 32, 30, ComponentKind::CssView as u32, "rtl-b", &[], &[]);
    engine.commit(4, |_| {});
    let (_, frtl) = layout_map(&mut engine, 4, 30, 200.0, f32::NAN);
    assert!(approx(frtl[&31].x, 140.0));
    assert!(approx(frtl[&32].x, 100.0));

    // 5. Absolute positioning + inset
    engine.upsert_node(5, 40, 0, ComponentKind::CssView as u32, "abs-host", &[], &[]);
    engine.upsert_node(5, 41, 40, ComponentKind::CssView as u32, "abs-child", &[], &[]);
    engine.commit(5, |_| {});
    let (_, fabs) = layout_map(&mut engine, 5, 40, 200.0, 100.0);
    assert!(approx(fabs[&41].x, 140.0) && approx(fabs[&41].y, 60.0));
}

#[test]
fn taffy_island_nested_css_views_zero_measure_and_foreign_leaf_measure_and_cache() {
    let css = r#"
        .root { display: flex; flex-direction: column; width: 300px; padding: 10px; gap: 8px; }
        .row { display: flex; flex-direction: row; gap: 6px; }
        .box { width: 50px; height: 24px; }
        .fixed-foreign { width: 120px; height: 32px; }
        .auto-text { flex-shrink: 1; }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    // 3 levels of nested CssView + 1 fixed-size foreign leaf + 1 auto-sized foreign Text leaf
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "root", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "row", &[], &[]);
    engine.upsert_node(1, 3, 2, ComponentKind::CssView as u32, "box", &[], &[]);
    engine.upsert_node(1, 4, 2, ComponentKind::LiquidGlass as u32, "fixed-foreign", &[], &[]);
    engine.upsert_node(1, 5, 1, ComponentKind::Text as u32, "auto-text", &[], &[]);
    engine.commit(1, |_| {});

    let calls_fixed = AtomicUsize::new(0);
    let calls_css = AtomicUsize::new(0);
    let calls_text = AtomicUsize::new(0);

    let run_layout = |engine: &mut NucRnEngine, text_h: f32| {
        let mut frames = HashMap::new();
        let res = engine
            .layout_island(
                1,
                1,
                300.0,
                f32::NAN,
                300.0,
                f32::NAN,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_MAX_CONTENT,
                2.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |tag, _kw, _kh, avail_w, _ah, avail_w_mode, _ah_mode| match tag {
                    1..=3 => {
                        calls_css.fetch_add(1, Ordering::Relaxed);
                        NucRnSize {
                            width: 0.0,
                            height: 0.0,
                        }
                    }
                    4 => {
                        calls_fixed.fetch_add(1, Ordering::Relaxed);
                        NucRnSize {
                            width: 999.0,
                            height: 999.0,
                        }
                    }
                    5 => {
                        calls_text.fetch_add(1, Ordering::Relaxed);
                        let w = if avail_w_mode == NUC_RN_SPACE_DEFINITE && avail_w.is_finite() {
                            avail_w.min(180.0)
                        } else {
                            180.0
                        };
                        NucRnSize {
                            width: w,
                            height: text_h,
                        }
                    }
                    _ => unreachable!(),
                },
                |f| {
                    frames.insert(f.tag, *f);
                },
            )
            .unwrap();
        (res, frames)
    };

    let (res1, frames1) = run_layout(&mut engine, 44.0);
    assert_eq!(calls_css.load(Ordering::Relaxed), 0, "CssView must never call measure_fn");
    assert_eq!(
        calls_fixed.load(Ordering::Relaxed),
        0,
        "foreign leaf with explicit width/height must not call measure_fn"
    );
    let text_calls_after_first = calls_text.load(Ordering::Relaxed);
    assert!(text_calls_after_first > 0, "auto foreign Text leaf must be measured");

    // Verify frames: padding 10, row height max(24, 32) = 32, gap 8, text height 44 -> total 10 + 32 + 8 + 44 + 10 = 104
    assert!(approx(res1.root_height, 104.0));
    assert!(approx(frames1[&4].x, 56.0) && approx(frames1[&4].width, 120.0) && approx(frames1[&4].height, 32.0));
    assert!(approx(frames1[&5].y, 50.0) && approx(frames1[&5].height, 44.0));
    assert_ne!(frames1[&2].flags & NUC_RN_FRAME_FLAG_CSS_VIEW, 0);
    assert_eq!(frames1[&5].flags & NUC_RN_FRAME_FLAG_CSS_VIEW, 0);

    // Repeat identical layout -> Taffy cache hit => 0 additional measure calls.
    let (res2, _) = run_layout(&mut engine, 44.0);
    assert!(approx(res2.root_height, 104.0));
    assert_eq!(
        calls_text.load(Ordering::Relaxed),
        text_calls_after_first,
        "cached island layout must not re-measure unchanged foreign leaf"
    );

    // Explicitly mark foreign text dirty (e.g. text string changed) -> re-measures to new height 88.
    assert!(engine.mark_layout_dirty(1, 5));
    let meta = engine.get_css_view_meta(1, 1).unwrap();
    assert_eq!(meta.layout_dirty, 1);
    let (res3, frames3) = run_layout(&mut engine, 88.0);
    assert!(calls_text.load(Ordering::Relaxed) > text_calls_after_first);
    assert!(approx(res3.root_height, 148.0));
    assert!(approx(frames3[&5].height, 88.0));
    assert_eq!(engine.get_css_view_meta(1, 1).unwrap().layout_dirty, 0);
}

#[test]
fn container_queries_inline_size_named_nested_and_cqw_units() {
    let css = r#"
        .outer {
            container-type: inline-size;
            container-name: card;
            display: block;
        }
        .grid {
            display: grid;
            grid-template-columns: 1fr;
            gap: 10px;
        }
        .cell { height: 30px; }
        .half-cq { width: 50cqw; height: 20px; }
        .label { color: #111111; }

        @container card (min-width: 240px) {
            .grid {
                grid-template-columns: 1fr 1fr;
            }
            .label {
                color: #00aa55;
            }
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "outer", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "grid", &[], &[]);
    engine.upsert_node(1, 3, 2, ComponentKind::CssView as u32, "cell", &[], &[]);
    engine.upsert_node(1, 4, 2, ComponentKind::CssView as u32, "cell", &[], &[]);
    engine.upsert_node(1, 5, 1, ComponentKind::CssView as u32, "half-cq", &[], &[]);
    engine.upsert_node(1, 6, 2, ComponentKind::Text as u32, "label", &[], &[]);
    engine.commit(1, |_| {});

    // Narrow container (200px < 240px): 1 column, cqw = 200 -> 50cqw = 100px
    let (res_narrow, fnarrow) = layout_map(&mut engine, 1, 1, 200.0, f32::NAN);
    assert!(res_narrow.container_passes >= 2);
    assert!(approx(fnarrow[&3].width, 200.0) && approx(fnarrow[&3].y, 0.0));
    assert!(approx(fnarrow[&4].width, 200.0) && approx(fnarrow[&4].y, 40.0));
    assert!(approx(fnarrow[&5].width, 100.0));
    let label_narrow = engine.get_resolved(1, 6).unwrap();
    assert_eq!(label_narrow.color, 0xFF111111);

    // Wide container (310px >= 240px): 2 columns ((310 - 10) / 2 = 150px), 50cqw = 155px,
    // foreign label marked dirty (needs_commit == 1) so follow-up commit emits real style patch.
    let (res_wide, fwide) = layout_map(&mut engine, 1, 1, 310.0, f32::NAN);
    assert!(res_wide.container_passes >= 2);
    assert!(res_wide.restyled_foreign_count >= 1);
    assert_eq!(res_wide.needs_commit, 1);
    assert!(approx(fwide[&3].x, 0.0) && approx(fwide[&3].width, 150.0));
    assert!(approx(fwide[&4].x, 160.0) && approx(fwide[&4].y, 0.0) && approx(fwide[&4].width, 150.0));
    assert!(approx(fwide[&5].width, 155.0));

    let mut followup_patches = HashMap::new();
    engine.commit(1, |p| {
        followup_patches.insert(p.tag, *p);
    });
    assert_eq!(
        followup_patches
            .get(&6)
            .expect("follow-up commit must emit patch for @container-restyled foreign Text")
            .color,
        0xFF00AA55
    );
    let label_wide = engine.get_resolved(1, 6).unwrap();
    assert_eq!(label_wide.color, 0xFF00AA55);
}

#[test]
fn inheritance_across_css_view_foreign_nodes_and_nested_css_view() {
    let css = r#"
        .outer-css {
            --accent: #3366ff;
            color: #224488;
            font-size: 20px;
            direction: rtl;
        }
        .glass {
            border: 1px solid var(--accent);
        }
        .txt {
            font-weight: 700;
        }
        .icon {
            width: 24px;
            height: 24px;
        }
        .inner-css {
            width: 2em;
            height: 10px;
            background-color: var(--accent);
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    // CssView (1) -> LiquidGlass (2) -> CssView (3) -> Text (4) & Svg (5)
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "outer-css", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::LiquidGlass as u32, "glass", &[], &[]);
    engine.upsert_node(1, 3, 2, ComponentKind::CssView as u32, "inner-css", &[], &[]);
    engine.upsert_node(1, 4, 3, ComponentKind::Text as u32, "txt", &[], &[]);
    engine.upsert_node(1, 5, 3, ComponentKind::Svg as u32, "icon", &[], &[]);
    engine.commit(1, |_| {});

    // LiquidGlass inherits --accent
    let glass = engine.get_resolved(1, 2).unwrap();
    assert_eq!(glass.border_top_color, 0xFF3366FF);

    // Nested CssView (tag 3) is its own Taffy island root (parent is LiquidGlass),
    // yet inherits font-size: 20px (so 2em == 40px) and --accent!
    let meta3 = engine.get_css_view_meta(1, 3).unwrap();
    assert_eq!(meta3.is_css_view, 1);
    assert_eq!(meta3.is_taffy_island_root, 1);
    let (res3, _) = layout_map(&mut engine, 1, 3, f32::NAN, f32::NAN);
    assert!(approx(res3.root_width, 40.0));
    let (var_val, _) = engine.get_var(1, 3, "--accent").unwrap();
    assert_eq!(var_val.kind, NUC_RN_VAR_COLOR);
    assert_eq!(var_val.color, 0xFF3366FF);

    // Text (4) and Svg (5) inside nested CssView inherit color #224488 and font-size 20px
    let txt = engine.get_resolved(1, 4).unwrap();
    assert_eq!(txt.color, 0xFF224488);
    assert!(approx(txt.font_size, 20.0));
    let svg = engine.get_resolved(1, 5).unwrap();
    assert_eq!(svg.color, 0xFF224488);
}

#[test]
fn pull_css_paint_wire_gradients_inset_shadow_mask_null_reset_and_rev_stability() {
    let css = r#"
        .fancy {
            width: 200px;
            height: 100px;
            background-image: linear-gradient(90deg, #ff0000, #0000ff), conic-gradient(#00ff00, #ffff00);
            box-shadow: inset 0 2px 6px rgba(0, 0, 0, 0.4);
            mask-image: linear-gradient(180deg, #000000, transparent);
            border-radius: 50%;
        }
        .plain {
            width: 200px;
            height: 100px;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "fancy", &[], &[]);
    engine.commit(1, |_| {});

    let (res, frames) = layout_map(&mut engine, 1, 1, 200.0, 100.0);
    assert!(approx(res.root_width, 200.0) && approx(res.root_height, 100.0));

    let (bytes1, rev1) = engine.get_paint_bytes(1, 1).expect("paint bytes present");
    assert!(rev1 > 0);
    assert_eq!(frames[&1].paint_rev, rev1);

    let decoded = css_paint::wire::decode(bytes1).expect("valid css_paint wire bytes");
    // Check linear-gradient + conic-gradient layers
    let has_layers = decoded.iter().any(|(p, v)| {
        *p == css_schema::StyleProp::BackgroundImage && matches!(v, css_paint::StyleValue::Layers(l) if l.len() == 2)
    });
    assert!(has_layers, "expected 2 background layers (linear + conic gradient), got: {decoded:?}");

    // Check inset box-shadow
    let has_inset_shadow = decoded.iter().any(|(p, v)| {
        *p == css_schema::StyleProp::BoxShadow
            && matches!(v, css_paint::StyleValue::Shadows(s) if s.iter().any(|sh| sh.inset))
    });
    assert!(has_inset_shadow, "expected inset box-shadow");

    // Check mask-image layers
    let has_mask = decoded.iter().any(|(p, v)| {
        *p == css_schema::StyleProp::MaskImage && matches!(v, css_paint::StyleValue::Layers(l) if !l.is_empty())
    });
    assert!(has_mask, "expected mask-image layers");

    // Check post-layout resolved 50% border-radius on 200x100 -> Pair(100, 50)
    let has_radius = decoded.iter().any(|(p, v)| {
        *p == css_schema::StyleProp::BorderTopLeftRadius
            && matches!(v, css_paint::StyleValue::Pair(rx, ry) if approx(*rx, 100.0) && approx(*ry, 50.0))
    });
    assert!(has_radius, "expected elliptical 50% radius (100, 50)");

    // No-op commit and no-op relayout must NOT increment paint_rev
    engine.commit(1, |_| {});
    let (_, _) = layout_map(&mut engine, 1, 1, 200.0, 100.0);
    let (_, rev2) = engine.get_paint_bytes(1, 1).unwrap();
    assert_eq!(rev2, rev1, "no-op commit/layout must keep paint_rev stable");

    // Partial removal while remaining in CssPaint mode emits StyleValue::Null resets
    // for removed properties (BoxShadow, BackgroundImage) and increments paint_rev.
    let css2 = r#"
        .fancy {
            width: 200px;
            height: 100px;
            background-image: linear-gradient(90deg, #ff0000, #0000ff), conic-gradient(#00ff00, #ffff00);
            box-shadow: inset 0 2px 4px rgba(0, 0, 0, 0.5), 0 4px 8px rgba(0, 0, 0, 0.25);
            mask-image: linear-gradient(180deg, #000000, transparent);
            border-radius: 50%;
        }
        .masked-only {
            width: 200px;
            height: 100px;
            mask-image: linear-gradient(180deg, #000000, transparent);
        }
        .plain { width: 200px; height: 100px; }
    "#;
    let bin2 = compile_full(css2);
    engine.set_stylesheet(&bin2).unwrap();
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "masked-only", &[], &[]);
    engine.commit(1, |_| {});
    let (bytes3, rev3) = engine.get_paint_bytes(1, 1).unwrap();
    assert!(rev3 > rev2, "removing BoxShadow/BackgroundImage must increment paint_rev");
    let decoded_reset = css_paint::wire::decode(bytes3).expect("valid reset wire bytes");
    assert!(
        decoded_reset
            .iter()
            .any(|(p, v)| *p == css_schema::StyleProp::BoxShadow && *v == css_paint::StyleValue::Null),
        "removed BoxShadow must emit Null reset"
    );
    assert!(
        decoded_reset
            .iter()
            .any(|(p, v)| *p == css_schema::StyleProp::BackgroundImage && *v == css_paint::StyleValue::Null),
        "removed BackgroundImage must emit Null reset"
    );

    // Removing all CssPaint-only classes transitions cleanly to Native Paint (empty paint_bytes
    // + bumped paint_rev so the host runs `YES -> NO` CssPaint reset).
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "plain", &[], &[]);
    engine.commit(1, |_| {});
    let (bytes4, rev4) = engine.get_paint_bytes(1, 1).unwrap();
    assert!(rev4 > rev3, "clearing all paint must increment paint_rev");
    assert!(bytes4.is_empty(), "plain node must transition to empty paint_bytes (Native Paint)");
    let meta4 = engine.get_css_view_meta(1, 1).unwrap();
    assert_ne!(
        meta4.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT,
        0,
        "plain node must advertise NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT"
    );
}

#[test]
fn full_keyframes_reject_background_shorthands_before_css_view_motion() {
    use css_paint::StyleValue;
    use css_schema::StyleProp;

    // Full keeps all nine background longhands until the animation check.
    // The non-animatable image rejects the whole shorthand, even for red.
    // A separate background-color must still reach the CssMotion wire.
    for suffix in ["", " blue", " transparent"] {
        let css = format!(r#"
            @keyframes tint {{
                from {{ background: red; background: var(--bg); opacity: .25 }}
                50% {{ background-color: red; background: var(--bg) }}
                to {{ background-color: blue; opacity: 1 }}
            }}
            .box {{ --bg: url(missing.png){suffix}; animation: tint 1s linear infinite }}
        "#);
        let out = css_compiler::compile_for(&[("test.css", &css)], css_compiler::TargetProfile::RnFull)
            .unwrap();
        assert!(out.images.is_empty() && out.sheet.images.is_empty());
        assert_eq!(out.warnings.len(), 3, "{:?}", out.warnings);
        assert!(out.warnings.iter().all(|w| w.message == "`background` in `@keyframes` isn't animated yet"));
        let frames = &out.sheet.keyframes[0].frames;
        assert_eq!(frames[0].decls.len(), 1);
        assert_eq!(frames[0].decls[0].known().unwrap().prop(), StyleProp::Opacity);
        assert_eq!(frames[1].decls.len(), 1);
        assert_eq!(frames[1].decls[0].known().unwrap().prop(), StyleProp::BackgroundColor);

        let mut engine = NucRnEngine::new();
        engine.set_stylesheet(&postcard::to_allocvec(&out.sheet).unwrap()).unwrap();
        engine.set_now_ms(1000.0);
        engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "box", &[], &[]);
        engine.commit(1, |_| {});
        let _ = layout_map(&mut engine, 1, 1, 100.0, 60.0);
        let (bytes, _) = engine.get_motion_bytes(1, 1).unwrap();
        let records = css_motion::wire::decode(bytes).unwrap();
        let tracks = records.iter().find_map(|record| match record {
            css_motion::Record::Animations(list) => list.iter().find(|a| a.name == "tint").map(|a| &a.tracks),
            _ => None,
        }).expect("tint animation");
        assert!(tracks.iter().all(|t| t.style != StyleProp::BackgroundImage));
        let colors = &tracks.iter().find(|t| t.style == StyleProp::BackgroundColor).unwrap().frames;
        assert_eq!(colors.len(), 3);
        assert_eq!(colors[0].value, None, "the first frame uses the underlying color");
        assert_eq!(colors[1].offset, 0.5);
        assert_eq!(colors[1].value, Some(StyleValue::Rgba { r: 255, g: 0, b: 0, a: 255 }));
        assert_eq!(colors[2].value, Some(StyleValue::Rgba { r: 0, g: 0, b: 255, a: 255 }));
    }
}

#[test]
fn pull_css_motion_wire_for_css_view_and_motion_engine_for_foreign_view() {
    let css = r#"
        @keyframes pulse {
            0% { opacity: 0.2; }
            100% { opacity: 1; }
        }
        .card {
            width: 100px;
            height: 60px;
            opacity: 1;
            transition: opacity 250ms -nuc-spring(0.2);
        }
        .card.dim {
            opacity: 0.25;
        }
        .enter {
            width: 100px;
            height: 60px;
            opacity: 1;
            transition: opacity 200ms linear;
        }
        @starting-style {
            .enter { opacity: 0; }
        }
        .pulsing {
            width: 100px;
            height: 60px;
            animation: pulse 400ms linear infinite;
        }
        .foreign-fade {
            opacity: 1;
            transition: opacity 200ms linear;
        }
        .foreign-fade.dim {
            opacity: 0;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    engine.set_now_ms(1000.0);

    // 1. CssView transition with -nuc-spring()
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "card", &[], &[]);
    // 2. CssView with @starting-style
    engine.upsert_node(1, 2, 0, ComponentKind::CssView as u32, "enter", &[], &[]);
    // 3. CssView with @keyframes
    engine.upsert_node(1, 3, 0, ComponentKind::CssView as u32, "pulsing", &[], &[]);
    // 4. Foreign View using rn-lite MotionEngine
    engine.upsert_node(1, 4, 0, ComponentKind::View as u32, "foreign-fade", &[], &[]);
    engine.commit(1, |_| {});

    // @starting-style on CssView (tag 2) produced Transition with from = Some(0.0)
    let (mbytes2, mrev2) = engine.get_motion_bytes(1, 2).unwrap();
    assert!(mrev2 > 0);
    let recs2 = css_motion::wire::decode(mbytes2).expect("decode starting-style motion");
    assert!(recs2.iter().any(|r| matches!(
        r,
        css_motion::Record::Transition(t)
            if t.style == css_schema::StyleProp::Opacity
                && t.from == Some(css_paint::StyleValue::Number(0.0))
    )));

    // @keyframes on CssView (tag 3) produced Record::Animations
    let (mbytes3, mrev3) = engine.get_motion_bytes(1, 3).unwrap();
    assert!(mrev3 > 0);
    let recs3 = css_motion::wire::decode(mbytes3).expect("decode keyframes motion");
    assert!(recs3.iter().any(|r| matches!(
        r,
        css_motion::Record::Animations(list)
            if list.len() == 1 && list[0].name == "pulse" && !list[0].tracks.is_empty()
    )));

    // No-op commit leaves motion_rev unchanged
    engine.commit(1, |_| {});
    assert_eq!(engine.get_motion_bytes(1, 3).unwrap().1, mrev3);

    // Trigger transition on CssView (tag 1) and foreign View (tag 4)
    engine.set_now_ms(1100.0);
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "card dim", &[], &[]);
    engine.upsert_node(1, 4, 0, ComponentKind::View as u32, "foreign-fade dim", &[], &[]);
    engine.commit(1, |_| {});

    // CssView (tag 1) produced spring Transition wire record
    let (mbytes1, mrev1) = engine.get_motion_bytes(1, 1).unwrap();
    assert!(mrev1 > 0);
    let recs1 = css_motion::wire::decode(mbytes1).expect("decode spring transition");
    assert!(recs1.iter().any(|r| matches!(
        r,
        css_motion::Record::Transition(t)
            if t.style == css_schema::StyleProp::Opacity
                && matches!(t.curve, css_motion::Curve::Spring { .. })
    )));

    // Foreign View (tag 4) continues to animate via rn-lite MotionEngine ticks!
    let mut ticked_tags = Vec::new();
    let (emitted, _sched) = engine.motion_tick(
        1200.0,
        |patch, _| {
            ticked_tags.push((patch.tag, patch.opacity));
        },
        |_| {},
    );
    assert!(emitted >= 1);
    assert!(
        ticked_tags
            .iter()
            .any(|&(tag, op)| tag == 4 && op > 0.3 && op < 0.7),
        "foreign View must interpolate mid-transition (~0.5), got {ticked_tags:?}"
    );
    assert!(
        !ticked_tags.iter().any(|&(tag, _)| tag == 1),
        "CssView visual transition must run on native compositor wire, not MotionEngine ticks"
    );
}

#[test]
fn forms_view_flattening_dynamic_transitions_including_pre_layout_gradient() {
    let css = r#"
        .layout-only {
            display: flex;
            flex-direction: column;
            padding: 12px;
            gap: 8px;
            width: 200px;
        }
        .grad {
            background-image: linear-gradient(90deg, #ff0000, #00ff00);
        }
        .bg {
            background-color: #334455;
        }
        .clip {
            overflow: hidden;
        }
        .interactive:active {
            opacity: 0.7;
        }
        .anim {
            transition: opacity 150ms linear;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    // 1. Pure layout CssView -> needs_view == false
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "layout-only", &[], &[]);
    let mut patches = HashMap::new();
    engine.commit(1, |p| {
        patches.insert(p.tag, *p);
    });
    assert_eq!(engine.get_css_view_meta(1, 1).unwrap().needs_view, 0);
    assert_eq!(patches[&1].flags & NUC_RN_PATCH_FLAG_FORMS_VIEW, 0);
    let (_, frames0) = layout_map(&mut engine, 1, 1, 200.0, 100.0);
    assert_eq!(frames0[&1].flags & NUC_RN_FRAME_FLAG_FORMS_VIEW, 0);

    // 2. Dynamic transition false -> true via linear-gradient BEFORE first layout of gradient
    //    (paint_box_needs == BoxNeeds::All must force needs_view = true immediately on commit!)
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "layout-only grad", &[], &[]);
    patches.clear();
    engine.commit(1, |p| {
        patches.insert(p.tag, *p);
    });
    assert_eq!(
        engine.get_css_view_meta(1, 1).unwrap().needs_view,
        1,
        "linear-gradient must set needs_view = true before layout"
    );
    assert_ne!(patches[&1].flags & NUC_RN_PATCH_FLAG_FORMS_VIEW, 0);
    let (_, frames1) = layout_map(&mut engine, 1, 1, 200.0, 100.0);
    assert_ne!(frames1[&1].flags & NUC_RN_FRAME_FLAG_FORMS_VIEW, 0);

    // 3. Dynamic transition true -> false when visual class is removed
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "layout-only", &[], &[]);
    patches.clear();
    engine.commit(1, |p| {
        patches.insert(p.tag, *p);
    });
    assert_eq!(
        engine.get_css_view_meta(1, 1).unwrap().needs_view,
        0,
        "removing gradient must restore needs_view = false"
    );
    assert_eq!(patches[&1].flags & NUC_RN_PATCH_FLAG_FORMS_VIEW, 0);

    // 4. Other visual/clip/state/motion triggers all set needs_view = true
    for (tag, cls) in [
        (10, "layout-only bg"),
        (11, "layout-only clip"),
        (12, "layout-only interactive"),
        (13, "layout-only anim"),
    ] {
        engine.upsert_node(1, tag, 0, ComponentKind::CssView as u32, cls, &[], &[]);
    }
    engine.commit(1, |_| {});
    for tag in [10, 11, 12, 13] {
        assert_eq!(
            engine.get_css_view_meta(1, tag).unwrap().needs_view,
            1,
            "tag {tag} must require FormsView"
        );
    }
}

#[test]
#[allow(unsafe_code)]
fn ffi_full_c_abi_roundtrip() {
    use nucss_rn::ffi::*;
    use std::ffi::{c_char, c_void};
    use std::ptr;

    extern "C" fn test_measure(
        tag: i32,
        _kw: f32,
        _kh: f32,
        _aw: f32,
        _ah: f32,
        _awm: u8,
        _ahm: u8,
        ctx: *mut c_void,
    ) -> NucRnSize {
        let count = unsafe { &mut *(ctx as *mut usize) };
        *count += 1;
        assert_eq!(tag, 2);
        NucRnSize {
            width: 80.0,
            height: 22.0,
        }
    }

    extern "C" fn collect_frame(frame: *const NucRnLayoutFrame, ctx: *mut c_void) {
        let out = unsafe { &mut *(ctx as *mut Vec<NucRnLayoutFrame>) };
        out.push(unsafe { *frame });
    }

    assert_ne!(nuc_rn_capabilities() & NUC_RN_CAP_FULL, 0);

    let css = r#"
        .root {
            display: flex;
            flex-direction: column;
            width: 240px;
            background-color: #123456;
            transition: opacity 200ms linear;
            opacity: 1;
        }
        .root.fade {
            opacity: 0.4;
        }
    "#;
    let sheet = compile_full(css);

    unsafe {
        let eng = nuc_rn_create();
        assert!(!eng.is_null());
        assert_eq!(nuc_rn_set_stylesheet(eng, sheet.as_ptr(), sheet.len()), 0);

        let cls = "root";
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                1,
                0,
                ComponentKind::CssView as u32,
                cls.as_ptr().cast::<c_char>(),
                cls.len(),
                ptr::null(),
                0,
                ptr::null(),
                0,
            ),
            1
        );
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                2,
                1,
                ComponentKind::Text as u32,
                ptr::null(),
                0,
                ptr::null(),
                0,
                ptr::null(),
                0,
            ),
            1
        );
        nuc_rn_set_now_ms(eng, 100.0);
        nuc_rn_commit(eng, 1, None, ptr::null_mut());

        let mut measure_calls = 0usize;
        let mut frames: Vec<NucRnLayoutFrame> = Vec::new();
        let mut res = NucRnIslandResult::default();
        assert_eq!(
            nuc_rn_layout_island(
                eng,
                1,
                1,
                240.0,
                f32::NAN,
                240.0,
                f32::NAN,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_MAX_CONTENT,
                3.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                Some(test_measure),
                (&mut measure_calls as *mut usize).cast::<c_void>(),
                Some(collect_frame),
                (&mut frames as *mut Vec<NucRnLayoutFrame>).cast::<c_void>(),
                &mut res,
            ),
            0
        );
        assert_eq!(res.frame_count, 2);
        assert!(approx(res.root_width, 240.0) && approx(res.root_height, 22.0));
        assert!(measure_calls > 0);
        assert_eq!(frames.len(), 2);

        // Pull paint bytes via FFI
        let mut p_ptr: *const u8 = ptr::null();
        let mut p_len: usize = 0;
        let mut p_rev: u64 = 0;
        assert_eq!(nuc_rn_get_paint_bytes(eng, 1, 1, &mut p_ptr, &mut p_len, &mut p_rev), 1);
        assert!(p_rev > 0 && !p_ptr.is_null() && p_len > 0);
        let paint_slice = std::slice::from_raw_parts(p_ptr, p_len);
        assert!(css_paint::wire::decode(paint_slice).is_ok());

        // Trigger transition -> pull motion bytes via FFI
        let cls2 = "root fade";
        nuc_rn_set_now_ms(eng, 200.0);
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                1,
                0,
                ComponentKind::CssView as u32,
                cls2.as_ptr().cast::<c_char>(),
                cls2.len(),
                ptr::null(),
                0,
                ptr::null(),
                0,
            ),
            1
        );
        nuc_rn_commit(eng, 1, None, ptr::null_mut());

        let mut m_ptr: *const u8 = ptr::null();
        let mut m_len: usize = 0;
        let mut m_rev: u64 = 0;
        assert_eq!(nuc_rn_get_motion_bytes(eng, 1, 1, &mut m_ptr, &mut m_len, &mut m_rev), 1);
        assert!(m_rev > 0 && !m_ptr.is_null() && m_len > 0);
        let motion_slice = std::slice::from_raw_parts(m_ptr, m_len);
        let motion_recs = css_motion::wire::decode(motion_slice).expect("valid motion bytes");
        assert!(!motion_recs.is_empty());

        // Metadata & mark_layout_dirty via FFI
        assert_eq!(nuc_rn_mark_layout_dirty(eng, 1, 2), 1);
        let mut meta = NucRnCssViewMeta::default();
        assert_eq!(nuc_rn_get_css_view_meta(eng, 1, 1, &mut meta), 1);
        assert_eq!(meta.is_css_view, 1);
        assert_eq!(meta.is_taffy_island_root, 1);
        assert_eq!(meta.needs_view, 1);
        assert_eq!(meta.layout_dirty, 1);
        assert_eq!(meta.motion_rev, m_rev);

        // Non-existent / foreign node checks
        assert_eq!(nuc_rn_get_paint_bytes(eng, 1, 2, &mut p_ptr, &mut p_len, &mut p_rev), 0);
        assert_eq!(nuc_rn_get_motion_bytes(eng, 1, 999, &mut m_ptr, &mut m_len, &mut m_rev), 0);

        // Ack motion via FFI clears bytes while keeping motion_rev monotonic
        assert_eq!(nuc_rn_ack_motion(eng, 1, 1, 0), 0);
        assert_eq!(nuc_rn_ack_motion(eng, 1, 1, meta.motion_rev), 1);
        assert_eq!(nuc_rn_get_motion_bytes(eng, 1, 1, &mut m_ptr, &mut m_len, &mut m_rev), 1);
        assert_eq!(m_len, 0);
        assert!(m_ptr.is_null());
        assert_eq!(m_rev, meta.motion_rev);

        nuc_rn_destroy(eng);
    }
}

#[test]
fn r1_b1_measure_only_does_not_mutate_container_paint_motion_or_layout() {
    let css = r#"
        .card {
            container-type: inline-size;
            display: block;
        }
        .badge {
            height: 30px;
            background-color: #112233;
            opacity: 0.4;
            transition: opacity 200ms linear;
        }
        @container (min-width: 240px) {
            .badge {
                height: 60px;
                background-color: #44aa66;
                opacity: 1;
            }
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    engine.set_now_ms(1000.0);

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "card", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "badge", &[], &[]);
    engine.commit(1, |_| {});

    // Final layout at width 300 (>= 240 -> height 60, opacity 1)
    let (res_final, frames_final) = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    assert!(approx(res_final.root_width, 300.0));
    assert!(approx(res_final.root_height, 60.0));
    assert!(approx(frames_final[&2].height, 60.0));

    let (paint_bytes_before, paint_rev_before) = engine.get_paint_bytes(1, 2).unwrap();
    let paint_bytes_before = paint_bytes_before.to_vec();
    let (_, motion_rev_before) = engine.get_motion_bytes(1, 2).unwrap();
    let meta_before = engine.get_css_view_meta(1, 2).unwrap();

    // Speculative MEASURE_ONLY at narrow width 150 (< 240) must NOT trigger @container restyle,
    // must NOT mutate container_box, paint_rev, motion_rev, or emit frames!
    engine.set_now_ms(1200.0);
    let mut measure_frames = 0usize;
    let res_measure = engine
        .layout_island(
            1,
            1,
            150.0,
            f32::NAN,
            150.0,
            f32::NAN,
            NUC_RN_SPACE_DEFINITE,
            NUC_RN_SPACE_MAX_CONTENT,
            2.0,
            NUC_RN_LAYOUT_FLAG_MEASURE_ONLY,
            |_, _, _, _, _, _, _| NucRnSize {
                width: 0.0,
                height: 0.0,
            },
            |_| {
                measure_frames += 1;
            },
        )
        .expect("MEASURE_ONLY succeeds");
    assert_eq!(measure_frames, 0);
    assert_eq!(res_measure.frame_count, 0);
    assert_eq!(res_measure.container_passes, 1);
    assert_eq!(res_measure.restyled_foreign_count, 0);
    assert_eq!(res_measure.needs_commit, 0);
    // Measured against the LAST committed container_box (300px -> height 60) at requested width 150.
    assert!(approx(res_measure.root_width, 150.0));
    assert!(approx(res_measure.root_height, 60.0));

    let (paint_bytes_after, paint_rev_after) = engine.get_paint_bytes(1, 2).unwrap();
    let (_, motion_rev_after) = engine.get_motion_bytes(1, 2).unwrap();
    let meta_after = engine.get_css_view_meta(1, 2).unwrap();
    assert_eq!(paint_rev_after, paint_rev_before);
    assert_eq!(paint_bytes_after, paint_bytes_before.as_slice());
    assert_eq!(motion_rev_after, motion_rev_before);
    assert_eq!(meta_after.layout_dirty, meta_before.layout_dirty);

    // Subsequent final layout at 300px still matches the committed container_box (0 restyles, 0 transitions).
    let (res_again, _) = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    assert_eq!(res_again.container_passes, 1);
    assert_eq!(engine.get_paint_bytes(1, 2).unwrap().1, paint_rev_before);
    assert_eq!(engine.get_motion_bytes(1, 2).unwrap().1, motion_rev_before);
}

#[test]
fn r1_b2_container_restyled_foreign_node_emits_real_patch_on_followup_commit() {
    let css = r#"
        .card {
            container-type: inline-size;
            display: block;
        }
        .title {
            color: #222222;
            font-size: 14px;
        }
        @container (min-width: 260px) {
            .title {
                color: #cc3300;
                font-size: 22px;
            }
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "card", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::Text as u32, "title", &[], &[]);

    let mut commit1 = HashMap::new();
    engine.commit(1, |p| {
        commit1.insert(p.tag, *p);
    });
    assert_eq!(commit1[&2].color, 0xFF222222);
    assert!(approx(commit1[&2].font_size, 14.0));

    // Layout at 320px triggers @container for foreign Text tag 2.
    let (res, _) = layout_map(&mut engine, 1, 1, 320.0, f32::NAN);
    assert_eq!(res.restyled_foreign_count, 1);
    assert_eq!(res.needs_commit, 1);

    // Follow-up commit MUST emit a real NucRnStylePatch with the new color and font-size!
    let mut commit2 = HashMap::new();
    let emitted = engine.commit(1, |p| {
        commit2.insert(p.tag, *p);
    });
    assert!(emitted >= 1, "follow-up commit must emit patch for foreign Text");
    let p2 = commit2
        .get(&2)
        .expect("foreign Text tag 2 must be present in follow-up commit patches");
    assert_eq!(p2.color, 0xFFCC3300);
    assert!(approx(p2.font_size, 22.0));
    assert_ne!(p2.changed_text_mask & NUC_RN_TEXT_COLOR, 0);
    assert_ne!(p2.changed_text_mask & NUC_RN_TEXT_FONT_SIZE, 0);
}

#[test]
fn r1_b3_root_known_dimensions_are_border_box_under_content_box() {
    let css = r#"
        .root {
            display: block;
            box-sizing: content-box;
            padding: 20px;
            border: 2px solid #000000;
        }
        .child {
            display: block;
            width: 100%;
            height: 40px;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "root", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "child", &[], &[]);
    engine.commit(1, |_| {});

    // known_w = 300 is border-box -> root_width MUST be 300 (NOT 344), inner child width = 300 - 44 = 256!
    let (res, frames) = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    assert!(
        approx(res.root_width, 300.0),
        "root_width must be 300.0 border-box, got {}",
        res.root_width
    );
    assert!(
        approx(frames[&1].width, 300.0),
        "root frame width must be 300.0, got {}",
        frames[&1].width
    );
    assert!(
        approx(frames[&2].width, 256.0),
        "child 100% width inside 300px border-box with 20px padding + 2px border must be 256.0, got {}",
        frames[&2].width
    );
    assert!(approx(res.root_height, 84.0)); // 40 + 2*20 + 2*2

    // MEASURE_ONLY with known_w = 300 also returns 300 x 84
    let res_m = engine
        .layout_island(
            1,
            1,
            300.0,
            f32::NAN,
            300.0,
            f32::NAN,
            NUC_RN_SPACE_DEFINITE,
            NUC_RN_SPACE_MAX_CONTENT,
            2.0,
            NUC_RN_LAYOUT_FLAG_MEASURE_ONLY,
            |_, _, _, _, _, _, _| NucRnSize {
                width: 0.0,
                height: 0.0,
            },
            |_| {},
        )
        .unwrap();
    assert!(approx(res_m.root_width, 300.0));
    assert!(approx(res_m.root_height, 84.0));
}

#[test]
fn r1_m1_no_spurious_transition_on_first_mount_with_container_query() {
    let css = r#"
        .card {
            container-type: inline-size;
            display: block;
        }
        .fade {
            height: 40px;
            opacity: 0.3;
            transition: opacity 200ms linear;
        }
        @container (min-width: 240px) {
            .fade {
                opacity: 1;
            }
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    engine.set_now_ms(1000.0);

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "card", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "fade", &[], &[]);
    engine.commit(1, |_| {});

    // First mount at width 300 matches @container (min-width: 240px) -> must NOT fire a transition!
    let _ = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    let (mbytes0, mrev0) = engine.get_motion_bytes(1, 2).unwrap();
    assert_eq!(mrev0, 0, "first mount with @container must not fire spurious transition");
    assert!(mbytes0.is_empty());

    // Paint snapshot reflects the final opacity = 1.0
    let (pbytes, _) = engine.get_paint_bytes(1, 2).unwrap();
    let decoded = css_paint::wire::decode(pbytes).unwrap();
    assert!(decoded.iter().any(|(p, v)| {
        *p == css_schema::StyleProp::Opacity
            && matches!(v, css_paint::StyleValue::Number(n) if approx(*n, 1.0))
    }));

    // Subsequent resize to 150px (< 240px) DOES fire a real transition 1.0 -> 0.3!
    engine.set_now_ms(1500.0);
    let _ = layout_map(&mut engine, 1, 1, 150.0, f32::NAN);
    let (mbytes1, mrev1) = engine.get_motion_bytes(1, 2).unwrap();
    assert_eq!(mrev1, 1, "post-mount @container change must fire one transition");
    let recs = css_motion::wire::decode(mbytes1).unwrap();
    assert!(recs.iter().any(|r| matches!(
        r,
        css_motion::Record::Transition(t) if t.style == css_schema::StyleProp::Opacity
    )));
}

#[test]
fn r1_m2_noop_recommit_and_relayout_preserves_gradient_radius_and_paint_rev() {
    let css = r#"
        .hero {
            width: 200px;
            height: 100px;
            background-image: linear-gradient(90deg, #ff0000, #0000ff);
            border-radius: 50%;
            --v: 1;
        }
        .hero.touch {
            --v: 2;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "hero", &[], &[]);
    engine.commit(1, |_| {});
    let _ = layout_map(&mut engine, 1, 1, 200.0, 100.0);

    let (bytes1, rev1) = engine.get_paint_bytes(1, 1).unwrap();
    let bytes1 = bytes1.to_vec();
    assert!(rev1 > 0);

    // Force a re-resolve (via unused custom var change) with identical visual output:
    // commit() must compute gradient + 50% radius against existing paint_geom (never flashing Null
    // and never bumping paint_rev!).
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "hero touch", &[], &[]);
    engine.commit(1, |_| {});

    let (bytes_after_commit, rev_after_commit) = engine.get_paint_bytes(1, 1).unwrap();
    assert_eq!(
        rev_after_commit, rev1,
        "re-commit with unchanged gradient/radius must NOT drop them to Null or bump paint_rev"
    );
    assert_eq!(bytes_after_commit, bytes1.as_slice());

    let _ = layout_map(&mut engine, 1, 1, 200.0, 100.0);
    let (bytes_after_layout, rev_after_layout) = engine.get_paint_bytes(1, 1).unwrap();
    assert_eq!(rev_after_layout, rev1);
    assert_eq!(bytes_after_layout, bytes1.as_slice());
}

#[test]
fn r1_m3_motion_bytes_accumulates_across_commit_and_finalize_until_ack() {
    let css = r#"
        .card {
            container-type: inline-size;
            display: block;
        }
        .box {
            height: 40px;
            opacity: 1;
            background-color: #111111;
            transition: opacity 200ms linear, background-color 200ms linear;
        }
        .box.dim {
            opacity: 0.4;
        }
        @container (min-width: 240px) {
            .box {
                background-color: #00aa88;
            }
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    engine.set_now_ms(1000.0);

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "card", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "box", &[], &[]);
    engine.commit(1, |_| {});
    let _ = layout_map(&mut engine, 1, 1, 150.0, f32::NAN);
    assert_eq!(engine.get_motion_bytes(1, 2).unwrap().1, 0);

    // Step 1: commit() triggers Opacity transition (host has NOT pulled/acked yet!)
    engine.set_now_ms(1200.0);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "box dim", &[], &[]);
    engine.commit(1, |_| {});
    let rev_after_commit = engine.get_motion_bytes(1, 2).unwrap().1;
    assert_eq!(rev_after_commit, 1);

    // Step 2: layout_island() crosses @container threshold -> triggers BackgroundColor transition
    // BEFORE host reads motion_bytes!
    let _ = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    let (mbytes, rev_after_layout) = engine.get_motion_bytes(1, 2).unwrap();
    assert_eq!(rev_after_layout, 2);
    let recs = css_motion::wire::decode(mbytes).expect("decode accumulated motion bytes");
    let has_opacity = recs.iter().any(|r| {
        matches!(
            r,
            css_motion::Record::Transition(t) if t.style == css_schema::StyleProp::Opacity
        )
    });
    let has_bg = recs.iter().any(|r| {
        matches!(
            r,
            css_motion::Record::Transition(t) if t.style == css_schema::StyleProp::BackgroundColor
        )
    });
    assert!(
        has_opacity && has_bg,
        "both commit() Opacity and finalize() BackgroundColor transitions must be present, got: {recs:?}"
    );

    // Partial ack (rev 1 < current rev 2) prunes rev <= 1 (Opacity) and keeps ONLY rev > 1
    // (BackgroundColor) with zero replay of already-acknowledged transitions!
    assert_eq!(engine.ack_motion(1, 2, rev_after_commit), Some(true));
    let (after_partial_bytes, rev_after_partial) = engine.get_motion_bytes(1, 2).unwrap();
    assert_eq!(rev_after_partial, rev_after_layout);
    let partial_recs = css_motion::wire::decode(after_partial_bytes).unwrap();
    assert_eq!(partial_recs.len(), 1);
    assert!(matches!(
        &partial_recs[0],
        css_motion::Record::Transition(t) if t.style == css_schema::StyleProp::BackgroundColor
    ));
    // Re-acking the already-pruned rev 1 is a no-op (nothing pruned, rev 2 still pending).
    assert_eq!(engine.ack_motion(1, 2, rev_after_commit), Some(false));

    // Current ack (rev 2) clears remaining bytes while preserving motion_rev == 2
    assert_eq!(engine.ack_motion(1, 2, rev_after_layout), Some(true));
    let (cleared_bytes, rev_after_ack) = engine.get_motion_bytes(1, 2).unwrap();
    assert!(cleared_bytes.is_empty());
    assert_eq!(rev_after_ack, rev_after_layout);
}

#[test]
fn r1_m4_m5_discrete_held_transition_on_box_needs_view_and_tick_notifies_host() {
    let css = r#"
        .card {
            width: 200px;
            height: 100px;
            background-image: linear-gradient(90deg, #ff0000, #0000ff);
            visibility: visible;
            transition: visibility 200ms linear allow-discrete;
        }
        .card.hide {
            visibility: hidden;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    engine.set_now_ms(1000.0);

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "card", &[], &[]);
    engine.commit(1, |_| {});
    let _ = layout_map(&mut engine, 1, 1, 200.0, 100.0);

    // Switch to visibility: hidden at t=1000ms (200ms linear allow-discrete holds visible until 1200ms)
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "card hide", &[], &[]);
    engine.commit(1, |_| {});

    let check_not_hidden = |engine: &NucRnEngine, label: &str| {
        let (bytes, _) = engine.get_paint_bytes(1, 1).unwrap();
        let decoded = css_paint::wire::decode(bytes).unwrap();
        let is_hidden = decoded.iter().any(|(p, v)| {
            *p == css_schema::StyleProp::Visibility
                && *v == css_paint::StyleValue::Keyword(css_schema::Visibility::Hidden.code())
        });
        assert!(!is_hidden, "{label}: visibility must stay held until flip time, got {decoded:?}");
    };

    check_not_hidden(&engine, "after commit");

    // Re-layout (changing size -> triggers finalize_island_paint_and_motion with BoxNeeds::All!):
    // M5: held filter MUST still prevent visibility from jumping to hidden!
    let _ = layout_map(&mut engine, 1, 1, 240.0, 100.0);
    check_not_hidden(&engine, "after finalize with BoxNeeds::All");

    // Schedule must request WAKE_ONCE for the discrete flip
    let sched = engine.motion_get_schedule(1000.0);
    assert_eq!(sched.mode, NUC_RN_WAKE_ONCE);
    assert!(sched.delay_ms > 0.0 && sched.delay_ms <= 201.0);

    let rev_before_flip = engine.get_paint_bytes(1, 1).unwrap().1;

    // Advance past flip time (t=1250ms): paint_bytes flips to hidden AND motion_tick notifies host
    // via NUC_RN_MOTION_FRAME_CSS_VIEW_PAINT!
    let mut notified: Vec<(i32, u32)> = Vec::new();
    let (emitted, sched_after) = engine.motion_tick(
        1250.0,
        |patch, flags| {
            notified.push((patch.tag, flags));
        },
        |_| {},
    );
    assert_eq!(emitted, 1);
    assert_eq!(notified, vec![(1, NUC_RN_MOTION_FRAME_CSS_VIEW_PAINT)]);
    assert_eq!(sched_after.mode, NUC_RN_WAKE_OFF);

    let (bytes_after, rev_after_flip) = engine.get_paint_bytes(1, 1).unwrap();
    assert!(rev_after_flip > rev_before_flip);
    let decoded_after = css_paint::wire::decode(bytes_after).unwrap();
    assert!(
        decoded_after.iter().any(|(p, v)| {
            *p == css_schema::StyleProp::Visibility
                && *v == css_paint::StyleValue::Keyword(css_schema::Visibility::Hidden.code())
        }),
        "visibility must flip to hidden after motion_tick, got {decoded_after:?}"
    );
}

#[test]
fn r1_m6_cross_foreign_boundary_invalidation_and_container_needs_commit() {
    let css = r#"
        .outer {
            container-type: inline-size;
            display: block;
        }
        .glass {
            display: block;
        }
        .inner {
            display: block;
            width: 80px;
            height: 20px;
        }
        @container (min-width: 240px) {
            .inner {
                width: 180px;
            }
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    // CssView A (1) -> LiquidGlass B (2) -> CssView C (3)
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "outer", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::LiquidGlass as u32, "glass", &[], &[]);
    engine.upsert_node(1, 3, 2, ComponentKind::CssView as u32, "inner", &[], &[]);
    engine.commit(1, |_| {});

    // Initial layout of outer A (150px) and inner C (separate island root)
    let (res_a1, _) = layout_map(&mut engine, 1, 1, 150.0, f32::NAN);
    assert_eq!(res_a1.needs_commit, 1, "initial container_box on A touches cross-boundary C");
    engine.commit(1, |_| {});
    let (res_c1, _) = layout_map(&mut engine, 1, 3, f32::NAN, f32::NAN);
    assert!(approx(res_c1.root_width, 80.0));
    assert_eq!(engine.get_css_view_meta(1, 1).unwrap().layout_dirty, 0);

    // 1. Invalidation on inner C crosses direct foreign parent B to dirty outer island A!
    assert!(engine.mark_layout_dirty(1, 3));
    assert_eq!(
        engine.get_css_view_meta(1, 1).unwrap().layout_dirty,
        1,
        "mark_layout_dirty on C must cross LiquidGlass B and mark outer island A dirty"
    );

    // 2. Resizing outer A to 300px (>= 240px) marks C dirty across B AND sets needs_commit == 1!
    let (res_a2, _) = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    assert_eq!(
        res_a2.needs_commit, 1,
        "@container change affecting C across foreign B must set needs_commit = 1"
    );

    // Follow-up commit + layout of C picks up width: 180px!
    engine.commit(1, |_| {});
    let (res_c2, _) = layout_map(&mut engine, 1, 3, f32::NAN, f32::NAN);
    assert!(approx(res_c2.root_width, 180.0));
}

#[test]
fn r1_m7_foreign_leaf_padding_border_not_double_counted_with_border_box_measure() {
    let css = r#"
        .root {
            display: flex;
            flex-direction: row;
            width: 300px;
        }
        .glass-leaf {
            padding: 16px;
            border: 2px solid #000000;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "root", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::LiquidGlass as u32, "glass-leaf", &[], &[]);
    engine.commit(1, |_| {});

    // Fabric's LayoutableShadowNode::measure() already includes padding (16*2) + border (2*2)
    // and returns border-box (100, 40). Taffy must NOT add another 36x36!
    let mut frames = HashMap::new();
    let _ = engine
        .layout_island(
            1,
            1,
            300.0,
            f32::NAN,
            300.0,
            f32::NAN,
            NUC_RN_SPACE_DEFINITE,
            NUC_RN_SPACE_MAX_CONTENT,
            2.0,
            NUC_RN_LAYOUT_FLAG_NONE,
            |tag, _kw, _kh, _aw, _ah, _awm, _ahm| {
                assert_eq!(tag, 2);
                NucRnSize {
                    width: 100.0,
                    height: 40.0,
                }
            },
            |f| {
                frames.insert(f.tag, *f);
            },
        )
        .unwrap();

    assert!(
        approx(frames[&2].width, 100.0) && approx(frames[&2].height, 40.0),
        "foreign leaf frame must be border-box (100, 40) without double padding/border, got ({}, {})",
        frames[&2].width,
        frames[&2].height
    );
}

#[test]
fn r1_m8_container_units_through_css_var_without_tls() {
    let css = r#"
        .card {
            container-type: inline-size;
            display: block;
            --w: 50cqw;
        }
        .bar {
            width: var(--w);
            height: 20px;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "card", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "bar", &[], &[]);
    engine.commit(1, |_| {});

    let (_, f1) = layout_map(&mut engine, 1, 1, 200.0, f32::NAN);
    assert!(
        approx(f1[&2].width, 100.0),
        "width: var(--w) with --w: 50cqw at 200px must be 100px, got {}",
        f1[&2].width
    );

    let (_, f2) = layout_map(&mut engine, 1, 1, 360.0, f32::NAN);
    assert!(
        approx(f2[&2].width, 180.0),
        "width: var(--w) with --w: 50cqw at 360px must update to 180px, got {}",
        f2[&2].width
    );
}

#[test]
#[allow(unsafe_code)]
fn r1_minor_layout_island_on_non_root_css_view_returns_err_and_zeroes_out() {
    use nucss_rn::ffi::*;
    use std::ptr;

    let css = ".box { width: 100px; height: 50px; }";
    let sheet = compile_full(css);
    unsafe {
        let eng = nuc_rn_create();
        assert_eq!(nuc_rn_set_stylesheet(eng, sheet.as_ptr(), sheet.len()), 0);
        let cls = "box";
        nuc_rn_upsert_node(
            eng,
            1,
            1,
            0,
            ComponentKind::CssView as u32,
            cls.as_ptr().cast(),
            cls.len(),
            ptr::null(),
            0,
            ptr::null(),
            0,
        );
        nuc_rn_upsert_node(
            eng,
            1,
            2,
            1,
            ComponentKind::CssView as u32,
            cls.as_ptr().cast(),
            cls.len(),
            ptr::null(),
            0,
            ptr::null(),
            0,
        );
        nuc_rn_commit(eng, 1, None, ptr::null_mut());

        // Calling nuc_rn_layout_island on child CssView (tag 2, NOT an island root) must return -1
        // and zero out_result!
        let mut out = NucRnIslandResult {
            struct_size: std::mem::size_of::<NucRnIslandResult>() as u32,
            frame_count: 99,
            root_width: 99.0,
            root_height: 99.0,
            container_passes: 99,
            restyled_foreign_count: 99,
            needs_commit: 1,
            _pad: [0; 3],
        };
        let rc = nuc_rn_layout_island(
            eng,
            1,
            2,
            100.0,
            50.0,
            100.0,
            50.0,
            NUC_RN_SPACE_DEFINITE,
            NUC_RN_SPACE_DEFINITE,
            2.0,
            NUC_RN_LAYOUT_FLAG_NONE,
            None,
            ptr::null_mut(),
            None,
            ptr::null_mut(),
            &mut out,
        );
        assert_eq!(rc, -1, "non-root CssView must fail with -1");
        assert_eq!(out.frame_count, 0);
        assert_eq!(out.root_width, 0.0);
        assert_eq!(out.needs_commit, 0);

        nuc_rn_destroy(eng);
    }
}

#[test]
fn r2_b_m7_foreign_leaf_content_box_border_box_min_width_and_auto_measure() {
    let css = r#"
        .root {
            display: flex;
            flex-direction: column;
            align-items: flex-start;
            width: 300px;
        }
        .auto-padded {
            padding: 16px;
            border: 2px solid #000000;
        }
        .img-content-box {
            box-sizing: content-box;
            width: 100px;
            height: 50px;
            padding: 10px;
            border: 2px solid #000000;
        }
        .img-border-box {
            box-sizing: border-box;
            width: 100px;
            height: 50px;
            padding: 10px;
            border: 2px solid #000000;
        }
        .min-padded {
            box-sizing: content-box;
            min-width: 80px;
            padding: 10px;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "root", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::LiquidGlass as u32, "auto-padded", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::Image as u32, "img-content-box", &[], &[]);
    engine.upsert_node(1, 4, 1, ComponentKind::Image as u32, "img-border-box", &[], &[]);
    engine.upsert_node(1, 5, 1, ComponentKind::Text as u32, "min-padded", &[], &[]);
    engine.commit(1, |_| {});

    let mut explicit_calls = 0usize;
    let mut frames = HashMap::new();
    let _ = engine
        .layout_island(
            1,
            1,
            300.0,
            f32::NAN,
            300.0,
            f32::NAN,
            NUC_RN_SPACE_DEFINITE,
            NUC_RN_SPACE_MAX_CONTENT,
            2.0,
            NUC_RN_LAYOUT_FLAG_NONE,
            |tag, _kw, _kh, avail_w, _ah, avail_w_mode, _ahm| match tag {
                2 => {
                    // Auto-sized leaf receives border-box available width (300) and returns border-box (100, 40).
                    if avail_w_mode == NUC_RN_SPACE_DEFINITE {
                        assert!(
                            approx(avail_w, 300.0),
                            "NucRnMeasureFn avail_w must be border-box 300.0, got {avail_w}"
                        );
                    }
                    NucRnSize {
                        width: 100.0,
                        height: 40.0,
                    }
                }
                3 | 4 => {
                    explicit_calls += 1;
                    NucRnSize {
                        width: 999.0,
                        height: 999.0,
                    }
                }
                5 => NucRnSize {
                    width: 50.0,
                    height: 30.0,
                },
                _ => unreachable!(),
            },
            |f| {
                frames.insert(f.tag, *f);
            },
        )
        .unwrap();

    assert_eq!(
        explicit_calls, 0,
        "explicit width/height foreign leaves must not call measure_fn"
    );
    // (a) Auto-sized foreign leaf with padding 16 + border 2 returning border-box (100, 40) -> (100, 40)
    assert!(
        approx(frames[&2].width, 100.0) && approx(frames[&2].height, 40.0),
        "auto-padded leaf must be (100, 40), got ({}, {})",
        frames[&2].width,
        frames[&2].height
    );
    // (b) Explicit content-box 100x50 + padding 10*2 + border 2*2 -> 124x74 (matches Chrome)
    assert!(
        approx(frames[&3].width, 124.0) && approx(frames[&3].height, 74.0),
        "content-box img must be 124x74, got ({}, {})",
        frames[&3].width,
        frames[&3].height
    );
    // (c) Explicit border-box 100x50 + padding 10 + border 2 -> 100x50
    assert!(
        approx(frames[&4].width, 100.0) && approx(frames[&4].height, 50.0),
        "border-box img must be 100x50, got ({}, {})",
        frames[&4].width,
        frames[&4].height
    );
    // (d) min-width: 80px + padding: 10px (content-box) -> min border-box 100px
    assert!(
        approx(frames[&5].width, 100.0) && approx(frames[&5].height, 30.0),
        "min-width 80 + padding 10 content-box leaf must be 100x30, got ({}, {})",
        frames[&5].width,
        frames[&5].height
    );
}

#[test]
fn yoga_at_most_measures_an_auto_block_flex_item_by_its_contents() {
    let css = r#"
        * { box-sizing: border-box }
        .host { display: flex; flex-direction: column; align-items: center }
        .item { display: block; align-content: center; padding: 6px 9px }
        .child { width: 27px; height: 13px }
        .percent { width: 75% }
        .limits { min-width: 51px; max-width: 60px }
        .wide { width: 80px }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    let view = ComponentKind::View as u32;
    let css_view = ComponentKind::CssView as u32;
    engine.upsert_node(1, 1, 0, view, "host", &[], &[]);
    // align-content keeps the item on the Taffy path even with simple children.
    engine.upsert_node(1, 2, 1, css_view, "item", &[], &[]);
    engine.upsert_node(1, 3, 2, css_view, "child", &[], &[]);
    engine.commit(1, |_| {});
    assert_eq!(engine.get_css_view_meta(1, 2).unwrap().is_taffy_island_root, 1);

    let measure = |engine: &mut NucRnEngine, known, available, width| {
        let result = engine.layout_island(
            1, 2, known, f32::NAN, available, f32::NAN,
            NUC_RN_SPACE_DEFINITE, NUC_RN_SPACE_MAX_CONTENT, 2.0,
            NUC_RN_LAYOUT_FLAG_MEASURE_ONLY,
            |_, _, _, _, _, _, _| panic!("no foreign leaves"),
            |_| panic!("measurement must not emit frames"),
        ).unwrap();
        assert!(approx(result.root_width, width), "expected {width}, got {}", result.root_width);
        assert!(approx(result.root_height, 25.0));
    };
    measure(&mut engine, f32::NAN, 100.0, 45.0);
    measure(&mut engine, 100.0, 100.0, 100.0); // Yoga stretch
    let (_, frames) = layout_map(&mut engine, 1, 2, 100.0, 25.0);
    assert!(approx(frames[&3].x, 9.0));
    // A previous exact layout at the same limit must not satisfy this query.
    measure(&mut engine, f32::NAN, 100.0, 45.0);
    for (class, expected) in [("item percent", 75.0), ("item limits", 51.0), ("item", 45.0)] {
        engine.upsert_node(1, 2, 1, css_view, class, &[], &[]);
        engine.commit(1, |_| {});
        measure(&mut engine, f32::NAN, 100.0, expected);
    }
    engine.upsert_node(1, 3, 2, css_view, "child wide", &[], &[]);
    engine.commit(1, |_| {});
    measure(&mut engine, f32::NAN, 120.0, 98.0);
}

#[test]
fn r2_m1_measure_only_matches_real_layout_for_root_margin_min_max_and_oof() {
    let css = r#"
        .root-margin {
            display: block;
            margin: 0 10px;
        }
        .root-minmax {
            display: block;
            min-width: 250px;
            max-width: 200px;
        }
        .root-oof {
            position: absolute;
            left: 15px;
            right: 25px;
            top: 10px;
            height: 60px;
        }
        .child {
            height: 40px;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();

    // Case 1: block root with horizontal margins (0 10px) in avail 300 -> 280x40
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "root-margin", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "child", &[], &[]);
    // Case 2: block root with min-width: 250px; max-width: 200px in avail 300 -> 250x40
    engine.upsert_node(2, 1, 0, ComponentKind::CssView as u32, "root-minmax", &[], &[]);
    engine.upsert_node(2, 2, 1, ComponentKind::CssView as u32, "child", &[], &[]);
    // Case 3: OOF root (position: absolute; left: 15px; right: 25px; height: 60px) in 300x200 -> 260x60
    engine.upsert_node(3, 1, 0, ComponentKind::CssView as u32, "root-oof", &[], &[]);
    engine.upsert_node(3, 2, 1, ComponentKind::CssView as u32, "child", &[], &[]);
    engine.commit(NUC_RN_ALL_SURFACES, |_| {});

    let check_parity = |engine: &mut NucRnEngine,
                        sid: i32,
                        avail_w: f32,
                        avail_h: f32,
                        avail_h_mode: u8,
                        exp_w: f32,
                        exp_h: f32| {
        let res_m = engine
            .layout_island(
                sid,
                1,
                f32::NAN,
                f32::NAN,
                avail_w,
                avail_h,
                NUC_RN_SPACE_DEFINITE,
                avail_h_mode,
                2.0,
                NUC_RN_LAYOUT_FLAG_MEASURE_ONLY,
                |_, _, _, _, _, _, _| NucRnSize {
                    width: 0.0,
                    height: 0.0,
                },
                |_| panic!("MEASURE_ONLY must not emit frames"),
            )
            .unwrap();
        let mut real_frames = HashMap::new();
        let res_real = engine
            .layout_island(
                sid,
                1,
                f32::NAN,
                f32::NAN,
                avail_w,
                avail_h,
                NUC_RN_SPACE_DEFINITE,
                avail_h_mode,
                2.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |_, _, _, _, _, _, _| NucRnSize {
                    width: 0.0,
                    height: 0.0,
                },
                |f| {
                    real_frames.insert(f.tag, *f);
                },
            )
            .unwrap();
        assert_eq!(
            res_m.root_width.to_bits(),
            res_real.root_width.to_bits(),
            "surface {sid}: MEASURE_ONLY width ({}) != real width ({})",
            res_m.root_width,
            res_real.root_width
        );
        assert_eq!(
            res_m.root_height.to_bits(),
            res_real.root_height.to_bits(),
            "surface {sid}: MEASURE_ONLY height ({}) != real height ({})",
            res_m.root_height,
            res_real.root_height
        );
        assert!(approx(res_real.root_width, exp_w));
        assert!(approx(res_real.root_height, exp_h));
        // Real layout wrote child frame cleanly (proving MEASURE_ONLY did not poison PerformLayout cache!)
        assert!(approx(real_frames[&2].height, 40.0));
    };

    check_parity(&mut engine, 1, 300.0, f32::NAN, NUC_RN_SPACE_MAX_CONTENT, 280.0, 40.0);
    check_parity(&mut engine, 2, 300.0, f32::NAN, NUC_RN_SPACE_MAX_CONTENT, 250.0, 40.0);
    check_parity(&mut engine, 3, 300.0, 200.0, NUC_RN_SPACE_DEFINITE, 260.0, 60.0);
}

#[test]
fn r2_m2_descendant_receiving_container_var_does_not_transition_on_first_mount() {
    let css = r#"
        .card {
            container-type: inline-size;
            display: block;
        }
        .inner {
            --o: 0.3;
        }
        @container (min-width: 240px) {
            .inner {
                --o: 1;
            }
        }
        .fade {
            height: 40px;
            opacity: var(--o);
            transition: opacity 200ms linear;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    engine.set_now_ms(1000.0);

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "card", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "inner", &[], &[]);
    engine.upsert_node(1, 3, 2, ComponentKind::CssView as u32, "fade", &[], &[]);
    engine.commit(1, |_| {});

    // First mount at width 300 updates --o on .inner (0.3 -> 1), which propagates to .fade via var(--o).
    // .fade must NOT fire a transition on first mount (motion_rev == 0)!
    let _ = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    let (mbytes0, mrev0) = engine.get_motion_bytes(1, 3).unwrap();
    assert_eq!(
        mrev0, 0,
        "descendant receiving @container value via var() must not fire transition on first mount"
    );
    assert!(mbytes0.is_empty());

    let (pbytes, _) = engine.get_paint_bytes(1, 3).unwrap();
    let decoded = css_paint::wire::decode(pbytes).unwrap();
    assert!(decoded.iter().any(|(p, v)| {
        *p == css_schema::StyleProp::Opacity
            && matches!(v, css_paint::StyleValue::Number(n) if approx(*n, 1.0))
    }));

    // Subsequent post-mount resize to 150px (< 240px) DOES fire 1 real transition (1.0 -> 0.3)!
    engine.set_now_ms(1400.0);
    let _ = layout_map(&mut engine, 1, 1, 150.0, f32::NAN);
    let (mbytes1, mrev1) = engine.get_motion_bytes(1, 3).unwrap();
    assert_eq!(mrev1, 1);
    let recs = css_motion::wire::decode(mbytes1).unwrap();
    assert!(recs.iter().any(|r| matches!(
        r,
        css_motion::Record::Transition(t) if t.style == css_schema::StyleProp::Opacity
    )));
}

#[test]
#[allow(unsafe_code)]
fn css_view_motion_events_transition_end_animation_end_and_reset_motion() {
    let css = r#"
        @keyframes pulse {
            from { opacity: 0.5; }
            to { opacity: 1; }
        }
        .box {
            opacity: 1;
            transition: opacity 400ms linear;
        }
        .box[data-active="true"] {
            opacity: 0.4;
        }
        .pill[data-running="true"] {
            animation: pulse 200ms linear 2 alternate;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    engine.set_now_ms(1000.0);

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "box", &[], &[]);
    engine.upsert_node(1, 2, 0, ComponentKind::CssView as u32, "pill", &[], &[]);
    assert!(engine.set_node_motion_events(
        1,
        1,
        u32::from(
            nucss_rn::NUC_RN_MOTION_EVENT_TRANSITION_END
                | nucss_rn::NUC_RN_MOTION_EVENT_TRANSITION_CANCEL
        ),
    ));
    assert!(engine.set_node_motion_events(
        1,
        2,
        u32::from(nucss_rn::NUC_RN_MOTION_EVENT_ANIMATION_END),
    ));
    engine.commit(1, |_| {});

    // Trigger transition on tag 1 and finite 2x200ms animation on tag 2 at t=1100ms
    engine.set_now_ms(1100.0);
    engine.upsert_node(
        1,
        1,
        0,
        ComponentKind::CssView as u32,
        "box",
        &[("data-active", "true")],
        &[],
    );
    engine.upsert_node(
        1,
        2,
        0,
        ComponentKind::CssView as u32,
        "pill",
        &[("data-running", "true")],
        &[],
    );
    engine.commit(1, |_| {});

    let sched = engine.motion_get_schedule(1100.0);
    assert_eq!(sched.mode, nucss_rn::NUC_RN_WAKE_ONCE);
    assert!(approx(sched.delay_ms as f32, 400.0));

    // Tick at t=1500ms -> both transitionend (opacity, 0.4s) and animationend (pulse, 0.4s) fire
    let mut events: Vec<(i32, u8, String, f64)> = Vec::new();
    let (_, sched_after) = engine.motion_tick(
        1500.0,
        |_, _| {},
        |ev| {
            let name = unsafe {
                std::str::from_utf8(std::slice::from_raw_parts(
                    ev.name.cast::<u8>(),
                    ev.name_len as usize,
                ))
                .unwrap()
                .to_owned()
            };
            events.push((ev.tag, ev.kind, name, ev.elapsed_time));
        },
    );
    assert_eq!(sched_after.mode, nucss_rn::NUC_RN_WAKE_OFF);
    assert!(events.iter().any(|(tag, kind, name, elapsed)| {
        *tag == 1
            && *kind == nucss_rn::NUC_RN_MOTION_EVENT_TRANSITION_END
            && name == "opacity"
            && (*elapsed - 0.4).abs() < 1e-4
    }));
    assert!(events.iter().any(|(tag, kind, name, elapsed)| {
        *tag == 2
            && *kind == nucss_rn::NUC_RN_MOTION_EVENT_ANIMATION_END
            && name == "pulse"
            && (*elapsed - 0.4).abs() < 1e-4
    }));

    // Start another transition at t=2000ms and resetMotion at t=2100ms -> emits Cancel record & returns 1
    engine.set_now_ms(2000.0);
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "box", &[], &[]);
    engine.commit(1, |_| {});
    let (_, rev_before) = engine.get_motion_bytes(1, 1).unwrap();
    engine.set_now_ms(2100.0);
    let reset_count = engine.reset_node_motion(1, 1, 0);
    assert_eq!(reset_count, 1);
    let (mbytes, rev_after) = engine.get_motion_bytes(1, 1).unwrap();
    assert!(rev_after > rev_before);
    let recs = css_motion::wire::decode(mbytes).unwrap();
    assert!(recs
        .iter()
        .any(|r| matches!(r, css_motion::Record::Cancel(css_schema::StyleProp::Opacity))));
}

#[test]
#[allow(unsafe_code)]
fn css_view_exact_boundary_animation_iterations_and_subtree_reset() {
    let css = r#"
        @keyframes pulse3 {
            from { opacity: 0.5; }
            to { opacity: 1; }
        }
        .parent {
            opacity: 1;
            transition: opacity 400ms linear;
        }
        .parent[data-on="1"] {
            opacity: 0.4;
        }
        .child {
            opacity: 1;
            transition: opacity 400ms linear;
        }
        .child[data-on="1"] {
            opacity: 0.3;
        }
        .iter3[data-run="1"] {
            animation: pulse3 200ms linear 3;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    engine.set_now_ms(1000.0);

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "parent", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "child", &[], &[]);
    engine.upsert_node(1, 3, 0, ComponentKind::CssView as u32, "iter3", &[], &[]);
    assert!(engine.set_node_motion_events(
        1,
        3,
        u32::from(
            nucss_rn::NUC_RN_MOTION_EVENT_ANIMATION_ITERATION
                | nucss_rn::NUC_RN_MOTION_EVENT_ANIMATION_END
        ),
    ));
    engine.commit(1, |_| {});

    // Start 3x200ms animation at t=1100ms -> exact boundaries at 1300, 1500, 1700ms.
    // Must emit exactly 2 animationiteration and 1 animationend (zero duplicates).
    engine.set_now_ms(1100.0);
    engine.upsert_node(
        1,
        3,
        0,
        ComponentKind::CssView as u32,
        "iter3",
        &[("data-run", "1")],
        &[],
    );
    engine.commit(1, |_| {});

    let mut iters = 0usize;
    let mut ends = 0usize;
    for t in [1300.0, 1500.0, 1700.0] {
        engine.motion_tick(
            t,
            |_, _| {},
            |ev| {
                if ev.tag == 3 && ev.kind == nucss_rn::NUC_RN_MOTION_EVENT_ANIMATION_ITERATION {
                    iters += 1;
                }
                if ev.tag == 3 && ev.kind == nucss_rn::NUC_RN_MOTION_EVENT_ANIMATION_END {
                    ends += 1;
                }
            },
        );
    }
    assert_eq!(iters, 2, "3 iterations must emit exactly 2 animationiteration events");
    assert_eq!(ends, 1, "3 iterations must emit exactly 1 animationend event");

    // Start transitions on both parent (1) and child (2), then resetMotion(1, subtree=true):
    engine.set_now_ms(2000.0);
    engine.upsert_node(
        1,
        1,
        0,
        ComponentKind::CssView as u32,
        "parent",
        &[("data-on", "1")],
        &[],
    );
    engine.upsert_node(
        1,
        2,
        1,
        ComponentKind::CssView as u32,
        "child",
        &[("data-on", "1")],
        &[],
    );
    engine.commit(1, |_| {});
    let (_, parent_rev0) = engine.get_motion_bytes(1, 1).unwrap();
    let (_, child_rev0) = engine.get_motion_bytes(1, 2).unwrap();

    engine.set_now_ms(2100.0);
    let count = engine.reset_node_motion(1, 1, nucss_rn::NUC_RN_RESET_MOTION_SUBTREE);
    assert_eq!(count, 2);

    let (p_bytes, parent_rev1) = engine.get_motion_bytes(1, 1).unwrap();
    let (c_bytes, child_rev1) = engine.get_motion_bytes(1, 2).unwrap();
    assert!(parent_rev1 > parent_rev0);
    assert!(child_rev1 > child_rev0);
    assert!(css_motion::wire::decode(p_bytes)
        .unwrap()
        .iter()
        .any(|r| matches!(r, css_motion::Record::Cancel(css_schema::StyleProp::Opacity))));
    assert!(css_motion::wire::decode(c_bytes)
        .unwrap()
        .iter()
        .any(|r| matches!(r, css_motion::Record::Cancel(css_schema::StyleProp::Opacity))));
}

#[test]
#[allow(unsafe_code)]
fn css_view_animation_cancel_matches_spec_across_remove_replace_hide_and_finished() {
    let css = r#"
        @keyframes pulse {
            from { opacity: 0.4; }
            to { opacity: 1; }
        }
        @keyframes other {
            from { opacity: 0.2; }
            to { opacity: 0.9; }
        }
        .a-inf { animation: pulse 400ms linear 100ms infinite; }
        .a-other { animation: other 400ms linear infinite; }
        .a-both { animation: pulse 400ms linear infinite, other 400ms linear infinite; }
        .a-once { animation: pulse 200ms linear 1 forwards; }
        .hide { display: none; }
        .box-grad {
            background-image: linear-gradient(90deg, #ff0000, #0000ff);
        }
    "#;

    let drain_cancels = |engine: &mut NucRnEngine, now_ms: f64| -> Vec<(i32, String, f64)> {
        let mut out = Vec::new();
        engine.motion_tick(
            now_ms,
            |_, _| {},
            |ev| {
                if ev.kind == nucss_rn::NUC_RN_MOTION_EVENT_ANIMATION_CANCEL {
                    let name = unsafe {
                        std::str::from_utf8(std::slice::from_raw_parts(
                            ev.name.cast::<u8>(),
                            ev.name_len as usize,
                        ))
                        .unwrap()
                        .to_owned()
                    };
                    out.push((ev.tag, name, ev.elapsed_time));
                }
            },
        );
        out
    };

    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    let cancel_mask = u32::from(nucss_rn::NUC_RN_MOTION_EVENT_ANIMATION_CANCEL);

    // 1. Remove running infinite animation (with 100ms delay) -> cancel "pulse" with elapsed = 0.15s
    engine.set_now_ms(1000.0);
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "a-inf", &[], &[]);
    engine.set_node_motion_events(1, 1, cancel_mask);
    engine.commit(1, |_| {});
    // Cancel before delay expires (at 1050ms < 1100ms) -> must NOT fire animationcancel!
    engine.set_now_ms(1050.0);
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "", &[], &[]);
    engine.commit(1, |_| {});
    assert!(drain_cancels(&mut engine, 1050.0).is_empty());

    // Start again at 1100ms (delay 100ms -> active at 1200ms), remove at 1350ms -> elapsed 0.15s
    engine.set_now_ms(1100.0);
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "a-inf", &[], &[]);
    engine.commit(1, |_| {});
    engine.set_now_ms(1350.0);
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "", &[], &[]);
    engine.commit(1, |_| {});
    let ev1 = drain_cancels(&mut engine, 1350.0);
    assert_eq!(ev1.len(), 1);
    assert_eq!(ev1[0].1, "pulse");
    assert!((ev1[0].2 - 0.15).abs() < 1e-4, "expected 0.15s, got {}", ev1[0].2);

    // 2. Replace `pulse` -> `other`: must cancel `"pulse"`, NOT `"other"`!
    engine.set_now_ms(2000.0);
    engine.upsert_node(1, 2, 0, ComponentKind::CssView as u32, "a-inf", &[], &[]);
    engine.set_node_motion_events(1, 2, cancel_mask);
    engine.commit(1, |_| {});
    engine.set_now_ms(2250.0);
    engine.upsert_node(1, 2, 0, ComponentKind::CssView as u32, "a-other", &[], &[]);
    engine.commit(1, |_| {});
    let ev2 = drain_cancels(&mut engine, 2250.0);
    assert_eq!(ev2.len(), 1);
    assert_eq!(ev2[0].1, "pulse");

    // 3. `pulse, other` -> `other`: must cancel `"pulse"`, NOT `"other"`!
    engine.set_now_ms(3000.0);
    engine.upsert_node(1, 3, 0, ComponentKind::CssView as u32, "a-both", &[], &[]);
    engine.set_node_motion_events(1, 3, cancel_mask);
    engine.commit(1, |_| {});
    engine.set_now_ms(3150.0);
    engine.upsert_node(1, 3, 0, ComponentKind::CssView as u32, "a-other", &[], &[]);
    engine.commit(1, |_| {});
    let ev3 = drain_cancels(&mut engine, 3150.0);
    assert_eq!(ev3.len(), 1);
    assert_eq!(ev3[0].1, "pulse");

    // 4. `display: none` while running -> cancel `"pulse"`; `display: none` after finished -> NO cancel!
    engine.set_now_ms(4000.0);
    engine.upsert_node(1, 4, 0, ComponentKind::CssView as u32, "a-once", &[], &[]);
    engine.upsert_node(1, 5, 0, ComponentKind::CssView as u32, "a-once", &[], &[]);
    engine.set_node_motion_events(1, 4, cancel_mask);
    engine.set_node_motion_events(1, 5, cancel_mask);
    engine.commit(1, |_| {});

    // Tag 4 hidden mid-flight at 4100ms (< 4200ms) -> fires cancel "pulse" (0.1s)
    engine.set_now_ms(4100.0);
    engine.upsert_node(1, 4, 0, ComponentKind::CssView as u32, "a-once hide", &[], &[]);
    engine.commit(1, |_| {});
    let ev4 = drain_cancels(&mut engine, 4100.0);
    assert_eq!(ev4.len(), 1);
    assert_eq!(ev4[0].0, 4);
    assert_eq!(ev4[0].1, "pulse");
    assert!((ev4[0].2 - 0.1).abs() < 1e-4);

    // Tag 5 hidden AFTER finishing at 5000ms (> 4200ms) -> NO animationcancel!
    engine.set_now_ms(5000.0);
    engine.upsert_node(1, 5, 0, ComponentKind::CssView as u32, "a-once hide", &[], &[]);
    engine.commit(1, |_| {});
    assert!(drain_cancels(&mut engine, 5000.0).is_empty());

    // 5. Post-layout finalize path (`BoxNeeds::All` with gradient): animation started in finalize,
    // then removed in next commit/finalize -> fires cancel `"pulse"`!
    engine.set_now_ms(6000.0);
    engine.upsert_node(1, 6, 0, ComponentKind::CssView as u32, "box-grad a-both", &[], &[]);
    engine.set_node_motion_events(1, 6, cancel_mask);
    engine.commit(1, |_| {});
    let _ = layout_map(&mut engine, 1, 6, 100.0, 40.0);
    engine.set_now_ms(6150.0);
    engine.upsert_node(1, 6, 0, ComponentKind::CssView as u32, "box-grad a-other", &[], &[]);
    engine.commit(1, |_| {});
    let _ = layout_map(&mut engine, 1, 6, 100.0, 40.0);
    let ev6 = drain_cancels(&mut engine, 6150.0);
    assert_eq!(ev6.len(), 1);
    assert_eq!(ev6[0].0, 6);
    assert_eq!(ev6[0].1, "pulse");
}

#[test]
fn css_view_starting_style_to_default_values_emits_paint_null_records() {
    let css = r#"
        .ring {
            transition: rotate 500ms ease-out, opacity 400ms ease-out;
        }
        @starting-style {
            .ring {
                rotate: -50deg;
                opacity: 0;
            }
        }
        .row {
            opacity: 1;
            translate: 0 0;
            background-color: #ffffff;
            transition: opacity 420ms ease-out, translate 420ms ease-out;
        }
        @starting-style {
            .row {
                opacity: 0;
                translate: 28px 0;
            }
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    engine.set_now_ms(1000.0);

    // 1. `.ring` omits `rotate` / `opacity` in its base rule (both resolve to defaults).
    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "ring", &[], &[]);
    // 2. `.row` declares explicit default `opacity: 1; translate: 0 0;` alongside background-color.
    engine.upsert_node(1, 2, 0, ComponentKind::CssView as u32, "row", &[], &[]);
    engine.commit(1, |_| {});

    let (ring_motion, ring_mrev) = engine.get_motion_bytes(1, 1).expect("ring motion");
    assert!(ring_mrev > 0 && !ring_motion.is_empty(), "ring must emit Transition records");
    let (ring_paint, ring_prev) = engine.get_paint_bytes(1, 1).expect("ring paint");
    assert!(
        ring_prev > 0 && !ring_paint.is_empty(),
        "ring must emit Null paint records for default rotate/opacity so native CssPaint runs @starting-style transitions"
    );
    // Verify `ring_paint` holds exactly the two Null records (opacity + rotate, 3 bytes each = 6 bytes).
    assert_eq!(ring_paint.len(), 6, "expected exactly 2 Null records (opacity + rotate), got {} bytes", ring_paint.len());
    assert_eq!(ring_paint[2], 0, "first record tag must be Null");
    assert_eq!(ring_paint[5], 0, "second record tag must be Null");

    // 2. `.row` has `translate` (which may require box geometry) -> transitions finalize on first layout.
    let _ = layout_map(&mut engine, 1, 2, 200.0, 40.0);
    let (row_motion, row_mrev) = engine.get_motion_bytes(1, 2).expect("row motion");
    assert!(row_mrev > 0 && !row_motion.is_empty(), "row must emit Transition records after first layout");
    let (row_paint, row_prev) = engine.get_paint_bytes(1, 2).expect("row paint");
    assert!(row_prev > 0 && !row_paint.is_empty());
    // Verify `row_paint` includes the two Null records (opacity + translate) in addition to background-color.
    assert!(row_paint.len() > 7, "row_paint should contain background-color plus opacity/translate Null records");
}

#[test]
fn css_view_layout_transition_calc_margin_top_steps_and_completes() {
    let css = r#"
        .stack {
            display: flex;
            flex-direction: column;
            width: 300px;
        }
        .card {
            height: 190px;
            transition: margin-top 400ms linear;
        }
        .card + .card {
            margin-top: calc(64px - 63.05%);
        }
        .card[data-open] + .card {
            margin-top: 14px;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    engine.set_now_ms(1000.0);

    engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "stack", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "card", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::CssView as u32, "card", &[], &[]);
    engine.set_children(1, 1, &[2, 3]);
    engine.commit(1, |_| {});

    let (_, frames0) = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    let y0 = frames0[&3].y;
    assert!((y0 - 64.85).abs() < 1.0, "expected collapsed card2 y ≈ 64.85, got {y0}");
    let sched0 = engine.motion_get_schedule(1000.0);
    assert_eq!(sched0.mode, NUC_RN_WAKE_OFF);

    // Open card 1 -> card 2 transitions `margin-top: calc(64px - 63.05%)` -> `14px` over 400ms.
    engine.set_now_ms(1000.0);
    engine.upsert_node(
        1,
        2,
        1,
        ComponentKind::CssView as u32,
        "card",
        &[("data-open", "")],
        &[],
    );
    engine.commit(1, |_| {});

    let sched1 = engine.motion_get_schedule(1000.0);
    assert_eq!(
        sched1.mode, NUC_RN_WAKE_EVERY_FRAME,
        "active CssView layout transition must request WAKE_EVERY_FRAME"
    );

    // Halfway (1200ms): tick emits frame for card 2, marks island dirty, layout interpolates to ~134.4px.
    let mut emitted_tags = Vec::new();
    let (_, sched_mid) = engine.motion_tick(
        1200.0,
        |patch, _flags| emitted_tags.push(patch.tag),
        |_| {},
    );
    assert!(emitted_tags.contains(&3), "expected card 2 (tag 3) in motion_tick frames, got {emitted_tags:?}");
    assert_eq!(sched_mid.mode, NUC_RN_WAKE_EVERY_FRAME);
    let meta_mid = engine.get_css_view_meta(1, 3).expect("meta");
    assert_ne!(meta_mid.layout_dirty, 0, "layout_dirty must be set after stepped layout tick");

    let (_, frames_mid) = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    let y_mid = frames_mid[&3].y;
    assert!(
        y_mid > 110.0 && y_mid < 160.0,
        "expected mid-transition card2 y around 134, got {y_mid}"
    );

    // Complete (1450ms): tick restores target (`y = 204px`) and turns schedule OFF.
    emitted_tags.clear();
    let (_, sched_end) = engine.motion_tick(
        1450.0,
        |patch, _flags| emitted_tags.push(patch.tag),
        |_| {},
    );
    assert!(emitted_tags.contains(&3));
    assert_eq!(sched_end.mode, NUC_RN_WAKE_OFF);
    let (_, frames_end) = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    let y_end = frames_end[&3].y;
    assert!((y_end - 204.0).abs() < 1.0, "expected open card2 y = 204, got {y_end}");

    // Reverse and interrupt mid-flight via `reset_motion`: snaps cleanly back to collapsed target.
    engine.set_now_ms(2000.0);
    engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "card", &[], &[]);
    engine.commit(1, |_| {});
    assert_eq!(engine.motion_get_schedule(2000.0).mode, NUC_RN_WAKE_EVERY_FRAME);
    let (_, _) = engine.motion_tick(2150.0, |_, _| {}, |_| {});
    assert!(engine.reset_node_motion(1, 3, 0) > 0);
    assert_eq!(engine.motion_get_schedule(2150.0).mode, NUC_RN_WAKE_OFF);
    let (_, frames_snapped) = layout_map(&mut engine, 1, 1, 300.0, f32::NAN);
    let y_snapped = frames_snapped[&3].y;
    assert!(
        (y_snapped - 64.85).abs() < 1.0,
        "reset_motion must snap card2 back to target y ≈ 64.85, got {y_snapped}"
    );
}

#[test]
fn hybrid_native_paint_and_yoga_passthrough_classification_and_transitions() {
    let css = r#"
        * { box-sizing: border-box; }
        @keyframes slide {
            from { transform: translateX(0%); }
            to { transform: translateX(100%); }
        }
        .flex-simple {
            display: flex;
            width: 32%;
            height: 100px;
            align-items: center;
            justify-content: center;
            border-radius: 16px;
            background-color: #00a8ff;
            border: 1px solid #000000;
            opacity: 0.9;
        }
        .flex-shadow {
            display: flex;
            width: 32%;
            height: 100px;
            border-radius: 16px;
            background-color: #00a8ff;
            box-shadow: 0 4px 12px rgba(0, 0, 0, 0.25);
        }
        .flex-gradient {
            display: flex;
            width: 32%;
            height: 100px;
            border-radius: 16px;
            background-image: linear-gradient(90deg, #ff0000, #0000ff);
        }
        .flex-aspect {
            display: flex;
            width: 100px;
            aspect-ratio: 1.5;
            background-color: #00a8ff;
        }
        .flex-anim {
            display: flex;
            width: 100px;
            height: 100px;
            animation: slide 300ms linear infinite;
        }
        .block-simple {
            padding: 16px;
            background-color: #f0f0f0;
            border-radius: 8px;
            z-index: 0;
        }
        .block-bordered {
            padding: 16px;
            background-color: #f0f0f0;
            border: 2px solid #222222;
        }
        .block-taffy-bordered {
            padding: 16px;
            background-color: #f0f0f0;
            border: 2px solid #222222;
            align-content: center;
        }
        .grid-box {
            display: grid;
            grid-template-columns: 1fr 1fr;
            background-color: #00a8ff;
        }
        .calc-box {
            display: flex;
            width: calc(100% - 16px);
            background-color: #00a8ff;
        }
        .flex-content-box {
            display: flex;
            box-sizing: content-box;
            width: 100px;
        }
        .cq-parent {
            display: flex;
            container-type: inline-size;
        }
    "#;
    let mut engine = NucRnEngine::new();
    let bin = compile_full(css);
    engine.set_stylesheet(&bin).unwrap();

    // Foreign ScrollView (tag 10) wrapping various CssViews (tags 11..23)
    engine.upsert_node(1, 10, 0, ComponentKind::View as u32, "", &[], &[]);
    // Tag 11: flex-simple with 1 unstyled <Text> child (tag 19) -> YogaPassthrough + NativePaint!
    engine.upsert_node(1, 11, 10, ComponentKind::CssView as u32, "flex-simple", &[], &[]);
    engine.upsert_node(1, 19, 11, ComponentKind::Text as u32, "", &[], &[]);
    // Tag 12: flex-gradient -> Taffy + CssPaint (BoxNeeds::All needs post-layout paint_geom)
    engine.upsert_node(1, 12, 10, ComponentKind::CssView as u32, "flex-gradient", &[], &[]);
    // Tag 13: block-simple (with z-index: 0, no collapsing children) -> YogaBlock + NativePaint + HAS_Z_INDEX
    engine.upsert_node(1, 13, 10, ComponentKind::CssView as u32, "block-simple", &[], &[]);
    // Tag 14: block-bordered (no collapsing children) -> YogaBlock + NativePaint
    engine.upsert_node(1, 14, 10, ComponentKind::CssView as u32, "block-bordered", &[], &[]);
    // Tag 29: block-taffy-bordered (align-content: center forces Taffy) -> Taffy + CssPaint
    engine.upsert_node(1, 29, 10, ComponentKind::CssView as u32, "block-taffy-bordered", &[], &[]);
    // Tags 15..18, 22, 23: grid, calc, content-box, container-type, aspect-ratio, @keyframes -> Taffy
    engine.upsert_node(1, 15, 10, ComponentKind::CssView as u32, "grid-box", &[], &[]);
    engine.upsert_node(1, 16, 10, ComponentKind::CssView as u32, "calc-box", &[], &[]);
    engine.upsert_node(1, 17, 10, ComponentKind::CssView as u32, "flex-content-box", &[], &[]);
    engine.upsert_node(1, 18, 10, ComponentKind::CssView as u32, "cq-parent", &[], &[]);
    engine.upsert_node(1, 22, 10, ComponentKind::CssView as u32, "flex-aspect", &[], &[]);
    engine.upsert_node(1, 23, 10, ComponentKind::CssView as u32, "flex-anim", &[], &[]);
    // Tag 24: empty leaf flex-simple (0 children) -> YogaPassthrough + NativePaint
    engine.upsert_node(1, 24, 10, ComponentKind::CssView as u32, "flex-simple", &[], &[]);
    // Tag 25: multi-child flex-simple (2 children) -> stays on Taffy (CSS Flexbox §4.5 min-size!)
    engine.upsert_node(1, 25, 10, ComponentKind::CssView as u32, "flex-simple", &[], &[]);
    engine.upsert_node(1, 26, 25, ComponentKind::Text as u32, "", &[], &[]);
    engine.upsert_node(1, 27, 25, ComponentKind::Text as u32, "", &[], &[]);
    // Tag 21: nested flex-simple inside YogaBlock tag 13 -> also YogaPassthrough!
    engine.upsert_node(1, 21, 13, ComponentKind::CssView as u32, "flex-simple", &[], &[]);
    // Tag 30: nested flex-simple inside Taffy block tag 29 -> stays inside parent's Taffy island!
    engine.upsert_node(1, 30, 29, ComponentKind::CssView as u32, "flex-simple", &[], &[]);

    engine.set_children(1, 10, &[11, 12, 13, 14, 29, 15, 16, 17, 18, 22, 23, 24, 25]);
    engine.set_children(1, 11, &[19]);
    engine.set_children(1, 13, &[21]);
    engine.set_children(1, 29, &[30]);
    engine.set_children(1, 25, &[26, 27]);
    let mut initial_emitted = Vec::new();
    engine.commit(1, |p| initial_emitted.push(p.tag));

    // Single-<Text>-child flex card and 0-child flex leaf both use YogaPassthrough + NativePaint.
    let m11 = engine.get_css_view_meta(1, 11).unwrap();
    assert_eq!(m11.is_taffy_island_root, 0);
    assert_ne!(m11.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_ne!(m11.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);
    assert_eq!(m11.paint_rev, 0);
    assert_eq!(m11.needs_view, 1);
    assert!(
        initial_emitted.contains(&19),
        "single unstyled <Text> child of YogaPassthrough must emit so host injects flex-shrink:1"
    );

    let m24 = engine.get_css_view_meta(1, 24).unwrap();
    assert_eq!(m24.is_taffy_island_root, 0);
    assert_ne!(m24.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_ne!(m24.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);

    // Multi-child flex container stays on Taffy (CSS Flexbox §4.5 safety), but gets NativePaint.
    let m25 = engine.get_css_view_meta(1, 25).unwrap();
    assert_eq!(m25.is_taffy_island_root, 1);
    assert_eq!(m25.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_eq!(m25.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0); // has border: 1px solid under Taffy

    // `.flex-gradient` needs post-layout `paint_geom` (`BoxNeeds::All`), so it stays on Taffy + CssPaint.
    let m12 = engine.get_css_view_meta(1, 12).unwrap();
    assert_eq!(m12.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_eq!(m12.is_taffy_island_root, 1);
    assert_eq!(m12.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);

    // `block-simple` (`width: auto`) wraps child tag 21 (`.flex-simple`, `width: 32%`): percentage
    // width inside an `auto`-width block falls back to Taffy for shrink-to-fit accuracy, while
    // keeping `NATIVE_PAINT | HAS_Z_INDEX`.
    let m13 = engine.get_css_view_meta(1, 13).unwrap();
    assert_eq!(m13.is_taffy_island_root, 1);
    assert_eq!(m13.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_ne!(m13.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);
    assert_ne!(m13.flags & nucss_rn::patch::NUC_RN_CSS_VIEW_FLAG_HAS_Z_INDEX, 0);
    assert_eq!(m13.z_index, 0);

    // Safe bordered block enters `YogaBlock` + `NativePaint`, whereas Taffy-laid-out block with
    // borders (`align-content: center`, tag 29) keeps `CssPaint` so border widths never drift.
    let m14 = engine.get_css_view_meta(1, 14).unwrap();
    assert_eq!(m14.is_taffy_island_root, 0);
    assert_ne!(m14.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_ne!(m14.flags & nucss_rn::patch::NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK, 0);
    assert_ne!(m14.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);

    let m29 = engine.get_css_view_meta(1, 29).unwrap();
    assert_eq!(m29.is_taffy_island_root, 1);
    assert_eq!(m29.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_eq!(m29.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);

    // Grid, calc(), content-box, container-type, aspect-ratio, @keyframes all stay on Taffy.
    for tag in [15, 16, 17, 18, 22, 23] {
        let m = engine.get_css_view_meta(1, tag).unwrap();
        assert_eq!(m.is_taffy_island_root, 1, "tag {tag} must be Taffy island root");
        assert_eq!(m.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    }

    // Nested flex-simple under Taffy blocks (tags 13 and 29) stay inside their parent Taffy islands.
    for tag in [21, 30] {
        let m = engine.get_css_view_meta(1, tag).unwrap();
        assert_eq!(m.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
        assert_eq!(m.is_taffy_island_root, 0);
    }

    // Dynamic child addition on tag 11 (1 Text -> 2 children) flips YogaPassthrough -> Taffy and
    // re-emits both tag 11 and existing child tag 19 so host clears injected flex-item defaults.
    engine.upsert_node(1, 28, 11, ComponentKind::Text as u32, "", &[], &[]);
    engine.set_children(1, 11, &[19, 28]);
    let mut emitted = Vec::new();
    engine.commit(1, |p| emitted.push(p.tag));
    assert!(emitted.contains(&11));
    assert!(emitted.contains(&19), "existing <Text> child 19 must re-emit on Yoga -> Taffy flip");
    assert_eq!(engine.get_css_view_meta(1, 11).unwrap().is_taffy_island_root, 1);
    assert_eq!(engine.get_css_view_meta(1, 11).unwrap().flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);

    // Dynamic child removal back to 1 Text flips Taffy -> YogaPassthrough cleanly.
    emitted.clear();
    engine.set_children(1, 11, &[19]);
    engine.commit(1, |p| emitted.push(p.tag));
    assert!(emitted.contains(&11));
    assert!(emitted.contains(&19));
    assert_ne!(engine.get_css_view_meta(1, 11).unwrap().flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);

    // Dynamic transition Native -> CssPaint (box-shadow, stays YogaPassthrough!) -> Native on tag 11:
    engine.upsert_node(1, 11, 10, ComponentKind::CssView as u32, "flex-shadow", &[], &[]);
    engine.commit(1, |_| {});
    let m11_shadow = engine.get_css_view_meta(1, 11).unwrap();
    assert_eq!(m11_shadow.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);
    assert_ne!(m11_shadow.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert!(m11_shadow.paint_rev > 0);
    assert!(!engine.get_paint_bytes(1, 11).unwrap().0.is_empty());

    // Back to Native: paint_bytes clears and paint_rev increments once so host runs YES -> NO reset.
    engine.upsert_node(1, 11, 10, ComponentKind::CssView as u32, "flex-simple", &[], &[]);
    engine.commit(1, |_| {});
    let m11_back = engine.get_css_view_meta(1, 11).unwrap();
    assert_ne!(m11_back.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);
    assert!(m11_back.paint_rev > m11_shadow.paint_rev);
    assert!(engine.get_paint_bytes(1, 11).unwrap().0.is_empty());
}

#[test]
fn full_commit_cache_produces_identical_results_across_1000_cards_and_theme_flip() {
    let css = r#"
        * { box-sizing: border-box; }
        :root { --bg: #00a8ff; --fg: #000000; }
        :root.dark { --bg: #273c75; --fg: #ffffff; }
        .card {
            display: flex;
            width: 32%;
            height: 100px;
            border-radius: 16px;
            background-color: var(--bg);
            align-items: center;
            justify-content: center;
        }
        .label { color: var(--fg); font-size: 24px; font-weight: 700; }
    "#;
    let mut engine = NucRnEngine::new();
    let bin = compile_full(css);
    engine.set_stylesheet(&bin).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);
    let mut card_tags = Vec::with_capacity(200);
    for i in 0..200 {
        let card_tag = 100 + i * 2;
        let text_tag = card_tag + 1;
        card_tags.push(card_tag);
        engine.upsert_node(1, card_tag, 1, ComponentKind::CssView as u32, "card", &[], &[]);
        engine.upsert_node(1, text_tag, card_tag, ComponentKind::Text as u32, "label", &[], &[]);
        engine.set_children(1, card_tag, &[text_tag]);
    }
    engine.set_children(1, 1, &card_tags);

    let mut light_patches = Vec::new();
    engine.commit(1, |p| light_patches.push(*p));
    assert_eq!(light_patches.len(), 401);

    let first_card = engine.get_css_view_meta(1, 100).unwrap();
    assert_ne!(first_card.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);
    assert_ne!(first_card.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    for &ct in &card_tags {
        assert_eq!(engine.get_css_view_meta(1, ct).unwrap(), first_card);
        let p = engine.get_resolved(1, ct).unwrap();
        assert_eq!(p.background_color, 0xFF00_A8FF);
        assert_eq!(p.border_top_left_radius.value, 16.0);
    }

    // Theme flip via :root.dark updates all 200 cards + 200 texts identically via CommitCache.
    engine.set_root_classes("dark");
    let mut dark_patches = Vec::new();
    engine.commit(1, |p| dark_patches.push(*p));
    assert_eq!(dark_patches.len(), 400);
    for &ct in &card_tags {
        let p = engine.get_resolved(1, ct).unwrap();
        assert_eq!(p.background_color, 0xFF27_3C75);
        let m = engine.get_css_view_meta(1, ct).unwrap();
        assert_eq!(m.paint_rev, 0, "native paint theme flip must keep paint_rev at 0");
    }
}

/// A node the engine has just created holds no inline layout and no children, so clearing its inline
/// layout and setting an empty child list change nothing: the host may skip both calls on insert,
/// including for a slot reused after a node with inline layout and children was removed.
#[test]
fn fresh_node_clear_inline_layout_and_empty_children_are_no_ops() {
    let css = r#"
        .root { width: 200px; display: flex; flex-direction: column; padding: 4px; }
        .card { height: 30px; margin: 2px; background-color: #f00; }
    "#;
    let bytes = compile_full(css);

    type Snapshot = (
        Vec<(i32, u64, u64, u64, u64)>,
        Vec<(i32, NucRnLayoutFrame)>,
        Vec<Option<NucRnCssViewMeta>>,
    );
    let run = |with_noop_calls: bool| -> Snapshot {
        let mut engine = NucRnEngine::new();
        engine.set_stylesheet(&bytes).unwrap();
        engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "root", &[], &[]);
        engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "card", &[], &[]);
        engine.upsert_node(1, 3, 2, ComponentKind::View as u32, "", &[], &[]);
        let wide = NucRnInlineLayout {
            layout_mask: NUC_RN_LAYOUT_HEIGHT,
            height: NucRnDim::pt(50.0),
            ..Default::default()
        };
        assert_eq!(engine.set_inline_layout(1, 2, Some(wide)), 1);
        engine.set_children(1, 1, &[2]);
        engine.set_children(1, 2, &[3]);
        engine.commit(1, |_| {});
        let _ = layout_map(&mut engine, 1, 1, 200.0, 400.0);

        // Remove the card (inline layout + child) so the next inserts reuse its slots.
        engine.remove_node(1, 3);
        engine.remove_node(1, 2);
        engine.set_children(1, 1, &[]);
        engine.commit(1, |_| {});

        for tag in [10, 11] {
            engine.upsert_node(1, tag, 1, ComponentKind::CssView as u32, "card", &[], &[]);
            if with_noop_calls {
                assert_eq!(engine.set_inline_layout(1, tag, None), 0);
                engine.set_children(1, tag, &[]);
            }
        }
        engine.set_children(1, 1, &[10, 11]);
        let mut patches = Vec::new();
        engine.commit(1, |p| {
            patches.push((
                p.tag,
                p.present_layout_mask,
                p.changed_layout_mask,
                p.present_visual_mask,
                p.changed_visual_mask,
            ));
        });
        patches.sort_by_key(|p| p.0);
        let (_, frames) = layout_map(&mut engine, 1, 1, 200.0, 400.0);
        let mut frames: Vec<_> = frames.into_iter().collect();
        frames.sort_by_key(|f| f.0);
        let metas = [1, 10, 11]
            .iter()
            .map(|&t| engine.get_css_view_meta(1, t))
            .collect();
        (patches, frames, metas)
    };

    let skipped = run(false);
    let called = run(true);
    assert_eq!(skipped, called);
    let card = skipped.1.iter().find(|f| f.0 == 10).expect("card frame").1;
    assert!(approx(card.height, 30.0), "a reused slot must not keep the removed node's inline height");
}

#[test]
fn yoga_block_passthrough_guards_nested_and_reactive_transitions() {
    use nucss_rn::patch::NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK;

    let css = r#"
        * { box-sizing: border-box; }
        .root-block { flex: 1 1 0%; margin-top: 100px; padding-left: 12px; padding-right: 12px; }
        .flow-root-box { display: flow-root; padding: 8px; }
        .status-box { padding: 16px; background-color: #cccccc; border-radius: 8px; margin-bottom: 16px; }
        .bordered-block { border: 2px solid #333333; padding: 8px; }
        .flex-box { display: flex; flex-direction: row; }
        .mb-4 { margin-bottom: 16px; }
        .mb-1 { margin-bottom: 4px; }
        .mt-2 { margin-top: 8px; }
        .mt-4 { margin-top: 16px; }
        .mt-neg { margin-top: -4px; }
        .mx-auto { width: 100px; margin-left: auto; margin-right: auto; }
        .mt-auto { margin-top: auto; }
        .inline-block-child { display: inline-block; width: 60px; height: 20px; }
        .abs-child { position: absolute; top: 0; left: 0; width: 20px; height: 20px; }
        .empty-block { display: block; }
        .align-center-block { align-content: center; height: 100px; }
        .p-4 { padding: 16px; }
        .h-20 { height: 20px; }
    "#;
    let mut engine = NucRnEngine::new();
    let bin = compile_full(css);
    engine.set_stylesheet(&bin).unwrap();

    // 1. App-like nested block topology:
    // - Outer `root-block` wrapping `<Text mb-4>`, nested `status-box` (`p-4 mb-4`), and `<ScrollView>`
    //   is `YogaBlock` (0 Taffy crossings for `<ScrollView>` and all cards inside it).
    // - Nested `status-box` with `<Text mb-1>` + `<Text>` is also `YogaBlock`; adding a third
    //   `<Text mt-2>` (or second `mb-1` on an auto-height text leaf) flips `status-box` reactively
    //   to Taffy while outer `root-block` stays `YogaBlock` (status-box's `p-4` blocks escape).
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);
    engine.upsert_node(1, 10, 1, ComponentKind::CssView as u32, "root-block", &[], &[]);
    engine.upsert_node(1, 11, 10, ComponentKind::Text as u32, "mb-4", &[], &[]);
    engine.upsert_node(1, 12, 10, ComponentKind::CssView as u32, "status-box", &[], &[]);
    engine.upsert_node(1, 13, 12, ComponentKind::Text as u32, "mb-1", &[], &[]);
    engine.upsert_node(1, 14, 12, ComponentKind::Text as u32, "", &[], &[]);
    engine.upsert_node(1, 15, 10, ComponentKind::ScrollView as u32, "", &[], &[]);
    engine.set_children(1, 1, &[10]);
    engine.set_children(1, 10, &[11, 12, 15]);
    engine.set_children(1, 12, &[13, 14]);
    engine.commit(1, |_| {});

    let m10 = engine.get_css_view_meta(1, 10).unwrap();
    let m12 = engine.get_css_view_meta(1, 12).unwrap();
    assert_eq!(m10.is_taffy_island_root, 0);
    assert_ne!(m10.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_ne!(m10.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK, 0);
    assert_eq!(m12.is_taffy_island_root, 0);
    assert_ne!(m12.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_ne!(m12.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK, 0);

    // Giving auto-height `<Text>` 14 `mb-1` after `<Text mb-1>` 13 conservatively flips `status-box`
    // to Taffy (an empty text leaf could self-collapse `mb-1` with sibling `mb-1`), while outer
    // `root-block` remains `YogaBlock` (`status-box` has `p-4`).
    engine.upsert_node(1, 14, 12, ComponentKind::Text as u32, "mb-1", &[], &[]);
    engine.commit(1, |_| {});
    let m10_mid = engine.get_css_view_meta(1, 10).unwrap();
    let m12_mid = engine.get_css_view_meta(1, 12).unwrap();
    assert_ne!(m10_mid.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK, 0);
    assert_eq!(m12_mid.is_taffy_island_root, 1);
    assert_eq!(m12_mid.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);

    // Add trailing `<Text className="mt-2">` to status-box -> still Taffy while outer stays `YogaBlock`.
    engine.upsert_node(1, 16, 12, ComponentKind::Text as u32, "mt-2", &[], &[]);
    engine.set_children(1, 12, &[13, 14, 16]);
    engine.commit(1, |_| {});
    let m10_after = engine.get_css_view_meta(1, 10).unwrap();
    let m12_after = engine.get_css_view_meta(1, 12).unwrap();
    assert_ne!(m10_after.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK, 0);
    assert_eq!(m12_after.is_taffy_island_root, 1);
    assert_eq!(m12_after.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);

    // 2. Reactive child class mutation on a bordered block: YogaBlock+NativePaint -> Taffy+CssPaint -> back!
    engine.upsert_node(1, 20, 1, ComponentKind::CssView as u32, "bordered-block", &[], &[]);
    engine.upsert_node(1, 21, 20, ComponentKind::CssView as u32, "mb-4 h-20", &[], &[]);
    engine.upsert_node(1, 22, 20, ComponentKind::CssView as u32, "h-20", &[], &[]);
    engine.set_children(1, 1, &[10, 20]);
    engine.set_children(1, 20, &[21, 22]);
    engine.commit(1, |_| {});
    let m20 = engine.get_css_view_meta(1, 20).unwrap();
    assert_ne!(m20.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK, 0);
    assert_ne!(m20.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);

    // Child 22 gains `mt-4` (parent 20 itself is untouched!) -> reactive flip to Taffy + CssPaint.
    engine.upsert_node(1, 22, 20, ComponentKind::CssView as u32, "mt-4 h-20", &[], &[]);
    let mut emitted = Vec::new();
    engine.commit(1, |p| emitted.push(p.tag));
    assert!(emitted.contains(&20), "parent 20 must re-emit on reactive YogaBlock -> Taffy flip");
    let m20_taffy = engine.get_css_view_meta(1, 20).unwrap();
    assert_eq!(m20_taffy.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_eq!(m20_taffy.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);
    assert_eq!(m20_taffy.is_taffy_island_root, 1);

    // Remove `mt-4` from child 22 -> reactive flip back to YogaBlock + NativePaint.
    emitted.clear();
    engine.upsert_node(1, 22, 20, ComponentKind::CssView as u32, "h-20", &[], &[]);
    engine.commit(1, |p| emitted.push(p.tag));
    assert!(emitted.contains(&20));
    let m20_back = engine.get_css_view_meta(1, 20).unwrap();
    assert_ne!(m20_back.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK, 0);
    assert_ne!(m20_back.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);

    // 3. Exhaustive guard rejections -> all must fall back to Taffy!
    let guard_cases: &[(&str, &[&str])] = &[
        ("align-center-block", &["h-20"]),
        ("flow-root-box", &["mt-neg h-20"]),
        ("flow-root-box", &["mx-auto h-20"]),
        ("flow-root-box", &["mt-auto h-20"]),
        ("flow-root-box", &["inline-block-child"]),
        ("flow-root-box", &["abs-child"]),
        ("flow-root-box", &["mb-4 h-20", "empty-block", "mt-4 h-20"]),
    ];
    let mut next_tag = 100i32;
    let mut root_kids = vec![10, 20];
    let mut case_roots = Vec::new();
    for (p_cls, child_clss) in guard_cases {
        let ptag = next_tag;
        next_tag += 1;
        engine.upsert_node(1, ptag, 1, ComponentKind::CssView as u32, p_cls, &[], &[]);
        let mut ctags = Vec::new();
        for c_cls in *child_clss {
            let ctag = next_tag;
            next_tag += 1;
            engine.upsert_node(1, ctag, ptag, ComponentKind::CssView as u32, c_cls, &[], &[]);
            ctags.push(ctag);
        }
        engine.set_children(1, ptag, &ctags);
        root_kids.push(ptag);
        case_roots.push((ptag, *p_cls, *child_clss));
    }

    // Deep escaping margin: outer[p-4] -> inner[empty-block, p-0] -> grandchild[mt-4 h-20]
    let outer_esc = next_tag;
    let inner_esc = next_tag + 1;
    let gc_esc = next_tag + 2;
    engine.upsert_node(1, outer_esc, 1, ComponentKind::CssView as u32, "p-4", &[], &[]);
    engine.upsert_node(1, inner_esc, outer_esc, ComponentKind::CssView as u32, "empty-block", &[], &[]);
    engine.upsert_node(1, gc_esc, inner_esc, ComponentKind::CssView as u32, "mt-4 h-20", &[], &[]);
    engine.set_children(1, outer_esc, &[inner_esc]);
    engine.set_children(1, inner_esc, &[gc_esc]);
    root_kids.push(outer_esc);

    engine.set_children(1, 1, &root_kids);
    engine.commit(1, |_| {});

    for (ptag, p_cls, child_clss) in case_roots {
        let m = engine.get_css_view_meta(1, ptag).unwrap();
        assert_eq!(
            m.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH,
            0,
            "case parent='{p_cls}' children={child_clss:?} must stay on Taffy"
        );
    }
    let m_esc = engine.get_css_view_meta(1, outer_esc).unwrap();
    assert_eq!(
        m_esc.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH,
        0,
        "escaping grandchild margin through zero-padding inner block must keep outer on Taffy"
    );

    // 4. Dynamic `display: block <-> display: flex` transition toggles `YOGA_BLOCK` cleanly.
    let flex_block_tag = 300;
    let fb_child = 301;
    engine.upsert_node(1, flex_block_tag, 1, ComponentKind::CssView as u32, "flow-root-box", &[], &[]);
    engine.upsert_node(1, fb_child, flex_block_tag, ComponentKind::Text as u32, "", &[], &[]);
    root_kids.push(flex_block_tag);
    engine.set_children(1, 1, &root_kids);
    engine.set_children(1, flex_block_tag, &[fb_child]);
    engine.commit(1, |_| {});
    let m_fb = engine.get_css_view_meta(1, flex_block_tag).unwrap();
    assert_ne!(m_fb.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_ne!(m_fb.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK, 0);

    emitted.clear();
    engine.upsert_node(1, flex_block_tag, 1, ComponentKind::CssView as u32, "flex-box", &[], &[]);
    engine.commit(1, |p| emitted.push(p.tag));
    assert!(emitted.contains(&flex_block_tag));
    assert!(emitted.contains(&fb_child), "child must re-emit on block -> flex transition");
    let m_fb_flex = engine.get_css_view_meta(1, flex_block_tag).unwrap();
    assert_ne!(m_fb_flex.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH, 0);
    assert_eq!(m_fb_flex.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK, 0);
}

#[test]
fn yoga_block_relative_percent_inset_and_unresolved_child_pct_height_guards() {
    let css = r#"
        * { box-sizing: border-box; }
        .blk-auto { display: block; }
        .blk-fixed { display: block; width: 300px; height: 200px; }
        .flex-row { display: flex; flex-direction: row; }
        .h-100 { height: 100px; }
        .h-40 { height: 40px; }
        .rel-top-pct { position: relative; top: 50%; height: 40px; }
        .rel-bottom-pct { position: relative; bottom: 25%; height: 40px; }
        .rel-left-pct { position: relative; left: 20%; height: 40px; }
        .static-top-pct { position: static; top: 50%; height: 40px; }
        .pct-h-50 { height: 50%; }
    "#;
    let mut engine = NucRnEngine::new();
    let bin = compile_full(css);
    engine.set_stylesheet(&bin).unwrap();
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);

    // 1. Auto-height `display: block` with `position: relative; top: 50%` child -> Taffy (M2).
    engine.upsert_node(1, 10, 1, ComponentKind::CssView as u32, "blk-auto", &[], &[]);
    engine.upsert_node(1, 11, 10, ComponentKind::CssView as u32, "h-100", &[], &[]);
    engine.upsert_node(1, 12, 10, ComponentKind::CssView as u32, "rel-top-pct", &[], &[]);
    engine.set_children(1, 10, &[11, 12]);

    // 2. Auto-height `display: block` with `position: relative; bottom: 25%` child -> Taffy (M2).
    engine.upsert_node(1, 20, 1, ComponentKind::CssView as u32, "blk-auto", &[], &[]);
    engine.upsert_node(1, 21, 20, ComponentKind::CssView as u32, "rel-bottom-pct", &[], &[]);
    engine.set_children(1, 20, &[21]);

    // 3. Auto-width `display: block` with `position: relative; left: 20%` child -> Taffy (M2).
    engine.upsert_node(1, 30, 1, ComponentKind::CssView as u32, "blk-auto", &[], &[]);
    engine.upsert_node(1, 31, 30, ComponentKind::CssView as u32, "rel-left-pct", &[], &[]);
    engine.set_children(1, 30, &[31]);

    // 4. Fixed px width & height `display: block` with `position: relative; top: 50%; left: 20%`
    //    AND auto-height with `position: static; top: 50%` (static ignores inset) -> YogaBlock.
    engine.upsert_node(1, 40, 1, ComponentKind::CssView as u32, "blk-fixed", &[], &[]);
    engine.upsert_node(1, 41, 40, ComponentKind::CssView as u32, "rel-top-pct", &[], &[]);
    engine.set_children(1, 40, &[41]);

    engine.upsert_node(1, 50, 1, ComponentKind::CssView as u32, "blk-auto", &[], &[]);
    engine.upsert_node(1, 51, 50, ComponentKind::CssView as u32, "static-top-pct", &[], &[]);
    engine.set_children(1, 50, &[51]);

    // 5. L2: `outer(block, auto) -> inner(flex YogaPassthrough) -> Text(height: 50%)` where Text
    //    skips `FullNodeData` under flex YogaPassthrough -> outer MUST fall back to Taffy.
    engine.upsert_node(1, 60, 1, ComponentKind::CssView as u32, "blk-auto", &[], &[]);
    engine.upsert_node(1, 61, 60, ComponentKind::CssView as u32, "flex-row", &[], &[]);
    engine.upsert_node(1, 62, 61, ComponentKind::Text as u32, "pct-h-50", &[], &[]);
    engine.set_children(1, 60, &[61]);
    engine.set_children(1, 61, &[62]);

    // 6. L2: `outer(block, auto) -> unstyled ScrollView -> unstyled ScrollContentView -> cards`
    //    (Render-1000 topology) MUST remain `YogaBlock` so foreign leaf does not force Taffy.
    engine.upsert_node(1, 70, 1, ComponentKind::CssView as u32, "blk-auto", &[], &[]);
    engine.upsert_node(1, 71, 70, ComponentKind::ScrollView as u32, "", &[], &[]);
    engine.upsert_node(1, 72, 71, ComponentKind::View as u32, "", &[], &[]);
    engine.upsert_node(1, 73, 72, ComponentKind::CssView as u32, "flex-row h-40", &[], &[]);
    engine.set_children(1, 70, &[71]);
    engine.set_children(1, 71, &[72]);
    engine.set_children(1, 72, &[73]);

    engine.set_children(1, 1, &[10, 20, 30, 40, 50, 60, 70]);
    engine.commit(1, |_| {});

    for tag in [10, 20, 30, 60] {
        let m = engine.get_css_view_meta(1, tag).unwrap();
        assert_eq!(
            m.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH,
            0,
            "tag {tag} must fall back to Taffy"
        );
        assert_eq!(m.is_taffy_island_root, 1, "tag {tag} must be Taffy island root");
    }

    for tag in [40, 50, 70] {
        let m = engine.get_css_view_meta(1, tag).unwrap();
        assert_ne!(
            m.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH,
            0,
            "tag {tag} must remain YogaPassthrough"
        );
        assert_ne!(
            m.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK,
            0,
            "tag {tag} must remain YogaBlock"
        );
        assert_eq!(m.is_taffy_island_root, 0, "tag {tag} must not be Taffy island root");
    }
}

#[test]
fn fabric_full_gradient_shorthand_keeps_its_layer_after_substitution() {
    let css = "
        .card { width:120px; height:60px; background-color:red;
                background:var(--bg,linear-gradient(blue,green)) !important }
        .explicit { --bg:linear-gradient(green,blue) red }
    ";
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_full(css)).unwrap();
    for class in ["card", "card explicit", "card"] {
        engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, class, &[], &[]);
        engine.commit(1, |_| {});
        let _ = layout_map(&mut engine, 1, 1, 120., 60.);
        let (bytes, _) = engine.get_paint_bytes(1, 1).unwrap();
        let paint = css_paint::wire::decode(bytes).unwrap();
        assert!(paint.iter().any(|(p, v)| *p == css_schema::StyleProp::BackgroundImage
            && matches!(v, css_paint::StyleValue::Layers(l) if l.len() == 1)));
        assert_eq!(paint.iter().any(|(p, v)| *p == css_schema::StyleProp::BackgroundColor
            && matches!(v, css_paint::StyleValue::Rgba {r:255, g:0, b:0, a:255})), class == "card explicit");
    }
}
