//! A node destroyed on another thread than the one that made it. NitroUI destroys a view's layout
//! node in the node's `deinit` (`LayoutNode.swift`), wherever the view is released: with Hermes,
//! often on its garbage collector's thread (seen in NitroUI's example app on NitroUI
//! `15814d51d052`: 49 of 50 destroys of a test run). The engine's state is the creating thread's;
//! such a destroy waits for that thread's next call, which forgets the node and frees it.

use std::ffi::c_void;

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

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
