//! Comprehensive integration tests for `crates/nucss-rn` motion engine:
//! transitions, reversing/retargeting, springs with velocity inheritance, `@starting-style`,
//! `allow-discrete`, `display: none` hold, layout transitions, `@keyframes`, `animation-composition`,
//! 8 motion events, view-recycling `reset_motion`, and zero-overhead idle fast path.

use std::mem::size_of;

use nucss_rn::patch::*;
use nucss_rn::{ComponentKind, NucRnEngine, RnNode};

fn compile_rn(css: &str) -> Vec<u8> {
    let compiled = css_compiler::compile(&[("test.css", css)])
        .unwrap_or_else(|errs| panic!("CSS compile errors: {errs:?}"));
    postcard::to_allocvec(&compiled.sheet).expect("postcard encode")
}

#[derive(Clone, Debug)]
struct CapturedEvent {
    #[allow(dead_code)]
    surface_id: i32,
    tag: i32,
    kind: u8,
    name: String,
    elapsed_time: f64,
}

#[allow(unsafe_code)]
fn capture_event(ev: &NucRnMotionEvent) -> CapturedEvent {
    let name = if ev.name.is_null() || ev.name_len == 0 {
        String::new()
    } else {
        // SAFETY: `NucRnMotionEvent::name` is valid UTF-8 of `name_len` bytes for callback duration.
        let slice = unsafe { std::slice::from_raw_parts(ev.name.cast::<u8>(), ev.name_len as usize) };
        std::str::from_utf8(slice).unwrap_or("").to_owned()
    };
    CapturedEvent {
        surface_id: ev.surface_id,
        tag: ev.tag,
        kind: ev.kind,
        name,
        elapsed_time: ev.elapsed_time,
    }
}

#[allow(unsafe_code)]
fn read_transforms(p: &NucRnStylePatch) -> Vec<NucRnTransformOp> {
    if p.transforms.is_null() || p.transform_len == 0 {
        return Vec::new();
    }
    // SAFETY: slice pointer valid for callback or until next mutating call.
    unsafe { std::slice::from_raw_parts(p.transforms, p.transform_len as usize).to_vec() }
}

#[allow(unsafe_code)]
fn read_shadows(p: &NucRnStylePatch) -> Vec<NucRnBoxShadow> {
    if p.box_shadows.is_null() || p.box_shadow_len == 0 {
        return Vec::new();
    }
    unsafe { std::slice::from_raw_parts(p.box_shadows, p.box_shadow_len as usize).to_vec() }
}

#[allow(unsafe_code)]
fn read_filters(p: &NucRnStylePatch) -> Vec<NucRnFilterOp> {
    if p.filters.is_null() || p.filter_len == 0 {
        return Vec::new();
    }
    unsafe { std::slice::from_raw_parts(p.filters, p.filter_len as usize).to_vec() }
}

#[test]
fn abi_and_struct_invariants() {
    assert_eq!(nucss_rn::ffi::nuc_rn_abi_version(), 1);
    assert_ne!(nucss_rn::ffi::nuc_rn_capabilities() & NUC_RN_CAP_MOTION, 0);
    #[cfg(not(feature = "full"))]
    assert_eq!(size_of::<RnNode>(), 160);
    #[cfg(feature = "full")]
    assert_eq!(size_of::<RnNode>(), 168);
    assert!(size_of::<RnNode>() <= 256);
    assert_eq!(size_of::<NucRnMotionSchedule>(), 24);
    #[cfg(target_pointer_width = "64")]
    {
        assert_eq!(size_of::<NucRnStylePatch>(), 552);
        assert_eq!(size_of::<NucRnMotionEvent>(), 32);
    }
}

#[test]
fn transition_opacity_color_transform_radius_shadow_filter() {
    let css = r#"
        .box {
            opacity: 1;
            background-color: #ff0000;
            border-radius: 4px;
            transform: translateX(0px) scale(1);
            box-shadow: 0px 2px 4px rgba(0, 0, 0, 0.2);
            filter: blur(0px) brightness(1);
            transition: opacity 200ms linear, background-color 200ms linear,
                        border-top-left-radius 200ms linear, transform 200ms linear,
                        box-shadow 200ms linear, filter 200ms linear;
        }
        .box.on {
            opacity: 0.2;
            background-color: rgba(0, 0, 255, 0.5);
            border-radius: 20px;
            transform: translateX(100px) scale(2);
            box-shadow: 0px 10px 20px rgba(0, 0, 0, 0.6);
            filter: blur(10px) brightness(2);
        }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(1000.0);
    eng.upsert_node(1, 10, 0, ComponentKind::View as u32, "box", &[], &[]);
    eng.commit(1, |_| {});

    let sched0 = eng.motion_get_schedule(1000.0);
    assert_eq!(sched0.mode, NUC_RN_WAKE_OFF);

    // Trigger transition at t=1000ms.
    eng.upsert_node(1, 10, 0, ComponentKind::View as u32, "box on", &[], &[]);
    let mut commit_patches = Vec::new();
    eng.commit(1, |p| commit_patches.push(*p));
    // At t=0 of transition, effective value still holds starting state (no 1-frame flash to target).
    let res0 = eng.get_resolved(1, 10).unwrap();
    assert!((res0.opacity - 1.0).abs() < 1e-4, "opacity at t=0: {}", res0.opacity);
    assert_eq!(res0.background_color, 0xFFFF0000);
    assert_ne!(res0.flags & NUC_RN_PATCH_FLAG_HAS_MOTION, 0);
    assert_ne!(res0.flags & NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE, 0);

    let sched = eng.motion_get_schedule(1000.0);
    assert_eq!(sched.mode, NUC_RN_WAKE_EVERY_FRAME);
    assert_eq!(sched.active_nodes, 1);

    // Midpoint t=1100ms (50%).
    let mut frames = Vec::new();
    let (n, sched_mid) = eng.motion_tick(
        1100.0,
        |p, f| {
            frames.push((*p, f, read_transforms(p), read_shadows(p), read_filters(p)));
        },
        |_| {},
    );
    assert_eq!(n, 1);
    assert_eq!(sched_mid.mode, NUC_RN_WAKE_EVERY_FRAME);
    let (ref p, flags, ref trs, ref sh, ref flt) = frames[0];
    assert_eq!(flags, NUC_RN_MOTION_FRAME_VISUAL_ONLY);
    assert!((p.opacity - 0.6).abs() < 1e-3, "mid opacity: {}", p.opacity);
    // Premultiplied sRGB midpoint between (255,0,0,1.0) and (0,0,255,0.5):
    // alpha = 0.75 (191), pr = 0.5 -> r = 0.5/0.75 = 170, pb = 0.25 -> b = 0.25/0.75 = 85.
    let a = (p.background_color >> 24) & 0xFF;
    let r = (p.background_color >> 16) & 0xFF;
    let b = p.background_color & 0xFF;
    assert!((a as i32 - 191).abs() <= 1, "mid alpha {a}");
    assert!((r as i32 - 170).abs() <= 1, "mid red {r}");
    assert!((b as i32 - 85).abs() <= 1, "mid blue {b}");
    assert!((p.border_top_left_radius.value - 12.0).abs() < 1e-2);
    assert_eq!(trs.len(), 2);
    assert!((trs[0].a - 50.0).abs() < 1e-2);
    assert!((trs[1].a - 1.5).abs() < 1e-2);
    assert_eq!(sh.len(), 1);
    assert!((sh[0].offset_y - 6.0).abs() < 1e-2);
    assert!((sh[0].blur_radius - 12.0).abs() < 1e-2);
    assert_eq!(flt.len(), 2);
    assert!((flt[0].a - 5.0).abs() < 1e-2);
    assert!((flt[1].a - 1.5).abs() < 1e-2);

    // End t=1200ms (100%): FINAL_SYNC must be set and schedule -> WAKE_OFF.
    let mut end_flags = 0u32;
    let mut end_opacity = 0.0f32;
    let (n_end, sched_end) = eng.motion_tick(
        1200.0,
        |p, f| {
            end_flags = f;
            end_opacity = p.opacity;
        },
        |_| {},
    );
    assert_eq!(n_end, 1);
    assert_ne!(end_flags & NUC_RN_MOTION_FRAME_FINAL_SYNC, 0);
    assert!((end_opacity - 0.2).abs() < 1e-4);
    assert_eq!(sched_end.mode, NUC_RN_WAKE_OFF);
    assert_eq!(sched_end.active_nodes, 0);
}

