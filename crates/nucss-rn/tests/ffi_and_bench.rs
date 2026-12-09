//! Stage 5 integration tests: full C FFI smoke, slice lifetimes, null/UTF-8 safety,
//! multi-threaded isolation & cross-thread mutex handoff, 100x Modal leak check,
//! and 1000-node cascade timing benchmark.

#![allow(unsafe_code)]

use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use nucss_rn::ffi::*;
use nucss_rn::patch::*;
use nucss_rn::{ComponentKind, NucRnEngine};

fn compile_bytes(css: &str) -> Vec<u8> {
    let compiled = css_compiler::compile(&[("test.css", css)])
        .unwrap_or_else(|errs| panic!("CSS compile failed: {errs:?}"));
    postcard::to_allocvec(&compiled.sheet).expect("postcard encode failed")
}

fn c_attr(key: &str, val: &str) -> NucRnAttr {
    NucRnAttr {
        key: key.as_ptr().cast::<c_char>(),
        key_len: key.len(),
        val: val.as_ptr().cast::<c_char>(),
        val_len: val.len(),
    }
}

struct Captured {
    patches: Vec<NucRnStylePatch>,
    font_families: Vec<(i32, String)>,
    transforms: Vec<(i32, Vec<NucRnTransformOp>)>,
    shadows: Vec<(i32, Vec<NucRnBoxShadow>)>,
    filters: Vec<(i32, Vec<NucRnFilterOp>)>,
}

extern "C" fn capture_cb(patch: *const NucRnStylePatch, ctx: *mut c_void) {
    let p = unsafe { &*patch };
    let cap = unsafe { &mut *ctx.cast::<Captured>() };
    cap.patches.push(*p);
    if !p.font_family.is_null() && p.font_family_len > 0 {
        let bytes = unsafe {
            std::slice::from_raw_parts(p.font_family.cast::<u8>(), p.font_family_len as usize)
        };
        cap.font_families
            .push((p.tag, std::str::from_utf8(bytes).unwrap().to_owned()));
    }
    if !p.transforms.is_null() && p.transform_len > 0 {
        let slice = unsafe { std::slice::from_raw_parts(p.transforms, p.transform_len as usize) };
        cap.transforms.push((p.tag, slice.to_vec()));
    }
    if !p.box_shadows.is_null() && p.box_shadow_len > 0 {
        let slice =
            unsafe { std::slice::from_raw_parts(p.box_shadows, p.box_shadow_len as usize) };
        cap.shadows.push((p.tag, slice.to_vec()));
    }
    if !p.filters.is_null() && p.filter_len > 0 {
        let slice = unsafe { std::slice::from_raw_parts(p.filters, p.filter_len as usize) };
        cap.filters.push((p.tag, slice.to_vec()));
    }
}

