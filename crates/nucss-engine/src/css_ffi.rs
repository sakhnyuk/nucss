//! nucss's own C functions, beside NitroUI's provider contract: what CSS needs to know
//! of a node (its element, `className` and states) and of the app (its stylesheet and
//! environment). Declared in `include/nucss_engine.h`; called by the package's native
//! module on the UI thread, like the contract's functions.

#![allow(clippy::missing_safety_doc)]

use std::ffi::c_char;

use css_schema::catalog::component;

use crate::css;
use crate::node::{self, Node};

/// The elements of `NUCElement` (the header), as the compiler's type selectors name them.
/// `NUCElement` 6: a scroll view's content view, CSS's anonymous box of a scroll container.
const SCROLL_CONTENT: u16 = 6;
/// `NUCElement` 7: a styled run inside a text (a nested text): CSS's `Text` element, an inline box (`crate::runs`).
const TEXT_RUN: u16 = 7;

fn element(code: u16) -> Option<css_schema::ComponentId> {
    match code {
        1 => Some(component::BOX),
        2 => Some(component::TEXT),
        3 => Some(component::SCROLL),
        4 => Some(component::IMAGE),
        5 => Some(component::TEXT_FIELD),
        _ => None,
    }
}

/// Marks a node, and what can see it, for a new style; layout follows when the style changes.
unsafe fn changed(n: *mut Node) {
    // SAFETY: the caller's contract (a live node on the UI thread).
    unsafe {
        css::kind_changed(n);
        css::classes_changed(n);
    }
}

/// Loads the app's stylesheet: the bytes `nuc-css` writes. 0 on success, -1 if the bytes are
/// not a stylesheet. Every node is styled again at the next layout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_set_stylesheet(bytes: *const u8, len: usize) -> i32 {
    if bytes.is_null() {
        return -1;
    }
    // SAFETY: the caller gives `len` readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };
    match css::set_stylesheet(bytes) {
        Ok(()) => {
            // SAFETY: on the UI thread, outside a layout (the contract of every function here).
            unsafe { css::relayout() };
            crate::values::changed();
            0
        }
        Err(_) => -1,
    }
}

/// Sets the color scheme: `prefers-color-scheme` and `light-dark()`.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_dark(dark: bool) {
    if css::set_dark(dark) {
        // SAFETY: on the UI thread, outside a layout.
        unsafe { css::relayout() };
        crate::values::changed();
    }
}

/// Sets the window: its size in points, the user's text scale (`rem` is 16 pt times it) and its
/// safe area insets (`env(safe-area-inset-*)`). The color scheme stays as it is. Lays out again
/// when anything changed.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_window(
    width: f32,
    height: f32,
    text_scale: f32,
    safe_top: f32,
    safe_right: f32,
    safe_bottom: f32,
    safe_left: f32,
) {
    let scale = if text_scale.is_finite() && text_scale > 0.0 {
        text_scale
    } else {
        1.0
    };
    // Read only when JS listens: with no listener a resize pays one flag.
    let before = crate::values::listening().then(css::window_key);
    if css::set_window(
        width,
        height,
        scale,
        [safe_top, safe_right, safe_bottom, safe_left],
    ) {
        // SAFETY: on the UI thread, outside a layout.
        unsafe { css::relayout() };
    }
    // A value JS reads may be a length in `vw` or `rem` even when no style reads them.
    if before.is_some_and(|b| css::window_key() != b) {
        crate::values::changed();
    }
}

/// Registers the native painter: `paint(owner, records, length)` gets a node's changed visual
/// properties (records of `css-paint`'s format) for the view that owns the node (the context it
/// gave `NLSetFrameCallback`); `resized(owner)` says a painted view got a new size;
/// `text_changed(owner)` says a painted text's view built its text again (it marked its node
/// dirty), so its CSS text styles go back over it before the next measurement.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_painter(
    paint: Option<unsafe extern "C" fn(*mut std::ffi::c_void, *const u8, usize)>,
    resized: Option<unsafe extern "C" fn(*mut std::ffi::c_void)>,
    text_changed: Option<unsafe extern "C" fn(*mut std::ffi::c_void)>,
) {
    let painter = match (paint, resized, text_changed) {
        (Some(paint), Some(resized), Some(text_changed)) => Some(css::Painter {
            paint,
            paint_batch: None,
            resized,
            text_changed,
            by_node: None,
        }),
        _ => None,
    };
    css::set_painter(painter);
}

