//! C ABI entry points matching `include/nucss_rn.h`.
//! This is the ONLY module in `crates/nucss-rn` allowed to contain `unsafe` code.

#![allow(unsafe_code, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void};
use std::ptr;
use std::slice;

use crate::engine::NucRnEngine;
#[cfg(feature = "full")]
use crate::patch::NUC_RN_CAP_FULL;
use crate::patch::{
    NUC_RN_ABI_VERSION, NUC_RN_CAP_IMPORTANT_MASKS, NUC_RN_CAP_LOGICAL_RTL, NUC_RN_CAP_MOTION,
    NUC_RN_CAP_VARS, NucRnAttr, NucRnCssViewMeta, NucRnEnvironment, NucRnFrameCallback,
    NucRnImportantMasks, NucRnInlineLayout, NucRnIslandResult, NucRnLayoutFrame, NucRnMeasureFn,
    NucRnMetrics,
    NucRnMotionEvent, NucRnMotionEventCallback, NucRnMotionFrameCallback, NucRnMotionSchedule,
    NucRnPatchCallback, NucRnSize, NucRnStylePatch, NucRnVarValue,
};

const MAX_FFI_PAIRS: usize = 65_536;

unsafe fn raw_slice<'a, T>(ptr: *const T, len: usize) -> Option<&'a [T]> {
    if len == 0 {
        return Some(&[]);
    }
    if ptr.is_null() || !ptr.is_aligned() {
        return None;
    }
    let elem_size = std::mem::size_of::<T>();
    if elem_size > 0 && len > (isize::MAX as usize) / elem_size {
        return None;
    }
    // SAFETY: Caller passes a valid, aligned slice of `len` elements and total byte length <= `isize::MAX`.
    Some(unsafe { slice::from_raw_parts(ptr, len) })
}

unsafe fn read_utf8<'a>(ptr: *const c_char, len: usize) -> Option<&'a str> {
    let bytes = unsafe { raw_slice(ptr.cast::<u8>(), len) }?;
    std::str::from_utf8(bytes).ok()
}

