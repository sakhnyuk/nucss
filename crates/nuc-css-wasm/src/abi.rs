//! The module's boundary: byte buffers in its own memory.
//!
//! Exports:
//! - `nuc_abi_version() -> u32`: [`ABI_VERSION`]; the plugin refuses a module built for another.
//! - `nuc_alloc(len) -> ptr`, `nuc_free(ptr, len)`: a buffer of the module's memory.
//! - `nuc_answer(ptr, len) -> ptr`: takes a request (`wire`), returns `u32` length + the response; the caller
//!   frees both buffers.
//!
//! Imports (module `nuc`), called while `nuc_answer` runs, each returning a buffer the host took with `nuc_alloc`
//! (freed here) that starts with the `u32` length of what follows:
//! - `locate(importer, importer_len, url, url_len) -> ptr`: the name of the file an `@import` names, or 0.
//! - `load(name, name_len) -> ptr`: a `u8` status (0 = read, 1 = not read), then the file's text or the reason.
//! - `load_bytes(name, name_len) -> ptr`: an image file's bytes (for its size), or 0 when it can't be read.
//!
//! A panic aborts (the workspace's release profile): the host sees a trap and makes a new instance.

use std::alloc::{Layout, alloc, dealloc};

/// Changes with any change of the exports, the imports or `wire`.
const ABI_VERSION: u32 = 3;

#[link(wasm_import_module = "nuc")]
unsafe extern "C" {
    fn locate(importer: *const u8, importer_len: usize, url: *const u8, url_len: usize) -> *mut u8;
    fn load(name: *const u8, name_len: usize) -> *mut u8;
    fn load_bytes(name: *const u8, name_len: usize) -> *mut u8;
}

fn layout(len: usize) -> Layout {
    // One byte at least: a zero-sized allocation has no address to hand out.
    Layout::from_size_align(len.max(1), 1).expect("a byte buffer's layout")
}

#[unsafe(no_mangle)]
pub extern "C" fn nuc_abi_version() -> u32 {
    ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn nuc_alloc(len: usize) -> *mut u8 {
    // SAFETY: the layout has a non-zero size.
    unsafe { alloc(layout(len)) }
}

/// # Safety
/// `ptr` came from `nuc_alloc(len)` (or is what `nuc_answer` returned, with its whole length) and is not used
/// again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        // SAFETY: by the contract above, the buffer was allocated with this layout.
        unsafe { dealloc(ptr, layout(len)) }
    }
}

/// Takes over a buffer the host returned: `u32` length, then that many bytes. Frees it.
fn take(ptr: *mut u8) -> Option<Vec<u8>> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: the host wrote the length and the bytes into a buffer of `4 + len` bytes it took with `nuc_alloc`.
    unsafe {
        let len = u32::from_le_bytes(*ptr.cast::<[u8; 4]>()) as usize;
        let bytes = std::slice::from_raw_parts(ptr.add(4), len).to_vec();
        dealloc(ptr, layout(4 + len));
        Some(bytes)
    }
}

/// # Safety
/// `ptr..ptr + len` is a request the host wrote into a buffer from `nuc_alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_answer(ptr: *const u8, len: usize) -> *mut u8 {
    // SAFETY: by the contract above.
    let request = unsafe { std::slice::from_raw_parts(ptr, len) };
    let mut find = |importer: &str, url: &str| {
        // SAFETY: the host reads the two strings during the call and returns a buffer as `take` expects.
        let found = unsafe { locate(importer.as_ptr(), importer.len(), url.as_ptr(), url.len()) };
        take(found).and_then(|b| String::from_utf8(b).ok())
    };
    let mut read = |_root: usize, name: &str| {
        // SAFETY: as above.
        let bytes = take(unsafe { load(name.as_ptr(), name.len()) })
            .ok_or_else(|| "the build gave no answer".to_owned())?;
        let (status, rest) = bytes
            .split_first()
            .ok_or("the build gave an empty answer")?;
        let text =
            String::from_utf8(rest.to_vec()).map_err(|_| "the file is not UTF-8".to_owned())?;
        if *status == 0 { Ok(text) } else { Err(text) }
    };
    let mut bytes = |name: &str| {
        // SAFETY: as above.
        take(unsafe { load_bytes(name.as_ptr(), name.len()) })
    };
    let response = crate::wire::answer(request, &mut find, &mut read, &mut bytes);
    let out = nuc_alloc(4 + response.len());
    // SAFETY: `out` has room for the length and the response.
    unsafe {
        out.cast::<[u8; 4]>()
            .write((response.len() as u32).to_le_bytes());
        std::ptr::copy_nonoverlapping(response.as_ptr(), out.add(4), response.len());
    }
    out
}
