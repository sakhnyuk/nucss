//! Allocation counts and release micro-benchmarks for `css-motion` hot paths.
//!
//! Run allocation checks:
//!   cargo test -p css-motion --test cost -- --nocapture
//! Run release timings (ignored by default):
//!   cargo test --release -p css-motion --test cost -- --ignored --nocapture

#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use css_motion::animations::{ResolvedFrame, tracks};
use css_motion::easing::{self, Spring};
use css_motion::interp::{self, op};
use css_motion::sample;
use css_motion::transitions::Running;
use css_motion::wire::{Curve, Frame};
use css_paint::StyleValue;
use css_schema::{Easing, StyleProp};

struct CountingAlloc;

thread_local! {
    static COUNT_ALLOCS: Cell<usize> = const { Cell::new(0) };
    static COUNT_BYTES: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_ALLOCS.try_with(|c| c.set(c.get() + 1));
        let _ = COUNT_BYTES.try_with(|b| b.set(b.get() + layout.size()));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = COUNT_ALLOCS.try_with(|c| c.set(c.get() + 1));
        let _ = COUNT_BYTES.try_with(|b| b.set(b.get() + new_size));
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;

fn measure_allocs<R>(f: impl FnOnce() -> R) -> (R, usize, usize) {
    COUNT_ALLOCS.with(|c| c.set(0));
    COUNT_BYTES.with(|b| b.set(0));
    let r = f();
    let allocs = COUNT_ALLOCS.with(Cell::get);
    let bytes = COUNT_BYTES.with(Cell::get);
    (r, allocs, bytes)
}

fn pt(v: f32) -> StyleValue {
    interp::from_linear(v, 0.0)
}

fn pc(v: f32) -> StyleValue {
    interp::from_linear(0.0, v)
}

fn min_expr() -> StyleValue {
    StyleValue::Numbers(Arc::from([
        op::MIN,
        2.0,
        op::LINEAR,
        0.0,
        1.0,
        op::LINEAR,
        400.0,
        0.0,
    ]))
}

#[test]
fn report_css_motion_allocations() {
    let points = easing::spring_points(0.3);
    let frames = vec![
        Frame {
            offset: 0.0,
            curve: Curve::EASE,
            value: None,
        },
        Frame {
            offset: 0.3,
            curve: Curve::Cubic([0.42, 0.0, 0.58, 1.0]),
            value: Some(StyleValue::Number(0.3)),
        },
        Frame {
            offset: 0.75,
            curve: Curve::Points(points.clone()),
            value: Some(StyleValue::Number(0.8)),
        },
        Frame {
            offset: 1.0,
            curve: Curve::EASE,
            value: Some(StyleValue::Number(1.0)),
        },
    ];

    let (_, bez_a, bez_b) = measure_allocs(|| {
        black_box(easing::cubic_bezier(0.25, 0.1, 0.25, 1.0, 0.5))
    });
    assert_eq!(bez_a, 0, "cubic_bezier must not allocate");

    let (_, lin_a, lin_b) = measure_allocs(|| black_box(easing::linear_points(&points, 0.42)));
    assert_eq!(lin_a, 0, "linear_points must not allocate");

    let (_, seg_a, seg_b) = measure_allocs(|| black_box(sample::segment(&frames, 0.55)));
    assert_eq!(seg_a, 0, "sample::segment must not allocate");

    let running_opacity = Running {
        prop: StyleProp::Opacity,
        created: 0.0,
        delay: 0.0,
        duration: 1.0,
        eased_over: 1.0,
        easing: Easing::Ease,
        from: Some(StyleValue::Number(0.0)),
        to: StyleValue::Number(1.0),
        reversing_from: Some(StyleValue::Number(0.0)),
        factor: 1.0,
        discrete: false,
        v0: 0.0,
    };
    let (_, cur_op_a, cur_op_b) = measure_allocs(|| black_box(running_opacity.current(0.4)));
    assert_eq!(cur_op_a, 0, "Running::current(opacity) must not allocate");

    let running_width = Running {
        prop: StyleProp::Width,
        created: 0.0,
        delay: 0.0,
        duration: 1.0,
        eased_over: 1.0,
        easing: Easing::Ease,
        from: Some(pt(50.0)),
        to: pt(150.0),
        reversing_from: Some(pt(50.0)),
        factor: 1.0,
        discrete: false,
        v0: 0.0,
    };
    let (_, cur_w_a, cur_w_b) = measure_allocs(|| black_box(running_width.current(0.4)));
    assert!(cur_w_a <= 1, "Running::current(width) allocates only the resulting Arc: {cur_w_a}");

    let (a_pt, b_pt) = (pt(50.0), pt(150.0));
    let (a_pc, b_min) = (pc(0.5), min_expr());
    let (_, mix_pt_a, mix_pt_b) = measure_allocs(|| black_box(interp::layout_mix(&a_pt, &b_pt, 0.4)));
    assert!(mix_pt_a <= 1, "layout_mix(pt, pt) allocates only the resulting Arc: {mix_pt_a}");
    let (_, mix_pc_a, mix_pc_b) = measure_allocs(|| black_box(interp::layout_mix(&a_pt, &a_pc, 0.4)));
    assert!(mix_pc_a <= 1, "layout_mix(pt, pc) allocates only the resulting Arc: {mix_pc_a}");
    let (_, mix_end_a, mix_end_b) =
        measure_allocs(|| black_box(interp::layout_mix(&b_min, &a_pt, 0.0)));
    assert_eq!(mix_end_a, 0, "layout_mix at p=0 must not allocate");
    let (_, mix_expr_a, mix_expr_b) =
        measure_allocs(|| black_box(interp::layout_mix(&b_min, &a_pt, 0.4)));

    let resolved = vec![
        ResolvedFrame {
            offset: 0.0,
            easing: None,
            values: vec![
                (StyleProp::Opacity, StyleValue::Number(0.0)),
                (StyleProp::Width, pt(50.0)),
            ],
        },
        ResolvedFrame {
            offset: 0.5,
            easing: Some(Easing::EaseInOut),
            values: vec![
                (StyleProp::Opacity, StyleValue::Number(0.8)),
                (StyleProp::Width, pt(120.0)),
            ],
        },
        ResolvedFrame {
            offset: 1.0,
            easing: None,
            values: vec![
                (StyleProp::Opacity, StyleValue::Number(1.0)),
                (StyleProp::Width, pt(200.0)),
            ],
        },
    ];
    let (_, tracks_a, tracks_b) = measure_allocs(|| black_box(tracks(&resolved, &Easing::Ease)));

    println!("css-motion allocs (count / bytes):");
    println!("  cubic_bezier:           {bez_a} / {bez_b}");
    println!("  linear_points(49):      {lin_a} / {lin_b}");
    println!("  sample::segment(4):     {seg_a} / {seg_b}");
    println!("  Running::current(op):   {cur_op_a} / {cur_op_b}");
    println!("  Running::current(w):    {cur_w_a} / {cur_w_b}");
    println!("  layout_mix(pt, pt):     {mix_pt_a} / {mix_pt_b}");
    println!("  layout_mix(pt, pc):     {mix_pc_a} / {mix_pc_b}");
    println!("  layout_mix(min, pt, 0): {mix_end_a} / {mix_end_b}");
    println!("  layout_mix(min, pt):    {mix_expr_a} / {mix_expr_b}");
    println!("  tracks(3 frames, 2p):   {tracks_a} / {tracks_b}");
}

fn median_ms(runs: usize, mut f: impl FnMut()) -> f64 {
    let mut times = Vec::with_capacity(runs);
    for _ in 0..runs {
        let start = Instant::now();
        f();
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    times[runs / 2]
}

#[test]
#[ignore]
fn bench_easing_release() {
    let n = 1_000_000usize;
    let inv = 1.0 / n as f64;

    let ease_ms = median_ms(5, || {
        let mut sum = 0.0;
        for i in 0..n {
            sum += easing::cubic_bezier(0.25, 0.1, 0.25, 1.0, i as f64 * inv);
        }
        black_box(sum);
    });

    let linear_cb_ms = median_ms(5, || {
        let mut sum = 0.0;
        for i in 0..n {
            sum += easing::cubic_bezier(0.0, 0.0, 1.0, 1.0, i as f64 * inv);
        }
        black_box(sum);
    });

    let steep_cb_ms = median_ms(5, || {
        let mut sum = 0.0;
        for i in 0..n {
            sum += easing::cubic_bezier(1.0, 0.0, 0.0, 1.0, i as f64 * inv);
        }
        black_box(sum);
    });

    let pts = easing::spring_points(0.3);
    let lin_pts_ms = median_ms(5, || {
        let mut sum = 0.0;
        for i in 0..n {
            sum += easing::linear_points(&pts, i as f64 * inv);
        }
        black_box(sum);
    });

    let spring_pts_ms = median_ms(5, || {
        for i in 0..10_000 {
            let b = -0.5 + (i % 100) as f32 * 0.014;
            black_box(easing::spring_points(b));
        }
    });

    let settle_ms = median_ms(5, || {
        let mut sum = 0.0;
        for i in 0..1_000 {
            let b = -0.5 + (i % 100) as f64 * 0.014;
            sum += Spring::new(0.5, b).settle_time(0.0, 1e-3);
        }
        black_box(sum);
    });

    println!("css-motion release timings (median of 5):");
    println!("  1e6 cubic_bezier(ease):       {ease_ms:.3} ms");
    println!("  1e6 cubic_bezier(0,0,1,1):    {linear_cb_ms:.3} ms");
    println!("  1e6 cubic_bezier(1,0,0,1):    {steep_cb_ms:.3} ms");
    println!("  1e6 linear_points(49):        {lin_pts_ms:.3} ms");
    println!("  1e4 spring_points:            {spring_pts_ms:.3} ms");
    println!("  1e3 Spring::settle_time:      {settle_ms:.3} ms");
}