/// Registers the native painter addressed by node rather than by owner, for a host whose frame
/// owner is not the view (NitroUI on Android binds its own C++ object): `paint(node, records,
/// length)` returns whether it found the node's view (`false` keeps the changes for the next
/// solve); `resized(node)` and `text_changed(node)` as in [`nuc_set_painter`]. Replaces a painter
/// registered with either function; any NULL hook removes it.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_node_painter(
    paint: Option<unsafe extern "C" fn(*mut Node, *const u8, usize) -> bool>,
    resized: Option<unsafe extern "C" fn(*mut Node)>,
    text_changed: Option<unsafe extern "C" fn(*mut Node)>,
) {
    let painter = match (paint, resized, text_changed) {
        (Some(paint), Some(resized), Some(text_changed)) => Some(css::Painter {
            paint: unused_owner_paint,
            paint_batch: None,
            resized: unused_owner_hook,
            text_changed: unused_owner_hook,
            by_node: Some(css::NodePainter {
                paint,
                paint_batch: None,
                resized,
                text_changed,
            }),
        }),
        _ => None,
    };
    css::set_painter(painter);
}

pub use crate::css::NUCPaintItem;

/// Registers an optional zero-copy batch paint hook for an owner-addressed painter
/// (`nuc_set_painter`). Passing NULL disables batching and falls back to per-node hooks.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_paint_batch(
    paint_batch: Option<unsafe extern "C" fn(*const NUCPaintItem, usize)>,
) {
    css::set_paint_batch(paint_batch);
}

/// Registers an optional zero-copy batch paint hook for a node-addressed painter
/// (`nuc_set_node_painter`). Passing NULL disables batching and falls back to per-node hooks.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_node_paint_batch(
    paint_batch: Option<
        unsafe extern "C" fn(*const NUCPaintItem, usize, *mut u32, usize) -> usize,
    >,
) {
    css::set_node_paint_batch(paint_batch);
}

/// The owner hooks of a painter addressed by node: never called.
unsafe extern "C" fn unused_owner_paint(_: *mut std::ffi::c_void, _: *const u8, _: usize) {}
unsafe extern "C" fn unused_owner_hook(_: *mut std::ffi::c_void) {}

/// Registers the host's state tracker addressed by frame owner (iOS): called outside a layout
/// when a View matches `:active` or `:hover` rules and has not been tracked yet. Returns `false`
/// when the host view is not available yet, keeping the node queued until `nuc_deliver_held` or
/// the next solve. NULL removes it.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_state_tracker(
    track: Option<unsafe extern "C" fn(*mut std::ffi::c_void, *mut Node, u8) -> bool>,
) {
    css::set_state_tracker(track.map(css::StateTracker::Owner));
}

/// Registers the host's state tracker addressed by node (Android): returns `false` when the view
/// is not registered yet, keeping the node queued until `nuc_deliver_held` or the next solve.
/// NULL removes it.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_node_state_tracker(
    track: Option<unsafe extern "C" fn(*mut Node, u8) -> bool>,
) {
    css::set_state_tracker(track.map(css::StateTracker::Node));
}

/// Sets or removes an inline custom property (`--*`, case-sensitive) on `n` (including
/// `nuc_document_root()`). NULL or `value_len == 0` removes it. Returns `false` if `name` does
/// not start with `--` or `value` is not valid CSS value syntax.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_var(
    n: *mut Node,
    name: *const c_char,
    name_len: usize,
    value: *const c_char,
    value_len: usize,
) -> bool {
    if n.is_null() || name.is_null() || name_len == 0 {
        return false;
    }
    // SAFETY: the caller gives `name_len` readable bytes.
    let Ok(name) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(name.cast::<u8>(), name_len) }) else {
        return false;
    };
    let val = if value.is_null() || value_len == 0 {
        None
    } else {
        // SAFETY: the caller gives `value_len` readable bytes.
        match std::str::from_utf8(unsafe { std::slice::from_raw_parts(value.cast::<u8>(), value_len) }) {
            Ok(s) => Some(s),
            Err(_) => return false,
        }
    };
    // SAFETY: the caller's contract (a live node on the UI thread).
    unsafe { css::set_inline_var(n, name, val) }
}