#[test]
fn transition_mismatched_transform_uses_matrix_decomposition_and_360_rotate_works() {
    let css = r#"
        .rot { transform: rotate(0deg); transition: transform 200ms linear; }
        .rot.spin { transform: rotate(360deg); }
        .mix { transform: translateX(40px); transition: transform 200ms linear; }
        .mix.alt { transform: rotate(90deg) scale(2); }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "rot", &[], &[]);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "mix", &[], &[]);
    eng.commit(1, |_| {});

    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "rot spin", &[], &[]);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "mix alt", &[], &[]);
    eng.commit(1, |_| {});

    let mut rot_ops = Vec::new();
    let mut mix_ops = Vec::new();
    eng.motion_tick(
        100.0,
        |p, _| {
            if p.tag == 1 {
                rot_ops = read_transforms(p);
            } else if p.tag == 2 {
                mix_ops = read_transforms(p);
            }
        },
        |_| {},
    );
    // Matching rotate(0deg) -> rotate(360deg) interpolates pairwise through 180deg!
    assert_eq!(rot_ops.len(), 1);
    assert_eq!(rot_ops[0].kind, NUC_RN_TRANSFORM_ROTATE);
    assert!((rot_ops[0].d - 180.0).abs() < 1e-2);

    // Mismatched translateX(40px) -> rotate(90deg) scale(2) decomposes into 4x4 matrix columns.
    assert_eq!(mix_ops.len(), 4);
    assert!(mix_ops.iter().all(|o| o.kind == NUC_RN_TRANSFORM_MATRIX_COL));
    // Column 3 (translation) at 50% should have tx = 20.0.
    assert!((mix_ops[3].a - 20.0).abs() < 1e-2);
}

#[test]
fn transition_reversing_shortening_and_final_sync_on_return_to_start() {
    let css = r#"
        .box { opacity: 1; background-color: #000000; transition: opacity 1000ms linear, background-color 1000ms linear; }
        .box.dim { opacity: 0; background-color: #ffffff; }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "box", &[], &[]);
    eng.commit(1, |_| {});

    // Start 1.0 -> 0.0 at t=0.
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "box dim", &[], &[]);
    eng.commit(1, |_| {});

    // Tick at 400ms (40%): opacity = 0.6, bg = #666666 (102).
    let mut mid_op = 0.0;
    let mut mid_r = 0u32;
    eng.motion_tick(
        400.0,
        |p, _| {
            mid_op = p.opacity;
            mid_r = (p.background_color >> 16) & 0xFF;
        },
        |_| {},
    );
    assert!((mid_op - 0.6).abs() < 1e-3);
    assert!((mid_r as i32 - 102).abs() <= 1);

    // Reverse back to initial class "box" at t=400ms!
    // CSS Transitions 1 §3.1: reversing shortening factor = 0.4 => takes 400ms (ends at t=800ms).
    eng.set_now_ms(400.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "box", &[], &[]);
    eng.commit(1, |_| {});

    // At t=600ms (halfway back): opacity should be 0.8 (no jump!), bg ~ 51.
    let mut rev_op = 0.0;
    let mut rev_r = 0u32;
    eng.motion_tick(
        600.0,
        |p, _| {
            rev_op = p.opacity;
            rev_r = (p.background_color >> 16) & 0xFF;
        },
        |_| {},
    );
    assert!((rev_op - 0.8).abs() < 1e-2, "reversing mid opacity: {rev_op}");
    assert!((rev_r as i32 - 51).abs() <= 2, "reversing mid red: {rev_r}");

    // At t=800ms: settles back at initial 1.0 & #000000 with FINAL_SYNC + OPACITY & BG bits set!
    let mut final_flags = 0u32;
    let mut final_changed_visual = 0u64;
    let mut final_op = 0.0f32;
    let (n, sched) = eng.motion_tick(
        800.0,
        |p, f| {
            final_flags = f;
            final_changed_visual = p.changed_visual_mask;
            final_op = p.opacity;
        },
        |_| {},
    );
    assert_eq!(n, 1);
    assert_ne!(final_flags & NUC_RN_MOTION_FRAME_FINAL_SYNC, 0);
    assert_ne!(final_changed_visual & NUC_RN_VISUAL_OPACITY, 0);
    assert_ne!(final_changed_visual & NUC_RN_VISUAL_BACKGROUND_COLOR, 0);
    assert!((final_op - 1.0).abs() < 1e-4);
    assert_eq!(sched.mode, NUC_RN_WAKE_OFF);
}

#[test]
fn spring_transition_inherits_velocity_on_interruption() {
    let css = r#"
        .ball { transform: translateX(0px); transition: transform 400ms -nuc-spring(0.2); }
        .ball.right { transform: translateX(200px); }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "ball", &[], &[]);
    eng.commit(1, |_| {});

    // Start moving right 0 -> 200 at t=0.
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "ball right", &[], &[]);
    eng.commit(1, |_| {});

    // At t=100ms, moving rapidly right.
    let mut x_at_100 = 0.0f32;
    eng.motion_tick(
        100.0,
        |p, _| {
            x_at_100 = read_transforms(p)[0].a;
        },
        |_| {},
    );
    assert!(x_at_100 > 30.0 && x_at_100 < 200.0, "x_at_100={x_at_100}");

    // Interrupt at t=100ms and reverse target back to 0px!
    eng.set_now_ms(100.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "ball", &[], &[]);
    eng.commit(1, |_| {});

    // 16ms later (t=116ms), because of inherited rightward velocity, the spring should briefly
    // continue further right (x_at_116 > x_at_100) before curving back toward 0!
    let mut x_at_116 = 0.0f32;
    eng.motion_tick(
        116.0,
        |p, _| {
            x_at_116 = read_transforms(p)[0].a;
        },
        |_| {},
    );
    assert!(
        x_at_116 > x_at_100,
        "expected spring momentum carry-through: x_at_100={x_at_100}, x_at_116={x_at_116}"
    );
}