#[unsafe(no_mangle)]
pub extern "C" fn nuc_rn_abi_version() -> u32 {
    NUC_RN_ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn nuc_rn_capabilities() -> u32 {
    #[allow(unused_mut)]
    let mut caps =
        NUC_RN_CAP_VARS | NUC_RN_CAP_LOGICAL_RTL | NUC_RN_CAP_MOTION | NUC_RN_CAP_IMPORTANT_MASKS;
    #[cfg(feature = "full")]
    {
        caps |= NUC_RN_CAP_FULL;
    }
    caps
}

#[unsafe(no_mangle)]
pub extern "C" fn nuc_rn_create() -> *mut NucRnEngine {
    Box::into_raw(Box::new(NucRnEngine::new()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_destroy(engine: *mut NucRnEngine) {
    if !engine.is_null() {
        // SAFETY: `engine` was allocated by `nuc_rn_create`.
        drop(unsafe { Box::from_raw(engine) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_set_stylesheet(
    engine: *mut NucRnEngine,
    bytes: *const u8,
    len: usize,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return -1;
    };
    if len == 0 {
        return -1;
    }
    let Some(slice) = (unsafe { raw_slice(bytes, len) }) else {
        return -1;
    };
    match engine.set_stylesheet(slice) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_last_error(
    engine: *const NucRnEngine,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return 0;
    };
    let msg = engine.last_error().as_bytes();
    if !buf.is_null() && cap > 0 {
        let copy_len = msg.len().min(cap - 1);
        unsafe {
            ptr::copy_nonoverlapping(msg.as_ptr(), buf.cast::<u8>(), copy_len);
            *buf.add(copy_len) = 0;
        }
    }
    msg.len()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_set_environment(
    engine: *mut NucRnEngine,
    env: *const NucRnEnvironment,
) -> i32 {
    let (Some(engine), Some(env)) = (unsafe { engine.as_mut() }, unsafe { env.as_ref() }) else {
        return -1;
    };
    if (env.struct_size as usize) < std::mem::size_of::<NucRnEnvironment>() {
        return -1;
    }
    i32::from(engine.set_environment(*env))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_set_color_roles(
    engine: *mut NucRnEngine,
    dark: u8,
    argb_roles: *const u32,
    count: usize,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return -1;
    };
    if count == 0 {
        return 0;
    }
    let Some(roles) = (unsafe { raw_slice(argb_roles, count) }) else {
        return -1;
    };
    i32::from(engine.set_color_roles(dark != 0, roles))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_set_root_classes(
    engine: *mut NucRnEngine,
    classes: *const c_char,
    len: usize,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return -1;
    };
    let Some(s) = (unsafe { read_utf8(classes, len) }) else {
        return -1;
    };
    i32::from(engine.set_root_classes(s))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_set_root_attr(
    engine: *mut NucRnEngine,
    key: *const c_char,
    key_len: usize,
    val: *const c_char,
    val_len: usize,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return -1;
    };
    let Some(k) = (unsafe { read_utf8(key, key_len) }) else {
        return -1;
    };
    let v = if val.is_null() {
        if val_len != 0 {
            return -1;
        }
        None
    } else {
        let Some(s) = (unsafe { read_utf8(val, val_len) }) else {
            return -1;
        };
        Some(s)
    };
    i32::from(engine.set_root_attr(k, v))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_set_root_var(
    engine: *mut NucRnEngine,
    name: *const c_char,
    name_len: usize,
    val: *const c_char,
    val_len: usize,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return -1;
    };
    let Some(n) = (unsafe { read_utf8(name, name_len) }) else {
        return -1;
    };
    let v = if val.is_null() {
        if val_len != 0 {
            return -1;
        }
        None
    } else {
        let Some(s) = (unsafe { read_utf8(val, val_len) }) else {
            return -1;
        };
        Some(s)
    };
    i32::from(engine.set_root_var(n, v))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_upsert_node(
    engine: *mut NucRnEngine,
    surface_id: i32,
    tag: i32,
    parent_tag: i32,
    component_kind: u32,
    class_name: *const c_char,
    class_len: usize,
    attrs: *const NucRnAttr,
    attr_count: usize,
    inline_vars: *const NucRnAttr,
    var_count: usize,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return -1;
    };
    let Some(class_str) = (unsafe { read_utf8(class_name, class_len) }) else {
        return -1;
    };

    let Some(raw_attrs) = (unsafe { raw_slice(attrs, attr_count) }) else {
        return -1;
    };
    if raw_attrs.len() > MAX_FFI_PAIRS {
        return -1;
    }
    let mut attr_pairs: Vec<(&str, &str)> = Vec::with_capacity(raw_attrs.len());
    for item in raw_attrs {
        let (Some(k), Some(v)) = (
            unsafe { read_utf8(item.key, item.key_len) },
            unsafe { read_utf8(item.val, item.val_len) },
        ) else {
            return -1;
        };
        attr_pairs.push((k, v));
    }

    let Some(raw_vars) = (unsafe { raw_slice(inline_vars, var_count) }) else {
        return -1;
    };
    if raw_vars.len() > MAX_FFI_PAIRS {
        return -1;
    }
    let mut var_pairs: Vec<(&str, &str)> = Vec::with_capacity(raw_vars.len());
    for item in raw_vars {
        let (Some(k), Some(v)) = (
            unsafe { read_utf8(item.key, item.key_len) },
            unsafe { read_utf8(item.val, item.val_len) },
        ) else {
            return -1;
        };
        var_pairs.push((k, v));
    }

    i32::from(engine.upsert_node(
        surface_id,
        tag,
        parent_tag,
        component_kind,
        class_str,
        &attr_pairs,
        &var_pairs,
    ))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_set_children(
    engine: *mut NucRnEngine,
    surface_id: i32,
    parent_tag: i32,
    child_tags: *const i32,
    count: usize,
) {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return;
    };
    let Some(children) = (unsafe { raw_slice(child_tags, count) }) else {
        return;
    };
    engine.set_children(surface_id, parent_tag, children);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_remove_node(
    engine: *mut NucRnEngine,
    surface_id: i32,
    tag: i32,
) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.remove_node(surface_id, tag);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_remove_surface(engine: *mut NucRnEngine, surface_id: i32) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.remove_surface(surface_id);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_set_state(
    engine: *mut NucRnEngine,
    surface_id: i32,
    tag: i32,
    state_bits: u32,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return -1;
    };
    i32::from(engine.set_state(surface_id, tag, state_bits))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_node_watched_states(
    engine: *const NucRnEngine,
    surface_id: i32,
    tag: i32,
) -> u32 {
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return 0;
    };
    engine.node_watched_states(surface_id, tag)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_sheet_watched_states(engine: *const NucRnEngine) -> u32 {
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return 0;
    };
    engine.sheet_watched_states()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_commit(
    engine: *mut NucRnEngine,
    surface_id: i32,
    out_cb: NucRnPatchCallback,
    ctx: *mut c_void,
) -> u32 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return 0;
    };
    engine.commit(surface_id, |patch| {
        if let Some(cb) = out_cb {
            cb(patch as *const NucRnStylePatch, ctx);
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_get_resolved(
    engine: *const NucRnEngine,
    surface_id: i32,
    tag: i32,
    out_patch: *mut NucRnStylePatch,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return -1;
    };
    let Some(out) = (unsafe { out_patch.as_mut() }) else {
        return -1;
    };
    match engine.get_resolved(surface_id, tag) {
        Some(patch) => {
            *out = patch;
            1
        }
        None => 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_get_important_masks(
    engine: *const NucRnEngine,
    surface_id: i32,
    tag: i32,
    out_masks: *mut NucRnImportantMasks,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return -1;
    };
    let Some(out) = (unsafe { out_masks.as_mut() }) else {
        return -1;
    };
    if (out.struct_size as usize) < std::mem::size_of::<NucRnImportantMasks>()
        && out.struct_size != 0
    {
        return -1;
    }
    match engine.get_important_masks(surface_id, tag) {
        Some(masks) => {
            *out = masks;
            1
        }
        None => {
            *out = NucRnImportantMasks {
                struct_size: std::mem::size_of::<NucRnImportantMasks>() as u32,
                _pad: 0,
                layout_mask: 0,
                visual_mask: 0,
                text_mask: 0,
            };
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_get_var(
    engine: *const NucRnEngine,
    surface_id: i32,
    tag: i32,
    name: *const c_char,
    name_len: usize,
    out_val: *mut NucRnVarValue,
    text_buf: *mut c_char,
    text_cap: usize,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return -1;
    };
    let Some(out) = (unsafe { out_val.as_mut() }) else {
        return -1;
    };
    let Some(var_name) = (unsafe { read_utf8(name, name_len) }) else {
        return -1;
    };
    match engine.get_var(surface_id, tag, var_name) {
        Some((val, text)) => {
            *out = val;
            if let Some(text) = text
                && !text_buf.is_null()
                && text_cap > 0
            {
                let bytes = text.as_bytes();
                let copy_len = bytes.len().min(text_cap - 1);
                unsafe {
                    ptr::copy_nonoverlapping(bytes.as_ptr(), text_buf.cast::<u8>(), copy_len);
                    *text_buf.add(copy_len) = 0;
                }
            }
            1
        }
        None => {
            *out = NucRnVarValue::default();
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_get_metrics(
    engine: *const NucRnEngine,
    out_metrics: *mut NucRnMetrics,
) {
    let (Some(engine), Some(out)) = (unsafe { engine.as_ref() }, unsafe { out_metrics.as_mut() })
    else {
        return;
    };
    if (out.struct_size as usize) < std::mem::size_of::<NucRnMetrics>() && out.struct_size != 0 {
        return;
    }
    *out = engine.metrics();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_set_now_ms(engine: *mut NucRnEngine, now_ms: f64) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.set_now_ms(now_ms);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_motion_get_schedule(
    engine: *const NucRnEngine,
    now_ms: f64,
    out_schedule: *mut NucRnMotionSchedule,
) {
    let Some(out) = (unsafe { out_schedule.as_mut() }) else {
        return;
    };
    if (out.struct_size as usize) < std::mem::size_of::<NucRnMotionSchedule>()
        && out.struct_size != 0
    {
        return;
    }
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        *out = NucRnMotionSchedule::default();
        return;
    };
    *out = engine.motion_get_schedule(now_ms);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_motion_tick(
    engine: *mut NucRnEngine,
    now_ms: f64,
    frame_cb: NucRnMotionFrameCallback,
    frame_ctx: *mut c_void,
    event_cb: NucRnMotionEventCallback,
    event_ctx: *mut c_void,
    out_schedule: *mut NucRnMotionSchedule,
) -> u32 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        if let Some(out) = unsafe { out_schedule.as_mut() } {
            *out = NucRnMotionSchedule::default();
        }
        return 0;
    };
    let (emitted, schedule) = engine.motion_tick(
        now_ms,
        |patch, frame_flags| {
            if let Some(cb) = frame_cb {
                cb(patch as *const NucRnStylePatch, frame_flags, frame_ctx);
            }
        },
        |event| {
            if let Some(cb) = event_cb {
                cb(event as *const NucRnMotionEvent, event_ctx);
            }
        },
    );
    if let Some(out) = unsafe { out_schedule.as_mut() }
        && ((out.struct_size as usize) >= std::mem::size_of::<NucRnMotionSchedule>()
            || out.struct_size == 0)
    {
        *out = schedule;
    }
    emitted
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_node_set_motion_events(
    engine: *mut NucRnEngine,
    surface_id: i32,
    tag: i32,
    event_mask: u32,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return -1;
    };
    i32::from(engine.set_node_motion_events(surface_id, tag, event_mask))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_node_reset_motion(
    engine: *mut NucRnEngine,
    surface_id: i32,
    tag: i32,
    flags: u32,
) -> i32 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return -1;
    };
    engine.reset_node_motion(surface_id, tag, flags)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_motion_begin_commit(
    engine: *mut NucRnEngine,
    surface_id: i32,
) -> u64 {
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return 0;
    };
    engine.motion_begin_commit(surface_id)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_motion_commit_txn(engine: *mut NucRnEngine, txn_id: u64) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.motion_commit_txn(txn_id);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_motion_rollback_txn(engine: *mut NucRnEngine, txn_id: u64) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.motion_rollback_txn(txn_id);
    }
}

/* ---- Additive Full Profile C ABI (NUC_RN_CAP_FULL) ---- */

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn nuc_rn_layout_island(
    engine: *mut NucRnEngine,
    surface_id: i32,
    root_tag: i32,
    known_w: f32,
    known_h: f32,
    avail_w: f32,
    avail_h: f32,
    avail_w_mode: u8,
    avail_h_mode: u8,
    point_scale: f32,
    flags: u32,
    measure_fn: NucRnMeasureFn,
    measure_ctx: *mut c_void,
    frame_cb: NucRnFrameCallback,
    frame_ctx: *mut c_void,
    out_result: *mut NucRnIslandResult,
) -> i32 {
    // Validate `out_result` alignment and `struct_size` before forming any `&`/`&mut` or writing.
    let out_writable = if out_result.is_null() {
        false
    } else {
        if !out_result.is_aligned() {
            return -1;
        }
        let sz = unsafe { ptr::addr_of!((*out_result).struct_size).read() };
        if sz != 0 && (sz as usize) < std::mem::size_of::<NucRnIslandResult>() {
            return -1;
        }
        true
    };

    #[cfg(feature = "full")]
    {
        let Some(engine) = (unsafe { engine.as_mut() }) else {
            if out_writable {
                unsafe { ptr::write(out_result, NucRnIslandResult::default()) };
            }
            return -1;
        };
        let Some(res) = engine.layout_island(
            surface_id,
            root_tag,
            known_w,
            known_h,
            avail_w,
            avail_h,
            avail_w_mode,
            avail_h_mode,
            point_scale,
            flags,
            |tag, kw, kh, aw, ah, aw_mode, ah_mode| match measure_fn {
                Some(cb) => cb(tag, kw, kh, aw, ah, aw_mode, ah_mode, measure_ctx),
                None => NucRnSize {
                    width: 0.0,
                    height: 0.0,
                },
            },
            |frame| {
                if let Some(cb) = frame_cb {
                    cb(frame as *const NucRnLayoutFrame, frame_ctx);
                }
            },
        ) else {
            if out_writable {
                unsafe { ptr::write(out_result, NucRnIslandResult::default()) };
            }
            return -1;
        };
        if out_writable {
            unsafe { ptr::write(out_result, res) };
        }
        0
    }
    #[cfg(not(feature = "full"))]
    {
        if out_writable {
            unsafe { ptr::write(out_result, NucRnIslandResult::default()) };
        }
        let _ = (
            engine,
            surface_id,
            root_tag,
            known_w,
            known_h,
            avail_w,
            avail_h,
            avail_w_mode,
            avail_h_mode,
            point_scale,
            flags,
            measure_fn,
            measure_ctx,
            frame_cb,
            frame_ctx,
        );
        let _ = (NucRnSize::default(), NucRnLayoutFrame::default());
        -1
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_get_paint_bytes(
    engine: *const NucRnEngine,
    surface_id: i32,
    tag: i32,
    out_ptr: *mut *const u8,
    out_len: *mut usize,
    out_rev: *mut u64,
) -> i32 {
    #[cfg(feature = "full")]
    {
        let Some(engine) = (unsafe { engine.as_ref() }) else {
            return -1;
        };
        if out_ptr.is_null()
            || out_len.is_null()
            || out_rev.is_null()
            || !out_ptr.is_aligned()
            || !out_len.is_aligned()
            || !out_rev.is_aligned()
        {
            return -1;
        }
        match engine.get_paint_bytes(surface_id, tag) {
            Some((bytes, rev)) => {
                unsafe {
                    *out_ptr = if bytes.is_empty() {
                        ptr::null()
                    } else {
                        bytes.as_ptr()
                    };
                    *out_len = bytes.len();
                    *out_rev = rev;
                }
                1
            }
            None => {
                unsafe {
                    *out_ptr = ptr::null();
                    *out_len = 0;
                    *out_rev = 0;
                }
                0
            }
        }
    }
    #[cfg(not(feature = "full"))]
    {
        let _ = (engine, surface_id, tag, out_ptr, out_len, out_rev);
        -1
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_get_motion_bytes(
    engine: *const NucRnEngine,
    surface_id: i32,
    tag: i32,
    out_ptr: *mut *const u8,
    out_len: *mut usize,
    out_rev: *mut u64,
) -> i32 {
    #[cfg(feature = "full")]
    {
        let Some(engine) = (unsafe { engine.as_ref() }) else {
            return -1;
        };
        if out_ptr.is_null()
            || out_len.is_null()
            || out_rev.is_null()
            || !out_ptr.is_aligned()
            || !out_len.is_aligned()
            || !out_rev.is_aligned()
        {
            return -1;
        }
        match engine.get_motion_bytes(surface_id, tag) {
            Some((bytes, rev)) => {
                unsafe {
                    *out_ptr = if bytes.is_empty() {
                        ptr::null()
                    } else {
                        bytes.as_ptr()
                    };
                    *out_len = bytes.len();
                    *out_rev = rev;
                }
                1
            }
            None => {
                unsafe {
                    *out_ptr = ptr::null();
                    *out_len = 0;
                    *out_rev = 0;
                }
                0
            }
        }
    }
    #[cfg(not(feature = "full"))]
    {
        let _ = (engine, surface_id, tag, out_ptr, out_len, out_rev);
        -1
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_ack_motion(
    engine: *mut NucRnEngine,
    surface_id: i32,
    tag: i32,
    acked_rev: u64,
) -> i32 {
    #[cfg(feature = "full")]
    {
        let Some(engine) = (unsafe { engine.as_mut() }) else {
            return -1;
        };
        match engine.ack_motion(surface_id, tag, acked_rev) {
            Some(true) => 1,
            Some(false) | None => 0,
        }
    }
    #[cfg(not(feature = "full"))]
    {
        let _ = (engine, surface_id, tag, acked_rev);
        -1
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_get_css_view_meta(
    engine: *const NucRnEngine,
    surface_id: i32,
    tag: i32,
    out_meta: *mut NucRnCssViewMeta,
) -> i32 {
    if out_meta.is_null() || !out_meta.is_aligned() {
        return -1;
    }
    // Validate `struct_size` before writing `NucRnCssViewMeta`.
    let sz = unsafe { ptr::addr_of!((*out_meta).struct_size).read() };
    if sz != 0 && (sz as usize) < std::mem::size_of::<NucRnCssViewMeta>() {
        return -1;
    }

    #[cfg(feature = "full")]
    {
        let Some(engine) = (unsafe { engine.as_ref() }) else {
            return -1;
        };
        match engine.get_css_view_meta(surface_id, tag) {
            Some(meta) => {
                unsafe { ptr::write(out_meta, meta) };
                1
            }
            None => {
                unsafe { ptr::write(out_meta, NucRnCssViewMeta::default()) };
                0
            }
        }
    }
    #[cfg(not(feature = "full"))]
    {
        let _ = (engine, surface_id, tag);
        -1
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_mark_layout_dirty(
    engine: *mut NucRnEngine,
    surface_id: i32,
    tag: i32,
) -> i32 {
    #[cfg(feature = "full")]
    {
        let Some(engine) = (unsafe { engine.as_mut() }) else {
            return -1;
        };
        i32::from(engine.mark_layout_dirty(surface_id, tag))
    }
    #[cfg(not(feature = "full"))]
    {
        let _ = (engine, surface_id, tag);
        -1
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuc_rn_set_inline_layout(
    engine: *mut NucRnEngine,
    surface_id: i32,
    tag: i32,
    inline_layout: *const NucRnInlineLayout,
) -> i32 {
    let parsed: Option<NucRnInlineLayout> = if inline_layout.is_null() {
        None
    } else {
        if !inline_layout.is_aligned() {
            return -1;
        }
        let sz = unsafe { ptr::addr_of!((*inline_layout).struct_size).read() };
        if (sz as usize) < std::mem::size_of::<NucRnInlineLayout>() {
            return -1;
        }
        Some(unsafe { ptr::read(inline_layout) })
    };

    #[cfg(feature = "full")]
    {
        let Some(engine) = (unsafe { engine.as_mut() }) else {
            return -1;
        };
        engine.set_inline_layout(surface_id, tag, parsed)
    }
    #[cfg(not(feature = "full"))]
    {
        let _ = (engine, surface_id, tag, parsed);
        -1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_version_and_capabilities_match_contract() {
        assert_eq!(nuc_rn_abi_version(), 1);
        let caps = nuc_rn_capabilities();
        assert_ne!(caps & NUC_RN_CAP_VARS, 0);
        assert_ne!(caps & NUC_RN_CAP_LOGICAL_RTL, 0);
        assert_ne!(caps & NUC_RN_CAP_MOTION, 0);
        assert_ne!(caps & NUC_RN_CAP_IMPORTANT_MASKS, 0);
        #[cfg(feature = "full")]
        assert_ne!(caps & NUC_RN_CAP_FULL, 0);
        #[cfg(not(feature = "full"))]
        assert_eq!(caps & crate::patch::NUC_RN_CAP_FULL, 0);
    }
}
