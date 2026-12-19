//! Stage 3 integration tests: full CSS cascade, selectors, logical RTL, variables,
//! colors, inheritance, percentage-preserving visual properties, perspective, truncate, object-fit.

use nucss_rn::patch::*;
use nucss_rn::{ComponentKind, NucRnEngine};

fn compile_bytes(css: &str) -> Vec<u8> {
    let compiled = css_compiler::compile(&[("test.css", css)])
        .unwrap_or_else(|errs| panic!("CSS compile failed: {errs:?}"));
    postcard::to_allocvec(&compiled.sheet).expect("postcard encode failed")
}

fn commit_map(engine: &mut NucRnEngine, surface_id: i32) -> std::collections::HashMap<i32, NucRnStylePatch> {
    let mut out = std::collections::HashMap::new();
    engine.commit(surface_id, |p| {
        out.insert(p.tag, *p);
    });
    out
}

#[test]
fn selectors_combinators_has_nth_is_where_not_attrs_dir_layers_important_media() {
    let css = r#"
        @layer base, theme, utilities;

        @layer utilities {
            .btn { background-color: #111111; padding-top: 4px !important; }
        }
        @layer base {
            .btn { background-color: #222222; padding-top: 12px !important; }
        }

        .container > .row { flex-direction: row; }
        .row .item + .item { margin-left: 8px; }
        .first ~ .tail { opacity: 0.5; }
        .list > .item:nth-child(2) { width: 120px; }
        .card:has(.badge) { border-style: solid; border-width: 2px; border-color: #ff0000; }
        :is(.a, .b):not(.skip) { height: 40px; }
        :where(.muted) { z-index: 5; }
        [data-state="open"][aria-expanded="true"][role="button"] { padding-left: 16px; }
        .dir-box:dir(rtl) { margin-right: 20px; }
        .dir-box:dir(ltr) { margin-left: 10px; }

        @media (prefers-color-scheme: dark) {
            .themed { background-color: #102030; }
        }
        @media (min-width: 600px) {
            .responsive { width: 500px; }
        }
    "#;

    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    // Root container on surface 1.
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "container", &[], &[]);
    // Layer + !important test: utilities beats base for normal bg, base beats utilities for !important padding-top.
    engine.upsert_node(1, 2, 1, ComponentKind::Pressable as u32, "btn", &[], &[]);
    // Combinators & :nth-child
    engine.upsert_node(1, 3, 1, ComponentKind::View as u32, "row list", &[], &[]);
    engine.upsert_node(1, 4, 3, ComponentKind::View as u32, "item first", &[], &[]);
    engine.upsert_node(1, 5, 3, ComponentKind::View as u32, "item", &[], &[]);
    engine.upsert_node(1, 6, 3, ComponentKind::View as u32, "item tail", &[], &[]);
    // :has()
    engine.upsert_node(1, 7, 1, ComponentKind::View as u32, "card", &[], &[]);
    engine.upsert_node(1, 8, 7, ComponentKind::View as u32, "badge", &[], &[]);
    // :is/:not/:where + attrs + role
    engine.upsert_node(
        1,
        9,
        1,
        ComponentKind::View as u32,
        "a muted",
        &[("data-state", "open"), ("aria-expanded", "true"), ("role", "button")],
        &[],
    );
    engine.upsert_node(1, 10, 1, ComponentKind::View as u32, "b skip", &[], &[]);
    // :dir()
    engine.upsert_node(1, 11, 1, ComponentKind::View as u32, "dir-box", &[("dir", "rtl")], &[]);
    engine.upsert_node(1, 12, 1, ComponentKind::View as u32, "dir-box", &[], &[]);
    // @media
    engine.upsert_node(1, 13, 1, ComponentKind::View as u32, "themed responsive", &[], &[]);

    let patches = commit_map(&mut engine, 1);

    // Layer + !important verification
    let btn = patches[&2];
    assert_eq!(btn.background_color, 0xFF111111);
    assert_eq!(btn.padding_top, NucRnDim::pt(12.0));

    // Combinators
    assert_eq!(patches[&3].flex_direction, NUC_RN_FLEX_DIR_ROW);
    assert!(!patches.contains_key(&4));
    assert_eq!(patches[&5].margin_left, NucRnDim::pt(8.0));
    assert_eq!(patches[&5].width, NucRnDim::pt(120.0));
    assert_eq!(patches[&6].margin_left, NucRnDim::pt(8.0));
    assert!((patches[&6].opacity - 0.5).abs() < 1e-5);

    // :has()
    let card = patches[&7];
    assert_ne!(card.present_layout_mask & NUC_RN_LAYOUT_BORDER_TOP_WIDTH, 0);
    assert_eq!(card.border_top_width, 2.0);
    assert_eq!(card.border_top_color, 0xFFFF0000);

    // :is/:not/:where + attrs + role
    let n9 = patches[&9];
    assert_eq!(n9.height, NucRnDim::pt(40.0));
    assert_eq!(n9.z_index, 5);
    assert_eq!(n9.padding_left, NucRnDim::pt(16.0));
    assert!(!patches.contains_key(&10));

    // :dir()
    assert_eq!(patches[&11].margin_right, NucRnDim::pt(20.0));
    assert_eq!(patches[&12].margin_left, NucRnDim::pt(10.0));

    // @media initially light, width 390 -> neither dark nor min-width: 600px applies.
    assert!(!patches.contains_key(&13));

    // Switch environment to dark + width 768.
    let env = NucRnEnvironment {
        dark: 1,
        width: 768.0,
        ..NucRnEnvironment::default()
    };
    assert!(engine.set_environment(env));
    let patches2 = commit_map(&mut engine, 1);
    let n13 = patches2[&13];
    assert_eq!(n13.background_color, 0xFF102030);
    assert_eq!(n13.width, NucRnDim::pt(500.0));
}

#[test]
fn logical_properties_resolve_by_direction_rtl() {
    let css = r#"
        .rtl-root { direction: rtl; }
        .box {
            padding-inline-start: 12px;
            padding-inline-end: 4px;
            margin-inline-start: 6px;
            margin-inline-end: 18px;
            inset-inline-start: 10px;
            border-inline-start-style: solid;
            border-inline-start-width: 3px;
            border-inline-start-color: #00ff00;
            border-start-start-radius: 14px;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "rtl-root", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "box", &[], &[]);

    let patches = commit_map(&mut engine, 1);
    let b = patches[&2];
    assert_eq!(b.direction, NUC_RN_DIRECTION_RTL);
    // In RTL: inline-start => right, inline-end => left, start-start => top-right.
    assert_eq!(b.padding_right, NucRnDim::pt(12.0));
    assert_eq!(b.padding_left, NucRnDim::pt(4.0));
    assert_eq!(b.margin_right, NucRnDim::pt(6.0));
    assert_eq!(b.margin_left, NucRnDim::pt(18.0));
    assert_eq!(b.right, NucRnDim::pt(10.0));
    assert_eq!(b.border_right_width, 3.0);
    assert_eq!(b.border_right_color, 0xFF00FF00);
    assert_eq!(b.border_top_right_radius, NucRnDim::pt(14.0));
}

#[test]
fn border_sides_and_deltas_across_inherited_direction_changes() {
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(r#"
        .rtl { direction: rtl }
        .ltr { direction: ltr }
        .physical { border-left: 3px solid red; border-right: 7px solid blue }
        .logical { border-inline-start: 3px solid red; border-inline-end: 7px solid blue }
        .start { border-inline-start: 3px solid red }
    "#)).unwrap();
    let view = ComponentKind::View as u32;
    engine.upsert_node(1, 1, 0, view, "", &[], &[]);
    engine.upsert_node(1, 2, 1, view, "physical", &[], &[]);
    engine.upsert_node(1, 3, 1, view, "logical", &[], &[]);
    engine.upsert_node(1, 4, 1, view, "start", &[], &[]);
    let widths = NUC_RN_LAYOUT_BORDER_LEFT_WIDTH | NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH;
    let colors = NUC_RN_VISUAL_BORDER_LEFT_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
    let sides = |p: &NucRnStylePatch| {
        assert_eq!(p.present_layout_mask & widths, widths);
        assert_eq!(p.present_visual_mask & colors, colors);
        ((p.border_left_width, p.border_left_color), (p.border_right_width, p.border_right_color))
    };
    let red = (3.0, 0xffff0000);
    let blue = (7.0, 0xff0000ff);
    let first = commit_map(&mut engine, 1);
    assert_eq!(sides(&first[&2]), (red, blue));
    assert_eq!(sides(&first[&3]), (red, blue));

    for rtl in [true, false] {
        engine.upsert_node(1, 1, 0, view, if rtl { "rtl" } else { "" }, &[], &[]);
        let updates = commit_map(&mut engine, 1);
        let physical = &updates[&2];
        // The host can get a direction-only delta even when its drawable needs new props.
        let direction = physical.changed_layout_mask | physical.reset_layout_mask;
        assert_ne!(direction & NUC_RN_LAYOUT_DIRECTION, 0);
        assert_eq!(physical.changed_layout_mask & widths, 0);
        assert_eq!(physical.changed_visual_mask & colors, 0);
        assert_eq!(sides(physical), (red, blue));
        let logical = &updates[&3];
        assert_eq!(logical.changed_layout_mask & widths, widths);
        assert_eq!(logical.changed_visual_mask & colors, colors);
        assert_eq!(sides(logical), if rtl { (blue, red) } else { (red, blue) });

        let start = &updates[&4];
        let width = if rtl { NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH } else { NUC_RN_LAYOUT_BORDER_LEFT_WIDTH };
        let color = if rtl { NUC_RN_VISUAL_BORDER_RIGHT_COLOR } else { NUC_RN_VISUAL_BORDER_LEFT_COLOR };
        assert_eq!(start.present_layout_mask & widths, width);
        assert_eq!(start.reset_layout_mask & widths, widths & !width);
        assert_eq!(start.present_visual_mask & colors, color);
        assert_eq!(start.reset_visual_mask & colors, colors & !color);
    }

    // The Android host must use the resolved direction of the leaf even
    // when its surface is RTL and an intermediate ancestor overrides it.
    assert!(engine.set_root_attr("dir", Some("rtl")));
    let inherited = commit_map(&mut engine, 1);
    assert_eq!(inherited[&2].direction, NUC_RN_DIRECTION_RTL);
    assert_eq!(sides(&inherited[&2]), (red, blue));
    assert_eq!(sides(&inherited[&3]), (blue, red));
    engine.upsert_node(1, 1, 0, view, "ltr", &[], &[]);
    let local = commit_map(&mut engine, 1);
    assert_ne!(local[&2].direction, NUC_RN_DIRECTION_RTL);
    assert_eq!(sides(&local[&2]), (red, blue));
    assert_eq!(sides(&local[&3]), (red, blue));
}

#[test]
fn vars_at_property_light_dark_inline_vars_oklch_color_mix_and_color_roles() {
    let css = r#"
        @property --gap-size {
            syntax: "<length>";
            inherits: true;
            initial-value: 8px;
        }
        :root {
            --surface: light-dark(#ffffff, #121212);
            --brand: oklch(0.65 0.2 250);
            --blended: color-mix(in srgb, #ff0000 50%, #0000ff);
        }
        .card {
            background-color: var(--surface);
            row-gap: var(--gap-size);
            opacity: var(--alpha, 0.9);
            border-style: solid;
            border-width: 1px;
            border-color: var(--blended);
        }
        .role-text {
            color: var(--label);
        }
        .oklch-box {
            background-color: var(--brand);
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);
    engine.upsert_node(
        1,
        2,
        1,
        ComponentKind::View as u32,
        "card",
        &[],
        &[("--alpha", "0.75"), ("--gap-size", "2rem")],
    );
    engine.upsert_node(1, 3, 1, ComponentKind::Text as u32, "role-text", &[], &[]);
    engine.upsert_node(1, 4, 1, ComponentKind::View as u32, "oklch-box", &[], &[]);

    let patches = commit_map(&mut engine, 1);
    let card = patches[&2];
    assert_eq!(card.background_color, 0xFFFFFFFF);
    assert_eq!(card.row_gap, NucRnDim::pt(32.0)); // 2rem * 16px
    assert!((card.opacity - 0.75).abs() < 1e-5);
    // 50% red + 50% blue in sRGB = ~#800080 (0xFF800080 or 0xFF7F007F)
    let r = (card.border_top_color >> 16) & 0xFF;
    let g = (card.border_top_color >> 8) & 0xFF;
    let b = card.border_top_color & 0xFF;
    assert!((126..=129).contains(&r), "r={r}");
    assert_eq!(g, 0);
    assert!((126..=129).contains(&b), "b={b}");

    // Default light HIG label color is black (0xFF000000).
    assert_eq!(patches[&3].color, 0xFF000000);
    // oklch color resolved to non-zero opaque sRGB.
    assert_eq!((patches[&4].background_color >> 24) & 0xFF, 0xFF);
    assert_ne!(patches[&4].background_color, 0xFF000000);

    // Override light ColorRole::Label (index 0) and verify update.
    let mut custom_roles = [0xFF000000u32; NUC_RN_COLOR_ROLE_COUNT];
    custom_roles[0] = 0xFF223344;
    assert!(engine.set_color_roles(false, &custom_roles));
    let patches2 = commit_map(&mut engine, 1);
    assert_eq!(patches2[&3].color, 0xFF223344);

    // Switch to dark mode -> `light-dark()` picks #121212, dark ColorRole::Label picks white.
    let env = NucRnEnvironment {
        dark: 1,
        ..NucRnEnvironment::default()
    };
    engine.set_environment(env);
    let patches3 = commit_map(&mut engine, 1);
    assert_eq!(patches3[&2].background_color, 0xFF121212);
    assert_eq!(patches3[&3].color, 0xFFFFFFFF);
}

#[test]
fn lite_inherits_typography_through_an_unstyled_view_and_cascades_color_per_label() {
    let css = r#"
        .gate { color: #e11d48; font-size: 20px; font-weight: 700; line-height: 1.5; padding: 12px; }
        .gate:has(.previous) { color: #b5410e; }
        .previous { color: #475569; }
    "#;
    let compiled =
        css_compiler::compile_for(&[("gate.css", css)], css_compiler::TargetProfile::RnLite)
            .expect("valid Lite stylesheet");
    assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);
    let mut engine = NucRnEngine::new();
    engine
        .set_stylesheet(&postcard::to_allocvec(&compiled.sheet).unwrap())
        .unwrap();
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "gate", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "", &[], &[]);
    engine.upsert_node(1, 3, 2, ComponentKind::Text as u32, "", &[], &[]);
    let initial = commit_map(&mut engine, 1);
    assert_eq!(initial[&3].color, 0xffe11d48);
    assert_eq!(
        initial[&3].present_layout_mask & NUC_RN_LAYOUT_PADDING_TOP,
        0
    );

    engine.upsert_node(1, 4, 2, ComponentKind::Text as u32, "previous", &[], &[]);
    let updated = commit_map(&mut engine, 1);
    assert_eq!(updated[&3].color, 0xffb5410e);
    assert_eq!(updated[&4].color, 0xff475569);
    for label in [&initial[&3], &updated[&4]] {
        assert_eq!(label.font_size, 20.0);
        assert_eq!(label.font_weight, 700);
        assert_eq!(label.line_height, 30.0);
    }
}

#[test]
fn inheritance_through_view_and_liquid_glass_into_text_svg_symbol_and_tint() {
    let css = r#"
        .parent {
            color: #e11d48;
            font-size: 20px;
            font-weight: 700;
            line-height: 1.5;
            font-family: "Inter", sans-serif;
        }
        .glass {
            --glass-tint: #38bdf8;
        }
        .toggle {
            accent-color: #22c55e;
        }
        .input::placeholder {
            color: #9ca3af;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "parent", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::LiquidGlass as u32, "glass", &[], &[]);
    engine.upsert_node(1, 3, 2, ComponentKind::Text as u32, "", &[], &[]);
    engine.upsert_node(1, 4, 2, ComponentKind::Svg as u32, "", &[], &[]);
    engine.upsert_node(1, 5, 2, ComponentKind::Symbol as u32, "", &[], &[]);
    engine.upsert_node(1, 6, 1, ComponentKind::Switch as u32, "toggle", &[], &[]);
    engine.upsert_node(1, 7, 1, ComponentKind::TextInput as u32, "input", &[], &[]);

    let mut font_family_seen = String::new();
    let mut patches = std::collections::HashMap::new();
    engine.commit(1, |p| {
        if p.tag == 3 && !p.font_family.is_null() && p.font_family_len > 0 {
            #[allow(unsafe_code)]
            let s = unsafe {
                let bytes = std::slice::from_raw_parts(p.font_family.cast::<u8>(), p.font_family_len as usize);
                std::str::from_utf8(bytes).unwrap().to_owned()
            };
            font_family_seen = s;
        }
        patches.insert(p.tag, *p);
    });

    // View does NOT emit text mask bits.
    assert_eq!(patches.get(&1).map_or(0, |p| p.present_text_mask), 0);

    // LiquidGlass receives `--glass-tint` into `tint_color`.
    assert_eq!(patches[&2].tint_color, 0xFF38BDF8);
    assert_ne!(patches[&2].present_visual_mask & NUC_RN_VISUAL_TINT_COLOR, 0);

    // Text inherits color, font-size, font-weight, line-height (1.5 * 20 = 30), font-family.
    let t = patches[&3];
    assert_eq!(t.color, 0xFFE11D48);
    assert_eq!(t.font_size, 20.0);
    assert_eq!(t.font_weight, 700);
    assert_eq!(t.line_height, 30.0);
    assert_eq!(font_family_seen, "Inter");

    // SVG and Symbol inherit `color`.
    assert_eq!(patches[&4].color, 0xFFE11D48);
    assert_eq!(patches[&5].color, 0xFFE11D48);

    // Switch receives `accent-color` into `tint_color`.
    assert_eq!(patches[&6].tint_color, 0xFF22C55E);

    // TextInput receives `::placeholder` color AND inherited text styles.
    let inp = patches[&7];
    assert_eq!(inp.placeholder_color, 0xFF9CA3AF);
    assert_ne!(inp.present_text_mask & NUC_RN_TEXT_PLACEHOLDER_COLOR, 0);
    assert_eq!(inp.color, 0xFFE11D48);
}

#[test]
fn pre_layout_percents_perspective_shadows_filters_truncate_and_object_fit() {
    let css = r#"
        .fancy {
            border-radius: 50%;
            perspective: 800px;
            translate: 50% 10px;
            rotate: 45deg;
            scale: 1.25;
            transform-origin: 0% 100%;
            box-shadow: 0px 4px 12px 2px rgba(0, 0, 0, 0.25);
            filter: blur(4px) brightness(1.1);
            padding-top: env(safe-area-inset-top);
            width: 50vw;
        }
        .truncate {
            overflow: hidden;
            text-overflow: ellipsis;
            white-space: nowrap;
        }
        .img-cover { object-fit: cover; }
        .img-contain { object-fit: contain; }
        .img-fill { object-fit: fill; }
        .img-none { object-fit: none; }
        .img-scaledown { object-fit: scale-down; }
    "#;
    let mut engine = NucRnEngine::new();
    let env = NucRnEnvironment {
        width: 400.0,
        height: 800.0,
        safe_area_top: 47.0,
        ..NucRnEnvironment::default()
    };
    engine.set_environment(env);
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "fancy", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::Text as u32, "truncate", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::Image as u32, "img-cover", &[], &[]);
    engine.upsert_node(1, 4, 1, ComponentKind::Image as u32, "img-contain", &[], &[]);
    engine.upsert_node(1, 5, 1, ComponentKind::Image as u32, "img-fill", &[], &[]);
    engine.upsert_node(1, 6, 1, ComponentKind::Image as u32, "img-none", &[], &[]);
    engine.upsert_node(1, 7, 1, ComponentKind::Image as u32, "img-scaledown", &[], &[]);

    let mut transforms_seen: Vec<NucRnTransformOp> = Vec::new();
    let mut shadows_seen: Vec<NucRnBoxShadow> = Vec::new();
    let mut filters_seen: Vec<NucRnFilterOp> = Vec::new();
    let mut patches = std::collections::HashMap::new();

    engine.commit(1, |p| {
        if p.tag == 1 {
            #[allow(unsafe_code)]
            unsafe {
                if !p.transforms.is_null() && p.transform_len > 0 {
                    transforms_seen =
                        std::slice::from_raw_parts(p.transforms, p.transform_len as usize).to_vec();
                }
                if !p.box_shadows.is_null() && p.box_shadow_len > 0 {
                    shadows_seen =
                        std::slice::from_raw_parts(p.box_shadows, p.box_shadow_len as usize)
                            .to_vec();
                }
                if !p.filters.is_null() && p.filter_len > 0 {
                    filters_seen =
                        std::slice::from_raw_parts(p.filters, p.filter_len as usize).to_vec();
                }
            }
        }
        patches.insert(p.tag, *p);
    });

    let f = patches[&1];
    assert_eq!(f.border_top_left_radius, NucRnDim::percent(50.0));
    assert_eq!(f.padding_top, NucRnDim::pt(47.0));
    assert_eq!(f.width, NucRnDim::pt(200.0));
    assert_eq!(f.transform_origin.x, NucRnDim::percent(0.0));
    assert_eq!(f.transform_origin.y, NucRnDim::percent(100.0));

    // Perspective MUST come first before translate, rotate, scale (CSS Transforms L2).
    assert_eq!(transforms_seen.len(), 4);
    assert_eq!(transforms_seen[0].kind, NUC_RN_TRANSFORM_PERSPECTIVE);
    assert_eq!(transforms_seen[0].a, 800.0);
    assert_eq!(transforms_seen[1].kind, NUC_RN_TRANSFORM_TRANSLATE);
    assert_eq!(transforms_seen[1].x_unit, NUC_RN_DIM_PERCENT);
    assert_eq!(transforms_seen[1].a, 50.0);
    assert_eq!(transforms_seen[1].y_unit, NUC_RN_DIM_PT);
    assert_eq!(transforms_seen[1].b, 10.0);
    assert_eq!(transforms_seen[2].kind, NUC_RN_TRANSFORM_ROTATE);
    assert_eq!(transforms_seen[2].d, 45.0);
    assert_eq!(transforms_seen[3].kind, NUC_RN_TRANSFORM_SCALE);
    assert_eq!(transforms_seen[3].a, 1.25);

    assert_eq!(shadows_seen.len(), 1);
    assert_eq!(shadows_seen[0].offset_y, 4.0);
    assert_eq!(shadows_seen[0].blur_radius, 12.0);
    assert_eq!(shadows_seen[0].spread_distance, 2.0);

    assert_eq!(filters_seen.len(), 2);
    assert_eq!(filters_seen[0].kind, NUC_RN_FILTER_BLUR);
    assert_eq!(filters_seen[0].a, 4.0);
    assert_eq!(filters_seen[1].kind, NUC_RN_FILTER_BRIGHTNESS);
    assert!((filters_seen[1].a - 1.1).abs() < 1e-5);

    // Tailwind `truncate`: overflow: hidden + text-overflow: ellipsis + text-wrap-mode: nowrap.
    let tr = patches[&2];
    assert_eq!(tr.overflow, NUC_RN_OVERFLOW_HIDDEN);
    assert_ne!(tr.present_text_mask & NUC_RN_TEXT_TEXT_OVERFLOW, 0);
    assert_eq!(tr.text_overflow, NUC_RN_TEXT_OVERFLOW_ELLIPSIS);
    assert_ne!(tr.present_text_mask & NUC_RN_TEXT_TEXT_WRAP_MODE, 0);
    assert_eq!(tr.text_wrap_mode, NUC_RN_TEXT_WRAP_NOWRAP);

    // `object-fit`: COVER=0, CONTAIN=1, FILL=2, NONE=3; scale-down is dropped (no bit).
    assert_eq!(patches[&3].object_fit, NUC_RN_OBJECT_FIT_COVER);
    assert_eq!(patches[&4].object_fit, NUC_RN_OBJECT_FIT_CONTAIN);
    assert_eq!(patches[&5].object_fit, NUC_RN_OBJECT_FIT_FILL);
    assert_eq!(patches[&6].object_fit, NUC_RN_OBJECT_FIT_NONE);
    assert!(!patches.contains_key(&7));
}

#[test]
fn dep_scheme_inherited_color_role_updates_text_svg_symbol_and_currentcolor_border() {
    let css = r#"
        .parent {
            color: var(--label);
        }
        .bordered {
            border-style: solid;
            border-width: 1px;
            border-color: currentcolor;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "parent", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::Text as u32, "", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::Svg as u32, "", &[], &[]);
    engine.upsert_node(1, 4, 1, ComponentKind::Symbol as u32, "", &[], &[]);
    engine.upsert_node(1, 5, 1, ComponentKind::View as u32, "bordered", &[], &[]);

    let light = commit_map(&mut engine, 1);
    assert_eq!(light[&2].color, 0xFF000000);
    assert_eq!(light[&3].color, 0xFF000000);
    assert_eq!(light[&4].color, 0xFF000000);
    assert_eq!(light[&5].border_top_color, 0xFF000000);

    // Switch to dark mode: inherited ColorRole::Label must update on all descendants.
    let dark_env = NucRnEnvironment {
        dark: 1,
        ..NucRnEnvironment::default()
    };
    assert!(engine.set_environment(dark_env));
    let dark = commit_map(&mut engine, 1);
    assert_eq!(dark.get(&2).map(|p| p.color), Some(0xFFFFFFFF));
    assert_eq!(dark.get(&3).map(|p| p.color), Some(0xFFFFFFFF));
    assert_eq!(dark.get(&4).map(|p| p.color), Some(0xFFFFFFFF));
    assert_eq!(dark.get(&5).map(|p| p.border_top_color), Some(0xFFFFFFFF));

    // Override dark ColorRole::Label via `set_color_roles`: descendants must update again.
    let mut custom_dark = [0xFFFFFFFFu32; NUC_RN_COLOR_ROLE_COUNT];
    custom_dark[0] = 0xFFABCDEF;
    assert!(engine.set_color_roles(true, &custom_dark));
    let custom = commit_map(&mut engine, 1);
    assert_eq!(custom.get(&2).map(|p| p.color), Some(0xFFABCDEF));
    assert_eq!(custom.get(&3).map(|p| p.color), Some(0xFFABCDEF));
    assert_eq!(custom.get(&4).map(|p| p.color), Some(0xFFABCDEF));
    assert_eq!(custom.get(&5).map(|p| p.border_top_color), Some(0xFFABCDEF));
}

#[test]
fn color_scheme_from_var_updates_light_dark_branch() {
    let css = r#"
        :root { --scheme: dark; }
        .card {
            color-scheme: var(--scheme);
            background-color: light-dark(#ffffff, #121212);
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "card", &[], &[]);
    let p1 = commit_map(&mut engine, 1);
    assert_eq!(p1[&1].background_color, 0xFF121212);

    assert!(engine.set_root_var("--scheme", Some("light")));
    let p2 = commit_map(&mut engine, 1);
    assert_eq!(p2[&1].background_color, 0xFFFFFFFF);
}

#[test]
fn dep_scheme_tracks_placeholder_glass_tint_and_drop_shadow() {
    let css = r#"
        .input::placeholder { color: var(--label); }
        .input-ld::placeholder { color: light-dark(#111111, #eeeeee); }
        .glass { --glass-tint: var(--label); }
        .glass-ld { --glass-tint: light-dark(#222222, #dddddd); }
        .shadowed { filter: drop-shadow(0px 2px 4px var(--label)); }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::TextInput as u32, "input", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::TextInput as u32, "input-ld", &[], &[]);
    engine.upsert_node(1, 4, 1, ComponentKind::LiquidGlass as u32, "glass", &[], &[]);
    engine.upsert_node(1, 5, 1, ComponentKind::LiquidGlass as u32, "glass-ld", &[], &[]);
    engine.upsert_node(1, 6, 1, ComponentKind::View as u32, "shadowed", &[], &[]);

    let read_filter_color = |eng: &mut NucRnEngine, expected_emitted: bool| -> (std::collections::HashMap<i32, NucRnStylePatch>, Option<u32>) {
        let mut map = std::collections::HashMap::new();
        let mut shadow_color = None;
        eng.commit(1, |p| {
            if p.tag == 6 && !p.filters.is_null() && p.filter_len > 0 {
                #[allow(unsafe_code)]
                let f = unsafe { std::slice::from_raw_parts(p.filters, p.filter_len as usize) };
                shadow_color = Some(f[0].color);
            }
            map.insert(p.tag, *p);
        });
        if expected_emitted {
            assert!(shadow_color.is_some(), "expected tag 6 filter patch");
        }
        (map, shadow_color)
    };

    let (light, light_shadow) = read_filter_color(&mut engine, true);
    assert_eq!(light[&2].placeholder_color, 0xFF000000);
    assert_eq!(light[&3].placeholder_color, 0xFF111111);
    assert_eq!(light[&4].tint_color, 0xFF000000);
    assert_eq!(light[&5].tint_color, 0xFF222222);
    assert_eq!(light_shadow, Some(0xFF000000));

    let dark_env = NucRnEnvironment {
        dark: 1,
        ..NucRnEnvironment::default()
    };
    assert!(engine.set_environment(dark_env));
    let (dark, dark_shadow) = read_filter_color(&mut engine, true);
    assert_eq!(dark.get(&2).map(|p| p.placeholder_color), Some(0xFFFFFFFF));
    assert_eq!(dark.get(&3).map(|p| p.placeholder_color), Some(0xFFEEEEEE));
    assert_eq!(dark.get(&4).map(|p| p.tint_color), Some(0xFFFFFFFF));
    assert_eq!(dark.get(&5).map(|p| p.tint_color), Some(0xFFDDDDDD));
    assert_eq!(dark_shadow, Some(0xFFFFFFFF));

    let mut custom_dark = [0xFFFFFFFFu32; NUC_RN_COLOR_ROLE_COUNT];
    custom_dark[0] = 0xFF556677;
    assert!(engine.set_color_roles(true, &custom_dark));
    let (custom, custom_shadow) = read_filter_color(&mut engine, true);
    assert_eq!(custom.get(&2).map(|p| p.placeholder_color), Some(0xFF556677));
    assert_eq!(custom.get(&4).map(|p| p.tint_color), Some(0xFF556677));
    assert_eq!(custom_shadow, Some(0xFF556677));
}

#[test]
fn direction_initial_inside_rtl_parent_emits_ltr() {
    let css = r#"
        .rtl-parent { direction: rtl; }
        .reset-dir { direction: initial; }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "rtl-parent", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "reset-dir", &[], &[]);

    let patches = commit_map(&mut engine, 1);
    assert_eq!(patches[&1].direction, NUC_RN_DIRECTION_RTL);
    let child = patches
        .get(&2)
        .expect("child with direction: initial inside RTL parent must emit a patch");
    assert_ne!(child.present_layout_mask & NUC_RN_LAYOUT_DIRECTION, 0);
    assert_eq!(child.direction, NUC_RN_DIRECTION_LTR);
}

#[test]
fn registered_at_property_viewport_length_recalculates_on_resize() {
    let css = r#"
        @property --half {
            syntax: "<length>";
            inherits: true;
            initial-value: 0px;
        }
        :root { --half: 50vw; }
        .box { width: var(--half); }
    "#;
    let mut engine = NucRnEngine::new();
    let env1 = NucRnEnvironment {
        width: 400.0,
        height: 800.0,
        ..NucRnEnvironment::default()
    };
    engine.set_environment(env1);
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "box", &[], &[]);
    let p1 = commit_map(&mut engine, 1);
    assert_eq!(p1[&1].width, NucRnDim::pt(200.0));

    let env2 = NucRnEnvironment {
        width: 800.0,
        height: 800.0,
        ..NucRnEnvironment::default()
    };
    assert!(engine.set_environment(env2));
    let p2 = commit_map(&mut engine, 1);
    assert_eq!(p2.get(&1).map(|p| p.width), Some(NucRnDim::pt(400.0)));
}

#[test]
fn accent_color_inherits_to_switch_symbol_and_image_without_color_bleeding_to_image() {
    let css = r#"
        .accent-wrap {
            color: #112233;
            accent-color: #ec4899;
        }
        .color-only {
            color: #224466;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "accent-wrap", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::Switch as u32, "", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::Symbol as u32, "", &[], &[]);
    engine.upsert_node(1, 4, 1, ComponentKind::Image as u32, "", &[], &[]);

    engine.upsert_node(1, 5, 0, ComponentKind::View as u32, "color-only", &[], &[]);
    engine.upsert_node(1, 6, 5, ComponentKind::Image as u32, "", &[], &[]);

    let patches = commit_map(&mut engine, 1);

    for tag in [2, 3, 4] {
        let p = patches
            .get(&tag)
            .unwrap_or_else(|| panic!("expected inherited accent-color patch on tag {tag}"));
        assert_ne!(p.present_visual_mask & NUC_RN_VISUAL_TINT_COLOR, 0);
        assert_eq!(p.tint_color, 0xFFEC4899);
    }

    // Ordinary raster Image inside a color-only parent must NOT inherit color as tint_color.
    assert!(
        patches
            .get(&6)
            .is_none_or(|p| (p.present_visual_mask & NUC_RN_VISUAL_TINT_COLOR) == 0),
        "Image must not receive tint_color from inherited color"
    );
}

#[test]
fn pointer_events_auto_inside_pointer_events_none_emits_explicit_auto() {
    let css = r#"
        .pe-none { pointer-events: none; }
        .pe-auto { pointer-events: auto; }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "pe-none", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::View as u32, "pe-auto", &[], &[]);

    let patches = commit_map(&mut engine, 1);
    assert_eq!(patches[&1].pointer_events, NUC_RN_POINTER_EVENTS_NONE);
    assert_eq!(patches[&2].pointer_events, NUC_RN_POINTER_EVENTS_NONE);
    let child_auto = patches
        .get(&3)
        .expect("pointer-events: auto child inside none parent must emit patch");
    assert_ne!(child_auto.present_visual_mask & NUC_RN_VISUAL_POINTER_EVENTS, 0);
    assert_eq!(child_auto.pointer_events, NUC_RN_POINTER_EVENTS_AUTO);
}

#[test]
fn important_masks_cover_own_rules_only_and_diff_on_toggle() {
    let css = r#"
        .parent-imp {
            color: #10b981 !important;
        }
        .box-normal {
            padding-top: 12px;
            background-color: #ef4444;
            color: #2563eb;
        }
        .box-imp {
            padding-top: 12px !important;
            background-color: #ef4444 !important;
            color: #2563eb !important;
        }
        .input-imp::placeholder {
            color: #9333ea !important;
        }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "parent-imp", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::Text as u32, "", &[], &[]);
    engine.upsert_node(1, 3, 0, ComponentKind::Text as u32, "box-imp", &[], &[]);
    engine.upsert_node(
        1,
        4,
        0,
        ComponentKind::TextInput as u32,
        "input-imp",
        &[],
        &[],
    );

    let p1 = commit_map(&mut engine, 1);
    // Child inheriting parent's !important color must NOT mark important_text_mask on child.
    assert_eq!(p1[&2].color, 0xFF10B981);
    assert_eq!(p1[&2].flags & NUC_RN_PATCH_FLAG_HAS_IMPORTANT, 0);
    assert!(engine.get_important_masks(1, 2).is_none());

    // Node with own !important rules sets HAS_IMPORTANT and exact masks.
    assert_ne!(p1[&3].flags & NUC_RN_PATCH_FLAG_HAS_IMPORTANT, 0);
    let m3 = engine
        .get_important_masks(1, 3)
        .expect("tag 3 must have important masks");
    assert_eq!(m3.layout_mask, NUC_RN_LAYOUT_PADDING_TOP);
    assert_eq!(m3.visual_mask, NUC_RN_VISUAL_BACKGROUND_COLOR);
    assert_eq!(m3.text_mask, NUC_RN_TEXT_COLOR);

    // ::placeholder !important on TextInput sets NUC_RN_TEXT_PLACEHOLDER_COLOR.
    assert_ne!(p1[&4].flags & NUC_RN_PATCH_FLAG_HAS_IMPORTANT, 0);
    let m4 = engine
        .get_important_masks(1, 4)
        .expect("tag 4 must have placeholder important mask");
    assert_eq!(m4.text_mask, NUC_RN_TEXT_PLACEHOLDER_COLOR);

    // Switching from !important to normal with identical values MUST emit changed_*_mask
    // so the host restores overridden inline styles.
    engine.upsert_node(1, 3, 0, ComponentKind::Text as u32, "box-normal", &[], &[]);
    let p2 = commit_map(&mut engine, 1);
    let diff = p2
        .get(&3)
        .expect("removing !important with identical values must emit a patch");
    assert_eq!(diff.flags & NUC_RN_PATCH_FLAG_HAS_IMPORTANT, 0);
    assert_ne!(diff.changed_layout_mask & NUC_RN_LAYOUT_PADDING_TOP, 0);
    assert_ne!(
        diff.changed_visual_mask & NUC_RN_VISUAL_BACKGROUND_COLOR,
        0
    );
    assert_ne!(diff.changed_text_mask & NUC_RN_TEXT_COLOR, 0);
    assert!(engine.get_important_masks(1, 3).is_none());
}

#[test]
fn get_var_uses_target_node_local_color_scheme_and_currentcolor() {
    let css = r#"
        :root {
            --adaptive: light-dark(#111111, #eeeeee);
            --tone: currentcolor;
        }
        .force-dark {
            color-scheme: dark;
            color: #ff5500;
        }
        .force-light {
            color-scheme: light;
            color: #00aa88;
        }
    "#;
    let mut engine = NucRnEngine::new();
    let env = NucRnEnvironment {
        dark: 0,
        ..NucRnEnvironment::default()
    };
    engine.set_environment(env);
    engine.set_stylesheet(&compile_bytes(css)).unwrap();

    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "force-dark", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "force-light", &[], &[]);
    let _ = commit_map(&mut engine, 1);

    // Root uses env.dark == 0 (light) and ROOT_COLOR.
    let (root_adaptive, _) = engine
        .get_var(NUC_RN_ALL_SURFACES, 0, "--adaptive")
        .expect("root --adaptive");
    assert_eq!(root_adaptive.kind, NUC_RN_VAR_COLOR);
    assert_eq!(root_adaptive.color, 0xFF111111);

    // Tag 1 forces dark scheme and local color #ff5500.
    let (dark_adaptive, _) = engine.get_var(1, 1, "--adaptive").expect("tag 1 --adaptive");
    assert_eq!(dark_adaptive.color, 0xFFEEEEEE);
    let (dark_tone, _) = engine.get_var(1, 1, "--tone").expect("tag 1 --tone");
    assert_eq!(dark_tone.color, 0xFFFF5500);
    // Built-in ColorRole fallback (`--label`) also respects local dark scheme.
    let (dark_label, _) = engine.get_var(1, 1, "--label").expect("tag 1 --label");
    assert_eq!(dark_label.color, 0xFFFFFFFF);

    // Tag 2 overrides back to light scheme and local color #00aa88.
    let (light_adaptive, _) = engine.get_var(1, 2, "--adaptive").expect("tag 2 --adaptive");
    assert_eq!(light_adaptive.color, 0xFF111111);
    let (light_tone, _) = engine.get_var(1, 2, "--tone").expect("tag 2 --tone");
    assert_eq!(light_tone.color, 0xFF00AA88);
    let (light_label, _) = engine.get_var(1, 2, "--label").expect("tag 2 --label");
    assert_eq!(light_label.color, 0xFF000000);
}

#[test]
fn block_like_display_is_dropped_even_through_var() {
    // Yoga has flex containers only: `block` and its relatives are web-only in `@nucss/rn-lite`. The compiler drops
    // them for that profile; one that reaches the engine anyway is dropped too, as `grid` is. From a sheet compiled
    // for another profile (this test's), the earlier `display: none` stays. Through `var()` the substituted
    // declaration has already won the cascade, so `display` is left unset (the view is a plain flex view), as CSS
    // does for a value that is invalid at computed-value time.
    let css = r#"
        :root { --shown: block; }
        .hidden { display: none; }
        .md-block { display: block; }
        .md-var { display: var(--shown); }
        .md-flex { display: flex; }
    "#;
    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&compile_bytes(css)).unwrap();
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "hidden md-block", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::View as u32, "hidden md-var", &[], &[]);
    engine.upsert_node(1, 4, 1, ComponentKind::View as u32, "hidden md-flex", &[], &[]);
    engine.upsert_node(1, 5, 1, ComponentKind::View as u32, "md-block", &[], &[]);
    let p = commit_map(&mut engine, 1);
    let display = |tag: i32| {
        p.get(&tag)
            .filter(|n| n.present_layout_mask & NUC_RN_LAYOUT_DISPLAY != 0)
            .map(|n| n.display)
    };
    assert_eq!(display(2), Some(NUC_RN_DISPLAY_NONE));
    assert_eq!(display(3), None);
    assert_eq!(display(4), Some(NUC_RN_DISPLAY_FLEX));
    assert_eq!(display(5), None);
}

#[test]
fn resolution_media_follows_the_device_pixel_ratio() {
    // A hairline: one device pixel at 1x, 2x and 3x, as `@nucss/tailwind`'s `border-hairline` writes it.
    let css = r#"
        .hairline { border-style: solid; border-width: 1px; }
        @media (min-resolution: 2dppx) { .hairline { border-width: 0.5px; } }
        @media (min-resolution: 3dppx) { .hairline { border-width: calc(1px / 3); } }
        @media (resolution < 192dpi) { .lowres { opacity: 0.5; } }
    "#;
    for profile in [css_compiler::TargetProfile::RnFull, css_compiler::TargetProfile::RnLite] {
        let compiled = css_compiler::compile_for(&[("test.css", css)], profile)
            .unwrap_or_else(|errs| panic!("CSS compile failed: {errs:?}"));
        assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);
        let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
        let mut engine = NucRnEngine::new();
        engine.set_stylesheet(&bytes).unwrap();
        engine.set_environment(NucRnEnvironment { scale: 3.0, ..NucRnEnvironment::default() });
        engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);
        engine.upsert_node(1, 2, 1, ComponentKind::View as u32, "hairline lowres", &[], &[]);
        let p = commit_map(&mut engine, 1);
        assert_eq!(p[&2].border_top_width, 1.0 / 3.0);
        assert_eq!(p[&2].present_visual_mask & NUC_RN_VISUAL_OPACITY, 0);

        for (scale, width, low) in [(2.625, 0.5, false), (2.0, 0.5, false), (1.0, 1.0, true), (3.0, 1.0 / 3.0, false)] {
            assert!(engine.set_environment(NucRnEnvironment { scale, ..NucRnEnvironment::default() }));
            // 2.625x -> 2x has no visual delta. Inspect the retained style too.
            let _ = commit_map(&mut engine, 1);
            let p = engine.get_resolved(1, 2).unwrap();
            assert_eq!(p.border_top_width, width, "at {scale}x");
            assert_eq!(p.border_left_width, width, "at {scale}x");
            assert_eq!(p.present_visual_mask & NUC_RN_VISUAL_OPACITY != 0, low, "at {scale}x");
        }
    }
}

#[test]
fn checked_and_invalid_states_compile_and_cascade_in_rn_lite() {
    let css = r#"
        .toggle { background-color: #cccccc; }
        .toggle:checked { background-color: #22c55e; }
        .toggle:not(:checked) { opacity: 0.6; }
        .row:has(:checked) { padding-left: 16px; }
        .field { border-style: solid; border-width: 1px; border-color: #999999; }
        .field:invalid { border-color: #ef4444; }
    "#;
    let compiled = css_compiler::compile_for(&[("test.css", css)], css_compiler::TargetProfile::RnLite)
        .unwrap_or_else(|errs| panic!("CSS compile failed: {errs:?}"));
    assert!(compiled.warnings.is_empty(), "unexpected warnings: {:?}", compiled.warnings);
    let bytes = postcard::to_allocvec(&compiled.sheet).expect("postcard encode failed");

    let mut engine = NucRnEngine::new();
    engine.set_stylesheet(&bytes).unwrap();
    engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "row", &[], &[]);
    engine.upsert_node(1, 2, 1, ComponentKind::Switch as u32, "toggle", &[], &[]);
    engine.upsert_node(1, 3, 1, ComponentKind::TextInput as u32, "field", &[], &[]);

    // Initial state: unchecked and valid.
    let p0 = commit_map(&mut engine, 1);
    assert_eq!(p0[&2].background_color, 0xFFCCCCCC);
    assert!((p0[&2].opacity - 0.6).abs() < 1e-5);
    assert_eq!(p0.get(&1).map_or(0, |n| n.present_layout_mask & NUC_RN_LAYOUT_PADDING_LEFT), 0);
    assert_eq!(p0[&3].border_top_color, 0xFF999999);

    // Toggle CHECKED on switch (tag 2) and INVALID on field (tag 3).
    engine.set_state(1, 2, NUC_RN_STATE_CHECKED);
    engine.set_state(1, 3, NUC_RN_STATE_INVALID);
    let p1 = commit_map(&mut engine, 1);
    assert_eq!(p1[&2].background_color, 0xFF22C55E);
    assert_eq!(p1[&2].present_visual_mask & NUC_RN_VISUAL_OPACITY, 0);
    assert_eq!(p1[&1].padding_left, NucRnDim::pt(16.0));
    assert_eq!(p1[&3].border_top_color, 0xFFEF4444);

    // Clear states: styles revert cleanly.
    engine.set_state(1, 2, 0);
    engine.set_state(1, 3, 0);
    let p2 = commit_map(&mut engine, 1);
    assert_eq!(p2[&2].background_color, 0xFFCCCCCC);
    assert!((p2[&2].opacity - 0.6).abs() < 1e-5);
    assert_eq!(p2[&1].present_layout_mask & NUC_RN_LAYOUT_PADDING_LEFT, 0);
    assert_eq!(p2[&3].border_top_color, 0xFF999999);
}

#[test]
fn rn_paragraph_selection_only_overrides_native_props_when_authored() {
    let css = "
        .t {user-select:text} .a {user-select:auto}
        .n {user-select:none !important} .all {user-select:all}
        .initial {user-select:initial} .unset {user-select:unset}
        .inherit {user-select:inherit} .plain {color:red}
    ";
    let text = Some(NUC_RN_USER_SELECT_TEXT);
    let none = Some(NUC_RN_USER_SELECT_NONE);
    let all = Some(NUC_RN_USER_SELECT_ALL);
    for profile in [css_compiler::TargetProfile::RnFull, css_compiler::TargetProfile::RnLite] {
        let sheet = css_compiler::compile_for(&[("test.css", css)], profile).unwrap().sheet;
        let mut engine = NucRnEngine::new();
        engine.set_stylesheet(&postcard::to_allocvec(&sheet).unwrap()).unwrap();
        let bit = NUC_RN_TEXT_USER_SELECT;
        let mut previous = None;
        for (parent, middle, class, expected) in [
            ("", "", "plain", None),
            ("", "", "a", text),
            ("", "", "n", none),
            ("", "", "t", text),
            ("", "", "initial", text),
            ("", "", "unset", text),
            ("n", "", "a", none),
            ("all", "", "a", all),
            ("all", "", "plain", all),
            ("all", "t", "plain", None),
            ("n", "t", "plain", None),
            ("n", "", "plain", none),
            ("", "", "plain", None),
            ("t", "", "plain", None),
            ("all", "", "plain", all),
            ("", "", "plain", None),
            ("", "n", "inherit", none),
            ("", "t", "inherit", text),
            ("", "all", "initial", all),
            ("", "n", "unset", none),
        ] {
            engine.upsert_node(1, 1, 0, ComponentKind::View as u32, parent, &[], &[]);
            engine.upsert_node(1, 2, 1, ComponentKind::View as u32, middle, &[], &[]);
            engine.upsert_node(1, 3, 2, ComponentKind::Text as u32, class, &[], &[]);
            let changes = commit_map(&mut engine, 1);
            let actual = engine.get_resolved(1, 3)
                .filter(|p| p.present_text_mask & bit != 0).map(|p| p.user_select);
            assert_eq!(actual, expected, "{profile:?} {parent}/{middle}/{class}");
            let imp = engine.get_important_masks(1, 3).map_or(0, |m| m.text_mask);
            assert_eq!(imp & bit != 0, class == "n");
            if expected.is_none() && previous.is_some() {
                assert_ne!(changes[&3].reset_text_mask & bit, 0);
            }
            previous = expected;
        }
    }
}

#[test]
fn rn_manual_frame_resolution_uses_the_same_paragraph_selection_as_the_cascade() {
    use css_schema::{Style, UserSelect};
    use nucss_rn::resolve::{ColorRoles, resolve_keyframe_decls};

    let base = [Style::UserSelect(UserSelect::None)];
    for (value, expected) in [
        (UserSelect::Auto, NUC_RN_USER_SELECT_TEXT),
        (UserSelect::None, NUC_RN_USER_SELECT_NONE),
        (UserSelect::All, NUC_RN_USER_SELECT_ALL),
    ] {
        let (result, _) = resolve_keyframe_decls(
            &base, &[Style::UserSelect(value)], &css_vars::Vars::new(),
            &css_paint::Inherited::root(16.), 16., &css_values::Lens::rf(16.),
            ComponentKind::Text, 1., false, false, false, &ColorRoles::default(),
        );
        assert_ne!(result.patch.present_text_mask & NUC_RN_TEXT_USER_SELECT, 0);
        assert_eq!(result.patch.user_select, expected);
    }
}

#[test]
fn rn_text_shadow_cascade_none_and_removal() {
    let css = ".p {text-shadow: 1px 2px 3px red} .t {text-shadow: 4px 5px blue; text-shadow: 8px 8px red, 9px 9px green !important} .off {text-shadow:none}";
    for profile in [css_compiler::TargetProfile::RnFull, css_compiler::TargetProfile::RnLite] {
        let sheet = css_compiler::compile_for(&[("test.css", css)], profile).unwrap().sheet;
        let mut engine = NucRnEngine::new();
        engine.set_stylesheet(&postcard::to_allocvec(&sheet).unwrap()).unwrap();
        engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "p", &[], &[]);
        for (class, expected) in [("", Some((1., 2., 3.))), ("t", Some((4., 5., 0.))), ("off", None), ("", Some((1., 2., 3.)))] {
            engine.upsert_node(1, 2, 1, ComponentKind::Text as u32, class, &[], &[]);
            let patch = commit_map(&mut engine, 1)[&2];
            let s = patch.text_shadow;
            let actual = (patch.present_text_mask & NUC_RN_TEXT_TEXT_SHADOW != 0).then_some((s.offset_x, s.offset_y, s.radius));
            assert_eq!(actual, expected, "{class}");
            if expected.is_none() {
                assert_ne!(patch.reset_text_mask & NUC_RN_TEXT_TEXT_SHADOW, 0);
            }
        }
    }
}

#[test]
fn rn_pending_shadow_rechecks_support_when_a_variable_changes() {
    let css = "
        .multi { --s: 8px 8px red, 9px 9px blue }
        .single { --s: 7px 7px green }
        .bad { --s: garbage }
        .label { text-shadow: 1px 2px red; text-shadow: var(--s, 3px 4px red, 5px 6px blue) !important }
    ";
    for profile in [css_compiler::TargetProfile::RnFull, css_compiler::TargetProfile::RnLite] {
        let out = css_compiler::compile_for(&[("test.css", css)], profile).unwrap();
        let mut engine = NucRnEngine::new();
        engine.set_stylesheet(&postcard::to_allocvec(&out.sheet).unwrap()).unwrap();
        for (class, expected) in [("", Some(1.)), ("single", Some(7.)), ("multi", Some(1.)), ("bad", None), ("single", Some(7.))] {
            engine.upsert_node(1, 1, 0, ComponentKind::View as u32, class, &[], &[]);
            engine.upsert_node(1, 2, 1, ComponentKind::Text as u32, "label", &[], &[]);
            let _ = commit_map(&mut engine, 1);
            let bit = NUC_RN_TEXT_TEXT_SHADOW;
            let actual = engine.get_resolved(1, 2).filter(|p| p.present_text_mask & bit != 0)
                .map(|p| p.text_shadow.offset_x);
            assert_eq!(actual, expected, "{profile:?} {class}");
            let important = engine.get_important_masks(1, 2).map_or(0, |m| m.text_mask);
            assert_eq!(important & bit != 0, class == "single");
        }
        assert!(out.warnings.iter().any(|w| w.message.contains("fallback") && w.message.contains("text-shadow")));
    }
}

#[test]
fn rn_pending_background_keeps_only_an_explicit_color_when_assets_are_unsupported() {
    let css = "
        .image { --bg: url(a.png) center / cover }
        .clear { --bg: url(a.png) transparent }
        .color { --bg: blue }
        .box { background-color: red; background: var(--bg, url(b.png)) }
    ";
    for profile in [css_compiler::TargetProfile::RnFull, css_compiler::TargetProfile::RnLite] {
        let out = css_compiler::compile_for(&[("test.css", css)], profile).unwrap();
        assert!(out.images.is_empty());
        assert!(out.warnings.iter().any(|w| w.message.contains("fallback")));
        let mut engine = NucRnEngine::new();
        engine.set_stylesheet(&postcard::to_allocvec(&out.sheet).unwrap()).unwrap();
        for (class, expected) in [
            ("box image", 0xFFFF0000), ("box color", 0xFF0000FF),
            ("box clear", 0), ("box", 0xFFFF0000),
        ] {
            engine.upsert_node(1, 1, 0, ComponentKind::View as u32, class, &[], &[]);
            let _ = commit_map(&mut engine, 1);
            let actual = engine.get_resolved(1, 1).map_or(0, |p| p.background_color);
            assert_eq!(actual, expected, "{profile:?} {class}");
        }
    }
}

#[test]
fn rn_fixed_unsupported_layers_still_unset_when_substitution_fails() {
    let css = "
        .box {
            text-shadow: 1px 2px red;
            text-shadow: var(--shadow), 2px 3px green;
            background-color: red;
            background: url(a.png) var(--suffix);
        }
        .valid { --shadow: 2px 3px blue; --suffix: center }
        .invalid { --shadow: bogus; --suffix: bogus }
    ";
    for profile in [css_compiler::TargetProfile::RnFull, css_compiler::TargetProfile::RnLite] {
        let out = css_compiler::compile_for(&[("test.css", css)], profile).unwrap();
        assert_eq!(out.warnings.len(), 2, "{:?}", out.warnings);
        let mut engine = NucRnEngine::new();
        engine.set_stylesheet(&postcard::to_allocvec(&out.sheet).unwrap()).unwrap();
        for (class, previous) in [("box valid", true), ("box", false), ("box invalid", false)] {
            engine.upsert_node(1, 1, 0, ComponentKind::Text as u32, class, &[], &[]);
            let _ = commit_map(&mut engine, 1);
            let p = engine.get_resolved(1, 1);
            assert_eq!(p.is_some_and(|p| p.present_text_mask & NUC_RN_TEXT_TEXT_SHADOW != 0), previous);
            assert_eq!(p.is_some_and(|p| p.background_color == 0xFFFF0000), previous);
        }
    }
}
