//! The values JS reads (docs/JS-VALUES.md; the logic is `crate::values`). Declared in
//! `include/nucss_engine.h`; called by the package's native module on the UI thread,
//! outside a layout.

#![allow(clippy::missing_safety_doc)]

use std::cell::RefCell;
use std::ffi::c_char;

use crate::values::{self, Value};
use crate::css;

thread_local! {
    /// The text of the last `nuc_root_value` that gave text: valid until the next call.
    static TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// What `nuc_root_value` found.
pub const NUC_VALUE_NONE: i32 = 0;
pub const NUC_VALUE_COLOR: i32 = 1;
pub const NUC_VALUE_NUMBER: i32 = 2;
pub const NUC_VALUE_TEXT: i32 = 3;

/// The document root's value of the custom property `name` (UTF-8, `length` bytes), typed:
/// - `NUC_VALUE_COLOR`: `*rgba` is the color, `0xRRGGBBAA` sRGB (a role resolved now by the host);
/// - `NUC_VALUE_NUMBER`: `*number` is a `<number>`, or a `<length>` in points;
/// - `NUC_VALUE_TEXT`: `*text` is the computed value as CSS text, NUL-terminated, `*text_length`
///   bytes without the NUL, valid until the next call;
/// - `NUC_VALUE_NONE`: it has no value, or no stylesheet is loaded.
///
/// Out pointers may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_root_value(
    name: *const c_char,
    length: usize,
    rgba: *mut u32,
    number: *mut f64,
    text: *mut *const c_char,
    text_length: *mut usize,
) -> i32 {
    let name = if name.is_null() || length == 0 {
        String::new()
    } else {
        // SAFETY: the caller gives `length` readable bytes.
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(name.cast::<u8>(), length) }).into_owned()
    };
    // SAFETY: on the UI thread, outside a layout (the contract of every function here).
    match unsafe { values::value(&name) } {
        None => NUC_VALUE_NONE,
        Some(Value::Color(c)) => {
            if !rgba.is_null() {
                // SAFETY: the caller gives a writable `uint32_t`.
                unsafe { *rgba = c };
            }
            NUC_VALUE_COLOR
        }
        Some(Value::Number(v)) => {
            if !number.is_null() {
                // SAFETY: the caller gives a writable `double`.
                unsafe { *number = f64::from(v) };
            }
            NUC_VALUE_NUMBER
        }
        Some(Value::Text(s)) => {
            TEXT.with(|t| {
                let mut t = t.borrow_mut();
                t.clear();
                t.extend_from_slice(s.as_bytes());
                t.push(0);
                if !text.is_null() {
                    // SAFETY: the caller gives a writable pointer.
                    unsafe { *text = t.as_ptr().cast() };
                }
                if !text_length.is_null() {
                    // SAFETY: the caller gives a writable `size_t`.
                    unsafe { *text_length = s.len() };
                }
            });
            NUC_VALUE_TEXT
        }
    }
}

/// `prefers-color-scheme: dark` as the engine has it.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_dark() -> bool {
    css::dark()
}

/// The function the engine calls when the values JS reads may have changed (the stylesheet, the
/// environment, or a host's `nuc_values_changed`): after the change, outside any layout, with no
/// engine state borrowed. NULL removes it.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_values_listener(listener: Option<unsafe extern "C" fn()>) {
    values::set_listener(listener);
}

/// A host's word that what a role resolves to changed without the engine knowing (iOS: the
/// contrast setting, the tint; Android: a configuration change with new dynamic colors).
#[unsafe(no_mangle)]
pub extern "C" fn nuc_values_changed() {
    values::changed();
}

/// The host's color resolver: `resolve(value, length, dark)` returns `0xRRGGBBAA` for a
/// `css-paint` color value on the wire (a role, an expression of one, a color per appearance)
/// under the current traits with the scheme `dark`. NULL removes it.
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_color_resolver(resolve: Option<values::ColorResolver>) {
    values::set_color_resolver(resolve);
}

/// `prefers-contrast` (`css_schema::Contrast`: 0 no-preference, 1 more, 2 less; iOS: Increase
/// Contrast is `more`). Lays out again when a media condition changed with it; the values
/// listener is told of any change (a role resolves to another color).
#[unsafe(no_mangle)]
pub extern "C" fn nuc_set_contrast(contrast: u8) {
    let before = css::contrast();
    if css::set_contrast(css_schema::Contrast::from_code(contrast)) {
        // SAFETY: on the UI thread, outside a layout.
        unsafe { css::relayout() };
    }
    if css::contrast() != before {
        values::changed();
    }
}