#[test]
fn discrete_allow_discrete_and_display_none_hold() {
    let css = r#"
        .panel {
            display: flex;
            opacity: 1;
            mix-blend-mode: normal;
            visibility: visible;
            transition: display 300ms allow-discrete, mix-blend-mode 200ms linear allow-discrete, visibility 200ms linear, opacity 300ms linear;
        }
        .panel.closed {
            display: none;
            opacity: 0;
            mix-blend-mode: multiply;
            visibility: hidden;
        }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "panel", &[], &[]);
    eng.commit(1, |_| {});

    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "panel closed", &[], &[]);
    eng.commit(1, |_| {});

    // At t=50ms: display held as flex, mix-blend-mode still normal, visibility visible, opacity fading.
    eng.motion_tick(50.0, |_, _| {}, |_| {});
    let r50 = eng.get_resolved(1, 1).unwrap();
    assert_eq!(r50.display, NUC_RN_DISPLAY_FLEX);
    assert_eq!(r50.mix_blend_mode, NUC_RN_BLEND_MODE_NORMAL);
    assert_eq!(r50.visibility, NUC_RN_VISIBILITY_VISIBLE);
    assert!(r50.opacity > 0.7 && r50.opacity < 0.9);

    // At t=120ms (past 50% of 200ms): discrete mix-blend-mode flipped to multiply,
    // while visibility stays visible on (0, 1) per CSS spec, and display stays flex!
    eng.motion_tick(120.0, |_, _| {}, |_| {});
    let r120 = eng.get_resolved(1, 1).unwrap();
    assert_eq!(r120.display, NUC_RN_DISPLAY_FLEX);
    assert_eq!(r120.mix_blend_mode, NUC_RN_BLEND_MODE_MULTIPLY);
    assert_eq!(r120.visibility, NUC_RN_VISIBILITY_VISIBLE);

    // At t=200ms: visibility reaches endpoint -> hidden; display still flex until 300ms.
    eng.motion_tick(200.0, |_, _| {}, |_| {});
    let r200 = eng.get_resolved(1, 1).unwrap();
    assert_eq!(r200.display, NUC_RN_DISPLAY_FLEX);
    assert_eq!(r200.visibility, NUC_RN_VISIBILITY_HIDDEN);

    // At t=300ms: display hold expires -> display becomes none with LAYOUT flag!
    let mut end_flags = 0u32;
    let mut end_display = NUC_RN_DISPLAY_FLEX;
    eng.motion_tick(
        300.0,
        |p, f| {
            end_flags = f;
            end_display = p.display;
        },
        |_| {},
    );
    assert_eq!(end_display, NUC_RN_DISPLAY_NONE);
    assert_ne!(end_flags & NUC_RN_MOTION_FRAME_LAYOUT, 0);
}

#[test]
fn starting_style_enters_without_flash() {
    let css = r#"
        .card {
            opacity: 1;
            transform: translateY(0px);
            transition: opacity 200ms linear, transform 200ms linear;
            @starting-style {
                opacity: 0;
                transform: translateY(20px);
            }
        }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(500.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "card", &[], &[]);

    let mut mount_op = -1.0f32;
    let mut mount_ty = -1.0f32;
    eng.commit(1, |p| {
        mount_op = p.opacity;
        mount_ty = read_transforms(p)[0].b;
    });
    assert!((mount_op - 0.0).abs() < 1e-4, "mount opacity should start at 0: {mount_op}");
    assert!((mount_ty - 20.0).abs() < 1e-2, "mount ty should start at 20: {mount_ty}");

    let mut mid_op = 0.0f32;
    let mut mid_ty = 0.0f32;
    eng.motion_tick(
        600.0,
        |p, _| {
            mid_op = p.opacity;
            mid_ty = read_transforms(p)[0].b;
        },
        |_| {},
    );
    assert!((mid_op - 0.5).abs() < 1e-2);
    assert!((mid_ty - 10.0).abs() < 1e-1);

    let (_, sched_end) = eng.motion_tick(700.0, |_, _| {}, |_| {});
    assert_eq!(sched_end.mode, NUC_RN_WAKE_OFF);
    let final_p = eng.get_resolved(1, 1).unwrap();
    assert!((final_p.opacity - 1.0).abs() < 1e-4);
}

#[test]
fn layout_transitions_emit_layout_flag() {
    let css = r#"
        .drawer {
            width: 100px;
            height: 0px;
            padding-top: 8px;
            border-style: solid;
            border-top-width: 1px;
            transition: width 200ms linear, height 200ms linear, padding-top 200ms linear, border-top-width 200ms linear;
        }
        .drawer.open {
            width: 300px;
            height: 50%;
            padding-top: 24px;
            border-top-width: 5px;
        }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "drawer", &[], &[]);
    eng.commit(1, |_| {});

    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "drawer open", &[], &[]);
    eng.commit(1, |_| {});

    let mut flags = 0u32;
    let mut w = NucRnDim::default();
    let mut h = NucRnDim::default();
    let mut pt = NucRnDim::default();
    let mut bw = 0.0f32;
    eng.motion_tick(
        100.0,
        |p, f| {
            flags = f;
            w = p.width;
            h = p.height;
            pt = p.padding_top;
            bw = p.border_top_width;
        },
        |_| {},
    );
    assert_ne!(flags & NUC_RN_MOTION_FRAME_LAYOUT, 0);
    assert_eq!(flags & NUC_RN_MOTION_FRAME_VISUAL_ONLY, 0);
    assert_eq!(w.unit, NUC_RN_DIM_PT);
    assert!((w.value - 200.0).abs() < 1e-2);
    // 0px -> 50% interpolates cleanly as 0% -> 50% (25% at midpoint).
    assert_eq!(h.unit, NUC_RN_DIM_PERCENT);
    assert!((h.value - 25.0).abs() < 1e-2);
    assert!((pt.value - 16.0).abs() < 1e-2);
    assert!((bw - 3.0).abs() < 1e-2);
}

#[test]
fn prefers_reduced_motion_disables_transition() {
    let css = r#"
        .btn { opacity: 1; transition: opacity 300ms linear; }
        .btn.dim { opacity: 0.3; }
        @media (prefers-reduced-motion: reduce) {
            .btn { transition: none; }
        }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    let env = NucRnEnvironment {
        reduced_motion: 1,
        ..NucRnEnvironment::default()
    };
    eng.set_environment(env);
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "btn", &[], &[]);
    eng.commit(1, |_| {});

    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "btn dim", &[], &[]);
    eng.commit(1, |_| {});

    assert_eq!(eng.motion_get_schedule(0.0).mode, NUC_RN_WAKE_OFF);
    assert!((eng.get_resolved(1, 1).unwrap().opacity - 0.3).abs() < 1e-4);
}

