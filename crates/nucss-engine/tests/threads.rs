//! A node destroyed on another thread than the one that made it. NitroUI destroys a view's layout
//! node in the node's `deinit` (`LayoutNode.swift`), wherever the view is released: with Hermes,
//! often on its garbage collector's thread (seen in NitroUI's example app on NitroUI
//! `15814d51d052`: 49 of 50 destroys of a test run). The engine's state is the creating thread's;
//! such a destroy waits for that thread's next call, which forgets the node and frees it.

use std::ffi::{c_char, c_void};

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::values_ffi::*;

const VIEW: u16 = 1;

unsafe extern "C" fn sink(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

fn node(class: &str) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        NLSetFrameCallback(n, std::ptr::null_mut(), Some(sink));
        nuc_node_set_element(n, VIEW);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
    }
    n
}

fn destroy_elsewhere(n: *mut Node) {
    let address = n as usize;
    std::thread::spawn(move || unsafe { NLDestroy(address as *mut Node) })
        .join()
        .expect("no panic");
}

fn load(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) }, 0);
}

#[test]
fn a_destroy_on_another_thread_waits_for_the_owners_next_call() {
    load(".a { width: 10px; height: 10px; } .row { display: flex; }");
    let root = node("row");
    let (a, b) = (node("a"), node("a"));
    unsafe {
        NLAppendChild(root, a);
        NLAppendChild(root, b);
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
    }
    destroy_elsewhere(a);
    // Still in the tree: the destroying thread touched none of the owner's state.
    assert_eq!(unsafe { NLChildCount(root) }, 2);
    // The owner's next layout forgets and frees it first.
    unsafe {
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
    }
    assert_eq!(unsafe { NLChildCount(root) }, 1);
    assert_eq!(unsafe { NLFirstChild(root) }, b);
}

#[test]
fn a_root_destroyed_on_another_thread_is_not_laid_out_again() {
    load(".a { width: 10px; height: 10px; }");
    let root = node("a");
    unsafe {
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
    }
    destroy_elsewhere(root);
    // A new stylesheet lays out every root the engine knows: the destroyed one is forgotten first
    // (it was a dangling pointer here before).
    load(".a { width: 20px; height: 20px; }");
    let other = node("a");
    unsafe {
        NLSolve(other, 100.0, 100.0);
        NLApplyLayout(other);
        assert_eq!(NLGetFrame(other).width, 20.0);
        NLDestroy(other);
    }
}

use std::cell::RefCell;
use std::ffi::c_int;

thread_local! {
    /// Contexts the engine called back with on this thread.
    static CALLED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}
unsafe extern "C" fn measure(ctx: *mut c_void, w: f32, _: c_int, _: f32, _: c_int) -> NLSize {
    CALLED.with(|c| c.borrow_mut().push(ctx as usize));
    NLSize { width: if w.is_finite() { w.min(50.0) } else { 50.0 }, height: 20.0 }
}
unsafe extern "C" fn frame(ctx: *mut c_void, _: f32, _: f32, _: f32, _: f32) {
    CALLED.with(|c| c.borrow_mut().push(ctx as usize));
}

#[test]
fn a_node_waiting_to_be_freed_is_never_called_back() {
    load(".row { display: flex; } .t { color: red; }");
    let root = node("row");
    let text = node("t");
    const TEXT: usize = 0xdead;
    unsafe {
        NLSetMeasureCallback(text, TEXT as *mut c_void, Some(measure));
        NLSetFrameCallback(text, TEXT as *mut c_void, Some(frame));
        NLAppendChild(root, text);
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
    }
    assert!(CALLED.with(|c| c.borrow().contains(&TEXT)));
    CALLED.with(|c| c.borrow_mut().clear());
    // Its host object is gone with it: from here on, nothing may reach that context.
    destroy_elsewhere(text);
    unsafe {
        NLMarkDirty(root);
        NLSolve(root, 200.0, 100.0);
        NLApplyLayout(root);
    }
    load(".row { display: flex; padding: 3px; } .t { color: blue; }");
    assert!(!CALLED.with(|c| c.borrow().contains(&TEXT)), "called back after its destroy");
    assert_eq!(unsafe { NLChildCount(root) }, 0);
}

