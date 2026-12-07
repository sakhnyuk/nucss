//! Allocation counts and release timing for `nuc_motion_tick` in `nucss-engine`.
//!
//! Run allocation checks:
//!   cargo test -p nucss-engine --test motion_cost -- --nocapture
//! Run release timings (ignored by default):
//!   cargo test --release -p nucss-engine --test motion_cost -- --ignored --nocapture

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::c_void;
use std::time::Instant;

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::motion_ffi::*;

struct CountingAlloc;

thread_local! {
    static COUNT_ALLOCS: Cell<usize> = const { Cell::new(0) };
    static COUNT_BYTES: Cell<usize> = const { Cell::new(0) };
    static NOW: Cell<f64> = const { Cell::new(100.0) };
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

unsafe extern "C" fn paint(_: *mut c_void, _: *const u8, _: usize) {}
unsafe extern "C" fn resized(_: *mut c_void) {}
unsafe extern "C" fn text_changed(_: *mut c_void) {}
unsafe extern "C" fn on_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}
unsafe extern "C" fn now() -> f64 {
    NOW.with(Cell::get)
}
unsafe extern "C" fn motion(_: *mut c_void, _: *const u8, _: usize) {}
unsafe extern "C" fn schedule(_: u8, _: f64) {}

const VIEW: u16 = 1;

fn setup_scene(count: usize, css: &str) -> (*mut Node, Vec<*mut Node>) {
    NOW.with(|t| t.set(100.0));
    nuc_set_painter(Some(paint), Some(resized), Some(text_changed));
    nuc_set_animator(Some(now), Some(motion), Some(schedule), None);
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(
        unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
        0
    );
    let root = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(root, VIEW);
        nuc_node_set_class_name(root, b"root".as_ptr().cast(), 4);
    }
    let mut nodes = Vec::with_capacity(count);
    for i in 0..count {
        let n = NLCreate(1.0);
        unsafe {
            nuc_node_set_element(n, VIEW);
            nuc_node_set_class_name(n, b"item".as_ptr().cast(), 4);
            NLSetFrameCallback(n, (i + 1) as *mut c_void, Some(on_frame));
            NLAppendChild(root, n);
        }
        nodes.push(n);
    }
    unsafe {
        NLSolve(root, 400.0, 8000.0);
        NLApplyLayout(root);
    }
    (root, nodes)
}

fn destroy_scene(root: *mut Node, nodes: Vec<*mut Node>) {
    for n in nodes {
        unsafe { NLDestroy(n) };
    }
    unsafe { NLDestroy(root) };
}

const SCENE_CSS: &str = "
    .root { display: flex; flex-direction: column; width: 400px; }
    @keyframes spring-h {
        from { height: 20px; animation-timing-function: -nuc-spring(0.3); }
        to { height: 60px; }
    }
    .item {
        width: 50px;
        height: 20px;
        transition: width 2s ease;
        animation: spring-h 2s infinite alternate;
    }
    .item.wide {
        width: 200px;
    }
";

#[test]
fn report_engine_tick_allocations() {
    // Run on a dedicated thread so the per-thread engine is clean.
    let (tick_a, tick_b) = std::thread::spawn(|| {
        let (root, nodes) = setup_scene(100, SCENE_CSS);
        for &n in &nodes {
            unsafe { nuc_node_set_class_name(n, b"item wide".as_ptr().cast(), 9) };
        }
        unsafe {
            NLSolve(root, 400.0, 8000.0);
            NLApplyLayout(root);
        }
        // Warm one tick so Taffy / engine buffers reach steady state.
        NOW.with(|t| t.set(100.1));
        nuc_motion_tick(100.1);
        let (_, allocs, bytes) = measure_allocs(|| {
            NOW.with(|t| t.set(100.2));
            nuc_motion_tick(100.2);
        });
        destroy_scene(root, nodes);
        (allocs, bytes)
    })
    .join()
    .unwrap();

    println!("nucss-engine allocs (count / bytes):");
    println!("  nuc_motion_tick(100 nodes, width+spring): {tick_a} / {tick_b}");
    // Steady-state tick over 100 linear-animating nodes allocates no per-node motion buffers
    // (only Taffy's own layout scratch).
    assert!(
        tick_a <= 16,
        "expected steady-state tick to do no per-node motion allocations, got {tick_a}"
    );
}