#[test]
fn keyframes_pause_fill_alternate_composition_and_important() {
    let css = r#"
        @keyframes pulse {
            from { opacity: 0.2; transform: scale(1); }
            to   { opacity: 1;   transform: scale(2); }
        }
        @keyframes slideAdd {
            from { transform: translateX(0px); }
            to   { transform: translateX(40px); }
        }
        .pulse {
            animation: pulse 200ms linear 100ms 2 alternate both;
        }
        .pulse.paused {
            animation-play-state: paused;
        }
        .pulse.imp {
            opacity: 0.5 !important;
        }
        .addbox {
            transform: translateX(10px);
            animation: slideAdd 200ms linear 0ms 1 forwards;
            animation-composition: add;
        }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "pulse", &[], &[]);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "addbox", &[], &[]);
    eng.commit(1, |_| {});

    // Node 1 is in its 100ms delay with fill: both -> holds from (opacity 0.2)!
    assert!((eng.get_resolved(1, 1).unwrap().opacity - 0.2).abs() < 1e-3);

    // At t=100ms: node 2 (slideAdd, composition: add over translateX(10px)) is at 50% -> 10 + 20 = 30px!
    eng.motion_tick(100.0, |_, _| {}, |_| {});
    let tr2 = read_transforms(&eng.get_resolved(1, 2).unwrap());
    assert!((tr2[0].a - 30.0).abs() < 1e-2, "composed tx: {}", tr2[0].a);

    // At t=200ms: node 1 is halfway through iter 0 (100ms into 200ms) -> opacity 0.6.
    eng.motion_tick(200.0, |_, _| {}, |_| {});
    assert!((eng.get_resolved(1, 1).unwrap().opacity - 0.6).abs() < 1e-2);

    // Pause node 1 at t=200ms, advance clock to t=1000ms -> opacity stays frozen at 0.6!
    eng.set_now_ms(200.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "pulse paused", &[], &[]);
    eng.commit(1, |_| {});
    eng.motion_tick(1000.0, |_, _| {}, |_| {});
    assert!((eng.get_resolved(1, 1).unwrap().opacity - 0.6).abs() < 1e-2);

    // Resume at t=1000ms; 200ms later (t=1200ms), elapsed active = 300ms -> halfway through
    // iter 1 (alternate = reverse: 1.0 -> 0.2 => 0.6). At t=1300ms (end of iter 1, fill both) -> 0.2!
    eng.set_now_ms(1000.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "pulse", &[], &[]);
    eng.commit(1, |_| {});
    eng.motion_tick(1300.0, |_, _| {}, |_| {});
    assert!((eng.get_resolved(1, 1).unwrap().opacity - 0.2).abs() < 1e-2);

    // `!important` declaration on node 1 beats `@keyframes` fill!
    eng.set_now_ms(1300.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "pulse imp", &[], &[]);
    eng.commit(1, |_| {});
    assert!((eng.get_resolved(1, 1).unwrap().opacity - 0.5).abs() < 1e-4);
}

#[test]
fn motion_events_all_eight_kinds_and_unsubscribed_zero_events() {
    let css = r#"
        @keyframes spin {
            from { transform: rotate(0deg); }
            to   { transform: rotate(360deg); }
        }
        .tr { opacity: 1; transition: opacity 200ms linear 50ms; }
        .tr.off { opacity: 0; }
        .an { animation: spin 100ms linear 0ms 2; }
        .none {}
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "tr", &[], &[]);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "none", &[], &[]);
    eng.upsert_node(1, 3, 0, ComponentKind::View as u32, "tr", &[], &[]);
    eng.commit(1, |_| {});

    let all_mask = 0xFFu32;
    assert!(eng.set_node_motion_events(1, 1, all_mask));
    assert!(eng.set_node_motion_events(1, 2, all_mask));
    // Node 3 stays unsubscribed (mask == 0).

    // Start transition on node 1 & 3, and 2-iteration animation on node 2.
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "tr off", &[], &[]);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "an", &[], &[]);
    eng.upsert_node(1, 3, 0, ComponentKind::View as u32, "tr off", &[], &[]);
    eng.commit(1, |_| {});

    let mut events = Vec::new();
    // Tick at t=0: transitionrun (node 1), animationstart (node 2).
    eng.motion_tick(0.0, |_, _| {}, |e| events.push(capture_event(e)));
    assert!(events.iter().all(|e| e.tag != 3), "unsubscribed node 3 emitted event");
    assert!(events.iter().any(|e| e.tag == 1 && e.kind == NUC_RN_MOTION_EVENT_TRANSITION_RUN && e.name == "opacity"));
    assert!(events.iter().any(|e| e.tag == 2 && e.kind == NUC_RN_MOTION_EVENT_ANIMATION_START && e.name == "spin"));

    // Tick at t=50ms: transitionstart (node 1).
    events.clear();
    eng.motion_tick(50.0, |_, _| {}, |e| events.push(capture_event(e)));
    assert!(events.iter().any(|e| e.tag == 1 && e.kind == NUC_RN_MOTION_EVENT_TRANSITION_START));

    // Tick at t=100ms: animationiteration (node 2, elapsed_time ~ 0.1).
    events.clear();
    eng.motion_tick(100.0, |_, _| {}, |e| events.push(capture_event(e)));
    assert!(events.iter().any(|e| e.tag == 2
        && e.kind == NUC_RN_MOTION_EVENT_ANIMATION_ITERATION
        && (e.elapsed_time - 0.1).abs() < 1e-3));

    // Tick at t=200ms: animationend (node 2, elapsed_time ~ 0.2).
    events.clear();
    eng.motion_tick(200.0, |_, _| {}, |e| events.push(capture_event(e)));
    assert!(events.iter().any(|e| e.tag == 2
        && e.kind == NUC_RN_MOTION_EVENT_ANIMATION_END
        && (e.elapsed_time - 0.2).abs() < 1e-3));

    // Tick at t=250ms: transitionend (node 1, elapsed_time ~ 0.2).
    events.clear();
    eng.motion_tick(250.0, |_, _| {}, |e| events.push(capture_event(e)));
    assert!(events.iter().any(|e| e.tag == 1
        && e.kind == NUC_RN_MOTION_EVENT_TRANSITION_END
        && (e.elapsed_time - 0.2).abs() < 1e-3));

    // Verify transitioncancel & animationcancel via reset_node_motion(..., EMIT_CANCEL).
    eng.set_now_ms(300.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "tr", &[], &[]);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "none", &[], &[]);
    eng.commit(1, |_| {});
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "an", &[], &[]);
    eng.commit(1, |_| {});

    eng.set_now_ms(380.0);
    eng.reset_node_motion(1, 1, NUC_RN_RESET_MOTION_EMIT_CANCEL);
    eng.reset_node_motion(1, 2, NUC_RN_RESET_MOTION_EMIT_CANCEL);
    events.clear();
    eng.motion_tick(380.0, |_, _| {}, |e| events.push(capture_event(e)));
    assert!(events.iter().any(|e| e.tag == 1 && e.kind == NUC_RN_MOTION_EVENT_TRANSITION_CANCEL));
    assert!(events.iter().any(|e| e.tag == 2 && e.kind == NUC_RN_MOTION_EVENT_ANIMATION_CANCEL));
}

