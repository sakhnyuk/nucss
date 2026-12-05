//! The C functions of styled runs inside a text (`crate::runs`): declared in `include/nucss_engine.h`, called
//! by the package on the UI thread, outside a layout.

#![allow(clippy::missing_safety_doc)]

use css_schema::Style as Decl;

use crate::node::Node;
use crate::runs;

/// A piece of a text's string that is inside a run: `[start, end)` in UTF-16 units, and the innermost run's node.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NUCPiece {
    pub start: u32,
    pub end: u32,
    pub run: *mut Node,
}

/// Says which pieces of a text's string are in which run (`count` pieces, in string order; the parts of the string
/// outside every run are left out). The text's class calls it whenever it assembled its string again; 0 pieces:
/// none of the string is in a run.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_text_set_pieces(n: *mut Node, pieces: *const NUCPiece, count: usize) {
    if n.is_null() {
        return;
    }
    let pieces: Vec<runs::Piece> = if pieces.is_null() || count == 0 {
        Vec::new()
    } else {
        // SAFETY: the caller gives `count` readable pieces.
        unsafe { std::slice::from_raw_parts(pieces, count) }
            .iter()
            .map(|p| runs::Piece { start: p.start, end: p.end, run: p.run })
            .collect()
    };
    // SAFETY: the caller's contract.
    unsafe { runs::set_pieces(n, &pieces) };
}

/// Says a text or a run can be pressed, with the id the press listener gets for it (never 0, never used for
/// another element); 0: it can't be pressed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_node_set_press(n: *mut Node, id: u32) {
    if n.is_null() {
        return;
    }
    // SAFETY: the caller's contract.
    unsafe { runs::set_press(n, id) };
    runs::tell_dead();
}

/// A run's inline style, from its component's props: `flags` says which of `rgba` (`NUCRunColor`, 0xRRGGBBAA),
/// `font_size` (`NUCRunFontSize`, pt) and `font_weight` (`NUCRunFontWeight`, 1–1000) are set. They beat the run's
/// CSS but an `!important` declaration; 0 removes them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_run_set_inline(n: *mut Node, flags: u8, rgba: u32, font_size: f32, font_weight: u16) {
    if n.is_null() {
        return;
    }
    let mut inline = Vec::new();
    if flags & 2 != 0 {
        let [r, g, b, a] = rgba.to_be_bytes();
        inline.push(Decl::Color(css_schema::Color::Rgba { r, g, b, a }));
    }
    if flags & 4 != 0 && font_size.is_finite() && font_size > 0.0 {
        inline.push(Decl::FontSize(css_schema::FontSize::Length(css_schema::Length::px(font_size))));
    }
    if flags & 8 != 0 {
        let weight = f32::from(font_weight).clamp(1.0, 1000.0);
        inline.push(Decl::FontWeight(css_schema::FontWeight::Number(weight)));
    }
    // SAFETY: the caller's contract.
    unsafe { runs::set_inline(n, inline) };
}

/// A touch on a text with runs: `utf16_offset` is the character under it in the text's string, -1 when it is on no
/// character; `phase` a `NUCTouchPhase`. The engine keeps `:active` on the runs around the character, and calls
/// the press listener when a press ends on an element that can be pressed. Returns whether a press is in progress
/// for something that can be pressed (for `NUCTouchUp`: whether one was completed).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_text_touch(n: *mut Node, utf16_offset: i32, phase: u8) -> bool {
    if n.is_null() {
        return false;
    }
    // SAFETY: the caller's contract.
    unsafe { runs::touch(n, utf16_offset, phase) }
}

/// Sets the function that receives presses: the pressed element's id (`nuc_node_set_press`) and `false`. It is also
/// called with an id and `true` once the element with that id is gone, so its handler can be forgotten: from the
/// next `nuc_node_set_press` or `nuc_text_touch`, never from inside a layout or a node's destruction. NULL removes
/// it.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_press_listener(listener: Option<runs::PressListener>) {
    runs::set_listener(listener);
}

/// How many entries the engine keeps for texts and runs on this thread (texts with pieces, inline styles, dropped
/// lists, press ids): for tests.
#[doc(hidden)]
pub fn run_registry_sizes() -> [usize; 4] {
    runs::sizes()
}
