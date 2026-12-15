//! Exercise substitution, important masks and removal on the same Fabric node.
use css_compiler::TargetProfile;
use nucss_rn::patch::*;
use nucss_rn::{ComponentKind, NucRnEngine};

fn engine(css: &str) -> NucRnEngine {
    let profile = if cfg!(feature = "full") {
        TargetProfile::RnFull
    } else {
        TargetProfile::RnLite
    };
    let out = css_compiler::compile_for(&[("test.css", css)], profile).unwrap();
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&postcard::to_allocvec(&out.sheet).unwrap()).unwrap();
    engine
}

fn apply(
    engine: &mut NucRnEngine, parent: &str, kind: ComponentKind, class: &str,
) -> (NucRnStylePatch, NucRnImportantMasks, NucRnStylePatch) {
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, parent, &[], &[]);
    engine.upsert_node(1, 2, 1, kind as u32, class, &[], &[]);
    let mut delta = NucRnStylePatch::default();
    engine.commit(1, |p| {
        if p.tag == 2 {
            delta = *p;
        }
    });
    (
        engine.get_resolved(1, 2).unwrap_or_default(),
        engine.get_important_masks(1, 2).unwrap_or_default(),
        delta,
    )
}

#[cfg(not(feature = "full"))]
#[test]
fn lite_rejects_only_implicit_color_resets_from_unsupported_layers() {
    let mut e = engine("
        .test { background-color:red; background:var(--bg, linear-gradient(blue,green)) !important }
        .fixed { background-color:red; background:linear-gradient(red,blue) var(--pos) !important }
        .prior { background-color:red !important; background:var(--bg) !important }
        .gradient { --bg:linear-gradient(red,green) }
        .position { --pos:center; --bg:center / cover; --stop:blue }
        .nested { background-color:red; background:linear-gradient(red,var(--stop)) !important }
        .clear { --bg:linear-gradient(red,green) transparent }
        .blue { --bg:linear-gradient(red,green) blue }
        .solid { --bg:blue }
        .reset { --bg:none }
    ");
    let bit = NUC_RN_VISUAL_BACKGROUND_COLOR;
    let red = 0xFFFF0000;
    let blue = 0xFF0000FF;
    for (parent, class, expected, important) in [
        ("", "test", red, false),
        ("solid", "test", blue, true),
        ("gradient", "test", red, false),
        ("clear", "test", 0, true),
        ("blue", "test", blue, true),
        ("position", "test", red, false),
        ("position", "fixed", red, false),
        ("position", "nested", red, false),
        ("gradient", "prior", red, true),
        ("reset", "test", 0, true),
        ("", "test", red, false),
    ] {
        let (p, imp, _) = apply(&mut e, parent, ComponentKind::View, class);
        assert_ne!(p.present_visual_mask & bit, 0, "{parent}/{class}");
        assert_eq!(p.background_color, expected, "{parent}/{class}");
        assert_eq!(imp.visual_mask & bit != 0, important, "{parent}/{class}");
    }
    let (p, imp, delta) = apply(&mut e, "", ComponentKind::View, "nested");
    assert_eq!((p.present_visual_mask | imp.visual_mask) & bit, 0);
    assert_ne!(delta.reset_visual_mask & bit, 0);
}

#[test]
fn invalid_selection_and_explicit_resets_have_the_same_used_value_and_priority() {
    let bit = NUC_RN_TEXT_USER_SELECT;
    for (extra, expression) in [
        ("", "var(--selection)"),
        (".unrelated {--selection:none}", "var(--selection)"),
        (".t {--selection:bogus}", "var(--selection)"),
        ("", "var(--selection, initial)"),
        ("", "initial"),
        ("", "unset"),
    ] {
        let mut e = engine(&format!("
            .n {{user-select:none}} .all {{user-select:all}}
            .t {{user-select:none; user-select:{expression} !important}} {extra}
        "));
        for (parent, expected) in [
            ("", NUC_RN_USER_SELECT_TEXT), ("n", NUC_RN_USER_SELECT_NONE),
            ("all", NUC_RN_USER_SELECT_ALL), ("", NUC_RN_USER_SELECT_TEXT),
        ] {
            let (p, imp, _) = apply(&mut e, parent, ComponentKind::Text, "t");
            assert_ne!(p.present_text_mask & bit, 0, "{extra}/{expression}/{parent}");
            assert_eq!(p.user_select, expected, "{extra}/{expression}/{parent}");
            assert_ne!(imp.text_mask & bit, 0, "{extra}/{expression}/{parent}");
        }
        // An explicit reset overrides selectable=false. Removing the class
        // releases the bit so Fabric can restore its original prop.
        let (p, imp, delta) = apply(&mut e, "", ComponentKind::Text, "");
        assert_eq!((p.present_text_mask | imp.text_mask) & bit, 0);
        assert_ne!(delta.reset_text_mask & bit, 0);
    }
}

#[test]
fn partial_selection_keeps_the_live_variable_branch() {
    let mut e = engine("
        .on { user-select:var(--selection,all) } .off { --selection:none }
        .contain { user-select:contain }
    ");
    for (parent, class, expected) in [
        ("", "on", NUC_RN_USER_SELECT_ALL), ("off", "on", NUC_RN_USER_SELECT_NONE),
        ("", "contain", NUC_RN_USER_SELECT_TEXT),
    ] {
        let (p, _, _) = apply(&mut e, parent, ComponentKind::Text, class);
        assert_ne!(p.present_text_mask & NUC_RN_TEXT_USER_SELECT, 0);
        assert_eq!(p.user_select, expected);
    }
}

#[test]
fn decoration_support_is_checked_per_substituted_longhand() {
    let mut e = engine("
        .t { text-decoration:underline dashed red;
             text-decoration-style:var(--ds,wavy) !important;
             text-decoration-line:var(--dl,overline) !important }
        .s { text-decoration:underline dashed red; text-decoration:var(--dec) !important }
        .static { text-decoration:underline dashed red; text-decoration:line-through wavy blue !important }
        .bad { --ds:wavy; --dl:overline; --dec:line-through wavy blue }
        .good { --ds:dotted; --dl:line-through; --dec:overline dotted blue }
    ");
    let line = NUC_RN_TEXT_TEXT_DECORATION_LINE;
    let style = NUC_RN_TEXT_TEXT_DECORATION_STYLE;
    let color = NUC_RN_TEXT_TEXT_DECORATION_COLOR;
    let underline = NUC_RN_TEXT_DECORATION_LINE_UNDERLINE;
    let strike = NUC_RN_TEXT_DECORATION_LINE_LINE_THROUGH;
    let dashed = NUC_RN_TEXT_DECORATION_STYLE_DASHED;
    let dotted = NUC_RN_TEXT_DECORATION_STYLE_DOTTED;
    for (parent, class, l, s, important) in [
        ("", "t", underline, dashed, 0),
        ("good", "t", strike, dotted, line | style),
        ("bad", "t", underline, dashed, 0),
        ("bad", "s", strike, dashed, line | color),
        ("good", "s", underline, dotted, style | color),
        ("", "static", strike, dashed, line | color),
    ] {
        let (p, imp, _) = apply(&mut e, parent, ComponentKind::Text, class);
        assert_eq!(p.text_decoration_line, l, "{parent}/{class}");
        assert_eq!(p.text_decoration_style, s, "{parent}/{class}");
        assert_eq!(p.text_decoration_color, if class == "t" { 0xFFFF0000 } else { 0xFF0000FF });
        assert_eq!(imp.text_mask & (line | style | color), important, "{parent}/{class}");
    }
    let (p, imp, delta) = apply(&mut e, "", ComponentKind::Text, "");
    assert_eq!((p.present_text_mask | imp.text_mask) & (line | style | color), 0);
    assert_eq!(delta.reset_text_mask & (line | style | color), line | style | color);
}

#[test]
fn important_shadow_none_writes_a_transparent_override_until_removal() {
    let mut e = engine("
        .parent { text-shadow:2px 3px blue }
        .plain { text-shadow:none }
        .clear { text-shadow:none !important }
        .dynamic { --s:none; text-shadow:var(--s) !important }
    ");
    let bit = NUC_RN_TEXT_TEXT_SHADOW;
    for class in ["clear", "dynamic"] {
        let (p, imp, _) = apply(&mut e, "parent", ComponentKind::Text, class);
        assert_ne!(p.present_text_mask & imp.text_mask & bit, 0);
        assert_eq!(p.text_shadow, NucRnTextShadow::default());
        let (p, imp, delta) = apply(&mut e, "parent", ComponentKind::Text, "plain");
        assert_eq!((p.present_text_mask | imp.text_mask) & bit, 0);
        assert_ne!(delta.reset_text_mask & bit, 0);
        let (p, _, _) = apply(&mut e, "parent", ComponentKind::Text, "");
        assert_eq!(p.text_shadow.offset_x, 2.);
        let _ = apply(&mut e, "", ComponentKind::Text, class);
        let (p, imp, delta) = apply(&mut e, "", ComponentKind::Text, "");
        assert_eq!((p.present_text_mask | imp.text_mask) & bit, 0);
        assert_ne!(delta.reset_text_mask & bit, 0);
    }
}

#[test]
fn fabric_targets_receive_backface_tint_and_only_placeholder_color() {
    let mut e = engine("
        .target { backface-visibility:hidden; accent-color:red }
        .field::placeholder { color:blue !important; opacity:.5 !important }
    ");
    let (p, _, _) = apply(&mut e, "", ComponentKind::View, "target");
    assert_ne!(p.present_visual_mask & NUC_RN_VISUAL_BACKFACE_VISIBILITY, 0);
    assert_eq!(p.backface_visibility, NUC_RN_BACKFACE_HIDDEN);
    e.upsert_node(1, 3, 1, ComponentKind::Switch as u32, "target", &[], &[]);
    e.upsert_node(1, 4, 1, ComponentKind::TextInput as u32, "field", &[], &[]);
    e.commit(1, |_| {});
    assert_eq!(e.get_resolved(1, 3).unwrap().tint_color, 0xFFFF0000);
    let p = e.get_resolved(1, 4).unwrap();
    assert_eq!(p.placeholder_color, 0xFF0000FF);
    assert_eq!(p.present_visual_mask & NUC_RN_VISUAL_OPACITY, 0);
    let imp = e.get_important_masks(1, 4).unwrap();
    assert_ne!(imp.text_mask & NUC_RN_TEXT_PLACEHOLDER_COLOR, 0);
    assert_eq!(imp.visual_mask & NUC_RN_VISUAL_OPACITY, 0);
}

#[test]
fn nested_missing_reference_is_only_invalid_when_the_fallback_runs() {
    let mut e = engine("
        .off {--a:none} .on {--a:text} .parent {user-select:none} .atomic {user-select:all}
        .t {user-select:var(--a,var(--missing)) !important}
        .values {--w:80px; --c:blue; --s:2px 2px blue;
            width:var(--w,var(--missing)) !important;
            color:var(--c,var(--missing)) !important;
            text-shadow:var(--s,var(--missing)) !important}
    ");
    let bit = NUC_RN_TEXT_USER_SELECT;
    for (parent, expected) in [
        ("off", NUC_RN_USER_SELECT_NONE), ("on", NUC_RN_USER_SELECT_TEXT),
        ("", NUC_RN_USER_SELECT_TEXT), ("parent", NUC_RN_USER_SELECT_NONE),
        ("atomic", NUC_RN_USER_SELECT_ALL), ("parent on", NUC_RN_USER_SELECT_TEXT),
    ] {
        let (p, imp, _) = apply(&mut e, parent, ComponentKind::Text, "t");
        assert_eq!(p.user_select, expected, "{parent}");
        assert_ne!(p.present_text_mask & imp.text_mask & bit, 0);
    }
    let (p, imp, delta) = apply(&mut e, "", ComponentKind::Text, "");
    assert_eq!((p.present_text_mask | imp.text_mask) & bit, 0);
    assert_ne!(delta.reset_text_mask & bit, 0);
    let (p, imp, _) = apply(&mut e, "", ComponentKind::Text, "values");
    assert_eq!(p.width, NucRnDim::pt(80.));
    assert_eq!(p.color, 0xFF0000FF);
    assert_eq!(p.text_shadow.offset_x, 2.);
    assert_ne!(imp.layout_mask & NUC_RN_LAYOUT_WIDTH, 0);
    let bits = NUC_RN_TEXT_TEXT_SHADOW | NUC_RN_TEXT_COLOR;
    assert_eq!(imp.text_mask & bits, bits);
}

#[test]
fn missing_reference_in_one_scheme_does_not_unset_the_other() {
    let mut e = engine("
        .base {color:red}
        .t {color:light-dark(blue,var(--missing))}
        .rgb {--channels:0,0,255; color:rgb(var(--channels,0,0,var(--missing)))}
    ");
    for (dark, expected) in [(0, 0xFF0000FF), (1, 0xFFFF0000), (0, 0xFF0000FF)] {
        e.set_environment(NucRnEnvironment { dark, ..Default::default() });
        let (p, _, _) = apply(&mut e, "base", ComponentKind::Text, "t");
        assert_eq!(p.color, expected);
    }
    let (p, _, _) = apply(&mut e, "base", ComponentKind::Text, "rgb");
    assert_eq!(p.color, 0xFF0000FF);
}

#[test]
fn composite_fallback_warnings_do_not_drop_the_live_branch() {
    let mut e = engine("
        .t {user-select:var(--a,var(--b,contain)); text-decoration-style:dashed;
            text-decoration:underline var(--style,wavy) red !important}
        .live {--b:none; --style:dotted; --bg:none}
        .first {--a:text}
        .bg {background-color:red; background:var(--bg,url(missing.png)) center / cover !important}
        .explicit {background-color:red; background:var(--bg,linear-gradient(red,blue)) transparent !important}
        .color {--bg:blue}
    ");
    for (parent, selection, style, important) in [
        ("", NUC_RN_USER_SELECT_TEXT, NUC_RN_TEXT_DECORATION_STYLE_DASHED, false),
        ("live", NUC_RN_USER_SELECT_NONE, NUC_RN_TEXT_DECORATION_STYLE_DOTTED, true),
        ("live first", NUC_RN_USER_SELECT_TEXT, NUC_RN_TEXT_DECORATION_STYLE_DOTTED, true),
        ("", NUC_RN_USER_SELECT_TEXT, NUC_RN_TEXT_DECORATION_STYLE_DASHED, false),
    ] {
        let (p, imp, _) = apply(&mut e, parent, ComponentKind::Text, "t");
        assert_eq!((p.user_select, p.text_decoration_style), (selection, style));
        assert_eq!(p.text_decoration_line, NUC_RN_TEXT_DECORATION_LINE_UNDERLINE);
        assert_eq!(p.text_decoration_color, 0xFFFF0000);
        assert_eq!(imp.text_mask & NUC_RN_TEXT_TEXT_DECORATION_STYLE != 0, important);
    }
    for (parent, class, color, important) in [
        ("", "bg", 0xFFFF0000, false), ("color", "bg", 0xFF0000FF, true),
        ("", "explicit", 0, true), ("", "bg", 0xFFFF0000, false),
    ] {
        let (p, imp, _) = apply(&mut e, parent, ComponentKind::View, class);
        assert_eq!(p.background_color, color, "{parent}/{class}");
        assert_eq!(imp.visual_mask & NUC_RN_VISUAL_BACKGROUND_COLOR != 0, important);
    }
}

#[test]
fn calculated_radii_reach_all_four_fabric_corners() {
    let mut e = engine("
        .round { width: 128px; height: 64px; border-radius: calc(infinity * 1px) }
        .corners { border-radius: calc(1px + 2px) min(9px, 4px) max(2px, 5px) clamp(1px, 7px, 6px) }
    ");
    let corners = |p: NucRnStylePatch| {
        [
            p.border_top_left_radius, p.border_top_right_radius,
            p.border_bottom_right_radius, p.border_bottom_left_radius,
        ]
    };
    let mask = NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS | NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS
        | NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS | NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;
    let (round, _, _) = apply(&mut e, "", ComponentKind::View, "round");
    assert_eq!(round.present_visual_mask & mask, mask);
    for dim in corners(round) {
        assert_eq!(dim.unit, NUC_RN_DIM_PT);
        assert!(dim.value.is_finite() && dim.value >= round.width.value.max(round.height.value) / 2.0);
    }
    let (mixed, _, _) = apply(&mut e, "", ComponentKind::View, "corners");
    assert_eq!(mixed.present_visual_mask & mask, mask);
    assert_eq!(corners(mixed), [3.0, 4.0, 5.0, 6.0].map(NucRnDim::pt));
    let (cleared, _, _) = apply(&mut e, "", ComponentKind::View, "");
    assert_eq!(cleared.present_visual_mask & mask, 0);
}

#[test]
fn plus_lighter_reaches_fabric_and_releases_the_blend_mode_on_reset() {
    let mut e = engine("
        .plus { mix-blend-mode:plus-lighter }
        .forced { mix-blend-mode:plus-lighter !important }
        .normal { mix-blend-mode:normal }
        .multiply { mix-blend-mode:multiply }
    ");
    let bit = NUC_RN_VISUAL_MIX_BLEND_MODE;
    for (class, reset) in [("plus", "normal"), ("forced", "")] {
        let (p, imp, _) = apply(&mut e, "", ComponentKind::View, class);
        assert_ne!(p.present_visual_mask & bit, 0);
        assert_eq!(p.mix_blend_mode, NUC_RN_BLEND_MODE_PLUS_LIGHTER);
        assert_eq!(imp.visual_mask & bit != 0, class == "forced");

        let (p, imp, delta) = apply(&mut e, "", ComponentKind::View, reset);
        assert_eq!((p.present_visual_mask | imp.visual_mask) & bit, 0);
        assert_ne!(delta.reset_visual_mask & bit, 0);
    }
    let (p, _, _) = apply(&mut e, "", ComponentKind::View, "multiply");
    assert_eq!(p.mix_blend_mode, NUC_RN_BLEND_MODE_MULTIPLY);
}