#[test]
fn reset_motion_recycling_subtree_and_auto_cleanup() {
    let css = r#"
        .cell { opacity: 1; transition: opacity 400ms linear; }
        .cell.faded { opacity: 0.2; }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 10, 0, ComponentKind::View as u32, "cell", &[], &[]);
    eng.upsert_node(1, 11, 10, ComponentKind::View as u32, "cell", &[], &[]);
    eng.commit(1, |_| {});

    // Start transitions on parent & child.
    eng.upsert_node(1, 10, 0, ComponentKind::View as u32, "cell faded", &[], &[]);
    eng.upsert_node(1, 11, 10, ComponentKind::View as u32, "cell faded", &[], &[]);
    eng.commit(1, |_| {});
    eng.motion_tick(100.0, |_, _| {}, |_| {});
    assert!((eng.get_resolved(1, 11).unwrap().opacity - 0.8).abs() < 1e-2);

    // FlashList recycles cell 10 subtree!
    let reset_count = eng.reset_node_motion(1, 10, NUC_RN_RESET_MOTION_SUBTREE);
    assert_eq!(reset_count, 2);
    // Because visual-only frames had moved platform views, an immediate WAKE_ONCE flush is
    // scheduled to snap platform UI views via VISUAL_ONLY | FINAL_SYNC.
    assert_eq!(eng.motion_get_schedule(100.0).mode, NUC_RN_WAKE_ONCE);

    // An intermediate commit before the recycled props arrive (same target "cell faded")
    // MUST NOT prematurely consume `skip_next_transition`.
    eng.set_now_ms(100.0);
    eng.commit(1, |_| {});

    // Next style update (recycled item binds fresh class "cell") MUST snap immediately without animating!
    eng.set_now_ms(102.0);
    eng.upsert_node(1, 10, 0, ComponentKind::View as u32, "cell", &[], &[]);
    eng.upsert_node(1, 11, 10, ComponentKind::View as u32, "cell", &[], &[]);
    eng.commit(1, |_| {});
    assert!((eng.get_resolved(1, 11).unwrap().opacity - 1.0).abs() < 1e-4);

    // Immediate FINAL_SYNC tick snaps both recycled UI views back to opacity=1.0 and stops ticker.
    let mut final_sync_tags = Vec::new();
    let (_, sched) = eng.motion_tick(
        102.0,
        |patch, flags| {
            assert_ne!(flags & NUC_RN_MOTION_FRAME_FINAL_SYNC, 0);
            assert_ne!(flags & NUC_RN_MOTION_FRAME_VISUAL_ONLY, 0);
            assert_ne!(patch.changed_visual_mask & NUC_RN_VISUAL_OPACITY, 0);
            assert!((patch.opacity - 1.0).abs() < 1e-4);
            final_sync_tags.push(patch.tag);
        },
        |_| {},
    );
    final_sync_tags.sort();
    assert_eq!(final_sync_tags, vec![10, 11]);
    assert_eq!(sched.mode, NUC_RN_WAKE_OFF);

    // Subsequent update (user interacts with recycled item) animates normally again!
    eng.set_now_ms(200.0);
    eng.upsert_node(1, 11, 10, ComponentKind::View as u32, "cell faded", &[], &[]);
    eng.commit(1, |_| {});
    assert_eq!(eng.motion_get_schedule(200.0).mode, NUC_RN_WAKE_EVERY_FRAME);

    // remove_node & remove_surface clean up all active motion cleanly.
    eng.remove_node(1, 11);
    assert_eq!(eng.motion_get_schedule(200.0).mode, NUC_RN_WAKE_OFF);
    eng.remove_surface(1);
    assert_eq!(eng.motion_get_schedule(200.0).active_nodes, 0);
}

#[test]
fn zero_overhead_fast_path_when_sheet_declares_no_motion() {
    let css = r#"
        .card { padding: 12px; background-color: #ffffff; }
        .dark .card { background-color: #111111; }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    for i in 1..=1000 {
        eng.upsert_node(1, i, 0, ComponentKind::View as u32, "card", &[], &[]);
    }
    eng.commit(1, |_| {});
    eng.set_root_classes("dark");
    let emitted = eng.commit(1, |_| {});
    assert_eq!(emitted, 1000);
    assert_eq!(eng.motion_get_schedule(0.0).mode, NUC_RN_WAKE_OFF);
    assert_eq!(eng.motion_get_schedule(0.0).active_nodes, 0);
    // B1: non-motion stylesheet returns txn_id == 0 (O(1), zero allocations).
    assert_eq!(eng.motion_begin_commit(1), 0);
}

#[test]
fn b1_speculative_commit_rollback_preserves_live_transitions_keyframes_and_plain_nodes() {
    let css = r#"
        @keyframes spin {
            from { transform: rotate(0deg); }
            to   { transform: rotate(360deg); }
        }
        .drawer { width: 100px; transition: width 400ms linear; }
        .drawer.open { width: 300px; }
        .drawer.wide { width: 500px; }
        .spinner { animation: spin 400ms linear infinite; }
        .plain { background-color: #111111; }
        .plain.alt { background-color: #222222; }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "drawer", &[], &[]);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "spinner", &[], &[]);
    eng.upsert_node(1, 3, 0, ComponentKind::View as u32, "plain", &[], &[]);
    eng.commit(1, |_| {});

    // Start layout transition 100 -> 300 at t=0.
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "drawer open", &[], &[]);
    eng.commit(1, |_| {});

    // Advance to t=100ms: drawer width = 150px, spinner angle = 90deg.
    eng.motion_tick(100.0, |_, _| {}, |_| {});
    assert!((eng.get_resolved(1, 1).unwrap().width.value - 150.0).abs() < 1e-1);
    assert!((read_transforms(&eng.get_resolved(1, 2).unwrap())[0].d - 90.0).abs() < 1.0);

    // Speculative Commit A at t=100ms modifies drawer to `.wide` (500px), touches plain node,
    // and is then rolled back!
    let txn_a = eng.motion_begin_commit(1);
    assert_ne!(txn_a, 0);
    eng.set_now_ms(100.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "drawer wide", &[], &[]);
    eng.upsert_node(1, 3, 0, ComponentKind::View as u32, "plain alt", &[], &[]);
    eng.commit(1, |_| {});

    // Roll back Commit A (tree restore + motion txn rollback).
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "drawer open", &[], &[]);
    eng.upsert_node(1, 3, 0, ComponentKind::View as u32, "plain", &[], &[]);
    eng.motion_rollback_txn(txn_a);

    // Winning Commit B at t=100ms commits the restored classes (plus commits its txn).
    let txn_b = eng.motion_begin_commit(1);
    assert_ne!(txn_b, 0);
    eng.set_now_ms(100.0);
    eng.commit(1, |_| {});
    eng.motion_commit_txn(txn_b);

    // Advance to t=200ms (50% of original 400ms transition & animation):
    // - drawer MUST still be smoothly transitioning 100 -> 300 (at 200px, NOT cancelled/snapped!)
    // - spinner MUST still be at 180deg (NOT restarted at t=100ms!)
    // - plain node MUST NOT have HAS_MOTION flag!
    eng.motion_tick(200.0, |_, _| {}, |_| {});
    let r1 = eng.get_resolved(1, 1).unwrap();
    assert!((r1.width.value - 200.0).abs() < 1.0, "drawer width at 200ms: {}", r1.width.value);
    let r2 = eng.get_resolved(1, 2).unwrap();
    assert!((read_transforms(&r2)[0].d - 180.0).abs() < 1.0, "spinner angle at 200ms");
    let r3 = eng.get_resolved(1, 3).unwrap();
    assert_eq!(r3.flags & NUC_RN_PATCH_FLAG_HAS_MOTION, 0, "plain node must not gain HAS_MOTION");

    // Subsequent transition on drawer still animates (skip_next_transition was NOT armed!).
    eng.motion_tick(400.0, |_, _| {}, |_| {});
    eng.set_now_ms(400.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "drawer", &[], &[]);
    eng.commit(1, |_| {});
    assert_eq!(eng.motion_get_schedule(400.0).mode, NUC_RN_WAKE_EVERY_FRAME);
}

#[test]
fn m3_transition_declared_only_on_new_rule_starts_immediately() {
    let css = r#"
        .a { opacity: 1; transform: translateX(0px); }
        .a.on { opacity: 0; transform: translateX(100px); transition: opacity 1s linear, transform 1s linear; }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "a", &[], &[]);
    eng.commit(1, |_| {});
    assert_eq!(eng.motion_get_schedule(0.0).mode, NUC_RN_WAKE_OFF);

    // Switch to `.a.on` where transition is declared ONLY in the new rule.
    eng.set_now_ms(100.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "a on", &[], &[]);
    eng.commit(1, |_| {});

    let sched = eng.motion_get_schedule(100.0);
    assert_eq!(sched.mode, NUC_RN_WAKE_EVERY_FRAME);
    assert_eq!(sched.active_nodes, 1);

    // At t=600ms (50%): opacity = 0.5, translateX = 50px!
    eng.motion_tick(600.0, |_, _| {}, |_| {});
    let res = eng.get_resolved(1, 1).unwrap();
    assert!((res.opacity - 0.5).abs() < 1e-2, "mid opacity: {}", res.opacity);
    let trs = read_transforms(&res);
    assert_eq!(trs.len(), 1);
    assert!((trs[0].a - 50.0).abs() < 1e-1, "mid tx: {}", trs[0].a);
}