/// Every state bit (`NUCState`) the stylesheet's selectors name anywhere: a view needs native
/// observers only for these.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_stylesheet_states() -> u8 {
    host_bits(css::sheet_states())
}

/// The state bits (`NUCState`) rules can read on a node with its element and classes now: its
/// view needs native observers for these only (`.btn:active` on a `.btn`, `.group:hover .x` on a
/// `.group`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_states(n: *mut Node) -> u8 {
    if n.is_null() {
        return 0;
    }
    // SAFETY: the caller's contract (a live node on the UI thread).
    host_bits(unsafe { css::node_states(n) })
}

/// The state bits a host switches (`NUCState`), of the engine's.
fn host_bits(states: u16) -> u8 {
    u8::try_from(states & css_schema::State::HOST).unwrap_or(0)
}

/// Lays out every root again: after a change made outside a React commit (a class set from a
/// layout effect), which NitroUI's renderer would not lay out.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_relayout() {
    // SAFETY: on the UI thread, outside a layout.
    unsafe { css::relayout() };
}

/// Hands the painter, now, the paint it found no view for (`nuc_set_node_painter`'s `paint` returned `false`): a host
/// that knows such a view may be in a window now (a list's cell laid out ahead of a scroll, attached later with
/// nothing to solve) asks for it instead of waiting for the next solve. A node still without a view keeps its paint.
/// Nothing is laid out.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_deliver_held() {
    // SAFETY: on the UI thread, outside a layout.
    unsafe { css::deliver_held() };
}

/// A host's word that the fonts a family name resolves to changed after texts were styled: a
/// face of the stylesheet's `@font-face` rules was registered late (a hot update, a stylesheet
/// reached only through `import()`), or a font file was replaced. Every painted text of a
/// laid-out tree gets its text styles again (the painter's `text_changed`), is measured again, and
/// every root is laid out. Nothing when no painted text is laid out yet.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_fonts_changed() {
    // SAFETY: on the UI thread, outside a layout.
    unsafe { css::fonts_changed() };
}

/// Sets what `@media`, viewport units, `rem` and `env(safe-area-inset-*)` read: the window's
/// size in points, the color scheme, the user's text scale (1 is the default size) and the
/// safe area insets. Until it is called, a solve's viewport stands in for the size.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_environment(
    width: f32,
    height: f32,
    dark: bool,
    text_scale: f32,
    safe_top: f32,
    safe_right: f32,
    safe_bottom: f32,
    safe_left: f32,
) {
    let scale = if text_scale.is_finite() && text_scale > 0.0 {
        text_scale
    } else {
        1.0
    };
    css::set_environment(&css::Environment {
        width,
        height,
        dark,
        text_scale: scale,
        safe_area: [safe_top, safe_right, safe_bottom, safe_left],
    });
    // SAFETY: on the UI thread, outside a layout.
    unsafe { css::relayout() };
    crate::values::changed();
}

/// Sets the element a node is: `NUCElement` (0 is none: one of NitroUI's own components).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_element(n: *mut Node, element_code: u16) {
    if n.is_null() {
        return;
    }
    let run = element_code == TEXT_RUN;
    let e = if run { Some(component::TEXT) } else { element(element_code) };
    let anonymous = element_code == SCROLL_CONTENT;
    if e.is_some() || anonymous {
        css::ensure_sheet();
    }
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    let was_css = node.follows_css();
    let attached = !node.parent.is_null();
    let css = &mut node.css;
    if css.element != e || css.anonymous() != anonymous || css.run() != run {
        css.element = e;
        css.set_anonymous(anonymous);
        if css.run() != run {
            // A run is styled as any element and has no view: never painted, never animated.
            css.set(node::CssNode::RUN, run);
            css.set(node::CssNode::VALUES_ONLY, run);
        }
        let is_css = node.follows_css();
        if attached && was_css != is_css {
            if is_css {
                node::dec_non_css_attached();
            } else {
                node::inc_non_css_attached();
            }
            // Invalidate ancestors' layout caches so `parent.fit` is recomputed on the next solve.
            // SAFETY: as above.
            unsafe { node::mark_dirty(n) };
        }
        // SAFETY: as above.
        unsafe { changed(n) };
    }
}

