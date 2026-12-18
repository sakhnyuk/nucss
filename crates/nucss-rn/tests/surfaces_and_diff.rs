//! Stage 4 integration tests: upsert idempotency, incremental invalidation,
//! 3x64-bit present/changed/reset masks, 1000-node theme switch (`changed_layout_mask == 0`),
//! Multi-Surface isolation + 50x Modal leak test, FOCUS_WITHIN, get_resolved, get_var, hot reload.

use std::collections::HashMap;
use std::time::Instant;

use nucss_rn::patch::*;
use nucss_rn::{ComponentKind, NucRnEngine};

fn compile_bytes(css: &str) -> Vec<u8> {
    let compiled = css_compiler::compile(&[("test.css", css)])
        .unwrap_or_else(|errs| panic!("CSS compile failed: {errs:?}"));
    postcard::to_allocvec(&compiled.sheet).expect("postcard encode failed")
}

fn commit_map(engine: &mut NucRnEngine, surface_id: i32) -> HashMap<i32, NucRnStylePatch> {
    let mut out = HashMap::new();
    engine.commit(surface_id, |p| {
        out.insert(p.tag, *p);
    });
    out
}

#[test]
fn generic_fonts_are_distinct_from_named_faces_with_the_same_native_spelling() {
    let mut engine = NucRnEngine::new();
    engine
        .set_stylesheet(&compile_bytes(
            r#".a {font-family: "System"} .b {font-family: system-ui}
               .c {font-family: "serif"} .d {font-family: serif}"#,
        ))
        .unwrap();
    for (class, generic) in [("a", 0), ("b", 1), ("a", 0), ("c", 0), ("d", 1)] {
        engine.upsert_node(1, 1, 0, ComponentKind::Text as u32, class, &[], &[]);
        let patch = commit_map(&mut engine, 1)[&1];
        assert_ne!(patch.changed_text_mask & NUC_RN_TEXT_FONT_FAMILY, 0);
        assert_eq!(patch.font_family_is_generic, generic);
    }
}

#[test]
fn upsert_node_is_strictly_idempotent() {
    let css = r#"
        .card { background-color: #ffffff; padding: 12px; }
        .card[data-active="1"] { border-style: solid; border-width: 1px; border-color: #007aff; }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    assert!(engine.upsert_node(
        1,
        10,
        0,
        ComponentKind::View as u32,
        "card extra",
        &[("data-active", "1"), ("aria-label", "hello")],
        &[("--x", "12px"), ("--c", "#ff0000")],
    ));
    let emitted1 = engine.commit(1, |_| {});
    assert_eq!(emitted1, 1);

    // Repeat with identical data (even different class/attr order & whitespace): pure no-op!
    assert!(!engine.upsert_node(
        1,
        10,
        0,
        ComponentKind::View as u32,
        "  extra   card  ",
        &[("aria-label", "hello"), ("data-active", "1")],
        &[("--c", "#ff0000"), ("--x", "12px")],
    ));
    let emitted2 = engine.commit(1, |_| {});
    assert_eq!(emitted2, 0);
    assert_eq!(engine.metrics().last_commit_visited, 0);
}