#[test]
fn m4_transform_identity_padding_preserves_percent_and_refuses_percent_matrix() {
    let css = r#"
        .card { transform: translateX(-50%); transition: transform 200ms linear; }
        .card.zoom { transform: translateX(-50%) scale(2); }
        .card.rot { transform: rotate(90deg); }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "card", &[], &[]);
    eng.commit(1, |_| {});

    // translateX(-50%) -> translateX(-50%) scale(2): identity-padded pairwise, keeping PERCENT!
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "card zoom", &[], &[]);
    eng.commit(1, |_| {});
    eng.motion_tick(100.0, |_, _| {}, |_| {});
    let trs = read_transforms(&eng.get_resolved(1, 1).unwrap());
    assert_eq!(trs.len(), 2, "expected pairwise [translate, scale], got {trs:?}");
    assert_eq!(trs[0].kind, NUC_RN_TRANSFORM_TRANSLATE);
    assert_eq!(trs[0].x_unit, NUC_RN_DIM_PERCENT);
    assert!((trs[0].a - (-50.0)).abs() < 1e-2);
    assert_eq!(trs[1].kind, NUC_RN_TRANSFORM_SCALE);
    assert!((trs[1].a - 1.5).abs() < 1e-2);

    // Mismatched translateX(-50%) -> rotate(90deg) must NOT enter matrix path treating -50% as -50pt.
    eng.motion_tick(200.0, |_, _| {}, |_| {});
    eng.set_now_ms(300.0);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "card", &[], &[]);
    eng.commit(1, |_| {});
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "card rot", &[], &[]);
    eng.commit(1, |_| {});
    eng.motion_tick(400.0, |_, _| {}, |_| {});
    let trs2 = read_transforms(&eng.get_resolved(1, 2).unwrap());
    assert!(
        trs2.iter().all(|o| o.kind != NUC_RN_TRANSFORM_MATRIX_COL),
        "must not convert non-zero % translate into pixel matrix: {trs2:?}"
    );
}

#[test]
fn m5_discrete_transition_stable_tokens_handle_reversal_and_unrelated_commits() {
    let css = r#"
        .txt { font-weight: 700; opacity: 1; transition: font-weight 200ms linear allow-discrete; }
        .txt.light { font-weight: 400; }
        .txt.dim { opacity: 0.5; }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::Text as u32, "txt", &[], &[]);
    eng.commit(1, |_| {});

    // Start discrete font-weight 700 -> 400 (flips at t=100ms).
    eng.upsert_node(1, 1, 0, ComponentKind::Text as u32, "txt light", &[], &[]);
    eng.commit(1, |_| {});
    assert_eq!(eng.get_resolved(1, 1).unwrap().font_weight, 700);

    // Unrelated commit at t=40ms (adds .dim): MUST NOT restart or cancel the font-weight flip!
    eng.set_now_ms(40.0);
    eng.upsert_node(1, 1, 0, ComponentKind::Text as u32, "txt light dim", &[], &[]);
    eng.commit(1, |_| {});
    assert_eq!(eng.get_resolved(1, 1).unwrap().font_weight, 700);

    // Reverse back to 700 BEFORE 50% (at t=60ms): cancels cleanly (`Decision::Nothing`) and goes WAKE_OFF!
    eng.set_now_ms(60.0);
    eng.upsert_node(1, 1, 0, ComponentKind::Text as u32, "txt dim", &[], &[]);
    eng.commit(1, |_| {});
    assert_eq!(eng.get_resolved(1, 1).unwrap().font_weight, 700);
    assert_eq!(eng.motion_get_schedule(60.0).mode, NUC_RN_WAKE_OFF);
}

#[test]
fn m6_reset_mid_layout_transition_syncs_shadow_tree_to_target() {
    let css = r#"
        .box { width: 100px; transition: width 200ms linear; }
        .box.wide { width: 200px; }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "box", &[], &[]);
    eng.commit(1, |_| {});

    // Start layout transition 100 -> 200, tick to 50% (width=150).
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "box wide", &[], &[]);
    eng.commit(1, |_| {});
    eng.motion_tick(100.0, |_, _| {}, |_| {});
    assert!((eng.get_resolved(1, 1).unwrap().width.value - 150.0).abs() < 1e-1);

    // Reset mid-flight -> commit MUST emit patch updating width from 150 -> 200!
    assert_eq!(eng.reset_node_motion(1, 1, 0), 1);
    let mut emitted_widths = Vec::new();
    eng.commit(1, |p| {
        if (p.changed_layout_mask & NUC_RN_LAYOUT_WIDTH) != 0 {
            emitted_widths.push(p.width.value);
        }
    });
    assert_eq!(emitted_widths.len(), 1, "commit after layout reset must emit width diff");
    assert!((emitted_widths[0] - 200.0).abs() < 1e-2);

    // Also verify reset -> motion_tick (without commit) emits LAYOUT | FINAL_SYNC with width=100!
    eng.set_now_ms(1000.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "box", &[], &[]);
    eng.commit(1, |_| {});
    eng.motion_tick(1100.0, |_, _| {}, |_| {});
    assert!((eng.get_resolved(1, 1).unwrap().width.value - 150.0).abs() < 1e-1);

    assert_eq!(eng.reset_node_motion(1, 1, 0), 1);
    let mut tick_flags = 0u32;
    let mut tick_w = 0.0f32;
    let (n, sched) = eng.motion_tick(
        1100.0,
        |p, f| {
            tick_flags = f;
            tick_w = p.width.value;
        },
        |_| {},
    );
    assert_eq!(n, 1);
    assert_ne!(tick_flags & NUC_RN_MOTION_FRAME_LAYOUT, 0);
    assert_ne!(tick_flags & NUC_RN_MOTION_FRAME_FINAL_SYNC, 0);
    assert!((tick_w - 100.0).abs() < 1e-2);
    assert_eq!(sched.mode, NUC_RN_WAKE_OFF);
}

#[test]
fn m1_reset_without_prop_change_does_not_disable_transitions_forever() {
    let css = r#"
        .item { opacity: 1; transition: opacity 200ms linear; }
        .item.dim { opacity: 0.2; }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "item", &[], &[]);
    eng.commit(1, |_| {});

    // Call resetMotion WITHOUT changing props, followed by its own flush commit.
    eng.reset_node_motion(1, 1, 0);
    eng.set_now_ms(0.0);
    eng.commit(1, |_| {});

    // 5 seconds later, user toggles `.dim`: MUST animate normally!
    eng.set_now_ms(5000.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "item dim", &[], &[]);
    eng.commit(1, |_| {});
    assert_eq!(eng.motion_get_schedule(5000.0).mode, NUC_RN_WAKE_EVERY_FRAME);
}

