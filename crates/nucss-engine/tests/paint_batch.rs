//! Zero-copy batch paint delivery (`nuc_set_paint_batch` / `nuc_set_node_paint_batch`) invariants.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::{c_int, c_void};

use css_schema::StyleProp;
use nucss_engine::Node;
use nucss_engine::css_ffi::{
    NUCPaintItem, nuc_deliver_held, nuc_node_set_class_name, nuc_node_set_element,
    nuc_set_node_paint_batch, nuc_set_node_painter, nuc_set_paint_batch, nuc_set_painter,
    nuc_set_stylesheet,
};
use nucss_engine::ffi::{
    NLAppendChild, NLApplyLayout, NLCreate, NLDestroy, NLSetFrameCallback, NLSetMeasureCallback,
    NLSize, NLSolve,
};
use nucss_engine::motion_ffi::{nuc_motion_tick, nuc_set_animator};

#[derive(Debug, Clone, PartialEq)]
enum Event {
    PerNodePaint(usize, Vec<(StyleProp, css_paint::StyleValue)>),
    PerNodeResized(usize),
    Motion(usize),
    Batch {
        items: Vec<(usize, Option<Vec<(StyleProp, css_paint::StyleValue)>>)>,
    },
}

thread_local! {
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static MISSED_NODES: RefCell<HashSet<usize>> = RefCell::new(HashSet::new());
    static NOW: RefCell<f64> = const { RefCell::new(1.0) };
}

fn take_events() -> Vec<Event> {
    EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()))
}

unsafe extern "C" fn noop_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

unsafe extern "C" fn text_measure(_: *mut c_void, _: f32, _: c_int, _: f32, _: c_int) -> NLSize {
    NLSize {
        width: 40.0,
        height: 16.0,
    }
}

unsafe extern "C" fn owner_paint(owner: *mut c_void, ptr: *const u8, len: usize) {
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let decoded = css_paint::decode(bytes).expect("valid paint bytes");
    EVENTS.with(|e| e.borrow_mut().push(Event::PerNodePaint(owner as usize, decoded)));
}

unsafe extern "C" fn owner_resized(owner: *mut c_void) {
    EVENTS.with(|e| e.borrow_mut().push(Event::PerNodeResized(owner as usize)));
}

unsafe extern "C" fn owner_text_changed(_: *mut c_void) {}

unsafe extern "C" fn owner_paint_batch(items: *const NUCPaintItem, count: usize) {
    let slice = unsafe { std::slice::from_raw_parts(items, count) };
    let mut out = Vec::with_capacity(count);
    for item in slice {
        if item.length == 0 {
            assert!(item.records.is_null(), "resized item must pass null records");
            out.push((item.target as usize, None));
        } else {
            let bytes = unsafe { std::slice::from_raw_parts(item.records, item.length) };
            let decoded = css_paint::decode(bytes).expect("valid batched paint bytes");
            out.push((item.target as usize, Some(decoded)));
        }
    }
    EVENTS.with(|e| e.borrow_mut().push(Event::Batch { items: out }));
}

unsafe extern "C" fn node_paint(n: *mut Node, ptr: *const u8, len: usize) -> bool {
    if MISSED_NODES.with(|m| m.borrow().contains(&(n as usize))) {
        return false;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let decoded = css_paint::decode(bytes).expect("valid paint bytes");
    EVENTS.with(|e| e.borrow_mut().push(Event::PerNodePaint(n as usize, decoded)));
    true
}

unsafe extern "C" fn node_resized(n: *mut Node) {
    EVENTS.with(|e| e.borrow_mut().push(Event::PerNodeResized(n as usize)));
}

unsafe extern "C" fn node_text_changed(_: *mut Node) {}

unsafe extern "C" fn node_paint_batch(
    items: *const NUCPaintItem,
    count: usize,
    out_missed: *mut u32,
    missed_cap: usize,
) -> usize {
    assert!(missed_cap >= count);
    let slice = unsafe { std::slice::from_raw_parts(items, count) };
    let missed_out = unsafe { std::slice::from_raw_parts_mut(out_missed, missed_cap) };
    let mut missed_count = 0usize;
    let mut delivered = Vec::new();
    for (i, item) in slice.iter().enumerate() {
        let addr = item.target as usize;
        if item.length == 0 {
            assert!(item.records.is_null());
            if !MISSED_NODES.with(|m| m.borrow().contains(&addr)) {
                delivered.push((addr, None));
            }
        } else if MISSED_NODES.with(|m| m.borrow().contains(&addr)) {
            missed_out[missed_count] = i as u32;
            missed_count += 1;
        } else {
            let bytes = unsafe { std::slice::from_raw_parts(item.records, item.length) };
            let decoded = css_paint::decode(bytes).expect("valid batched paint bytes");
            delivered.push((addr, Some(decoded)));
        }
    }
    EVENTS.with(|e| e.borrow_mut().push(Event::Batch { items: delivered }));
    missed_count
}

unsafe extern "C" fn anim_now() -> f64 {
    NOW.with(|n| *n.borrow())
}

unsafe extern "C" fn anim_motion(owner: *mut c_void, _: *const u8, _: usize) {
    EVENTS.with(|e| e.borrow_mut().push(Event::Motion(owner as usize)));
}

unsafe extern "C" fn anim_schedule(_: u8, _: f64) {}

fn load_css(src: &str) {
    let compiled = css_compiler::compile(&[("app.css", src)]).expect("compile css");
    let bytes = postcard::to_allocvec(&compiled.sheet).expect("encode sheet");
    let rc = unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) };
    assert_eq!(rc, 0);
}