#[test]
fn ffi_end_to_end_slices_get_resolved_get_var_and_error_handling() {
    let css = r#"
        :root {
            --brand: #2563eb;
            --spacing: 1.5rem;
        }
        :root.dark {
            --brand: #60a5fa;
        }
        .hero {
            background-color: var(--brand);
            padding-top: var(--spacing);
            perspective: 600px;
            translate: 25% 12px;
            box-shadow: 0px 2px 8px 0px #00000040;
            filter: blur(3px);
        }
        .hero:active {
            opacity: 0.8;
        }
        .label {
            font-family: "SF Pro Text", sans-serif;
            color: var(--label);
        }
    "#;
    let bytes = compile_bytes(css);

    unsafe {
        let eng = nuc_rn_create();
        assert!(!eng.is_null());

        // Invalid stylesheet returns -1 and populates `nuc_rn_last_error`.
        let garbage = [0xFFu8, 0xFE, 0xFD];
        assert_eq!(nuc_rn_set_stylesheet(eng, garbage.as_ptr(), garbage.len()), -1);
        let mut err_buf = [0 as c_char; 256];
        let err_len = nuc_rn_last_error(eng, err_buf.as_mut_ptr(), err_buf.len());
        assert!(err_len > 0);

        // Null / invalid UTF-8 defensive checks return -1 without panicking.
        assert_eq!(nuc_rn_set_stylesheet(ptr::null_mut(), bytes.as_ptr(), bytes.len()), -1);
        let bad_utf8 = [0xFFu8, 0xFE];
        assert_eq!(
            nuc_rn_set_root_classes(eng, bad_utf8.as_ptr().cast(), bad_utf8.len()),
            -1
        );
        assert_eq!(nuc_rn_set_environment(eng, ptr::null()), -1);
        assert_eq!(nuc_rn_set_color_roles(eng, 0, ptr::null(), 4), -1);

        // Load real stylesheet.
        assert_eq!(nuc_rn_set_stylesheet(eng, bytes.as_ptr(), bytes.len()), 0);
        assert_eq!(nuc_rn_sheet_watched_states(eng), NUC_RN_STATE_ACTIVE);

        // Set environment and custom color role.
        let env = NucRnEnvironment::default();
        assert_eq!(nuc_rn_set_environment(eng, &env), 0); // identical to default -> 0
        let mut light_roles = [0xFF000000u32; NUC_RN_COLOR_ROLE_COUNT];
        light_roles[0] = 0xFF123456;
        assert_eq!(
            nuc_rn_set_color_roles(eng, 0, light_roles.as_ptr(), light_roles.len()),
            1
        );

        let cls_hero = "hero";
        let attrs = [c_attr("data-id", "h1")];
        let vars = [c_attr("--custom", "42px")];
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                10,
                0,
                ComponentKind::View as u32,
                cls_hero.as_ptr().cast(),
                cls_hero.len(),
                attrs.as_ptr(),
                attrs.len(),
                vars.as_ptr(),
                vars.len(),
            ),
            1
        );
        // Strict FFI idempotency: identical call returns 0.
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                10,
                0,
                ComponentKind::View as u32,
                cls_hero.as_ptr().cast(),
                cls_hero.len(),
                attrs.as_ptr(),
                attrs.len(),
                vars.as_ptr(),
                vars.len(),
            ),
            0
        );

        let cls_label = "label";
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                11,
                10,
                ComponentKind::Text as u32,
                cls_label.as_ptr().cast(),
                cls_label.len(),
                ptr::null(),
                0,
                ptr::null(),
                0,
            ),
            1
        );

        let children = [11i32];
        nuc_rn_set_children(eng, 1, 10, children.as_ptr(), children.len());
        assert_eq!(nuc_rn_node_watched_states(eng, 1, 10), NUC_RN_STATE_ACTIVE);
        assert_eq!(nuc_rn_node_watched_states(eng, 1, 11), 0);

        let mut cap = Captured {
            patches: Vec::new(),
            font_families: Vec::new(),
            transforms: Vec::new(),
            shadows: Vec::new(),
            filters: Vec::new(),
        };
        let emitted = nuc_rn_commit(
            eng,
            1,
            Some(capture_cb),
            (&mut cap as *mut Captured).cast::<c_void>(),
        );
        assert_eq!(emitted, 2);
        assert_eq!(cap.font_families, vec![(11, "SF Pro Text".to_owned())]);
        assert_eq!(cap.transforms.len(), 1);
        assert_eq!(cap.transforms[0].1.len(), 2);
        assert_eq!(cap.transforms[0].1[0].kind, NUC_RN_TRANSFORM_PERSPECTIVE);
        assert_eq!(cap.transforms[0].1[1].kind, NUC_RN_TRANSFORM_TRANSLATE);
        assert_eq!(cap.shadows.len(), 1);
        assert_eq!(cap.filters.len(), 1);

        // `nuc_rn_get_resolved` returns valid slice pointers matching the callback.
        let mut got = NucRnStylePatch::default();
        assert_eq!(nuc_rn_get_resolved(eng, 1, 11, &mut got), 1);
        assert_eq!(got.color, 0xFF123456);
        let ff_bytes =
            std::slice::from_raw_parts(got.font_family.cast::<u8>(), got.font_family_len as usize);
        assert_eq!(std::str::from_utf8(ff_bytes).unwrap(), "SF Pro Text");

        // `nuc_rn_get_var` for `:root` and element-scoped var.
        let mut var_val = NucRnVarValue::default();
        let mut text_buf = [0 as c_char; 64];
        let name_brand = "--brand";
        assert_eq!(
            nuc_rn_get_var(
                eng,
                NUC_RN_ALL_SURFACES,
                0,
                name_brand.as_ptr().cast(),
                name_brand.len(),
                &mut var_val,
                text_buf.as_mut_ptr(),
                text_buf.len(),
            ),
            1
        );
        assert_eq!(var_val.kind, NUC_RN_VAR_COLOR);
        assert_eq!(var_val.color, 0xFF2563EB);

        let name_custom = "--custom";
        assert_eq!(
            nuc_rn_get_var(
                eng,
                1,
                10,
                name_custom.as_ptr().cast(),
                name_custom.len(),
                &mut var_val,
                text_buf.as_mut_ptr(),
                text_buf.len(),
            ),
            1
        );
        assert_eq!(var_val.kind, NUC_RN_VAR_NUMBER);
        assert_eq!(var_val.number, 42.0);

        // Root class toggle `.dark` updates `--brand`.
        let root_cls = "dark";
        assert_eq!(
            nuc_rn_set_root_classes(eng, root_cls.as_ptr().cast(), root_cls.len()),
            1
        );
        let root_var_k = "--extra";
        let root_var_v = "100px";
        assert_eq!(
            nuc_rn_set_root_var(
                eng,
                root_var_k.as_ptr().cast(),
                root_var_k.len(),
                root_var_v.as_ptr().cast(),
                root_var_v.len(),
            ),
            1
        );
        assert_eq!(nuc_rn_commit(eng, NUC_RN_ALL_SURFACES, None, ptr::null_mut()), 1);
        assert_eq!(nuc_rn_get_resolved(eng, 1, 10, &mut got), 1);
        assert_eq!(got.background_color, 0xFF60A5FA);

        // Remove node and destroy.
        nuc_rn_remove_node(eng, 1, 11);
        assert_eq!(nuc_rn_get_resolved(eng, 1, 11, &mut got), 0);
        nuc_rn_destroy(eng);
    }
}