#[test]
fn m2_ancestor_display_none_stops_child_motion_and_triggers_starting_style_on_return() {
    let css = r#"
        @keyframes pulse {
            from { opacity: 0.2; }
            to   { opacity: 1; }
        }
        .wrap { display: flex; }
        .wrap.hidden { display: none; }
        .child {
            opacity: 1;
            transition: opacity 200ms linear;
            animation: pulse 200ms linear infinite;
            @starting-style { opacity: 0; }
        }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "wrap", &[], &[]);
    eng.upsert_node(1, 2, 1, ComponentKind::View as u32, "child", &[], &[]);
    eng.set_children(1, 1, &[2]);
    eng.commit(1, |_| {});
    assert!(eng.set_node_motion_events(1, 2, 0xFF));
    assert_eq!(eng.motion_get_schedule(0.0).mode, NUC_RN_WAKE_EVERY_FRAME);

    // Hide ancestor -> child animation & transition cancel and ticker goes WAKE_OFF!
    eng.set_now_ms(50.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "wrap hidden", &[], &[]);
    eng.commit(1, |_| {});
    let mut cancel_events = Vec::new();
    let (_, sched_hidden) = eng.motion_tick(50.0, |_, _| {}, |e| cancel_events.push(capture_event(e)));
    assert!(cancel_events.iter().any(|e| e.tag == 2 && e.kind == NUC_RN_MOTION_EVENT_ANIMATION_CANCEL));
    assert_eq!(sched_hidden.mode, NUC_RN_WAKE_OFF);

    // No further events while ancestor stays display: none.
    let mut hidden_events = Vec::new();
    eng.motion_tick(500.0, |_, _| {}, |e| hidden_events.push(capture_event(e)));
    assert!(hidden_events.is_empty());

    // Show ancestor again -> child re-enters with @starting-style (opacity starts at 0)!
    eng.set_now_ms(600.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "wrap", &[], &[]);
    eng.commit(1, |_| {});
    assert!((eng.get_resolved(1, 2).unwrap().opacity - 0.0).abs() < 1e-3);
    assert_eq!(eng.motion_get_schedule(600.0).mode, NUC_RN_WAKE_EVERY_FRAME);
}

#[test]
fn m3_m4_event_accuracy_forwards_no_cancel_delay_excluded_unmatched_elapsed_and_reset_prunes_due() {
    let css = r#"
        @keyframes fade {
            from { opacity: 0; }
            to   { opacity: 1; }
        }
        .fwd { animation: fade 100ms linear 50ms 1 forwards; }
        .none {}
        .tr { opacity: 1; transition: opacity 200ms linear; }
        .tr.off { opacity: 0; }
        .tr.off.notr { transition: none; }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "fwd", &[], &[]);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "fwd", &[], &[]);
    eng.upsert_node(1, 3, 0, ComponentKind::View as u32, "tr", &[], &[]);
    eng.upsert_node(1, 4, 0, ComponentKind::View as u32, "tr", &[], &[]);
    eng.commit(1, |_| {});
    for tag in 1..=4 {
        eng.set_node_motion_events(1, tag, 0xFF);
    }

    // 1. Node 2 cancelled mid-animation (at t=100ms, delay=50ms -> elapsed_time MUST be 0.05s, NOT 0.10s!).
    eng.set_now_ms(100.0);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "none", &[], &[]);
    eng.commit(1, |_| {});
    let mut evs = Vec::new();
    eng.motion_tick(100.0, |_, _| {}, |e| evs.push(capture_event(e)));
    let cancel2 = evs
        .iter()
        .find(|e| e.tag == 2 && e.kind == NUC_RN_MOTION_EVENT_ANIMATION_CANCEL)
        .expect("expected animationcancel on node 2");
    assert!((cancel2.elapsed_time - 0.05).abs() < 1e-3, "elapsed={}", cancel2.elapsed_time);

    // 2. Node 1 finishes at t=150ms (forwards), then animation is removed at t=200ms: NO animationcancel!
    eng.motion_tick(160.0, |_, _| {}, |_| {});
    eng.set_now_ms(200.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "none", &[], &[]);
    eng.commit(1, |_| {});
    evs.clear();
    eng.motion_tick(200.0, |_, _| {}, |e| evs.push(capture_event(e)));
    assert!(
        !evs.iter().any(|e| e.tag == 1 && e.kind == NUC_RN_MOTION_EVENT_ANIMATION_CANCEL),
        "finished forwards animation must not emit animationcancel: {evs:?}"
    );

    // 3. Node 3 unmatched transitioncancel reports actual elapsed_time (~0.08s, NOT 0.0s!).
    eng.set_now_ms(300.0);
    eng.upsert_node(1, 3, 0, ComponentKind::View as u32, "tr off", &[], &[]);
    eng.commit(1, |_| {});
    eng.set_now_ms(380.0);
    eng.upsert_node(1, 3, 0, ComponentKind::View as u32, "tr off notr", &[], &[]);
    eng.commit(1, |_| {});
    evs.clear();
    eng.motion_tick(380.0, |_, _| {}, |e| evs.push(capture_event(e)));
    let cancel3 = evs
        .iter()
        .find(|e| e.tag == 3 && e.kind == NUC_RN_MOTION_EVENT_TRANSITION_CANCEL)
        .expect("expected unmatched transitioncancel on node 3");
    assert!((cancel3.elapsed_time - 0.08).abs() < 1e-3, "unmatched elapsed={}", cancel3.elapsed_time);

    // 4. m4: Node 4 reset_node_motion(EMIT_CANCEL) prunes future transitionend so it never fires!
    eng.set_now_ms(500.0);
    eng.upsert_node(1, 4, 0, ComponentKind::View as u32, "tr off", &[], &[]);
    eng.commit(1, |_| {});
    eng.set_now_ms(550.0);
    eng.reset_node_motion(1, 4, NUC_RN_RESET_MOTION_EMIT_CANCEL);
    evs.clear();
    eng.motion_tick(550.0, |_, _| {}, |e| evs.push(capture_event(e)));
    assert!(evs.iter().any(|e| e.tag == 4 && e.kind == NUC_RN_MOTION_EVENT_TRANSITION_CANCEL));
    // Advance past original end time (t=700ms): NO stale transitionend!
    evs.clear();
    eng.motion_tick(800.0, |_, _| {}, |e| evs.push(capture_event(e)));
    assert!(
        !evs.iter().any(|e| e.tag == 4 && e.kind == NUC_RN_MOTION_EVENT_TRANSITION_END),
        "stale transitionend fired after reset_node(EMIT_CANCEL): {evs:?}"
    );
}

