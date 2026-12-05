//! The C functions of motion (CSS transitions and animations), declared in
//! `include/nucss_engine.h`: the host's animator, the tick it drives, reduced motion,
//! and which motion events a node listens to. Called on the UI thread, like the rest.

#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void};

use crate::css;
use crate::motion::{self, Animator, MotionHook};
use crate::node::Node;

type Now = unsafe extern "C" fn() -> f64;
type Schedule = unsafe extern "C" fn(u8, f64);
type Event = unsafe extern "C" fn(*mut Node, u8, *const c_char, usize, f64);

fn animator(
    now: Option<Now>,
    motion: Option<MotionHook>,
    schedule: Option<Schedule>,
    event: Option<Event>,
) -> Option<Animator> {
    match (now, motion, schedule) {
        (Some(now), Some(motion), Some(schedule)) => Some(Animator {
            now,
            motion,
            schedule,
            event,
        }),
        _ => None,
    }
}

/// Registers the host's animator, for a host whose painter is `nuc_set_painter`'s:
/// `now()` gives seconds on a monotonic clock; `motion(owner, records, length)` gets a node's
/// motion records (`css-motion`'s wire) for the view that owns the node, immediately before
/// the paint batch they belong to; `schedule(mode, delay)` asks for `nuc_motion_tick` (0 no
/// longer, 1 every display frame, 2 once in `delay` seconds); `event(node, kind, name, length,
/// elapsed)` gets the motion events of nodes that listen (may be NULL). A NULL `now`, `motion`
/// or `schedule` removes the animator. Without one nothing animates: every change is plain
/// paint.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_animator(
    now: Option<Now>,
    motion: Option<unsafe extern "C" fn(*mut c_void, *const u8, usize)>,
    schedule: Option<Schedule>,
    event: Option<Event>,
) {
    motion::set_animator(animator(
        now,
        motion.map(MotionHook::Owner),
        schedule,
        event,
    ));
}

/// [`nuc_set_animator`] for a host whose painter is `nuc_set_node_painter`'s: `motion(node,
/// records, length)` gets the node and returns whether it found the node's view; `false`
/// keeps the records, with the paint they belong to, for the next solve.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_node_animator(
    now: Option<Now>,
    motion: Option<unsafe extern "C" fn(*mut Node, *const u8, usize) -> bool>,
    schedule: Option<Schedule>,
    event: Option<Event>,
) {
    motion::set_animator(animator(now, motion.map(MotionHook::Node), schedule, event));
}

/// The tick the animator's `schedule` asked for: `now` is the time of the frame being drawn
/// (or of the timer), on the clock of the animator's `now()`.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_motion_tick(now: f64) {
    crate::trace::span!(crate::trace::Phase::MotionTick);
    // SAFETY: on the UI thread, outside a layout (the contract of every function here).
    unsafe { motion::tick(now) };
}

/// `prefers-reduced-motion`: the user asked the system for less motion. Lays out again when
/// a media condition changed.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_reduced_motion(reduce: bool) {
    if css::set_reduced_motion(reduce) {
        // SAFETY: on the UI thread, outside a layout (the contract of every function here).
        unsafe { css::relayout() };
        crate::values::changed();
    }
}

/// Sets the function that receives motion events (`transitionend`, `animationiteration`…) of
/// the nodes that listen, whatever animator is registered: the package's JS layer has one for
/// every platform. NULL removes it. Events are sent from `nuc_motion_tick`, never from inside
/// a layout.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_motion_listener(event: Option<Event>) {
    css::ENGINE.with(|e| e.borrow_mut().motion.listener = event);
}

/// Says which motion events (`NUCMotionEvent` bits) a node's component listens to; 0, the
/// default, costs nothing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_motion_events(n: *mut Node, mask: u8) {
    if n.is_null() {
        return;
    }
    // SAFETY: the caller's contract (a live node on the UI thread).
    unsafe { motion::set_events(n, mask) };
}