fn make_box(class: &str, owner: usize) -> *mut Node {
    let n = NLCreate(2.0);
    unsafe {
        nuc_node_set_element(n, 1);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, owner as *mut c_void, Some(noop_frame));
    }
    n
}

fn make_text(class: &str, owner: usize) -> *mut Node {
    let n = NLCreate(2.0);
    unsafe {
        nuc_node_set_element(n, 2);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetMeasureCallback(n, owner as *mut c_void, Some(text_measure));
        NLSetFrameCallback(n, owner as *mut c_void, Some(noop_frame));
    }
    n
}

#[test]
fn owner_batch_coalesces_mount_and_resize_and_preserves_order() {
    load_css(
        r#"
        .root { display: flex; flex-direction: column; }
        .card { background: #ffffff; border-radius: 12px; padding: 8px; }
        .pill { background: #112233; border-radius: 50%; height: 40px; }
        .title { color: #223344; font-size: 16px; }
        "#,
    );
    nuc_set_painter(Some(owner_paint), Some(owner_resized), Some(owner_text_changed));
    nuc_set_paint_batch(Some(owner_paint_batch));

    let root = make_box("root", 1);
    let mut nodes = vec![root];
    for i in 0..20usize {
        let card = make_box("card", 100 + i);
        let pill = make_box("pill", 200 + i);
        let title = make_text("title", 300 + i);
        unsafe {
            NLAppendChild(card, pill);
            NLAppendChild(card, title);
            NLAppendChild(root, card);
        }
        nodes.extend([card, pill, title]);
    }

    take_events();
    unsafe {
        NLSolve(root, 320.0, 800.0);
        NLApplyLayout(root);
    }
    let mount_events = take_events();
    // Expect exactly 2 batch calls on mount: 1 pre-layout (20 titles) + 1 after-layout (20 cards + 20 pills),
    // and 0 per-node paint or resized calls.
    assert_eq!(mount_events.len(), 2, "expected 2 batches on mount, got {mount_events:?}");
    let Event::Batch { items: pre } = &mount_events[0] else {
        panic!("expected pre-layout batch");
    };
    let Event::Batch { items: post } = &mount_events[1] else {
        panic!("expected post-layout batch");
    };
    assert_eq!(pre.len(), 20);
    assert!(pre.iter().all(|(owner, payload)| (300..320).contains(owner) && payload.is_some()));
    assert_eq!(post.len(), 40);
    assert!(post.iter().all(|(_, payload)| payload.is_some()));

    // Resize the root width: cards get resized (length == 0), pills get updated % radius paint
    // strictly BEFORE their resized item in the SAME batch!
    unsafe {
        NLSolve(root, 400.0, 800.0);
        NLApplyLayout(root);
    }
    let resize_events = take_events();
    assert_eq!(resize_events.len(), 1, "expected 1 batch on resize, got {resize_events:?}");
    let Event::Batch { items: resized } = &resize_events[0] else {
        panic!("expected resize batch");
    };
    // For each pill (200..220), verify paint (Some) arrives strictly before resized (None).
    for pill_owner in 200..220 {
        let paint_pos = resized
            .iter()
            .position(|(o, p)| *o == pill_owner && p.is_some())
            .expect("pill updated paint");
        let resize_pos = resized
            .iter()
            .position(|(o, p)| *o == pill_owner && p.is_none())
            .expect("pill resized");
        assert!(paint_pos < resize_pos, "paint must precede resized for owner {pill_owner}");
    }
    // Disabling batch falls back cleanly to per-node hooks.
    nuc_set_paint_batch(None);
    unsafe {
        NLSolve(root, 360.0, 800.0);
        NLApplyLayout(root);
    }
    let fallback_events = take_events();
    assert!(
        fallback_events.iter().any(|e| matches!(e, Event::PerNodeResized(_))),
        "expected per-node fallback after nuc_set_paint_batch(None)"
    );
    assert!(
        !fallback_events.iter().any(|e| matches!(e, Event::Batch { .. })),
        "no batch calls expected after disabling batch hook"
    );

    for n in nodes.into_iter().rev() {
        unsafe { NLDestroy(n) };
    }
    nuc_set_painter(None, None, None);
}

#[test]
fn node_batch_requeues_only_missed_nodes_and_delivers_held() {
    load_css(
        r#"
        .root { display: flex; flex-direction: column; }
        .card { background: #abcdef; border-radius: 8px; height: 24px; }
        .title { color: #334455; }
        "#,
    );
    nuc_set_node_painter(Some(node_paint), Some(node_resized), Some(node_text_changed));
    nuc_set_node_paint_batch(Some(node_paint_batch));

    let root = make_box("root", 1);
    let c1 = make_box("card", 2);
    let c2 = make_box("card", 3);
    let t1 = make_text("title", 4);
    let t2 = make_text("title", 5);
    unsafe {
        NLAppendChild(c1, t1);
        NLAppendChild(c2, t2);
        NLAppendChild(root, c1);
        NLAppendChild(root, c2);
    }

    // Mark c2 and t2 as not yet attached (missed).
    MISSED_NODES.with(|m| {
        let mut m = m.borrow_mut();
        m.clear();
        m.insert(c2 as usize);
        m.insert(t2 as usize);
    });

    take_events();
    unsafe {
        NLSolve(root, 300.0, 600.0);
        NLApplyLayout(root);
    }
    let first = take_events();
    assert_eq!(first.len(), 2, "pre-layout + post-layout batches");
    let painted_addrs: Vec<usize> = first
        .iter()
        .flat_map(|ev| match ev {
            Event::Batch { items } => items.iter().map(|(a, _)| *a).collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect();
    assert!(painted_addrs.contains(&(c1 as usize)));
    assert!(painted_addrs.contains(&(t1 as usize)));
    assert!(!painted_addrs.contains(&(c2 as usize)));
    assert!(!painted_addrs.contains(&(t2 as usize)));

    // Now c2 and t2 become attached; `nuc_deliver_held` delivers ONLY the missed nodes in 1 batch!
    MISSED_NODES.with(|m| m.borrow_mut().clear());
    nuc_deliver_held();
    let held = take_events();
    assert_eq!(held.len(), 1, "expected 1 held batch, got {held:?}");
    let Event::Batch { items } = &held[0] else {
        panic!("expected held batch");
    };
    let held_addrs: HashSet<usize> = items.iter().map(|(a, _)| *a).collect();
    assert_eq!(held_addrs, HashSet::from([c2 as usize, t2 as usize]));

    // Replacing painter clears the batch hook automatically.
    nuc_set_node_painter(Some(node_paint), Some(node_resized), Some(node_text_changed));
    unsafe {
        NLSolve(root, 350.0, 600.0);
        NLApplyLayout(root);
    }
    let after_replace = take_events();
    assert!(!after_replace.iter().any(|e| matches!(e, Event::Batch { .. })));

    for n in [t2, t1, c2, c1, root] {
        unsafe { NLDestroy(n) };
    }
    nuc_set_node_painter(None, None, None);
}

#[test]
fn batch_flushes_before_motion_to_preserve_motion_then_paint_ordering() {
    load_css(
        r#"
        .root { display: flex; flex-direction: column; }
        .plain { color: #111111; }
        .plain.alt { color: #00aa00; }
        .anim { color: #222222; transition: color 200ms linear; }
        .anim.hot { color: #ff0000; }
        "#,
    );
    nuc_set_painter(Some(owner_paint), Some(owner_resized), Some(owner_text_changed));
    nuc_set_paint_batch(Some(owner_paint_batch));
    nuc_set_animator(Some(anim_now), Some(anim_motion), Some(anim_schedule), None);

    let root = make_box("root", 1);
    let p1 = make_text("plain", 10);
    let a1 = make_text("anim", 20);
    let p2 = make_text("plain", 30);
    unsafe {
        NLAppendChild(root, p1);
        NLAppendChild(root, a1);
        NLAppendChild(root, p2);
        NLSolve(root, 300.0, 600.0);
        NLApplyLayout(root);
    }
    take_events();

    // Trigger a plain restyle on p1 and p2 alongside a transition on a1.
    NOW.with(|n| *n.borrow_mut() = 2.0);
    unsafe {
        let alt = "plain alt";
        let hot = "anim hot";
        nuc_node_set_class_name(p1, alt.as_ptr().cast(), alt.len());
        nuc_node_set_class_name(a1, hot.as_ptr().cast(), hot.len());
        nuc_node_set_class_name(p2, alt.as_ptr().cast(), alt.len());
        NLSolve(root, 300.0, 600.0);
        NLApplyLayout(root);
    }
    let events = take_events();
    let p1_batch_idx = events
        .iter()
        .position(|e| matches!(e, Event::Batch { items } if items.iter().any(|(o, _)| *o == 10)))
        .expect("p1 batch flushed before motion");
    let motion_idx = events
        .iter()
        .position(|e| matches!(e, Event::Motion(20)))
        .expect("motion delivered for owner 20");
    let paint_idx = events
        .iter()
        .position(|e| matches!(e, Event::PerNodePaint(20, _)))
        .expect("paint delivered for owner 20");
    let p2_batch_idx = events
        .iter()
        .position(|e| matches!(e, Event::Batch { items } if items.iter().any(|(o, _)| *o == 30)))
        .expect("p2 batch delivered after motion");
    assert!(p1_batch_idx < motion_idx, "prior batch must flush before motion: {events:?}");
    assert!(motion_idx < paint_idx, "motion must precede paint for animated node: {events:?}");
    assert!(paint_idx < p2_batch_idx, "subsequent nodes batch after animated node: {events:?}");

    // Advance past transition end cleanly.
    nuc_motion_tick(3.0);

    for n in [p2, a1, p1, root] {
        unsafe { NLDestroy(n) };
    }
    nuc_set_animator(None, None, None, None);
    nuc_set_painter(None, None, None);
}

thread_local! {
    static DESTROY_IN_CALLBACK: RefCell<Option<*mut Node>> = const { RefCell::new(None) };
}

unsafe extern "C" fn destroying_owner_batch(items: *const NUCPaintItem, count: usize) {
    let slice = unsafe { std::slice::from_raw_parts(items, count) };
    assert!(!slice.is_empty());
    if let Some(victim) = DESTROY_IN_CALLBACK.with(|d| d.borrow_mut().take()) {
        unsafe { NLDestroy(victim) };
    }
}

#[test]
fn destroying_node_during_batch_callback_is_skipped_without_uaf() {
    load_css(
        r#"
        .root { display: flex; flex-direction: column; }
        .title { color: #334455; }
        "#,
    );
    nuc_set_painter(Some(owner_paint), Some(owner_resized), Some(owner_text_changed));
    nuc_set_paint_batch(Some(destroying_owner_batch));

    let root = make_box("root", 1);
    let t1 = make_text("title", 10);
    let t2 = make_text("title", 20);
    unsafe {
        NLAppendChild(root, t1);
        NLAppendChild(root, t2);
    }
    DESTROY_IN_CALLBACK.with(|d| *d.borrow_mut() = Some(t2));
    unsafe {
        NLSolve(root, 300.0, 600.0);
        NLApplyLayout(root);
    }
    assert!(DESTROY_IN_CALLBACK.with(|d| d.borrow().is_none()));

    for n in [t1, root] {
        unsafe { NLDestroy(n) };
    }
    nuc_set_painter(None, None, None);
}

#[test]
fn node_batch_missed_paint_with_resized_requeues_only_paint_and_recovers() {
    load_css(
        r#"
        .root { display: flex; flex-direction: column; }
        .pill { background: #112233; border-radius: 50%; height: 40px; }
        "#,
    );
    nuc_set_node_painter(Some(node_paint), Some(node_resized), Some(node_text_changed));
    nuc_set_node_paint_batch(Some(node_paint_batch));

    let root = make_box("root", 1);
    let pill = make_box("pill", 2);
    unsafe {
        NLAppendChild(root, pill);
        NLSolve(root, 200.0, 400.0);
        NLApplyLayout(root);
    }
    take_events();

    // Mark `pill` missed during resize: updated % radius paint + resized land in the same batch;
    // paint is missed and requeued, resized is skipped cleanly.
    MISSED_NODES.with(|m| {
        m.borrow_mut().clear();
        m.borrow_mut().insert(pill as usize);
    });
    unsafe {
        NLSolve(root, 320.0, 400.0);
        NLApplyLayout(root);
    }
    let missed_pass = take_events();
    assert_eq!(missed_pass.len(), 1);
    let Event::Batch { items } = &missed_pass[0] else {
        panic!("expected batch");
    };
    assert!(items.is_empty(), "missed pill must not be reported as delivered");

    // Once view is available, `nuc_deliver_held` delivers the requeued paint cleanly.
    MISSED_NODES.with(|m| m.borrow_mut().clear());
    nuc_deliver_held();
    let recovered = take_events();
    assert_eq!(recovered.len(), 1);
    let Event::Batch { items } = &recovered[0] else {
        panic!("expected held batch");
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].0, pill as usize);
    assert!(items[0].1.is_some());

    for n in [pill, root] {
        unsafe { NLDestroy(n) };
    }
    nuc_set_node_painter(None, None, None);
}