#[test]
fn m10_transitions_override_keyframes_visibility_spec_and_perspective_matrix() {
    let css = r#"
        @keyframes kf {
            from { opacity: 0.1; }
            to   { opacity: 0.1; }
        }
        .both {
            opacity: 1;
            transition: opacity 200ms linear;
            animation: kf 200ms linear infinite;
        }
        .both.end { opacity: 0.5; }

        .vis { visibility: visible; transition: visibility 200ms linear; }
        .vis.hide { visibility: hidden; }

        .persp { transform: perspective(500px) translateX(0px); transition: transform 200ms linear; }
        .persp.alt { transform: perspective(500px) rotateY(60deg); }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "both", &[], &[]);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "vis", &[], &[]);
    eng.upsert_node(1, 3, 0, ComponentKind::View as u32, "persp", &[], &[]);
    eng.commit(1, |_| {});

    // (b) Trigger transition on node 1 while @keyframes is active (opacity: 0.1).
    // CSS Cascade 5 §6.1: transition (1.0 -> 0.5 => 0.75 at 50%) MUST override @keyframes (0.1)!
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "both end", &[], &[]);
    // (c) Trigger visibility: visible -> hidden WITHOUT allow-discrete.
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "vis hide", &[], &[]);
    // (a) Trigger mismatched perspective transform -> matrix decomposition with perspective.
    eng.upsert_node(1, 3, 0, ComponentKind::View as u32, "persp alt", &[], &[]);
    eng.commit(1, |_| {});

    eng.motion_tick(100.0, |_, _| {}, |_| {});
    let r1 = eng.get_resolved(1, 1).unwrap();
    assert!((r1.opacity - 0.75).abs() < 1e-2, "transition must beat @keyframes: {}", r1.opacity);

    let r2 = eng.get_resolved(1, 2).unwrap();
    assert_eq!(r2.visibility, NUC_RN_VISIBILITY_VISIBLE, "visibility must stay visible on (0, 1)");

    let tr3 = read_transforms(&eng.get_resolved(1, 3).unwrap());
    assert_eq!(tr3.len(), 4);
    assert!(tr3.iter().all(|o| o.kind == NUC_RN_TRANSFORM_MATRIX_COL));
    // Perspective -1/500 = -0.002 preserved cleanly in col 2 row 3 (with cos(30deg) scaling).
    assert!(tr3[2].d < -0.001 && tr3[2].d.is_finite(), "perspective entry: {}", tr3[2].d);

    // At t=200ms: transition on node 1 ends so @keyframes (0.1) shows; node 2 becomes hidden!
    eng.motion_tick(200.0, |_, _| {}, |_| {});
    assert!((eng.get_resolved(1, 1).unwrap().opacity - 0.1).abs() < 1e-2);
    assert_eq!(eng.get_resolved(1, 2).unwrap().visibility, NUC_RN_VISIBILITY_HIDDEN);

    // Reverse visibility: hidden -> visible becomes visible immediately at t=210ms (p = 0.05 > 0)!
    eng.set_now_ms(200.0);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "vis", &[], &[]);
    eng.commit(1, |_| {});
    eng.motion_tick(210.0, |_, _| {}, |_| {});
    assert_eq!(eng.get_resolved(1, 2).unwrap().visibility, NUC_RN_VISIBILITY_VISIBLE);
}

#[test]
fn n1_n2_rollback_preserves_tick_drain_reset_events_and_cleans_empty_surface() {
    let css = r#"
        .box { opacity: 1; transition: opacity 200ms linear; }
        .box.dim { opacity: 0.2; }
        .box.alt { opacity: 0.6; }
    "#;
    let mut eng = NucRnEngine::new();
    eng.set_stylesheet(&compile_rn(css)).unwrap();
    eng.set_now_ms(0.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "box", &[], &[]);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "box", &[], &[]);
    eng.commit(1, |_| {});
    assert!(eng.set_node_motion_events(1, 1, 0xFF));

    // Start a real transition on node 1 (1.0 -> 0.2 over 200ms).
    eng.set_now_ms(10.0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "box dim", &[], &[]);
    eng.commit(1, |_| {});

    // 1. Speculative commit touches node 1 BEFORE the first tick drains `transitionrun`/`transitionstart`.
    eng.set_now_ms(20.0);
    let txn1 = eng.motion_begin_commit(1);
    assert_ne!(txn1, 0);
    eng.upsert_node(1, 1, 0, ComponentKind::View as u32, "box alt", &[], &[]);
    eng.commit(1, |_| {});

    // Tick runs while `txn1` is still open: emits `transitionrun` / `transitionstart` and marks visual frames.
    let mut first_tick_events = Vec::new();
    eng.motion_tick(
        50.0,
        |_, _| {},
        |e| first_tick_events.push(capture_event(e)),
    );
    assert!(
        first_tick_events
            .iter()
            .any(|e| e.tag == 1 && e.kind == NUC_RN_MOTION_EVENT_TRANSITION_RUN)
    );
    assert!(
        first_tick_events
            .iter()
            .any(|e| e.tag == 1 && e.kind == NUC_RN_MOTION_EVENT_TRANSITION_START)
    );

    // Roll back `txn1` (simulating lost CAS): subsequent tick MUST NOT re-emit already-drained run/start events.
    eng.motion_rollback_txn(txn1);
    let mut after_rollback_events = Vec::new();
    eng.motion_tick(
        60.0,
        |_, _| {},
        |e| after_rollback_events.push(capture_event(e)),
    );
    assert!(
        !after_rollback_events.iter().any(|e| e.tag == 1
            && (e.kind == NUC_RN_MOTION_EVENT_TRANSITION_RUN
                || e.kind == NUC_RN_MOTION_EVENT_TRANSITION_START)),
        "duplicate run/start emitted after rollback: {after_rollback_events:?}"
    );

    // At t=220ms transition finishes and MUST still emit FINAL_SYNC because `had_visual_only_frames` survived rollback.
    let mut final_flags = 0u32;
    eng.motion_tick(
        220.0,
        |p, f| {
            if p.tag == 1 {
                final_flags |= f;
            }
        },
        |_| {},
    );
    assert_ne!(final_flags & NUC_RN_MOTION_FRAME_FINAL_SYNC, 0);

    // 2. `reset_node_motion` and `set_node_motion_events` between `begin_commit` and `rollback_txn` survive rollback.
    eng.set_now_ms(300.0);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "box dim", &[], &[]);
    eng.commit(1, |_| {});
    eng.motion_tick(350.0, |_, _| {}, |_| {});
    assert!((eng.get_resolved(1, 2).unwrap().opacity - 0.2).abs() > 0.1);

    let txn2 = eng.motion_begin_commit(1);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "box alt", &[], &[]);
    eng.commit(1, |_| {});
    // Explicit reset & event subscription happen while `txn2` is open.
    assert!(eng.reset_node_motion(1, 2, 0) >= 1);
    assert!(eng.set_node_motion_events(1, 2, 0xFF));
    eng.motion_rollback_txn(txn2);
    // Reset MUST still be in effect: schedule is WAKE_ONCE (for FINAL_SYNC snap), NOT EVERY_FRAME.
    assert_eq!(eng.motion_get_schedule(350.0).mode, NUC_RN_WAKE_ONCE);
    let mut reset_final_flags = 0u32;
    let (_, after_snap_sched) = eng.motion_tick(
        350.0,
        |p, f| {
            if p.tag == 2 {
                reset_final_flags |= f;
            }
        },
        |_| {},
    );
    assert_ne!(reset_final_flags & NUC_RN_MOTION_FRAME_FINAL_SYNC, 0);
    assert_eq!(after_snap_sched.mode, NUC_RN_WAKE_OFF);
    // And the event subscription added during `txn2` also survived rollback.
    eng.set_now_ms(1000.0);
    eng.upsert_node(1, 2, 0, ComponentKind::View as u32, "box", &[], &[]);
    eng.commit(1, |_| {});
    let mut sub_events = Vec::new();
    eng.motion_tick(1000.0, |_, _| {}, |e| sub_events.push(capture_event(e)));
    assert!(sub_events.iter().any(|e| e.tag == 2 && e.kind == NUC_RN_MOTION_EVENT_TRANSITION_RUN));

    // 3. N2: `remove_surface` on an empty surface with an open transaction cleans it up cleanly.
    let empty_txn = eng.motion_begin_commit(99);
    assert_ne!(empty_txn, 0);
    eng.remove_surface(99);
    // Rolling back after remove_surface is a safe no-op.
    eng.motion_rollback_txn(empty_txn);
}