/// Sets a node's `className`: UTF-8, `len` bytes, classes separated by white space.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_class_name(n: *mut Node, text: *const c_char, len: usize) {
    if n.is_null() {
        return;
    }
    let bytes = if text.is_null() || len == 0 {
        &[][..]
    } else {
        // SAFETY: the caller gives `len` readable bytes.
        unsafe { std::slice::from_raw_parts(text.cast::<u8>(), len) }
    };
    let new_id = css::intern_classes(bytes);
    // SAFETY: the caller's contract.
    let css = &mut unsafe { node::at(n) }.css;
    if css.class_list == new_id {
        css::release_classes(new_id);
        return;
    }
    let old_id = std::mem::replace(&mut css.class_list, new_id);
    // SAFETY: as above; `old_id` remains alive until released below.
    unsafe {
        css::kind_changed(n);
        if css::is_document_root(n) {
            css::document_changed();
        } else {
            css::classes_changed_from(n, &old_id);
        }
    }
    css::release_classes(old_id);
}

/// Sets a node's states: `NUCState` bits a host switches (pressed, focused, checked, hover). The
/// others (disabled, enabled, read-write, focus-within) are the engine's: from `nuc_node_set_flags`
/// and the tree; given here they are ignored.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_states(n: *mut Node, states: u8) {
    if n.is_null() {
        return;
    }
    let states = states & host_bits(css_schema::State::HOST);
    // SAFETY: the caller's contract.
    let node_css = &mut unsafe { node::at(n) }.css;
    let flipped = node_css.states ^ states;
    if flipped == 0 {
        return;
    }
    node_css.states = states;
    // SAFETY: as above.
    unsafe {
        css::states_changed(n, u16::from(flipped));
        if u16::from(flipped) & css_schema::State::FOCUSED != 0 {
            css::focus_changed(n);
        }
    }
}

/// Sets a node's flags (`NUCFlag`), from its component's props: `NUCFlagControl` (it takes
/// `disabled`: `:enabled` / `:disabled` apply), `NUCFlagDisabled`, `NUCFlagReadOnly` (a text field's
/// `readOnly`), `NUCFlagInert`. They decide the states `:disabled`, `:enabled`, `:read-write`,
/// `:read-only` and the attributes `[disabled]`, `[readonly]`, `[inert]`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_flags(n: *mut Node, flags: u8) {
    if n.is_null() {
        return;
    }
    // SAFETY: the caller's contract.
    let css = &mut unsafe { node::at(n) }.css;
    let old = css.flags;
    if old == flags {
        return;
    }
    css.flags = flags;
    // SAFETY: as above.
    unsafe { css::flags_changed(n, old) };
}

/// Sets one of a node's attributes: `name` (`name_len` bytes of UTF-8, a `data-*`, `aria-*`,
/// `role`, or `dir` name; ASCII case doesn't matter) to `value` (`value_len` bytes of UTF-8); a
/// NULL `value` removes it. Other names are ignored: the other attributes CSS can read are the
/// node's flags and classes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_attribute(
    n: *mut Node,
    name: *const c_char,
    name_len: usize,
    value: *const c_char,
    value_len: usize,
) {
    if n.is_null() || name.is_null() {
        return;
    }
    // SAFETY: the caller gives `name_len` readable bytes, and `value_len` when `value` isn't NULL.
    let name = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(name.cast::<u8>(), name_len) })
        .to_ascii_lowercase();
    if !(name.starts_with("data-")
        || name.starts_with("aria-")
        || matches!(name.as_str(), "role" | "dir"))
    {
        return;
    }
    let value = (!value.is_null()).then(|| {
        // SAFETY: as above.
        let bytes = unsafe { std::slice::from_raw_parts(value.cast::<u8>(), value_len) };
        Box::<str>::from(String::from_utf8_lossy(bytes))
    });
    // SAFETY: the caller's contract.
    let css = &mut unsafe { node::at(n) }.css;
    // Removing an attribute from a node with no `RareCss` is a no-op: do not allocate `RareCss`.
    let (changed, names_changed, added_dir, removed_dir) = if value.is_none() {
        let Some(rare) = css.rare.as_deref_mut() else {
            return;
        };
        let list = &mut rare.attrs;
        let Some(i) = list.iter().position(|(k, _)| **k == *name) else {
            return;
        };
        list.swap_remove(i);
        if list.is_empty() {
            rare.attr_bloom = [0; 4];
        }
        (true, true, false, name == "dir")
    } else {
        let v = value.expect("checked is_some above");
        let rare = css.rare_mut();
        let list = &mut rare.attrs;
        let before = list.len();
        let at = list.iter().position(|(k, _)| **k == *name);
        let changed = match at {
            Some(i) if list[i].1 != v => {
                list[i].1 = v;
                true
            }
            Some(_) => false,
            None => {
                list.push((name.as_str().into(), v));
                true
            }
        };
        let names_changed = list.len() != before;
        let added_dir = name == "dir" && list.len() > before;
        (changed, names_changed, added_dir, false)
    };
    if added_dir {
        css::dir_attr_count(true);
    } else if removed_dir {
        css::dir_attr_count(false);
    }
    if names_changed {
        css::refresh_attr_bloom(css);
    }
    if changed {
        // SAFETY: as above.
        unsafe {
            if css::is_document_root(n) {
                css::document_changed();
            } else {
                css::attribute_changed(n, &name);
            }
        }
    }
}