#[test]
fn a_parent_destroyed_before_its_children_and_a_child_on_its_own_thread() {
    load(".a { width: 10px; height: 10px; }");
    let root = node("a");
    let parent = node("a");
    let (c1, c2) = (node("a"), node("a"));
    unsafe {
        NLAppendChild(root, parent);
        NLAppendChild(parent, c1);
        NLAppendChild(parent, c2);
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
    }
    // The parent goes elsewhere first; one child elsewhere, the other here, at once.
    destroy_elsewhere(parent);
    destroy_elsewhere(c1);
    unsafe { NLDestroy(c2) };
    // c2 went at once and after the waiting ones (it was linked to `parent`, which waited).
    assert_eq!(unsafe { NLChildCount(root) }, 0);
    unsafe {
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
    }
    assert_eq!(nucss_engine::registry_sizes()[0], 1); // `root` alone
}

#[test]
fn a_destroy_on_the_owners_thread_is_at_once() {
    load(".a { width: 10px; height: 10px; }");
    let root = node("a");
    let child = node("a");
    unsafe {
        NLAppendChild(root, child);
        NLDestroy(child);
        assert_eq!(NLChildCount(root), 0);
        NLDestroy(root);
    }
    assert_eq!(nucss_engine::registry_sizes()[0], 0);
}

/// Mounting and unmounting a list again and again, its nodes destroyed elsewhere in no
/// particular order (as a garbage collector frees them): the engine's registries come back to the
/// same size every time and keep nothing of the nodes that are gone.
#[test]
fn registries_keep_nothing_of_lists_destroyed_elsewhere() {
    load(
        ".list { display: flex; flex-direction: column; } .card { display: flex; padding: 4px; }
         .card:nth-child(odd) { padding: 6px; } .card:has(.badge) { gap: 2px; } .badge { width: 8px; height: 8px; }
         .box { container-type: inline-size; } @container (min-width: 50px) { .badge { width: 9px; } }",
    );
    let root = node("list");
    unsafe {
        NLSolve(root, 300.0, 800.0);
        NLApplyLayout(root);
    }
    let base = nucss_engine::registry_sizes();
    for round in 0..20 {
        let list = node("list box");
        let mut made = vec![list];
        for i in 0..200 {
            let card = node("card");
            unsafe { NLAppendChild(list, card) };
            made.push(card);
            if i % 3 == 0 {
                let badge = node("badge");
                unsafe { NLAppendChild(card, badge) };
                made.push(badge);
            }
        }
        unsafe {
            NLAppendChild(root, list);
            NLSolve(root, 300.0, 800.0);
            NLApplyLayout(root);
            NLRemoveChild(root, list);
            NLSolve(root, 300.0, 800.0);
            NLApplyLayout(root);
        }
        // Freed elsewhere, children before or after their parents by the round.
        if round % 2 == 1 {
            made.reverse();
        }
        let addresses: Vec<usize> = made.iter().map(|n| *n as usize).collect();
        std::thread::spawn(move || {
            for a in addresses {
                unsafe { NLDestroy(a as *mut Node) };
            }
        })
        .join()
        .expect("no panic");
        unsafe {
            NLSolve(root, 300.0, 800.0);
            NLApplyLayout(root);
        }
        assert_eq!(nucss_engine::registry_sizes(), base, "round {round}");
    }
}

unsafe extern "C" fn hold_state_tracker(_node: *mut Node, _states: u8) -> bool {
    false
}

#[test]
fn a_node_in_track_queue_destroyed_elsewhere_is_forgotten() {
    nuc_set_node_state_tracker(Some(hold_state_tracker));
    load(".a { opacity: 1; }");
    let root = node("a");
    let child = node("a");
    unsafe {
        NLAppendChild(root, child);
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
    }
    let base = nucss_engine::registry_sizes();
    // Hot update queues `root` and `child` in track_queue (tracker returns false -> held).
    load(".a { opacity: 1; } .a:active { opacity: 0.5; }");
    assert_eq!(nucss_engine::registry_sizes()[7], 2);

    // Destroy `child` on another thread while it sits in track_queue.
    destroy_elsewhere(child);
    nuc_deliver_held();
    // `child` was drained and forgotten before track_queue was walked; only `root` remains held.
    assert_eq!(nucss_engine::registry_sizes()[7], 1);

    // Destroy `root` elsewhere too and verify registries return cleanly to empty.
    destroy_elsewhere(root);
    nuc_deliver_held();
    assert_eq!(nucss_engine::registry_sizes()[7], 0);
    assert_eq!(nucss_engine::registry_sizes()[0], 0);
    assert_eq!(base[7], 0);
    nuc_set_node_state_tracker(None);
}

