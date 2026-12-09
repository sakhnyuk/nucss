//! nucss's native engine: a NitroUI layout provider.
//!
//! Layout: the C functions of NitroUI's provider contract (`ffi`) over a tree of
//! nodes (`node`) laid out by Taffy (`layout`) and snapped and delivered as Yoga's provider does
//! (`apply`). A node no CSS styles follows the semantics of NitroUI's `layout` prop (`style`).

mod apply;
mod css;
pub mod css_ffi;
pub mod ffi;
mod intern;
mod layout;
mod motion;
pub mod motion_ffi;
mod motion_layout;
mod motion_metrics;
mod node;
mod runs;
pub mod runs_ffi;
mod stacking;
mod style;
mod values;
pub mod trace;
pub mod values_ffi;

pub use node::Node;

/// The sizes of the engine's registries of nodes on this thread (roots, containers, paint and
/// text queues, sibling indexes, motion's holding and animating nodes, state-tracker queue,
/// inline custom properties, watched nodes and dirty watchers): for tests.
#[doc(hidden)]
pub fn registry_sizes() -> [usize; 11] {
    css::registry_sizes()
}

/// How many live nodes carry a flag layout reads (`display: contents`, a containing block by `transform` or `filter`,
/// `nowrap`): while none does, layout reads no node's flags. For tests that check it goes back to 0.
#[doc(hidden)]
pub fn layout_flagged_nodes() -> u32 {
    node::flagged_count()
}

/// How many live texts have runs: while none has, layout asks for a node's children without reading its flags.
/// For tests that check it goes back to 0.
#[doc(hidden)]
pub fn texts_with_runs() -> u32 {
    node::runs_count()
}

/// How many live attached nodes do not follow CSS: while none does, layout skips Yoga's `fit_to_parent` and
/// `record_fit`. For tests that check it goes back to 0.
#[doc(hidden)]
pub fn non_css_attached_nodes() -> u32 {
    node::non_css_attached_count()
}

/// Number of live class-list slots in the engine's interner (including permanent empty slot 0): for tests.
#[doc(hidden)]
pub fn interned_class_lists() -> usize {
    css::interned_class_lists()
}

/// Number of nodes with pending paint entries in `Engine::paint_pending`: for tests.
#[doc(hidden)]
pub fn pending_paint_nodes() -> usize {
    css::pending_paint_nodes()
}

/// Whether `node.css.rare` is `None` (zero rare-CSS heap allocation): for tests and audits.
///
/// # Safety
///
/// `n` is live, on this thread.
#[doc(hidden)]
pub unsafe fn css_rare_is_none(n: *mut Node) -> bool {
    // SAFETY: the caller's contract.
    unsafe { node::at(n) }.css.rare.is_none()
}

/// The engine's version as a NUL-terminated string with static lifetime.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_engine_version() -> *const std::ffi::c_char {
    c"nucss-engine 0.0.0".as_ptr()
}

/// A node's computed custom properties as CSS text: for tests.
///
/// # Safety
///
/// `n` is live, on this thread.
#[doc(hidden)]
pub unsafe fn custom_properties_of(n: *mut Node) -> Vec<(String, String)> {
    // SAFETY: the caller's contract.
    unsafe { values::properties_of(n) }
}

/// The custom properties of the document root JS reads (`nuc_root_value`), as CSS text: for
/// tests.
///
/// # Safety
///
/// On the engine's thread, outside a layout.
#[doc(hidden)]
pub unsafe fn document_root_properties() -> Vec<(String, String)> {
    // SAFETY: the caller's contract.
    unsafe { values::doc_root() }.map_or_else(Vec::new, |n| unsafe { values::properties_of(n) })
}