/// Gives a measured node (a text) a way to tell its min-content width: the width of its widest
/// unbreakable run, which CSS keeps a text from shrinking below (`min-width: auto`) and which
/// NitroUI's measure contract can't ask for. `callback` gets `context`; NULL removes it, and the
/// node's min-content width is then taken as 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_min_content(
    n: *mut Node,
    context: *mut std::ffi::c_void,
    callback: Option<unsafe extern "C" fn(*mut std::ffi::c_void) -> f32>,
) {
    if n.is_null() {
        return;
    }
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    node.set_min_content_callback(callback.map(|callback| node::MinContent { callback, context }));
    // SAFETY: as above.
    unsafe { node::mark_dirty(n) };
}

/// Says which fields a node's `layout` prop object has: `style::field` bits. With it the prop
/// beats the node's CSS on exactly those fields, whatever their values; without it a value equal
/// to NitroUI's default counts as not set.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_inline_mask(n: *mut Node, mask: u64) {
    if n.is_null() {
        return;
    }
    // SAFETY: the caller's contract.
    let node_css = &mut unsafe { node::at(n) }.css;
    // The `display` code above the field bits stays (`nuc_node_set_display`).
    let shift = crate::style::field::INLINE_DISPLAY_SHIFT;
    let current = node_css.inline_mask();
    let display = current.map_or(0, |m| m >> shift << shift);
    let mask = (mask & ((1u64 << shift) - 1)) | display;
    if current != Some(mask) {
        node_css.set_inline_mask(Some(mask));
        // SAFETY: as above.
        unsafe { css::mark(n, false) };
    }
}

/// The document root: the web's `document.documentElement`. Its classes and `data-*` / `aria-*`
/// attributes are set with the node calls (`nuc_node_set_class_name`, `nuc_node_set_attribute`);
/// `:root` matches it alone, every tree's root is its child for selectors and inheritance, and the
/// values JS reads are its. A change of its classes or attributes styles and lays out every tree
/// again. Made with the first stylesheet (an empty one if none was loaded).
#[unsafe(no_mangle)]
pub extern "C" fn nuc_document_root() -> *mut Node {
    css::ensure_sheet();
    css::document_root()
}

/// Sets the `display` of a node's `layout` prop (nucss's components; NitroUI's prop has no
/// `display`): 0 not set, 1 `block`, 2 `flex`, 3 `grid`, 4 `none`. An inline style: it beats the
/// node's CSS but an `!important` declaration.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_display(n: *mut Node, display: u8) {
    if n.is_null() {
        return;
    }
    let shift = crate::style::field::INLINE_DISPLAY_SHIFT;
    let code = u64::from(if display <= 4 { display } else { 0 });
    // SAFETY: the caller's contract.
    let node_css = &mut unsafe { node::at(n) }.css;
    let current = node_css.inline_mask();
    let fields = current.map_or(0, |m| m & ((1u64 << shift) - 1));
    let mask = fields | (code << shift);
    let next = (current.is_some() || code != 0).then_some(mask);
    if current != next {
        node_css.set_inline_mask(next);
        // SAFETY: as above.
        unsafe { css::mark(n, false) };
    }
}