thread_local! {
    static GONE: RefCell<Vec<(usize, bool)>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn record_node_values(n: *mut Node, _: *const c_char, _: usize, gone: bool) {
    GONE.with(|g| g.borrow_mut().push((n as usize, gone)));
}

#[test]
fn watched_and_inline_var_nodes_destroyed_elsewhere_notify_gone_and_leave_clean_registries() {
    GONE.with(|g| g.borrow_mut().clear());
    nuc_set_node_values_listener(Some(record_node_values));
    load(".a { width: var(--w, 10px); height: 10px; }");
    let root = node("a");
    unsafe {
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
    }
    let base = nucss_engine::registry_sizes();
    let watched = node("a");
    let watched_addr = watched as usize;
    unsafe {
        NLAppendChild(root, watched);
        assert!(nuc_node_set_var(watched, b"--w".as_ptr().cast(), 3, b"40px".as_ptr().cast(), 4));
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
        nuc_node_watch_value(watched, b"--w".as_ptr().cast(), 3);
    }
    assert_eq!(nucss_engine::registry_sizes()[8], 1, "1 inline_vars entry");
    assert_eq!(nucss_engine::registry_sizes()[9], 1, "1 watched node");

    // Destroy on another thread (Gap 6), then exercise unwatch, node_value, NLSolve, and stylesheet reload.
    destroy_elsewhere(watched);
    unsafe {
        // Reading or unwatching a node waiting to be freed must not crash.
        let mut num = 0.0;
        assert_eq!(
            nuc_node_value(
                watched,
                b"--w".as_ptr().cast(),
                3,
                std::ptr::null_mut(),
                &mut num,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            NUC_VALUE_NONE
        );
        nuc_node_unwatch_value(watched, b"--w".as_ptr().cast(), 3);
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
    }
    load(".a { width: var(--w, 20px); height: 10px; }");
    assert!(
        GONE.with(|g| g.borrow().contains(&(watched_addr, true))),
        "expected gone=true notification for destroyed watched node"
    );
    assert_eq!(nucss_engine::registry_sizes(), base);

    nuc_set_node_values_listener(None);
    unsafe { NLDestroy(root) };
}

#[test]
fn multi_var_watched_node_destroyed_elsewhere_before_values_changed_has_no_uaf() {
    GONE.with(|g| g.borrow_mut().clear());
    nuc_set_node_values_listener(Some(record_node_values));
    load(".a { --a: 10px; --b: 20px; width: var(--a); }");
    let root = node("a");
    let watched = node("a");
    let watched_addr = watched as usize;
    unsafe {
        NLAppendChild(root, watched);
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
        // Watch two custom properties simultaneously on the same node: previously the first
        // `value_of` drained and freed `watched`, causing a UAF on the second `value_of`.
        nuc_node_watch_value(watched, b"--a".as_ptr().cast(), 3);
        nuc_node_watch_value(watched, b"--b".as_ptr().cast(), 3);
    }
    assert_eq!(nucss_engine::registry_sizes()[9], 1);

    destroy_elsewhere(watched);
    nuc_values_changed();

    assert_eq!(
        GONE.with(|g| std::mem::take(&mut *g.borrow_mut())),
        vec![(watched_addr, true)],
        "expected exactly one gone=true notification with no UAF"
    );
    let sizes = nucss_engine::registry_sizes();
    assert_eq!(sizes[9], 0, "watched_nodes must be 0");
    assert_eq!(sizes[10], 0, "dirty watchers must be 0");

    nuc_set_node_values_listener(None);
    unsafe { NLDestroy(root) };
}

#[test]
fn watched_node_destroyed_elsewhere_during_solve_cycle_is_safe_and_notifies_on_apply() {
    GONE.with(|g| g.borrow_mut().clear());
    nuc_set_node_values_listener(Some(record_node_values));
    load(".a { --a: 10px; --b: 20px; width: var(--a); }");
    let root = node("a");
    let live = node("a");
    let doomed = node("a");
    let live_addr = live as usize;
    let doomed_addr = doomed as usize;
    unsafe {
        NLAppendChild(root, live);
        NLAppendChild(root, doomed);
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
        nuc_node_watch_value(live, b"--a".as_ptr().cast(), 3);
        nuc_node_watch_value(live, b"--b".as_ptr().cast(), 3);
        nuc_node_watch_value(doomed, b"--a".as_ptr().cast(), 3);
        nuc_node_watch_value(doomed, b"--b".as_ptr().cast(), 3);
    }
    GONE.with(|g| g.borrow_mut().clear());

    // Mutate both nodes, then run NLSolve: watchers must NOT flush inside NLSolve.
    unsafe {
        assert!(nuc_node_set_var(live, b"--a".as_ptr().cast(), 3, b"30px".as_ptr().cast(), 4));
        assert!(nuc_node_set_var(doomed, b"--a".as_ptr().cast(), 3, b"40px".as_ptr().cast(), 4));
        NLSolve(root, 100.0, 100.0);
    }
    assert!(
        GONE.with(|g| g.borrow().is_empty()),
        "watchers must not flush inside NLSolve"
    );

    // Destroy `doomed` on another thread between NLSolve and NLApplyLayout.
    destroy_elsewhere(doomed);
    unsafe { NLApplyLayout(root) };

    let events = GONE.with(|g| std::mem::take(&mut *g.borrow_mut()));
    assert!(events.contains(&(doomed_addr, true)), "expected gone=true for doomed: {events:?}");
    assert!(events.contains(&(live_addr, false)), "expected value change for live: {events:?}");
    assert!(
        !events.contains(&(doomed_addr, false)),
        "doomed node must not emit value change after destroy: {events:?}"
    );
    assert_eq!(nucss_engine::registry_sizes()[9], 1, "only live remains watched");
    assert_eq!(nucss_engine::registry_sizes()[10], 0, "no dirty watchers left");

    nuc_set_node_values_listener(None);
    unsafe {
        NLDestroy(live);
        NLDestroy(root);
    }
    assert_eq!(nucss_engine::registry_sizes()[9], 0);
}

#[test]
fn listener_destroying_sibling_mid_flush_has_no_uaf() {
    thread_local! {
        static TARGET: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        static TRIGGER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
    unsafe extern "C" fn kill_sibling_on_first_event(
        n: *mut Node,
        _name: *const std::ffi::c_char,
        _len: usize,
        gone: bool,
    ) {
        let addr = n as usize;
        GONE.with(|g| g.borrow_mut().push((addr, gone)));
        if !gone && addr == TRIGGER.with(std::cell::Cell::get) {
            let victim = TARGET.with(|t| t.replace(0));
            if victim != 0 {
                destroy_elsewhere(victim as *mut Node);
            }
        }
    }

    GONE.with(|g| g.borrow_mut().clear());
    nuc_set_node_values_listener(Some(kill_sibling_on_first_event));
    load(".a { --a: 10px; --b: 20px; }");
    let root = node("a");
    let first = node("a");
    let second = node("a");
    unsafe {
        NLAppendChild(root, first);
        NLAppendChild(root, second);
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
        nuc_node_watch_value(first, b"--a".as_ptr().cast(), 3);
        nuc_node_watch_value(first, b"--b".as_ptr().cast(), 3);
        nuc_node_watch_value(second, b"--a".as_ptr().cast(), 3);
        nuc_node_watch_value(second, b"--b".as_ptr().cast(), 3);
    }
    GONE.with(|g| g.borrow_mut().clear());
    TRIGGER.with(|t| t.set(first as usize));
    TARGET.with(|t| t.set(second as usize));

    // Both nodes are dirty in the same flush_watchers pass; whichever runs first triggers an
    // off-thread destroy of the other mid-flush (or if `second` ran first, we trigger on `second` too).
    unsafe {
        assert!(nuc_node_set_var(first, b"--a".as_ptr().cast(), 3, b"30px".as_ptr().cast(), 4));
        assert!(nuc_node_set_var(first, b"--b".as_ptr().cast(), 3, b"31px".as_ptr().cast(), 4));
        assert!(nuc_node_set_var(second, b"--a".as_ptr().cast(), 3, b"40px".as_ptr().cast(), 4));
        assert!(nuc_node_set_var(second, b"--b".as_ptr().cast(), 3, b"41px".as_ptr().cast(), 4));
        NLSolve(root, 100.0, 100.0);
        NLApplyLayout(root);
        // Drain any remaining off-thread destroy (in case `second` iterated before `first`).
        nuc_values_changed();
    }

    let events = GONE.with(|g| std::mem::take(&mut *g.borrow_mut()));
    assert!(events.contains(&(first as usize, false)));
    assert!(events.contains(&(second as usize, true)));
    assert_eq!(nucss_engine::registry_sizes()[9], 1);

    nuc_set_node_values_listener(None);
    unsafe {
        NLDestroy(first);
        NLDestroy(root);
    }
    assert_eq!(nucss_engine::registry_sizes()[9], 0);
}