#[test]
fn tick_over_200_held_transitions_allocates_no_list_buffer() {
    let (allocs, bytes) = std::thread::spawn(|| {
        let css = "
            .root { width: 400px; }
            .item { width: 20px; height: 20px; mix-blend-mode: normal;
                    transition: mix-blend-mode 2s linear allow-discrete; }
            .item.on { mix-blend-mode: multiply; }
        ";
        let (root, nodes) = setup_scene(200, css);
        for &n in &nodes {
            unsafe { nuc_node_set_class_name(n, b"item on".as_ptr().cast(), 7) };
        }
        unsafe {
            NLSolve(root, 400.0, 8000.0);
            NLApplyLayout(root);
        }
        // Tick before the 1s flip: all 200 nodes are on `Motion::holding`, none due yet.
        let (_, allocs, bytes) = measure_allocs(|| {
            NOW.with(|t| t.set(100.5));
            nuc_motion_tick(100.5);
        });
        destroy_scene(root, nodes);
        (allocs, bytes)
    })
    .join()
    .unwrap();

    println!("  nuc_motion_tick(200 held, none due):      {allocs} / {bytes}");
    assert_eq!(allocs, 0, "walking 200 held nodes must allocate no list buffer");
}

#[test]
fn unchanged_animation_restyle_does_not_rebuild_records() {
    let run = |count: usize, css: &'static str| {
        std::thread::spawn(move || {
            let (root, nodes) = setup_scene(count, css);
            for &n in &nodes {
                unsafe { nuc_node_set_class_name(n, b"item noop".as_ptr().cast(), 9) };
            }
            unsafe {
                NLSolve(root, 400.0, 8000.0);
                NLApplyLayout(root);
            }
            for &n in &nodes {
                unsafe { nuc_node_set_class_name(n, b"item".as_ptr().cast(), 4) };
            }
            let (_, allocs, bytes) = measure_allocs(|| unsafe {
                NLSolve(root, 400.0, 8000.0);
                NLApplyLayout(root);
            });
            destroy_scene(root, nodes);
            (allocs, bytes)
        })
        .join()
        .unwrap()
    };

    let css = ".root { width: 400px; } \
               @keyframes fade { 0% { opacity: 0; } 50% { opacity: 0.6; } 100% { opacity: 1; } } \
               .item { width: 40px; height: 20px; animation: fade 1s infinite; }";
    let (a50, b50) = run(50, css);
    let (a200, b200) = run(200, css);

    println!("  restyle 50 nodes (unchanged animation):   {a50} / {b50}");
    println!("  restyle 200 nodes (unchanged animation):  {a200} / {b200}");
    // `Keyframes::resolve` runs once per shared cascade result; the remaining nodes must not
    // rebuild animation tracks or records per node.
    assert_eq!(
        a200, a50,
        "unchanged animation restyle must do O(1) allocations regardless of node count"
    );
}

#[test]
#[ignore]
fn bench_ticks_release() {
    let median = std::thread::spawn(|| {
        let (root, nodes) = setup_scene(100, SCENE_CSS);
        for &n in &nodes {
            unsafe { nuc_node_set_class_name(n, b"item wide".as_ptr().cast(), 9) };
        }
        unsafe {
            NLSolve(root, 400.0, 8000.0);
            NLApplyLayout(root);
        }
        let runs = 5usize;
        let ticks_per_run = 10_000usize;
        let mut times = Vec::with_capacity(runs);
        for run in 0..runs {
            // Restart the transition on each run so all 10k ticks step both the width
            // transition and the infinite spring animation.
            let base = 100.0 + run as f64 * 100.0;
            NOW.with(|t| t.set(base));
            let cls: &[u8] = if run % 2 == 0 { b"item wide" } else { b"item" };
            for &n in &nodes {
                unsafe { nuc_node_set_class_name(n, cls.as_ptr().cast(), cls.len()) };
            }
            unsafe {
                NLSolve(root, 400.0, 8000.0);
                NLApplyLayout(root);
            }
            let start = Instant::now();
            for i in 1..=ticks_per_run {
                // Keep time inside the 2s transition window by stepping 0.1ms per tick.
                let t = base + i as f64 * 0.0001;
                NOW.with(|c| c.set(t));
                nuc_motion_tick(t);
            }
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        destroy_scene(root, nodes);
        times.sort_by(f64::total_cmp);
        times[runs / 2]
    })
    .join()
    .unwrap();

    println!("nucss-engine release timings (median of 5):");
    println!("  10k ticks (100 nodes, width+spring): {median:.3} ms ({:.3} us/tick)", median * 1000.0 / 10_000.0);
}