#[test]
fn thousand_node_theme_switch_emits_zero_layout_changes_and_local_active_is_incremental() {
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
        .screen {
            flex-direction: column;
            background-color: var(--bg);
            padding: 16px;
            row-gap: 8px;
        }
        .card {
            flex-direction: row;
            align-items: center;
            padding: 12px;
            border-radius: 10px;
            border-style: solid;
            border-width: 1px;
            border-color: var(--border);
            background-color: var(--card-bg);
            height: 56px;
        }
        .title {
            font-size: 16px;
            font-weight: 600;
            color: var(--fg);
        }
        .action {
            padding: 8px;
            background-color: #2563eb;
        }
        .action:active {
            opacity: 0.7;
        }
    "#;

    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    // Build 1000 nodes: 1 screen + 333 cards * 3 nodes (card + title + action/plain view).
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "screen", &[], &[]);
    let mut tag = 2i32;
    let mut first_action_tag = 0i32;
    let mut first_plain_title_tag = 0i32;
    for i in 0..333 {
        let card_tag = tag;
        tag += 1;
        let title_tag = tag;
        tag += 1;
        let child_tag = tag;
        tag += 1;
        engine.upsert_node(1, card_tag, 1, ComponentKind::View as u32, "card", &[], &[]);
        engine.upsert_node(
            1,
            title_tag,
            card_tag,
            ComponentKind::Text as u32,
            "title",
            &[],
            &[],
        );
        let cls = if i == 0 { "action" } else { "card" };
        engine.upsert_node(
            1,
            child_tag,
            card_tag,
            ComponentKind::Pressable as u32,
            cls,
            &[],
            &[],
        );
        if i == 0 {
            first_action_tag = child_tag;
            first_plain_title_tag = title_tag;
        }
    }
    assert_eq!(engine.metrics().node_count, 1000);

    // Initial mount commit.
    let t0 = Instant::now();
    let mount_emitted = engine.commit(1, |_| {});
    let mount_us = t0.elapsed().as_micros();
    assert_eq!(mount_emitted, 1000);

    // Switch `:root[data-theme="dark"]`: MUST emit ZERO layout changes across all 1000 nodes!
    assert!(engine.set_root_attr("data-theme", Some("dark")));
    let t1 = Instant::now();
    let mut theme_patches = 0usize;
    let mut any_layout_change = false;
    engine.commit(1, |p| {
        theme_patches += 1;
        if (p.changed_layout_mask | p.reset_layout_mask) != 0 {
            any_layout_change = true;
        }
        // Only color/visual/text bits changed.
        assert_eq!(p.changed_layout_mask, 0, "tag {} had layout change", p.tag);
        assert_eq!(p.reset_layout_mask, 0, "tag {} had layout reset", p.tag);
    });
    let theme_us = t1.elapsed().as_micros();
    assert!(!any_layout_change);
    assert_eq!(engine.metrics().last_commit_layout_changed, 0);
    // 1 screen + 333 cards + 333 titles + 332 inner cards = 999 nodes use theme vars; `.action` has fixed blue bg.
    assert_eq!(theme_patches, 999);

    // Toggling `:active` on a node with `watched_states == 0` is a complete O(1) no-op.
    assert_eq!(engine.node_watched_states(1, first_plain_title_tag), 0);
    assert!(!engine.set_state(1, first_plain_title_tag, NUC_RN_STATE_ACTIVE));
    assert_eq!(engine.commit(1, |_| {}), 0);
    assert_eq!(engine.metrics().last_commit_visited, 0);

    // Toggling `:active` on the single `.action` button visits ONLY that 1 node!
    assert_eq!(
        engine.node_watched_states(1, first_action_tag),
        NUC_RN_STATE_ACTIVE
    );
    assert!(engine.set_state(1, first_action_tag, NUC_RN_STATE_ACTIVE));
    let t2 = Instant::now();
    let mut active_patches = Vec::new();
    engine.commit(1, |p| active_patches.push(*p));
    let active_us = t2.elapsed().as_micros();

    assert_eq!(engine.metrics().last_commit_visited, 1);
    assert_eq!(active_patches.len(), 1);
    assert_eq!(active_patches[0].tag, first_action_tag);
    assert_eq!(active_patches[0].changed_visual_mask, NUC_RN_VISUAL_OPACITY);
    assert_eq!(active_patches[0].changed_layout_mask, 0);
    assert!((active_patches[0].opacity - 0.7).abs() < 1e-5);
    assert_ne!(
        active_patches[0].flags & NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE,
        0
    );

    // Releasing `:active` puts `OPACITY` in `reset_visual_mask`.
    assert!(engine.set_state(1, first_action_tag, NUC_RN_STATE_NONE));
    let mut release_patches = Vec::new();
    engine.commit(1, |p| release_patches.push(*p));
    assert_eq!(release_patches.len(), 1);
    assert_eq!(release_patches[0].reset_visual_mask, NUC_RN_VISUAL_OPACITY);
    assert_eq!(release_patches[0].changed_visual_mask, 0);

    let _ = (mount_us, theme_us, active_us);
}