struct SendEngine(*mut NucRnEngine);
unsafe impl Send for SendEngine {}

#[test]
fn ffi_multithreaded_independent_engines_and_mutex_handoff() {
    let css = r#"
        :root { --c: #112233; }
        :root[data-theme="dark"] { --c: #aabbcc; }
        .card { background-color: var(--c); padding: 8px; }
        .card:active { opacity: 0.5; }
    "#;
    let bytes = Arc::new(compile_bytes(css));

    // 1. Four independent engines running concurrently on 4 threads (verifies zero TLS state).
    let mut handles = Vec::new();
    for tid in 0..4i32 {
        let sheet_bytes = Arc::clone(&bytes);
        handles.push(thread::spawn(move || unsafe {
            let eng = nuc_rn_create();
            assert_eq!(
                nuc_rn_set_stylesheet(eng, sheet_bytes.as_ptr(), sheet_bytes.len()),
                0
            );
            let dark = tid % 2 == 1;
            if dark {
                let k = "data-theme";
                let v = "dark";
                nuc_rn_set_root_attr(eng, k.as_ptr().cast(), k.len(), v.as_ptr().cast(), v.len());
            }
            let cls = "card";
            for i in 1..=50i32 {
                nuc_rn_upsert_node(
                    eng,
                    1,
                    i,
                    if i == 1 { 0 } else { 1 },
                    ComponentKind::View as u32,
                    cls.as_ptr().cast(),
                    cls.len(),
                    ptr::null(),
                    0,
                    ptr::null(),
                    0,
                );
            }
            assert_eq!(nuc_rn_commit(eng, 1, None, ptr::null_mut()), 50);
            let mut got = NucRnStylePatch::default();
            assert_eq!(nuc_rn_get_resolved(eng, 1, 25, &mut got), 1);
            assert_eq!(got.background_color, if dark { 0xFFAABBCC } else { 0xFF112233 });
            nuc_rn_destroy(eng);
        }));
    }
    for h in handles {
        h.join().unwrap();
    }

    // 2. Single engine handed off across 4 threads under an external Mutex (mirrors C++ std::mutex).
    let shared = Arc::new(Mutex::new(SendEngine(nuc_rn_create())));
    {
        let guard = shared.lock().unwrap();
        unsafe {
            assert_eq!(
                nuc_rn_set_stylesheet(guard.0, bytes.as_ptr(), bytes.len()),
                0
            );
            let cls = "card";
            nuc_rn_upsert_node(
                guard.0,
                1,
                1,
                0,
                ComponentKind::View as u32,
                cls.as_ptr().cast(),
                cls.len(),
                ptr::null(),
                0,
                ptr::null(),
                0,
            );
            assert_eq!(nuc_rn_commit(guard.0, 1, None, ptr::null_mut()), 1);
        }
    }

    let mut handoff_threads = Vec::new();
    for step in 0..4usize {
        let shared = Arc::clone(&shared);
        handoff_threads.push(thread::spawn(move || {
            let guard = shared.lock().unwrap();
            unsafe {
                let k = "data-theme";
                let v = if step % 2 == 0 { "dark" } else { "light" };
                nuc_rn_set_root_attr(
                    guard.0,
                    k.as_ptr().cast(),
                    k.len(),
                    v.as_ptr().cast(),
                    v.len(),
                );
                nuc_rn_commit(guard.0, 1, None, ptr::null_mut());
                let mut got = NucRnStylePatch::default();
                assert_eq!(nuc_rn_get_resolved(guard.0, 1, 1, &mut got), 1);
                assert_eq!(
                    got.background_color,
                    if step % 2 == 0 { 0xFFAABBCC } else { 0xFF112233 }
                );
            }
        }));
    }
    for h in handoff_threads {
        h.join().unwrap();
    }
    unsafe {
        let guard = shared.lock().unwrap();
        nuc_rn_destroy(guard.0);
    }
}

#[test]
fn ffi_hundred_surface_cycles_zero_leaks() {
    let css = r#"
        .root { padding: 8px; background-color: #ffffff; }
        .row { flex-direction: row; gap: 4px; }
    "#;
    let bytes = compile_bytes(css);
    unsafe {
        let eng = nuc_rn_create();
        assert_eq!(nuc_rn_set_stylesheet(eng, bytes.as_ptr(), bytes.len()), 0);

        for cycle in 0..100i32 {
            let sid = cycle + 1;
            let cls_root = format!("root c-{cycle}");
            nuc_rn_upsert_node(
                eng,
                sid,
                1,
                0,
                ComponentKind::View as u32,
                cls_root.as_ptr().cast(),
                cls_root.len(),
                ptr::null(),
                0,
                ptr::null(),
                0,
            );
            let cls_row = format!("row r-{cycle}");
            let a = [c_attr("data-c", "1")];
            let v = [c_attr("--v", "4px")];
            for child in 2..=10 {
                nuc_rn_upsert_node(
                    eng,
                    sid,
                    child,
                    1,
                    ComponentKind::View as u32,
                    cls_row.as_ptr().cast(),
                    cls_row.len(),
                    a.as_ptr(),
                    a.len(),
                    v.as_ptr(),
                    v.len(),
                );
            }
            assert_eq!(nuc_rn_commit(eng, sid, None, ptr::null_mut()), 10);
            nuc_rn_remove_surface(eng, sid);
        }

        let mut metrics = NucRnMetrics {
            struct_size: std::mem::size_of::<NucRnMetrics>() as u32,
            ..NucRnMetrics::default()
        };
        nuc_rn_get_metrics(eng, &mut metrics);
        assert_eq!(metrics.surface_count, 0);
        assert_eq!(metrics.node_count, 0);
        assert_eq!(metrics.styled_node_count, 0);
        assert_eq!(metrics.class_set_count, 0);
        assert_eq!(metrics.attr_node_count, 0);
        assert_eq!(metrics.inline_var_node_count, 0);

        nuc_rn_destroy(eng);
    }
}

#[test]
fn bench_1000_nodes_cascade_timing() {
    let css = r#"
        :root {
            --bg: #ffffff;
            --card-bg: #f8fafc;
            --fg: #0f172a;
            --border: #e2e8f0;
        }
        :root[data-theme="dark"] {
            --bg: #0b1120;
            --card-bg: #1e293b;
            --fg: #f8fafc;
            --border: #334155;
        }
        .screen { flex-direction: column; background-color: var(--bg); padding: 16px; row-gap: 8px; }
        .card {
            flex-direction: row; align-items: center; padding: 12px; border-radius: 10px;
            border-style: solid; border-width: 1px; border-color: var(--border);
            background-color: var(--card-bg); height: 56px;
        }
        .title { font-size: 16px; font-weight: 600; color: var(--fg); }
        .action { padding: 8px; background-color: #2563eb; }
        .action:active { opacity: 0.7; }
    "#;
    let bytes = compile_bytes(css);
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&bytes).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "screen", &[], &[]);
    let mut tag = 2i32;
    for i in 0..333 {
        let c = tag;
        tag += 1;
        let t = tag;
        tag += 1;
        let a = tag;
        tag += 1;
        engine.upsert_node(1, c, 1, ComponentKind::View as u32, "card", &[], &[]);
        engine.upsert_node(1, t, c, ComponentKind::Text as u32, "title", &[], &[]);
        let cls = if i == 0 { "action" } else { "card" };
        engine.upsert_node(1, a, c, ComponentKind::Pressable as u32, cls, &[], &[]);
    }

    let t0 = Instant::now();
    let mount_emitted = engine.commit(1, |_| {});
    let mount_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(mount_emitted, 1000);

    // Measure 20 alternating theme switches to get median/avg in release mode.
    let mut theme_samples = Vec::with_capacity(20);
    for i in 0..20 {
        let theme = if i % 2 == 0 { "dark" } else { "light" };
        engine.set_root_attr("data-theme", Some(theme));
        let start = Instant::now();
        let emitted = engine.commit(1, |p| {
            assert_eq!(p.changed_layout_mask, 0);
            assert_eq!(p.reset_layout_mask, 0);
        });
        theme_samples.push(start.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(emitted, 999);
    }
    theme_samples.sort_by(f64::total_cmp);
    let theme_median_ms = theme_samples[theme_samples.len() / 2];

    // Measure 100 local `:active` toggles on tag 4 (the `.action` node).
    let mut active_samples = Vec::with_capacity(100);
    for i in 0..100 {
        let bits = if i % 2 == 0 {
            NUC_RN_STATE_ACTIVE
        } else {
            NUC_RN_STATE_NONE
        };
        engine.set_state(1, 4, bits);
        let start = Instant::now();
        let emitted = engine.commit(1, |_| {});
        active_samples.push(start.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(emitted, 1);
    }
    active_samples.sort_by(f64::total_cmp);
    let active_median_ms = active_samples[active_samples.len() / 2];

    eprintln!(
        "BENCH_1000_NODES: mount={mount_ms:.3}ms theme_median={theme_median_ms:.3}ms active_median={active_median_ms:.4}ms"
    );
}

#[test]
fn ffi_null_with_nonzero_len_rejected_safely_without_clearing_children() {
    let css = r#"
        .parent:empty { background-color: #ff0000; }
        .parent > .child { background-color: #00ff00; }
    "#;
    let bytes = compile_bytes(css);
    unsafe {
        let eng = nuc_rn_create();
        assert_eq!(nuc_rn_set_stylesheet(eng, bytes.as_ptr(), bytes.len()), 0);

        let p_cls = "parent";
        let c_cls = "child";
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                10,
                0,
                ComponentKind::View as u32,
                p_cls.as_ptr().cast(),
                p_cls.len(),
                ptr::null(),
                0,
                ptr::null(),
                0,
            ),
            1
        );
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                11,
                10,
                ComponentKind::View as u32,
                c_cls.as_ptr().cast(),
                c_cls.len(),
                ptr::null(),
                0,
                ptr::null(),
                0,
            ),
            1
        );
        assert_eq!(nuc_rn_commit(eng, 1, None, ptr::null_mut()), 1);

        // (NULL, 100) for class_name, attrs, inline_vars must return -1 without OOM or panic.
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                12,
                10,
                ComponentKind::View as u32,
                ptr::null(),
                100,
                ptr::null(),
                0,
                ptr::null(),
                0,
            ),
            -1
        );
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                12,
                10,
                ComponentKind::View as u32,
                c_cls.as_ptr().cast(),
                c_cls.len(),
                ptr::null(),
                100,
                ptr::null(),
                0,
            ),
            -1
        );
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                12,
                10,
                ComponentKind::View as u32,
                c_cls.as_ptr().cast(),
                c_cls.len(),
                ptr::null(),
                0,
                ptr::null(),
                100,
            ),
            -1
        );
        // Huge count with NULL must also return -1 immediately without trying to allocate.
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                12,
                10,
                ComponentKind::View as u32,
                c_cls.as_ptr().cast(),
                c_cls.len(),
                ptr::null(),
                usize::MAX / 2,
                ptr::null(),
                0,
            ),
            -1
        );

        // (NULL, 100) in `nuc_rn_set_children` must be ignored (MUST NOT clear child 11!).
        nuc_rn_set_children(eng, 1, 10, ptr::null(), 100);
        assert_eq!(nuc_rn_commit(eng, 1, None, ptr::null_mut()), 0);
        let mut got_parent = NucRnStylePatch::default();
        assert_eq!(nuc_rn_get_resolved(eng, 1, 10, &mut got_parent), 0);
        let mut got_child = NucRnStylePatch::default();
        assert_eq!(nuc_rn_get_resolved(eng, 1, 11, &mut got_child), 1);
        assert_eq!(got_child.background_color, 0xFF00FF00);

        nuc_rn_destroy(eng);
    }
}