/// Switches one state bit of a node (`NUCState`), as a native observer of touches, pointer or
/// focus sees it, and lays out the node's tree again: the renderer doesn't know of the change. Several sources
/// can own different bits of one node without knowing of each other.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_state(n: *mut Node, bit: u8, on: bool) {
    if n.is_null() {
        return;
    }
    // SAFETY: the caller's contract.
    let current = unsafe { node::at(n) }.css.states;
    let next = if on { current | bit } else { current & !bit };
    if next == current {
        return;
    }
    // SAFETY: as above.
    unsafe {
        nuc_node_set_states(n, next);
        css::relayout_root_of(n, false);
    }
}

/// Says which visual properties a node's `style` prop (or a text's own props: `color`,
/// `fontSize`…) sets, as CSS property names separated by commas or white space
/// (`background-color, opacity`). Those beat the node's CSS: the engine doesn't paint them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_inline_paint(n: *mut Node, names: *const c_char, len: usize) {
    if n.is_null() {
        return;
    }
    let mut props: Vec<css_schema::StyleProp> = if names.is_null() || len == 0 {
        Vec::new()
    } else {
        // SAFETY: the caller gives `len` readable bytes.
        let bytes = unsafe { std::slice::from_raw_parts(names.cast::<u8>(), len) };
        String::from_utf8_lossy(bytes)
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter_map(css_schema::StyleProp::from_name)
            .collect()
    };
    props.sort_by_key(|p| p.code());
    props.dedup();
    // SAFETY: the caller's contract.
    let node_css = &mut unsafe { node::at(n) }.css;
    if node_css.set_inline_paint(props) {
        // SAFETY: as above.
        unsafe { css::mark(n, false) };
    }
}

/// The platform the engine is built for (`@media (platform: …)`).
pub use crate::css::target_platform;

/// For tests, not part of the C ABI: the platform `@media (platform: …)` reads, so that a
/// stylesheet's Android and iOS rules can be tried on the machine the tests run on. An app's
/// engine answers for the platform it is built for and has no way to say otherwise.
pub fn set_platform_for_tests(platform: css_schema::Platform) {
    css::set_platform(platform);
}

/// A measured node's own measure function (its view's) under the given constraints, called directly: no
/// earlier measurement reused, nothing remembered. For tests of what a view's measure function gives (the
/// probe's canary of the text rule in `layout.rs`, docs/internals/TAFFY-PERF.md); false for a node without one.
///
/// # Safety
///
/// `n` is a live node on this thread (or null); the call is outside a layout; the outputs are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_measure(
    n: *mut Node,
    width: f32,
    width_mode: i32,
    height: f32,
    height_mode: i32,
    out_width: *mut f32,
    out_height: *mut f32,
) -> bool {
    if n.is_null() || out_width.is_null() || out_height.is_null() {
        return false;
    }
    // SAFETY: the caller's contract.
    let Some(m) = unsafe { node::at(n) }.measure_callback() else {
        return false;
    };
    // SAFETY: the view gave this callback and context for exactly this call; the outputs are the caller's.
    unsafe {
        let size = (m.callback)(m.context, width, width_mode, height, height_mode);
        *out_width = size.width;
        *out_height = size.height;
    }
    true
}

/// The keys of the stylesheet's image table, in table order (the index a layer's image has), each
/// ended by a 0 byte, written into `out` (at most `capacity` bytes). Returns the bytes the whole
/// list takes: call again with a larger buffer when it is more than `capacity`.
///
/// # Safety
///
/// `out` is valid for `capacity` bytes, or `capacity` is 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_image_keys(out: *mut u8, capacity: usize) -> usize {
    let mut all = Vec::new();
    for k in css::image_keys() {
        all.extend_from_slice(k.as_bytes());
        all.push(0);
    }
    if !out.is_null() && all.len() <= capacity {
        // SAFETY: the caller's contract.
        unsafe { std::ptr::copy_nonoverlapping(all.as_ptr(), out, all.len()) };
    }
    all.len()
}