#[test]
fn multi_surface_isolation_and_fifty_modal_cycles_zero_leaks() {
    let css = r#"
        :root { --bg: #ffffff; }
        :root[data-theme="dark"] { --bg: #111111; }
        .surface-root { background-color: var(--bg); }
        .surface-root + .surface-root { border-style: solid; border-width: 4px; }
        .surface-root:nth-child(2) { opacity: 0.3; }
        .modal-card { padding: 16px; background-color: var(--bg); }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    // Surface 1 (main screen)
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "surface-root", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "modal-card", &[], &[]);
    let s1_init = commit_map(&mut engine, 1);
    assert_eq!(s1_init[&1].background_color, 0xFFFFFFFF);

    // Mount Surface 2 (<Modal>) and check sibling combinators do NOT leak across surfaces!
    engine.upsert_node(2, 100, 0, ComponentKind::View as u32, "surface-root", &[], &[]);
    engine.upsert_node(
        2,
        101,
        100,
        ComponentKind::View as u32,
        "modal-card",
        &[("data-modal", "true")],
        &[("--m", "8px")],
    );
    let s2_init = commit_map(&mut engine, 2);
    assert_eq!(s2_init[&100].background_color, 0xFFFFFFFF);
    assert_eq!(s2_init[&100].present_layout_mask & NUC_RN_LAYOUT_BORDER_TOP_WIDTH, 0);
    assert_eq!(s2_init[&100].present_visual_mask & NUC_RN_VISUAL_OPACITY, 0);

    // Switch `:root[data-theme="dark"]`: commit surface 1 first, then surface 2 — BOTH update!
    assert!(engine.set_root_attr("data-theme", Some("dark")));
    let s1_dark = commit_map(&mut engine, 1);
    assert_eq!(s1_dark[&1].background_color, 0xFF111111);
    assert_eq!(s1_dark[&2].background_color, 0xFF111111);

    let s2_dark = commit_map(&mut engine, 2);
    assert_eq!(s2_dark[&100].background_color, 0xFF111111);
    assert_eq!(s2_dark[&101].background_color, 0xFF111111);

    engine.remove_surface(2);

    let baseline = engine.metrics();
    assert_eq!(baseline.surface_count, 1);
    assert_eq!(baseline.node_count, 2);

    // 50x mount/unmount <Modal> leak test.
    for cycle in 0..50i32 {
        let sid = 10 + cycle;
        engine.upsert_node(
            sid,
            1,
            0,
            ComponentKind::View as u32,
            &format!("surface-root modal-cycle-{cycle}"),
            &[("data-cycle", "yes")],
            &[("--cycle-var", "12px")],
        );
        for child in 2..=20 {
            engine.upsert_node(
                sid,
                child,
                1,
                ComponentKind::View as u32,
                &format!("modal-card unique-cls-{cycle}-{child}"),
                &[("data-item", "x")],
                &[("--v", "#123456")],
            );
        }
        let emitted = engine.commit(sid, |_| {});
        assert_eq!(emitted, 20);
        engine.remove_surface(sid);
    }

    let after = engine.metrics();
    assert_eq!(after.surface_count, baseline.surface_count);
    assert_eq!(after.node_count, baseline.node_count);
    assert_eq!(after.styled_node_count, baseline.styled_node_count);
    assert_eq!(after.class_set_count, baseline.class_set_count);
    assert_eq!(after.attr_node_count, baseline.attr_node_count);
    assert_eq!(after.inline_var_node_count, baseline.inline_var_node_count);
}

#[test]
fn focus_within_disabled_reset_masks_and_non_collapsable_flag() {
    let css = r#"
        .form:focus-within {
            border-style: solid;
            border-width: 2px;
            border-color: #3b82f6;
        }
        .input:focus {
            background-color: #eff6ff;
        }
        .btn:active {
            opacity: 0.5;
        }
        .btn:disabled {
            background-color: #d1d5db;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    assert_ne!(engine.sheet_watched_states() & NUC_RN_STATE_FOCUS_WITHIN, 0);
    assert_ne!(engine.sheet_watched_states() & NUC_RN_STATE_FOCUS, 0);
    assert_ne!(engine.sheet_watched_states() & NUC_RN_STATE_ACTIVE, 0);
    assert_ne!(engine.sheet_watched_states() & NUC_RN_STATE_DISABLED, 0);

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "form", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "wrapper", &[], &[]);
    engine.upsert_node(1, 3, 2, ComponentKind::TextInput as u32, "input", &[], &[]);
    engine.upsert_node(1, 4, 1, ComponentKind::Pressable as u32, "btn", &[], &[]);
    engine.commit(1, |_| {});

    // Focusing nested input triggers `:focus` on input AND `:focus-within` on `.form`.
    assert!(engine.set_state(1, 3, NUC_RN_STATE_FOCUS));
    let p_focus = commit_map(&mut engine, 1);
    assert_eq!(p_focus[&3].background_color, 0xFFEFF6FF);
    assert_eq!(p_focus[&1].border_top_width, 2.0);
    assert_eq!(p_focus[&1].border_top_color, 0xFF3B82F6);

    // Blurring input resets both!
    assert!(engine.set_state(1, 3, NUC_RN_STATE_NONE));
    let p_blur = commit_map(&mut engine, 1);
    assert_eq!(p_blur[&3].reset_visual_mask, NUC_RN_VISUAL_BACKGROUND_COLOR);
    assert_ne!(p_blur[&1].reset_layout_mask & NUC_RN_LAYOUT_BORDER_TOP_WIDTH, 0);
    assert_ne!(p_blur[&1].reset_visual_mask & NUC_RN_VISUAL_BORDER_TOP_COLOR, 0);

    // Disabled state applies and resets cleanly.
    assert!(engine.set_state(1, 4, NUC_RN_STATE_DISABLED));
    let p_dis = commit_map(&mut engine, 1);
    assert_eq!(p_dis[&4].background_color, 0xFFD1D5DB);
    assert!(engine.set_state(1, 4, NUC_RN_STATE_NONE));
    let p_en = commit_map(&mut engine, 1);
    assert_eq!(p_en[&4].reset_visual_mask, NUC_RN_VISUAL_BACKGROUND_COLOR);

    // Removing `.btn` class clears `NEEDS_NON_COLLAPSABLE` flag and `watched_states`.
    assert!(engine.upsert_node(1, 4, 1, ComponentKind::Pressable as u32, "", &[], &[]));
    let p_unclassed = commit_map(&mut engine, 1);
    assert_eq!(p_unclassed[&4].watched_states, 0);
    assert_eq!(
        p_unclassed[&4].flags & NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE,
        0
    );
}

#[test]
fn get_resolved_get_var_and_hot_css_reload() {
    let css_v1 = r#"
        :root {
            --accent: #0ea5e9;
            --space: 1.5rem;
            --label-text: hello-rn;
        }
        .box {
            padding: 10px;
            background-color: var(--accent);
            font-size: 20px;
            --local-em: 2em;
            --accent: #ef4444;
        }
        .txt {
            font-family: "JetBrains Mono", monospace;
            color: var(--accent);
        }
    "#;

    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css_v1)).unwrap();
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "box", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::Text as u32, "txt", &[], &[]);
    engine.commit(1, |_| {});

    // `get_resolved` returns valid slice pointers borrowing from engine storage.
    let resolved_txt = engine.get_resolved(1, 2).expect("txt should be resolved");
    assert_eq!(resolved_txt.color, 0xFFEF4444);
    assert!(!resolved_txt.font_family.is_null());
    #[allow(unsafe_code)]
    let ff = unsafe {
        let bytes = std::slice::from_raw_parts(
            resolved_txt.font_family.cast::<u8>(),
            resolved_txt.font_family_len as usize,
        );
        std::str::from_utf8(bytes).unwrap().to_owned()
    };
    assert_eq!(ff, "JetBrains Mono");

    // `get_var` on `:root` (`-1, 0`): color, rem length, text, built-in ColorRole `--label`.
    let (v_accent, s_accent) = engine.get_var(NUC_RN_ALL_SURFACES, 0, "--accent").unwrap();
    assert_eq!(v_accent.kind, NUC_RN_VAR_COLOR);
    assert_eq!(v_accent.color, 0xFF0EA5E9);
    assert_eq!(s_accent.as_deref(), Some("#0ea5e9"));

    let (v_space, _) = engine.get_var(NUC_RN_ALL_SURFACES, 0, "--space").unwrap();
    assert_eq!(v_space.kind, NUC_RN_VAR_NUMBER);
    assert_eq!(v_space.number, 24.0);

    let (v_text, s_text) = engine.get_var(NUC_RN_ALL_SURFACES, 0, "--label-text").unwrap();
    assert_eq!(v_text.kind, NUC_RN_VAR_TEXT);
    assert_eq!(s_text.as_deref(), Some("hello-rn"));

    let (v_role, _) = engine.get_var(NUC_RN_ALL_SURFACES, 0, "--label").unwrap();
    assert_eq!(v_role.kind, NUC_RN_VAR_COLOR);
    assert_eq!(v_role.color, 0xFF000000);

    // `get_var` element-scoped: local override `--accent` and `2em` against node's own `font-size: 20px`.
    let (v_local_accent, _) = engine.get_var(1, 1, "--accent").unwrap();
    assert_eq!(v_local_accent.color, 0xFFEF4444);
    let (v_local_em, _) = engine.get_var(1, 1, "--local-em").unwrap();
    assert_eq!(v_local_em.kind, NUC_RN_VAR_NUMBER);
    assert_eq!(v_local_em.number, 40.0);

    // Hot CSS reload: remove `padding` from `.box` and change color -> `reset_layout_mask` catches padding!
    let css_v2 = r#"
        :root { --accent: #10b981; }
        .box { background-color: var(--accent); }
    "#;
    engine.set_stylesheet(&compile_bytes(css_v2)).unwrap();
    let reload = commit_map(&mut engine, 1);
    let b = reload[&1];
    assert_eq!(b.background_color, 0xFF10B981);
    assert_eq!(b.changed_visual_mask, NUC_RN_VISUAL_BACKGROUND_COLOR);
    assert_ne!(b.reset_layout_mask & NUC_RN_LAYOUT_PADDING_TOP, 0);
    assert_ne!(b.reset_layout_mask & NUC_RN_LAYOUT_PADDING_LEFT, 0);
    let t = reload[&2];
    assert_ne!(t.reset_text_mask & NUC_RN_TEXT_FONT_FAMILY, 0);
    assert_ne!(t.reset_text_mask & NUC_RN_TEXT_COLOR, 0);
}