#[test]
fn ffi_get_important_masks_is_live_inside_commit_callback() {
    struct Ctx {
        eng: *const NucRnEngine,
        saw_masks: NucRnImportantMasks,
        ret: i32,
    }
    extern "C" fn cb(patch: *const NucRnStylePatch, raw_ctx: *mut c_void) {
        let p = unsafe { &*patch };
        let ctx = unsafe { &mut *raw_ctx.cast::<Ctx>() };
        if (p.flags & NUC_RN_PATCH_FLAG_HAS_IMPORTANT) != 0 {
            ctx.saw_masks.struct_size = std::mem::size_of::<NucRnImportantMasks>() as u32;
            ctx.ret = unsafe {
                nuc_rn_get_important_masks(ctx.eng, p.surface_id, p.tag, &mut ctx.saw_masks)
            };
        }
    }

    let css = ".imp { background-color: #ff0000 !important; width: 42px !important; }";
    let bytes = compile_bytes(css);
    unsafe {
        let eng = nuc_rn_create();
        assert_eq!(nuc_rn_abi_version(), 1);
        assert_ne!(nuc_rn_capabilities() & NUC_RN_CAP_IMPORTANT_MASKS, 0);
        assert_eq!(nuc_rn_set_stylesheet(eng, bytes.as_ptr(), bytes.len()), 0);
        let cls = "imp";
        assert_eq!(
            nuc_rn_upsert_node(
                eng,
                1,
                7,
                0,
                ComponentKind::View as u32,
                cls.as_ptr().cast(),
                cls.len(),
                ptr::null(),
                0,
                ptr::null(),
                0,
            ),
            1
        );

        let mut ctx = Ctx {
            eng,
            saw_masks: NucRnImportantMasks::default(),
            ret: -99,
        };
        assert_eq!(
            nuc_rn_commit(eng, 1, Some(cb), (&mut ctx as *mut Ctx).cast()),
            1
        );
        assert_eq!(ctx.ret, 1);
        assert_eq!(ctx.saw_masks.layout_mask, NUC_RN_LAYOUT_WIDTH);
        assert_eq!(ctx.saw_masks.visual_mask, NUC_RN_VISUAL_BACKGROUND_COLOR);
        assert_eq!(ctx.saw_masks.text_mask, 0);

        // Null/invalid struct_size safety checks.
        let mut bad = NucRnImportantMasks {
            struct_size: 4,
            ..NucRnImportantMasks::default()
        };
        assert_eq!(nuc_rn_get_important_masks(eng, 1, 7, &mut bad), -1);
        assert_eq!(nuc_rn_get_important_masks(ptr::null(), 1, 7, &mut bad), -1);

        nuc_rn_destroy(eng);
    }
}