#[test]
fn commit_cache_does_not_alias_node_match_ids_after_match_cache_reset() {
    let css = r#"
        :root { --bg: #ffffff; }
        :root[data-theme="dark"] { --bg: #111111; }
        .card { background-color: var(--bg); padding-top: 10px; }
        .temp { padding-top: 4px; }
        .badge { background-color: var(--bg); padding-top: 20px; }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    // Surface 2 has `.temp` first, surface 1 has `.card` so `.card` gets NodeMatch::id == 3.
    engine.upsert_node(2, 2, 0, ComponentKind::View as u32, "temp", &[], &[]);
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "card", &[], &[]);
    let p1 = commit_map(&mut engine, NUC_RN_ALL_SURFACES);
    assert_eq!(p1[&1].padding_top, NucRnDim::pt(10.0));
    assert_eq!(p1[&1].background_color, 0xFFFFFFFF);

    // Removing surface 2 resets MatchCache (restarting NodeMatch::id from 0).
    engine.remove_surface(2);

    // Add `.badge` under the same parent (`:root`) and toggle theme so `.card` resolves
    // with its old `Arc<NodeMatch>` while `.badge` gets a freshly minted `NodeMatch::id`.
    engine.upsert_node(1, 3, 0, ComponentKind::View as u32, "badge", &[], &[]);
    assert!(engine.set_root_attr("data-theme", Some("dark")));
    let p2 = commit_map(&mut engine, NUC_RN_ALL_SURFACES);

    assert_eq!(p2[&1].background_color, 0xFF111111);
    assert_eq!(p2[&1].padding_top, NucRnDim::pt(10.0));
    assert_eq!(p2[&3].background_color, 0xFF111111);
    assert_eq!(p2[&3].padding_top, NucRnDim::pt(20.0));
}

#[test]
fn enabled_pseudo_and_disabled_attr_react_to_set_state_disabled() {
    let css = r#"
        .en-btn:enabled { background-color: #22c55e; }
        .dis-btn[disabled] { opacity: 0.4; }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    assert_ne!(engine.sheet_watched_states() & NUC_RN_STATE_DISABLED, 0);

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::Pressable as u32, "en-btn", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::Pressable as u32, "dis-btn", &[], &[]);

    assert_ne!(engine.node_watched_states(1, 2) & NUC_RN_STATE_DISABLED, 0);
    assert_ne!(engine.node_watched_states(1, 3) & NUC_RN_STATE_DISABLED, 0);

    let p0 = commit_map(&mut engine, 1);
    assert_eq!(p0[&2].background_color, 0xFF22C55E);
    assert_ne!(p0[&2].watched_states & NUC_RN_STATE_DISABLED, 0);
    assert_eq!(p0[&3].present_visual_mask & NUC_RN_VISUAL_OPACITY, 0);
    assert_ne!(p0[&3].watched_states & NUC_RN_STATE_DISABLED, 0);

    // Disable both buttons -> `.en-btn:enabled` resets bg, `.dis-btn[disabled]` applies opacity 0.4.
    assert!(engine.set_state(1, 2, NUC_RN_STATE_DISABLED));
    assert!(engine.set_state(1, 3, NUC_RN_STATE_DISABLED));
    let p1 = commit_map(&mut engine, 1);
    assert_ne!(
        p1.get(&2).map_or(0, |p| p.reset_visual_mask) & NUC_RN_VISUAL_BACKGROUND_COLOR,
        0
    );
    assert!((p1[&3].opacity - 0.4).abs() < 1e-5);

    // Re-enable both buttons -> `.en-btn:enabled` restores bg, `.dis-btn[disabled]` resets opacity.
    assert!(engine.set_state(1, 2, NUC_RN_STATE_NONE));
    assert!(engine.set_state(1, 3, NUC_RN_STATE_NONE));
    let p2 = commit_map(&mut engine, 1);
    assert_eq!(p2[&2].background_color, 0xFF22C55E);
    assert_ne!(
        p2.get(&3).map_or(0, |p| p.reset_visual_mask) & NUC_RN_VISUAL_OPACITY,
        0
    );
}

#[test]
fn set_children_reparent_updates_focus_within_and_descendant_matching() {
    let css = r#"
        .form-a:focus-within { border-style: solid; border-width: 2px; border-color: #ff0000; }
        .form-b:focus-within { border-style: solid; border-width: 2px; border-color: #00ff00; }
        .form-a .leaf { background-color: #111111; }
        .form-b .leaf { background-color: #222222; }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "form-a", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::View as u32, "form-b", &[], &[]);
    engine.upsert_node(1, 4, 2, ComponentKind::View as u32, "wrapper", &[], &[]);
    engine.upsert_node(1, 5, 4, ComponentKind::TextInput as u32, "", &[], &[]);
    engine.upsert_node(1, 6, 4, ComponentKind::View as u32, "leaf", &[], &[]);

    engine.commit(1, |_| {});
    assert!(engine.set_state(1, 5, NUC_RN_STATE_FOCUS));
    let p1 = commit_map(&mut engine, 1);
    assert_eq!(p1[&2].border_top_color, 0xFFFF0000);
    assert!(!p1.contains_key(&3));
    assert_eq!(engine.get_resolved(1, 6).unwrap().background_color, 0xFF111111);

    // Reparent focused wrapper (4) from form-a (2) into form-b (3) using `set_children`.
    engine.set_children(1, 3, &[4]);
    let p2 = commit_map(&mut engine, 1);

    // Old parent loses `:focus-within`, new parent gains `:focus-within`, descendant `.leaf` rematches.
    assert_ne!(
        p2.get(&2).map_or(0, |p| p.reset_visual_mask) & NUC_RN_VISUAL_BORDER_TOP_COLOR,
        0
    );
    assert_eq!(p2.get(&3).map(|p| p.border_top_color), Some(0xFF00FF00));
    assert_eq!(p2.get(&6).map(|p| p.background_color), Some(0xFF222222));
}

#[test]
fn remove_focused_input_resets_descendant_focus_within_rule() {
    let css = r#"
        .form:focus-within .submit-btn {
            background-color: #2563eb;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "form", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::TextInput as u32, "", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::Pressable as u32, "submit-btn", &[], &[]);
    engine.commit(1, |_| {});

    assert!(engine.set_state(1, 2, NUC_RN_STATE_FOCUS));
    let p1 = commit_map(&mut engine, 1);
    assert_eq!(p1[&3].background_color, 0xFF2563EB);

    // Removing the focused TextInput must clear `:focus-within` and reset `.submit-btn`.
    engine.remove_node(1, 2);
    let p2 = commit_map(&mut engine, 1);
    assert_ne!(
        p2.get(&3).map_or(0, |p| p.reset_visual_mask) & NUC_RN_VISUAL_BACKGROUND_COLOR,
        0
    );
}

#[test]
fn upsert_node_and_set_children_reject_self_parent_and_cycles() {
    let css = r#"
        .a .b .c { background-color: #10b981; }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "a", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "b", &[], &[]);
    engine.upsert_node(1, 3, 2, ComponentKind::View as u32, "c", &[], &[]);
    let p0 = commit_map(&mut engine, 1);
    assert_eq!(p0[&3].background_color, 0xFF10B981);

    // Attempt self-parent and ancestor->descendant cycles via both `upsert_node` and `set_children`.
    engine.upsert_node(1, 2, 2, ComponentKind::View as u32, "b", &[], &[]);
    engine.upsert_node(1, 1, 3, ComponentKind::View as u32, "a", &[], &[]);
    engine.set_children(1, 3, &[1]);
    engine.set_children(1, 2, &[2]);

    // Engine must not hang/overflow and hierarchy remains acyclic with `.c` still styled.
    let _ = engine.commit(1, |_| {});
    assert_eq!(engine.get_resolved(1, 3).unwrap().background_color, 0xFF10B981);
}

#[test]
fn get_var_parses_negative_length_as_number() {
    let css = r#"
        :root {
            --offset: -12px;
            --neg-rem: -1.5rem;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);
    engine.commit(1, |_| {});

    let (v_px, _) = engine.get_var(NUC_RN_ALL_SURFACES, 0, "--offset").unwrap();
    assert_eq!(v_px.kind, NUC_RN_VAR_NUMBER);
    assert_eq!(v_px.number, -12.0);

    let (v_rem, _) = engine.get_var(NUC_RN_ALL_SURFACES, 0, "--neg-rem").unwrap();
    assert_eq!(v_rem.kind, NUC_RN_VAR_NUMBER);
    assert_eq!(v_rem.number, -24.0);
}

#[test]
fn has_next_sibling_invalidates_preceding_sibling_on_upsert_and_remove() {
    let css = r#"
        .a:has(+ .b) { background-color: #f97316; }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "a", &[], &[]);
    let p0 = commit_map(&mut engine, 1);
    assert!(!p0.contains_key(&2));

    // Upserting sibling `.b` after `.a` must invalidate `.a` so `.a:has(+ .b)` matches.
    engine.upsert_node(1, 3, 1, ComponentKind::View as u32, "b", &[], &[]);
    let p1 = commit_map(&mut engine, 1);
    assert_eq!(p1.get(&2).map(|p| p.background_color), Some(0xFFF97316));

    // Removing sibling `.b` must invalidate `.a` so `.a:has(+ .b)` resets.
    engine.remove_node(1, 3);
    let p2 = commit_map(&mut engine, 1);
    assert_ne!(
        p2.get(&2).map_or(0, |p| p.reset_visual_mask) & NUC_RN_VISUAL_BACKGROUND_COLOR,
        0
    );
}
