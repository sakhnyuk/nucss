//! CSS shared by both Fabric targets, with NitroUI as the independent control.
use css_compiler::{Compiled, TargetProfile, compile_for, compile_with_for};
use css_schema::{Color, MediaQuery, Style, StyleProp, UserSelect};

const RN: [TargetProfile; 2] = [TargetProfile::RnFull, TargetProfile::RnLite];

fn compile(profile: TargetProfile, css: &str) -> Compiled {
    compile_for(&[("app.css", css)], profile).unwrap_or_else(|e| panic!("{css}: {e:?}"))
}

fn styles(out: &Compiled) -> Vec<&Style> {
    out.sheet.rules.iter().flat_map(|r| &r.decls).map(|d| d.known().unwrap()).collect()
}

#[test]
fn import_supports_observes_the_same_profile_as_nested_supports() {
    for profile in [TargetProfile::RnLite, TargetProfile::RnFull, TargetProfile::Nitro] {
        let css = r#"@import "a.css" supports(display: grid);
            @supports (display: grid) { .b { opacity: .5 } }"#;
        let out = compile_with_for(
            &[("app.css", css)],
            &mut |_, _| Ok(".a { opacity: .25 }".into()),
            profile,
        ).unwrap();
        assert_eq!(out.sheet.rules.len(), 2);
        let q = |i: usize| &out.sheet.media[out.sheet.rules[i].media.unwrap() as usize];
        assert_eq!(q(0), q(1), "{profile:?}");
        assert_eq!(*q(0) == MediaQuery::Any(vec![]), profile == TargetProfile::RnLite);
    }
}

#[test]
fn rn_paragraph_and_keyword_size_limits_apply_after_validation() {
    for profile in RN {
        for declaration in [
            "hyphens: auto", "hyphens: var(--mode, auto)", "hyphens: inherit",
            "font-variation-settings: \"wght\" 700", "font-feature-settings: \"kern\"",
            "interpolate-size: allow-keywords", "text-decoration-style: wavy",
            "text-shadow: 1px 1px red, 2px 2px blue",
        ] {
            let css = format!(".x {{\n  {declaration} !important; color: red }} .y {{ opacity: .4 }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), 1, "{profile:?} {css}: {:?}", out.warnings);
            let w = &out.warnings[0];
            assert_eq!((w.file.as_str(), w.line), ("app.css", 2));
            assert!(declaration.contains(&css[w.offset..w.offset + w.len]));
            assert!(w.help.as_ref().is_some_and(|h| !h.is_empty() && !h.contains("upgrade")));
            assert!(matches!(styles(&out).as_slice(), [Style::Color(_), Style::Opacity(_)]), "{css}");
            let out = compile(profile, &format!("@supports ({declaration}) {{ .x {{ color: red }} }}"));
            let rule = &out.sheet.rules[0];
            assert_eq!(out.sheet.media[rule.media.unwrap() as usize], MediaQuery::Any(vec![]), "{css}");
        }
        for css in [".x { hyphens: incorrect }", ".x { text-shadow: 1px }",
                    "@font-face { font-family: Test; font-weight: bad; src: url(a.ttf) }"] {
            assert!(compile_for(&[("app.css", css)], profile).is_err(), "{css}");
        }
        let ok = compile(profile, ".x { text-decoration: underline; white-space: nowrap; font-weight: 700; interpolate-size: numeric-only }");
        assert!(ok.warnings.is_empty(), "{:?}", ok.warnings);
    }
}

#[test]
fn rn_keeps_paragraph_props_without_nitro_warnings() {
    let css = ".x { text-shadow: 1px 2px 3px red; user-select: text } .y { text-shadow: none; user-select: none }";
    for profile in RN {
        let out = compile(profile, css);
        assert!(out.warnings.is_empty(), "{profile:?}: {:?}", out.warnings);
        assert_eq!(styles(&out).len(), 4);
        let all = compile(profile, ".x { user-select: all }");
        assert_eq!(all.warnings.len(), 1);
        assert!(all.warnings[0].message.contains("user-select"));
        assert!(matches!(styles(&all).as_slice(), [Style::UserSelect(UserSelect::All)]));
    }
    assert_eq!(compile(TargetProfile::Nitro, css).warnings.len(), 4);
}

#[test]
fn rn_drops_undeliverable_images_and_keeps_local_font_files() {
    let css = r#"@font-face { font-family: Test; src: local("Test"), url("./a.ttf") }
        .x { color: red; background-image: url("./a.png"), linear-gradient(red,blue);
             mask-image: image-set(url("b.png") 1x, url("c.png") 2x) }"#;
    for profile in RN {
        let out = compile(profile, css);
        assert!(out.images.is_empty() && out.sheet.images.is_empty());
        assert_eq!(out.fonts[0].path(), Some("a.ttf"));
        assert_eq!(out.warnings.len(), 3, "{:?}", out.warnings);
        for w in &out.warnings {
            assert!(w.help.as_ref().is_some_and(|h| !h.contains("upgrade")));
            assert!(!w.message.contains("NitroUI"));
        }
        assert!(matches!(styles(&out).as_slice(), [Style::Color(_)]));
        let out = compile(profile, "@supports (background-image: url('./a.png')) { .x { color: red } }");
        assert_eq!(out.sheet.media[0], MediaQuery::Any(vec![]));
    }
    let nitro = compile(TargetProfile::Nitro, css);
    assert_eq!((nitro.images.len(), nitro.fonts.len()), (3, 1));
}

#[test]
fn rn_image_rejection_preserves_previous_layers_and_only_explicit_colors() {
    for profile in RN {
        for (suffix, expected) in [
            ("", None), (" transparent", Some(0)), (" rgba(0,0,0,0)", Some(0)), (" blue", Some(255)),
        ] {
            let css = format!(".x {{ background-color: red; background: url(a.png) center / cover{suffix} }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
            let decls = styles(&out);
            assert_eq!(decls.len(), 1 + usize::from(expected.is_some()), "{css}: {decls:?}");
            if let Some(alpha) = expected {
                assert!(matches!(decls[1], Style::BackgroundColor(Color::Rgba { a, .. }) if *a == alpha));
            }
        }
    }
    let full = compile(TargetProfile::RnFull, ".x { background-image: linear-gradient(red, blue); background-size: cover; background: url(a.png); }");
    assert_eq!(styles(&full).iter().map(|s| s.prop()).collect::<Vec<_>>(), [StyleProp::BackgroundImage, StyleProp::BackgroundSize]);
    let mask = compile(TargetProfile::RnFull, ".x { mask-image: linear-gradient(red, blue); mask: url(a.png) center; }");
    assert!(matches!(styles(&mask).as_slice(), [Style::MaskImage(_)]));
}

#[test]
fn keyframes_and_nested_rules_share_the_host_filter() {
    let css = "
        @keyframes pulse {
            from { opacity: .3; text-shadow: 1px 1px red, 2px 2px blue }
            to { opacity: .8; text-shadow: 1px 2px green }
        }
        .x {
            @media (max-resolution: 252dpi) {
                @supports not (hyphens: auto) { color: red; hyphens: auto }
            }
        }
    ";
    for profile in RN {
        let out = compile(profile, css);
        assert_eq!(out.warnings.len(), 2, "{:?}", out.warnings);
        let frames = &out.sheet.keyframes[0].frames;
        assert_eq!(frames[0].decls.len(), 1);
        assert_eq!(frames[1].decls.len(), 2);
        assert!(matches!(styles(&out).as_slice(), [Style::Color(_)]));
    }
}

#[test]
fn fabric_lite_warns_about_background_layer_fallback_only() {
    for layer in ["linear-gradient(blue,green)", "center / cover", "no-repeat"] {
        let css = format!(".x {{ background-color:red; background:var(--bg,{layer}) !important }}");
        let lite = compile(TargetProfile::RnLite, &css);
        assert_eq!(lite.warnings.len(), 1, "{css}");
        assert!(lite.warnings[0].message.contains("fallback"));
        assert!(matches!(styles(&lite).as_slice(), [
            Style::BackgroundColor(_), Style::Pending {prop: StyleProp::BackgroundColor, ..}
        ]));
        assert!(compile(TargetProfile::RnFull, &css).warnings.is_empty());
        assert!(compile(TargetProfile::Nitro, &css).warnings.is_empty());
    }
}

#[test]
fn fabric_decorations_warn_only_for_the_unsupported_fallback_branch() {
    for profile in RN {
        for (prop, fallback) in [
            ("text-decoration-style", "wavy"),
            ("text-decoration-line", "overline"),
            ("text-decoration", "line-through wavy red"),
        ] {
            let css = format!(".x {{ {prop}: var(--dec, {fallback}) }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), 1, "{css}");
            let warning = &out.warnings[0];
            assert!(warning.message.contains("fallback") && warning.message.contains(prop));
            assert!(warning.help.is_some());
            assert!(styles(&out).iter().all(|s| matches!(s, Style::Pending { .. })));
        }
    }
}

#[test]
fn fabric_selection_explains_partial_support_without_discarding_the_value() {
    for profile in RN {
        for (value, limit) in [("all", "entire"), ("contain", "bound")] {
            for expr in [value.to_owned(), format!("var(--selection, {value})")] {
                let css = format!(".x {{ user-select: {expr} }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
                let w = &out.warnings[0];
                assert!(w.message.contains(value) && w.message.contains(limit), "{w:?}");
                assert_eq!(w.message.contains("fallback"), expr.starts_with("var"));
                assert!(w.help.as_deref().is_some_and(|h| h.contains("text")));
                assert_eq!(styles(&out)[0].prop(), StyleProp::UserSelect);
            }
        }
    }
}

#[test]
fn fabric_faces_keep_static_files_and_validate_descriptors() {
    for profile in RN {
        for src in [
            "url('https://example.com/a.ttf')",
            "url('data:font/ttf;base64,AAAA')",
            "url(a.woff2) format('woff2')",
            "local(Brand)",
            "url(../outside.ttf)",
        ] {
            let css = format!("@font-face {{ font-family: Brand; src: {src} }}");
            let out = compile(profile, &css);
            assert!(out.fonts.is_empty());
            assert_eq!(out.warnings.len(), 1, "{css}: {:?}", out.warnings);
            assert!(out.warnings[0].message.contains("no effect"));
        }
        for src in [
            "url(a.ttf)",
            "url(a.woff2), url(a.ttf)",
            "local(Brand), url(a.ttf)",
        ] {
            let css = format!("@font-face {{font-family:Brand;src:{src}}}");
            let out = compile_for(&[("src/app.css", &css)], profile).unwrap();
            assert_eq!(out.fonts[0].path(), Some("src/a.ttf"));
            assert_eq!(out.warnings.len(), usize::from(src.contains(',')));
        }
        let conditional = compile(profile,
            "@media (min-width: 320px) { @font-face { font-family: Brand; src:url(a.ttf) } }");
        assert!(conditional.fonts.is_empty());
        assert_eq!(conditional.warnings.len(), 1);
        assert!(conditional.warnings[0].message.contains("condition"));
        for body in [
            "src:url(https://example.com/a.ttf)", "font-family: Brand",
            "font-family: Brand; src: url(a.woff2) bogus", "font-family: Brand; src: local()",
            "font-family: Brand; src: url(a.ttf); font-weight: bogus",
        ] {
            let css = format!("@font-face {{ {body} }}");
            assert!(compile_for(&[("app.css", &css)], profile).is_err(), "{css}");
        }
    }
    let nitro = compile(TargetProfile::Nitro, "@font-face {font-family:Brand;src:url(a.woff2),url(a.ttf);unicode-range:U+0-7F}");
    assert_eq!(nitro.fonts.len(), 1);
    assert_eq!(nitro.warnings.len(), 2);
    assert!(
        nitro
            .warnings
            .iter()
            .any(|w| w.message.contains("unicode-range"))
    );
    assert!(nitro.warnings.iter().any(|w| w.message.contains("woff2")));
}

#[test]
fn fabric_placeholder_error_suggests_a_supported_selector() {
    for profile in [TargetProfile::RnFull, TargetProfile::RnLite, TargetProfile::Nitro] {
        let errors = compile_for(&[("app.css", "View::placeholder {color:red}")], profile).unwrap_err();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("`TextInput`"));
        assert!(errors[0].help.as_deref().is_some_and(|h| h.contains("`TextInput::placeholder`")));
        let fixed = compile(profile, "TextInput::placeholder {color:red}");
        assert!(fixed.warnings.is_empty());
        assert!(matches!(styles(&fixed).as_slice(), [Style::Color(_)]));
    }
}

#[test]
fn fabric_targets_and_placeholder_have_host_specific_diagnostics() {
    let supported = ".card { backface-visibility: hidden; accent-color: red }";
    let placeholder = ".input::placeholder { color: red; opacity: .5 }";
    for profile in RN {
        let out = compile(profile, supported);
        assert!(out.warnings.is_empty(), "{profile:?}: {:?}", out.warnings);
        assert_eq!(styles(&out).len(), 2);
        let out = compile(profile, placeholder);
        assert!(matches!(styles(&out).as_slice(), [Style::Color(_)]));
        assert_eq!(out.warnings.len(), 1);
        let warning = &out.warnings[0];
        assert!(warning.message.contains("::placeholder") && warning.message.contains("opacity"));
        assert!(warning.help.as_deref().is_some_and(|h| h.contains("color") && !h.contains("upgrade")));
    }
    assert_eq!(compile(TargetProfile::Nitro, supported).warnings.len(), 2);
    assert_eq!(styles(&compile(TargetProfile::Nitro, placeholder)).len(), 2);
}

#[test]
fn fabric_and_nitro_only_unset_unconditional_missing_references() {
    for profile in [TargetProfile::Nitro, TargetProfile::RnFull, TargetProfile::RnLite] {
        for decl in [
            "--a:80px; width:var(--a,var(--missing))",
            "--a:blue; color:var(--a,var(--missing))",
            "width:calc(2px + var(--a,var(--missing)))",
            "color:rgb(var(--channels,0,0,var(--missing)))",
            "color:light-dark(blue,var(--missing))",
            "color:light-dark(var(--missing),blue)",
        ] {
            let out = compile(profile, &format!(".x {{ {decl} !important }}"));
            assert!(!out.warnings.iter().any(|w| w.message.contains("declared nowhere")), "{profile:?} {decl}");
            assert!(matches!(styles(&out).as_slice(), [Style::Pending { .. }]), "{profile:?} {decl}");
        }
        for decl in ["width:var(--missing)", "width:calc(var(--missing) + var(--a,2px))"] {
            let out = compile(profile, &format!(".x {{ {decl} }}"));
            assert!(out.warnings.iter().any(|w| w.message.contains("declared nowhere")));
            assert!(matches!(styles(&out).as_slice(), [Style::Wide(StyleProp::Width, css_schema::CssWide::Unset)]));
        }
    }
}

#[test]
fn fabric_conditional_warnings_parse_the_complete_fallback_declaration() {
    for profile in RN {
        for (decl, reason) in [
            ("user-select:var(--a,var(--b,contain))", "boundaries"),
            ("text-decoration:underline var(--style,wavy) red", "wavy"),
            ("text-decoration:var(--line,overline) var(--style,dashed) red", "overline"),
            ("background:var(--bg,url(a.png)) center / cover", "image URLs"),
            ("background:var(--bg,var(--other,url(a.png))) transparent", "image URLs"),
            ("text-shadow:var(--outer,var(--inner,1px 1px blue,2px 2px red))", "one text shadow"),
            ("text-shadow:var(--s,1px 1px rgb(var(--rgb,0,0,0)),2px 2px red)", "one text shadow"),
        ] {
            let out = compile(profile, &format!(".x {{ {decl} }}"));
            assert_eq!(out.warnings.len(), 1, "{profile:?} {decl}: {:?}", out.warnings);
            let w = &out.warnings[0];
            assert!(w.message.contains("fallback") && w.message.contains(reason), "{w:?}");
            assert!(!styles(&out).is_empty());
            assert!(out.sheet.images.is_empty());
        }
        let out = compile(profile, ".x {background:var(--bg,linear-gradient(red,blue)) transparent}");
        assert_eq!(out.warnings.len(), usize::from(profile == TargetProfile::RnLite));
        for decl in [
            "user-select:var(--a,var(--b,text))",
            "text-decoration:underline var(--style,dotted) red",
            "text-decoration:underline var(--style,broken) red",
            "text-shadow:var(--s,1px 1px rgb(var(--rgb,0,0,0)))",
            "background:var(--bg,blue)", "background:var(--bg,var(--unknown))",
        ] {
            let out = compile(profile, &format!(".x {{ {decl} }}"));
            assert!(out.warnings.is_empty(), "{profile:?} {decl}: {:?}", out.warnings);
        }
    }
}

#[test]
fn fabric_font_descriptors_are_validated_before_the_host_warning() {
    let face = |d: &str| format!("@font-face {{font-family:A;src:url(a.ttf);{d}}}");
    for profile in RN {
        for d in [
            "font-display:garbage", "font-display:swap auto", "font-display:'swap'",
            "unicode-range:garbage", "unicode-range:U+FF-0", "unicode-range:U+110000",
            "unicode-range:U+0-7F,", "unicode-range:U+0-7F,wat", "unicode-range:U+1?2",
            "size-adjust:garbage", "size-adjust:-1%", "size-adjust:0", "size-adjust:3px",
            "size-adjust:100% 120%", "size-adjust:calc(10px)",
        ] {
            let css = face(d);
            let errors = compile_for(&[("face.css", &css)], profile).expect_err(d);
            assert!(errors.iter().any(|e| e.message.contains(d.split(':').next().unwrap())), "{d}: {errors:?}");
        }
        for d in [
            "font-display:auto", "font-display:block", "font-display:SWAP",
            "font-display:fallback", "font-display:optional",
            "unicode-range:U+0-7F, u+4??, U+1F600, U+10FFFF", "unicode-range:U+????",
            "size-adjust:0%", "size-adjust:112.5%", "size-adjust:calc(100% + 5%)",
        ] {
            let out = compile(profile, &face(d));
            assert_eq!(
                out.warnings.len(),
                usize::from(!d.starts_with("font-display")),
                "{profile:?} {d}"
            );
            assert_eq!(out.fonts.len(), 1);
        }
    }
    let nitro = compile(TargetProfile::Nitro, &face("font-display:swap;unicode-range:U+4??;size-adjust:110%"));
    assert_eq!((nitro.fonts.len(), nitro.warnings.len()), (1, 2));
}

#[test]
fn fabric_placeholder_state_hint_uses_a_supported_selector() {
    for profile in [TargetProfile::RnFull, TargetProfile::RnLite, TargetProfile::Nitro] {
        let bad = "TextInput::placeholder:focused {color:red}";
        let errors = compile_for(&[("app.css", bad)], profile).unwrap_err();
        assert_eq!(errors.len(), 1);
        let hint = errors[0].help.as_deref().unwrap();
        assert!(hint.contains("`TextInput:focused::placeholder`"), "{hint}");
        let fixed = compile(profile, "TextInput:focused::placeholder {color:red}");
        assert!(fixed.warnings.is_empty());
        assert!(matches!(styles(&fixed).as_slice(), [Style::Color(_)]));
    }
}

#[test]
fn fabric_fallback_limits_do_not_depend_on_the_color_source() {
    for profile in RN {
        for color in ["red", "var(--label)", "var(--label,red)", "light-dark(red,blue)",
                      "light-dark(var(--missing),blue)", "light-dark(red,var(--missing))"] {
            for (decl, reason) in [
                (format!("text-decoration:var(--d,underline wavy {color})"), Some("wavy")),
                (format!("text-decoration:var(--d,underline dotted {color})"), None),
                (format!("text-shadow:var(--s,1px 1px {color},2px 2px red)"), Some("one text shadow")),
                (format!("text-shadow:var(--s,1px 1px {color})"), None),
                (format!("background:var(--img,url(x.png)) {color}"), Some("image URLs")),
                (format!("background:var(--img,linear-gradient(red,blue)) {color}"),
                    (profile == TargetProfile::RnLite).then_some("background layers")),
            ] {
                let out = compile(profile, &format!(".x {{ {decl} }}"));
                assert_eq!(out.warnings.len(), usize::from(reason.is_some()), "{profile:?} {decl}: {:?}", out.warnings);
                if let Some(reason) = reason {
                    assert!(out.warnings[0].message.contains(reason), "{decl}: {:?}", out.warnings);
                }
                assert!(!styles(&out).is_empty());
                assert!(out.sheet.images.is_empty());
            }
        }
    }
}

#[test]
fn fabric_size_adjust_validates_percentages_without_evaluating_them() {
    let face = |value: &str| format!(
        "@font-face {{font-family:A;src:url(a.ttf);size-adjust:{value}}} .other {{ color:red }}"
    );
    for profile in RN {
        for value in [
            "abs(-105%)", "round(103%, 5%)", "round(up, 103%, 5%)", "calc(100% * sqrt(4))",
            "min(80%,abs(-10%))", "calc(100% * (2 - 1))", "calc(100% * -1)", "0%", "-0%",
            "calc(100% * 2px / 1em)", "calc((10% + 5%) * sin(1turn))",
            "clamp(none, 100%, 120%)", "hypot(3%,4%)", "calc(10% * pow(2,3) + 1%)",
        ] {
            let out = compile(profile, &face(value));
            assert_eq!(out.warnings.len(), 1, "{value}");
            assert!(out.warnings[0].message.contains("size-adjust"), "{value}");
            assert!(matches!(styles(&out).as_slice(), [Style::Color(_)]), "{value}");
        }
        for value in [
            "garbage", "3px", "calc(10px)", "abs(3px)", "sqrt(4)", "calc(10% + 3px)",
            "-0.00001%", "-1%", "calc(100% * (2 -1))", "calc(100% * (2- 1))",
            "calc(100% * (2 +1))", "calc(100% * (2+ 1))",
            "calc(100% * 2px / 1s)", "calc(10% * 20%)", "min(10%, 2px)",
            "clamp(10%, none, 120%)", "round(wrong,20%,5%)", "sqrt(10%)", "calc()",
        ] {
            assert!(compile_for(&[("app.css", &face(value))], profile).is_err(), "{profile:?}: {value}");
        }
    }
}

#[test]
fn fabric_diagnostic_matches_the_branch_being_evaluated() {
    for profile in RN {
        let out = compile(profile, ".x {text-decoration:underline wavy light-dark(red,blue)}");
        assert_eq!(out.warnings.len(), 1, "{profile:?}");
        let message = &out.warnings[0].message;
        assert!(message.contains("wavy") && !message.contains("var()"), "{message}");
        for prop in ["background-image", "mask", "mask-image"] {
            let css = format!(".x {{ {prop}:var(--image,url(a.png)) }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), 1, "{profile:?}: {css}");
            let full = profile == TargetProfile::RnFull;
            assert_eq!(out.warnings[0].message.contains("fallback"), full);
            assert_eq!(!styles(&out).is_empty(), full);
            assert!(out.sheet.images.is_empty());
        }
    }
}

#[test]
fn fabric_size_adjust_checks_progress_arguments_and_result_type() {
    for profile in RN {
        for (args, valid) in [
            ("5,0,10", true), ("5px,0em,10px", true), ("50%,0%,100%", true),
            ("no-clamp 2s,0s,1s", true), ("5,0", false), ("1,2,3,4", false),
            ("1px,0s,10px", false), ("0,0%,1", false), ("no-clamp,0,1", false),
        ] {
            let css = format!(
                "@font-face{{font-family:A;src:url(a.ttf);size-adjust:calc(100% * progress({args}))}} .x{{color:red}}"
            );
            let result = compile_for(&[("app.css", &css)], profile);
            assert_eq!(result.is_ok(), valid, "{profile:?}: {args}");
            if let Ok(out) = result {
                assert_eq!(out.warnings.len(), 1);
                assert!(out.warnings[0].message.contains("size-adjust"));
                assert!(matches!(styles(&out).as_slice(), [Style::Color(_)]));
            }
        }
        let css = "@font-face{font-family:A;src:url(a.ttf);size-adjust:progress(1%,0%,2%)}";
        assert!(compile_for(&[("app.css", css)], profile).is_err());
    }
}

#[test]
fn fabric_pending_decoration_reports_nondefault_thickness() {
    for profile in RN {
        for thickness in ["auto", "2px", "from-font", "15%", "calc(1px + 2%)"] {
            for (value, conditional) in [
                (format!("underline {thickness} light-dark(red,blue)"), false),
                (format!("underline {thickness} var(--c)"), false),
                (format!("var(--d,underline {thickness} var(--label))"), true),
                (format!("underline var(--weight,{thickness}) red"), true),
            ] {
                let out = compile(profile, &format!(".x {{ --c:green; text-decoration:{value} }}"));
                assert_eq!(out.warnings.len(), usize::from(thickness != "auto"), "{profile:?} {value}");
                if let Some(w) = out.warnings.first() {
                    assert!(w.message.contains("text-decoration-thickness"), "{w:?}");
                    assert_eq!(w.message.contains("fallback"), conditional, "{w:?}");
                    assert!(w.help.is_some());
                }
                for prop in [StyleProp::TextDecorationLine, StyleProp::TextDecorationColor] {
                    assert!(styles(&out).iter().any(|s| s.prop() == prop), "{profile:?} {value}");
                }
            }
        }
    }
}

#[test]
fn fabric_decoration_warnings_follow_the_unsupported_component() {
    for profile in RN {
        for color in [
            "light-dark(var(--c,red),blue)", "light-dark(blue,var(--c,red))",
            "light-dark(var(--c,red),var(--c,blue))", "var(--c,red)", "var(--c)",
        ] {
            for (line, reason) in [("underline wavy", "wavy"), ("overline", "overline")] {
                let css = format!(".x {{ --c:green; text-decoration:{line} {color} }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
                let w = &out.warnings[0];
                assert!(w.message.contains(reason) && !w.message.contains("fallback"), "{w:?}");
            }
        }
        let css = ".x { --c:green; text-decoration:underline var(--s,wavy) light-dark(var(--c,red),blue) }";
        let out = compile(profile, css);
        assert_eq!(out.warnings.len(), 1);
        assert!(out.warnings[0].message.contains("fallback"));
    }
}

#[test]
fn pending_properties_keep_css_names_and_case_sensitive_variable_references() {
    for profile in [TargetProfile::RnFull, TargetProfile::RnLite, TargetProfile::Nitro] {
        for (property, value) in [
            ("WIDTH", "var(--w,80px)"), ("CoLoR", "var(--Accent)"),
            ("BACKGROUND", "var(--bg,url(missing.png)) var(--label)"),
            ("TEXT-DECORATION", "var(--deco,underline wavy red)"),
            ("background-COLOR", "light-dark(red,blue)"), ("-WEBKIT-LINE-CLAMP", "var(--n,2)"),
        ] {
            let build = |name: &str| compile(profile,
                &format!(".x {{ --Accent:red; --accent:green; {name}:{value} }}"));
            let a = build(property);
            let b = build(&property.to_ascii_lowercase());
            assert_eq!(styles(&a), styles(&b), "{profile:?} {property}");
            assert_eq!(a.warnings.len(), b.warnings.len(), "{profile:?} {property}");
        }
    }
}

#[test]
fn fabric_decoration_math_is_thickness_even_when_an_operand_is_unknown() {
    for profile in RN {
        for math in [
            "calc(1px + var(--w))", "calc(1px + var(--w,2px))", "min(2px,calc(1px + var(--w)))",
            "max(var(--w),1px)", "clamp(1px,var(--w),2px)",
        ] {
            for (value, reason, conditional) in [
                (format!("underline {math} blue"), "text-decoration-thickness", false),
                (format!("underline wavy {math} blue"), "wavy", false),
                (format!("{math} blue overline"), "overline", false),
                (format!("var(--d,underline {math} blue)"), "text-decoration-thickness", true),
                (format!("underline var(--t,var(--z,{math})) blue"), "text-decoration-thickness", true),
            ] {
                let css = format!(".x {{ --w:1px; text-decoration:{value} }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
                let w = &out.warnings[0];
                assert!(w.message.contains(reason), "{css}: {w:?}");
                assert_eq!(w.message.contains("fallback"), conditional, "{css}: {w:?}");
                assert!(w.help.is_some());
                for prop in [StyleProp::TextDecorationLine, StyleProp::TextDecorationColor] {
                    assert!(styles(&out).iter().any(|s| s.prop() == prop), "{css}");
                }
            }
        }
    }
}

#[test]
fn fabric_decoration_fallback_is_independent_of_unknown_color_channels() {
    for profile in RN {
        for color in [
            "var(--c)", "rgb(var(--r) 0 0)", "rgb(calc(50 + var(--r)) 0 0)",
            "light-dark(var(--c),blue)", "var(--label,wavy)",
        ] {
            for (value, reason) in [
                ("underline var(--s,wavy)", Some("wavy")),
                ("var(--line,overline)", Some("overline")),
                ("underline var(--t,2px)", Some("text-decoration-thickness")),
                ("underline var(--s,dotted)", None),
                ("underline var(--s,broken)", None),
                ("underline auto", None),
            ] {
                let css = format!(".x {{ --r:120; --c:red; text-decoration:{value} {color} }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), usize::from(reason.is_some()), "{profile:?} {css}");
                if let Some(reason) = reason {
                    let w = &out.warnings[0];
                    assert!(w.message.contains("fallback") && w.message.contains(reason), "{css}: {w:?}");
                }
            }
        }
    }
}

#[test]
fn fabric_decoration_resets_and_aliases_only_diagnose_authored_limits() {
    for profile in RN {
        for name in ["text-decoration", "-webkit-text-decoration", "-WebKit-Text-Decoration"] {
            for (value, reason, conditional) in [
                ("underline", None, false),
                ("unset", None, false),
                ("initial", None, false),
                ("inherit", None, false),
                ("underline var(--missing)", Some("--missing"), false),
                ("underline 2px var(--missing)", Some("--missing"), false),
                ("underline 2px", Some("text-decoration-thickness"), false),
                ("underline wavy var(--c)", Some("wavy"), false),
                ("underline var(--s,wavy) var(--c)", Some("wavy"), true),
            ] {
                let css = format!(".x {{ --c:blue; {name}:{value} }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), usize::from(reason.is_some()), "{profile:?} {css}");
                if let Some(reason) = reason {
                    let w = &out.warnings[0];
                    assert!(w.message.contains(reason), "{css}: {w:?}");
                    assert_eq!(w.message.starts_with("if the"), conditional, "{css}: {w:?}");
                }
            }
            for (value, supported) in [("underline", true), ("underline wavy", false), ("underline 2px", false)] {
                let css = format!("@supports ({name}: {value}) {{ .x {{ color: red }} }}");
                let out = compile(profile, &css);
                assert!(out.warnings.is_empty(), "{css}");
                let query = &out.sheet.media[out.sheet.rules[0].media.unwrap() as usize];
                assert_eq!(*query != MediaQuery::Any(vec![]), supported, "{profile:?} {css}");
            }
        }
    }
}

#[test]
fn fabric_decoration_diagnostics_respect_duplicate_colors_and_thicknesses() {
    for profile in RN {
        for color in [
            "blue", "rgb(0 0 255)", "var(--label)", "light-dark(red,blue)",
            "rgb(var(--r) 0 0)", "color-mix(in srgb, var(--c), blue)",
        ] {
            for fallback in ["wavy red", "overline red", "2px red"] {
                let css = format!(".x {{ --r:120; --c:red; text-decoration:underline var(--s,{fallback}) {color} }}");
                let out = compile(profile, &css);
                assert!(out.warnings.is_empty(), "{profile:?} {css}: {:?}", out.warnings);
            }
        }
        for math in ["calc(2px)", "calc(var(--w,2px))", "calc(1px + var(--w))", "min(var(--w),2px)"] {
            for other in ["auto", "from-font", "2px", "calc(var(--w))"] {
                let css = format!(".x {{ --w:1px; text-decoration:underline {other} var(--t,{math}) blue }}");
                let out = compile(profile, &css);
                if other == "auto" {
                    assert!(out.warnings.is_empty(), "{profile:?} {css}: {:?}", out.warnings);
                } else {
                    assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
                    assert!(out.warnings[0].message.contains("text-decoration-thickness"));
                    assert!(!out.warnings[0].message.contains("fallback"));
                }
            }
        }
    }
}

#[test]
fn fabric_fallback_limits_preserve_colors_with_unknown_channels() {
    for profile in RN {
        for color in [
            "rgb(120 0 0)", "rgb(var(--r) 0 0)", "rgb(var(--r,120) 0 0)",
            "hsl(var(--r) 40% 50%)", "color-mix(in srgb, var(--c), blue)",
            "light-dark(rgb(var(--r) 0 0),var(--label))",
        ] {
            for (decl, reason) in [
                (format!("background:var(--img,url(a.png)) {color}"), Some("image URLs")),
                (format!("background:var(--img,linear-gradient(red,blue)) {color}"),
                    (profile == TargetProfile::RnLite).then_some("background layers")),
                (format!("text-shadow:var(--s,1px 1px {color},2px 2px red)"), Some("one text shadow")),
                (format!("text-shadow:var(--s,1px 1px {color})"), None),
                (format!("text-decoration:underline var(--s,wavy) {color}"), Some("wavy")),
                (format!("text-decoration:underline var(--s,dotted) {color}"), None),
            ] {
                let css = format!(".x {{ --r:120; --c:red; {decl} }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), usize::from(reason.is_some()), "{profile:?} {css}: {:?}", out.warnings);
                if let Some(reason) = reason {
                    let w = &out.warnings[0];
                    assert!(w.message.contains("fallback") && w.message.contains(reason), "{css}: {w:?}");
                }
                assert!(!styles(&out).is_empty());
                assert!(out.sheet.images.is_empty());
            }
        }
    }
}

#[test]
fn fabric_shorthand_resets_only_warn_for_missing_variables() {
    for profile in RN {
        for (name, kept) in [
            ("white-space", StyleProp::TextWrapMode),
            ("text-wrap", StyleProp::TextWrapMode),
            ("font", StyleProp::FontSize),
            ("font-variant", StyleProp::FontVariantCaps),
            ("animation", StyleProp::AnimationName),
            ("text-decoration", StyleProp::TextDecorationLine),
            ("-webkit-text-decoration", StyleProp::TextDecorationLine),
        ] {
            for value in ["initial", "inherit", "unset", "revert", "revert-layer", "var(--missing)"] {
                let css = format!(".x {{ {name}:{value}; color:red }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), usize::from(value == "var(--missing)"), "{profile:?} {css}: {:?}", out.warnings);
                if let Some(w) = out.warnings.first() {
                    assert!(w.message.contains("--missing"), "{w:?}");
                }
                let decls = styles(&out);
                assert!(decls.iter().any(|s| matches!(s, Style::Wide(prop, _) if *prop == kept)), "{css}: {decls:?}");
                assert!(decls.iter().any(|s| matches!(s, Style::Color(_))));
            }
        }
        // The same property, explicitly requested as a longhand, still needs a warning.
        for name in [
            "white-space-collapse", "text-wrap-style", "font-variant-ligatures",
            "font-variant-position", "font-width", "font-kerning", "font-optical-sizing",
            "text-decoration-thickness", "animation-range-start",
        ] {
            let out = compile(profile, &format!(".x {{ {name}:unset }}"));
            assert_eq!(out.warnings.len(), 1, "{profile:?} {name}");
            assert!(out.warnings[0].message.contains(name));
        }
    }
}

#[test]
fn fabric_nested_colors_use_one_scheme_per_candidate() {
    for profile in RN {
        for color in [
            "color-mix(in srgb, light-dark(red,blue), green)",
            "color-mix(in srgb, light-dark(blue,red), green)",
            "color-mix(in srgb, light-dark(var(--a),var(--b)), green)",
            "rgb(from light-dark(red,blue) r g b)",
            "light-dark(var(--a),var(--b))",
        ] {
            for (value, reason, conditional) in [
                ("underline wavy", "wavy", false),
                ("overline", "overline", false),
                ("underline 2px", "text-decoration-thickness", false),
                ("underline var(--style,wavy)", "wavy", true),
                ("underline dotted", "", false),
            ] {
                let css = format!(".x {{ --a:red; --b:blue; text-decoration:{value} {color} }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), usize::from(!reason.is_empty()), "{profile:?} {css}");
                if let Some(w) = out.warnings.first() {
                    assert!(w.message.contains(reason) && w.help.is_some(), "{w:?}");
                    assert_eq!(w.message.contains("fallback"), conditional, "{css}: {w:?}");
                }
                assert!(styles(&out).iter().any(|s| s.prop() == StyleProp::TextDecorationColor));
            }
        }
    }
}

#[test]
fn fabric_color_fallbacks_preserve_known_arguments() {
    for profile in RN {
        for (color, valid) in [
            ("color-mix(in oops, var(--a), blue)", false),
            ("color-mix(in srgb, var(--a), blue)", true),
            ("color-mix(in srgb, var(--a) 150%, blue)", false),
            ("color-mix(in srgb, var(--a) 20%, blue)", true),
            ("light-dark(red blue,red blue)", false),
            ("light-dark(red blue,red)", true),
            ("light-dark(red,red blue)", true),
            ("light-dark(var(--a),var(--b))", true),
        ] {
            for (decl, reason) in [
                (format!("background:var(--img,url(a.png) {color})"), "image URLs"),
                (format!("text-shadow:var(--s,1px 1px {color},2px 2px red)"), "one text shadow"),
                (format!("text-decoration:underline var(--style,wavy {color})"), "wavy"),
            ] {
                let css = format!(".x {{ --a:red; --b:blue; --img:green; {decl} }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), usize::from(valid), "{profile:?} {css}: {:?}", out.warnings);
                if let Some(w) = out.warnings.first() {
                    assert!(w.message.contains(reason) && w.message.contains("fallback"), "{w:?}");
                }
                assert!(out.sheet.images.is_empty());
            }
        }
    }
}

#[test]
fn fabric_color_arguments_do_not_make_a_fixed_layer_conditional() {
    for color in [
        "rgb(var(--r,120) var(--g) 0)",
        "rgb(var(--r) var(--g,0) 0)",
        "light-dark(var(--c,red),blue)",
        "color-mix(in srgb, var(--c,red), blue)",
    ] {
        for (layer, conditional) in [("no-repeat", false), ("var(--layer,no-repeat)", true)] {
            let css = format!(".x {{ --r:120; --g:0; --c:red; background:{layer} {color} }}");
            let out = compile(TargetProfile::RnLite, &css);
            assert_eq!(out.warnings.len(), 1, "{css}");
            assert_eq!(out.warnings[0].message.contains("fallback"), conditional, "{css}");
            assert!(compile(TargetProfile::RnFull, &css).warnings.is_empty());
        }
    }
    for profile in RN {
        for value in [
            "overline var(--s) light-dark(bad,worse)",
            "underline var(--s,wavy) light-dark(red)",
            "underline var(--s,wavy) light-dark(red,blue,green)",
            "underline var(foo,wavy) var(--s)",
        ] {
            let css = format!(".x {{ --s:dotted; text-decoration:{value} }}");
            assert!(compile(profile, &css).warnings.is_empty(), "{profile:?} {css}");
        }
    }
}

fn check_channel_diagnostics(color: &str) {
    for profile in RN {
        for (decl, reason, conditional) in [
            (format!("text-decoration:underline wavy {color}"), "wavy", false),
            (format!("text-decoration:underline var(--style,wavy) {color}"), "wavy", true),
            (format!("text-decoration:underline dotted {color}"), "", false),
            (format!("background:var(--img,url(a.png)) {color}"), "image URLs", true),
            (format!("text-shadow:var(--s,1px 1px {color},2px 2px red)"), "one text shadow", true),
        ] {
            let css = format!(".x {{ --r:120; --a:red; --p:25%; --h:longer; --angle:20deg; --div:2; --space:lch; --word:hue; {decl} }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), usize::from(!reason.is_empty()), "{profile:?} {css}");
            if let Some(w) = out.warnings.first() {
                assert!(w.message.contains(reason) && w.help.is_some(), "{css} {w:?}");
                assert_eq!(w.message.contains("fallback"), conditional, "{css} {w:?}");
            }
            assert!(out.sheet.images.is_empty());
        }
    }
}

#[test]
fn fabric_nested_fallback_keeps_its_channel_position() {
    for color in [
        "rgb(var(--x,var(--r)) 0 0)",
        "rgb(var(--x,var(--r),0,0))",
        "rgb(from var(--x,var(--a)) r g b)",
        "color(from var(--x,var(--a)) display-p3 r g b)",
    ] {
        check_channel_diagnostics(color);
    }
}

#[test]
fn fabric_mix_keeps_roles_and_interpolation_fields() {
    for color in [
        "color-mix(in srgb, var(--p) var(--label), blue)",
        "color-mix(in srgb, var(--label) var(--p), blue)",
        "color-mix(in lch var(--h) hue, red, blue)",
        "color-mix(in var(--space) longer hue, red, blue)",
        "color-mix(in lch longer var(--word), red, blue)",
    ] {
        check_channel_diagnostics(color);
    }
    for profile in RN {
        for method in ["oops", "srgb var(--h) hue", "lch var(--h) bad"] {
            let css = format!(".x {{ --h:longer; background:var(--img,url(a.png) color-mix(in {method},red,blue)) }}");
            assert!(compile(profile, &css).warnings.is_empty(), "{css}");
        }
    }
}

#[test]
fn fabric_diagnostics_do_not_evaluate_unknown_color_math() {
    for color in [
        "rgb(calc(120 / var(--div)) 0 0)",
        "hsl(calc(120deg + var(--angle)) 60% 50%)",
        "rgb(min(250,calc(120 / var(--div))) 0 0)",
        "rgb(120 0 0 / calc(1 / var(--div)))",
    ] {
        check_channel_diagnostics(color);
    }
}

#[test]
fn relative_color_math_preserves_the_outer_diagnostic() {
    for channel in [
        "abs(var(--r))", "round(var(--r),10)", "sin(var(--r))", "sqrt(var(--r))",
        "calc(abs(var(--r)) + 1)", "calc((r + var(--r)) * 0.5)", "abs(var(--r,120))",
    ] {
        let color = format!("rgb(from red {channel} g b)");
        check_channel_diagnostics(&color);
        let css = format!(".x {{ --r:120; background:no-repeat {color} }}");
        let out = compile(TargetProfile::RnLite, &css);
        assert_eq!(out.warnings.len(), 1, "{css}");
        assert!(!out.warnings[0].message.contains("fallback"), "{css}");
    }
    for channel in ["abs(var(--r),1)", "fake(var(--r))", "atan2(var(--r))"] {
        for profile in RN {
            let css = format!(".x {{ --r:120; text-decoration:underline var(--s,wavy rgb(from red {channel} g b)) }}");
            assert!(compile(profile, &css).warnings.is_empty(), "{css}");
        }
    }
}

#[test]
fn relative_color_has_distinct_rgb_and_xyz_channel_names() {
    for (space, channels) in [("xyz", "x y z"), ("xyz", "calc(x + var(--r)) y z"), ("srgb", "r g b")] {
        for profile in RN {
            let css = format!(".x {{ --r:1; --c:red; --sp:{space}; text-decoration:underline wavy color(from var(--c) var(--sp) {channels}) }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), 1, "{css}");
            assert!(out.warnings[0].message.contains("wavy"));
        }
    }
}

#[test]
fn lite_reports_a_fixed_background_layer_independently_of_color() {
    for layer in ["no-repeat", "fixed", "center / cover", "content-box"] {
        for (background, conditional) in [
            (format!("{layer} var(--c)"), false),
            (format!("{layer} var(--c,red)"), false),
            (format!("{layer} red var(--extra,)"), false),
            (format!("var(--layer,{layer}) red"), true),
        ] {
            let css = format!(".x {{ --c:blue; --extra:scroll; background:{background} }}");
            let lite = compile(TargetProfile::RnLite, &css);
            assert_eq!(lite.warnings.len(), 1, "{css}");
            assert_eq!(lite.warnings[0].message.contains("fallback"), conditional, "{css}");
            assert!(styles(&lite).iter().any(|s| s.prop() == StyleProp::BackgroundColor));
            assert!(compile(TargetProfile::RnFull, &css).warnings.is_empty(), "{css}");
        }
    }
    for layer in ["repeat", "scroll", "none", "left top"] {
        let css = format!(".x {{ --c:blue; background:{layer} var(--c,red) }}");
        assert!(compile(TargetProfile::RnLite, &css).warnings.is_empty(), "{css}");
    }
}

#[test]
fn absolute_color_channels_reject_unsupported_math_in_fallbacks() {
    for profile in RN {
        for expression in [
            "env(--x,var(--r))", "abs(var(--r))", "calc(abs(var(--r)) + 1)",
            "calc(env(--x,var(--r)))", "calc(var(--r), 2)", "clamp(var(--r), 2)",
        ] {
            let css = format!(".x {{ --r:120; text-decoration:underline var(--s,wavy) rgb({expression} 0 0) }}");
            assert!(compile(profile, &css).warnings.is_empty(), "{profile:?} {css}");
        }
    }
    for color in [
        "rgb(from red (r + var(--r)) g b)",
        "oklch(from red calc(l + sin(var(--angle)) * 0.1) c h)",
        "hsl(from red mod(h + var(--angle),360deg) s l)",
        "rgb(clamp(0,calc(var(--r) + 1),255) 0 0)",
    ] {
        check_channel_diagnostics(color);
    }
}

#[test]
fn lite_does_not_infer_defaults_from_an_incomplete_background() {
    for (value, warning) in [
        ("left var(--y,top) red", None),
        ("var(--x,left) top red", None),
        ("padding-box var(--clip,border-box) red", None),
        ("var(--origin,padding-box) border-box red", None),
        ("left var(--y,top no-repeat) red", Some(true)),
        ("padding-box var(--clip,border-box fixed) red", Some(true)),
        ("left top / var(--size,cover) red", Some(true)),
        ("no-repeat left top / var(--size,auto) red", Some(false)),
        ("no-repeat left top / var(--size) red", Some(false)),
        ("left top / var(--size) fixed red", Some(false)),
    ] {
        let css = format!(".x {{ --size:auto; background:{value} }}");
        let lite = compile(TargetProfile::RnLite, &css);
        assert_eq!(lite.warnings.len(), usize::from(warning.is_some()), "{css}");
        if let Some(conditional) = warning {
            assert_eq!(lite.warnings[0].message.contains("fallback"), conditional, "{css}");
        }
        assert!(styles(&lite).iter().any(|s| s.prop() == StyleProp::BackgroundColor));
        assert!(compile(TargetProfile::RnFull, &css).warnings.is_empty(), "{css}");
    }
}

#[test]
fn open_channel_math_still_checks_known_operands() {
    for profile in RN {
        for (expr, valid) in [
            ("min(var(--r),bogus)", false),
            ("min(var(--r),calc(1 + ))", false),
            ("max(3px,var(--r))", false),
            ("clamp(0,var(--r),calc(3 / 0))", false),
            ("calc(var(--r) + bogus)", false),
            ("min(var(--r),1% + 2)", false),
            ("min(var(--r),240)", true),
            ("calc(120 / var(--r))", true),
        ] {
            let css = format!(".x {{ --r:120; text-decoration:underline var(--s,wavy) rgb({expr} 0 0) }}");
            let result = compile(profile, &css);
            assert_eq!(result.warnings.len(), usize::from(valid), "{profile:?} {css}");
            if valid {
                assert!(result.warnings[0].message.contains("fallback"));
            }
        }
    }
}

#[test]
fn an_unknown_operand_cannot_change_known_channel_dimensions() {
    for profile in RN {
        for (color, valid) in [
            ("rgb(calc(var(--r) / 0) 0 0)", false),
            ("rgb(calc(var(--r) / calc(3 - 3)) 0 0)", false),
            ("rgb(calc(var(--r) / 20%) 0 0)", false),
            ("rgb(min(var(--r),20%,1) 0 0)", false),
            ("rgb(max(10%,min(1,var(--r))) 0 0)", false),
            ("rgb(calc(var(--r) + 10deg) 0 0)", false),
            ("hsl(calc(var(--r) + 20%) 30% 40%)", false),
            ("rgb(calc(10 / var(--r)) 0 0)", true),
            ("rgb(max(10%,min(2%,var(--r))) 0 0)", true),
            ("hsl(calc(var(--angle) + 20deg) 30% 40%)", true),
        ] {
            let css = format!(".x {{ --r:120; --angle:45deg; text-decoration:underline var(--s,wavy) {color} }}");
            let result = compile(profile, &css);
            assert_eq!(result.warnings.len(), usize::from(valid), "{profile:?} {css}");
            if valid {
                assert!(result.warnings[0].message.contains("fallback"));
            }
        }
    }
}

#[test]
fn decoration_thickness_checks_the_expression_before_warning() {
    for profile in RN {
        for (expr, valid) in [
            ("env(safe-area-inset-top,var(--t))", false),
            ("calc(env(safe-area-inset-top,var(--t)) + 1px)", false),
            ("calc(var(--t) + env(safe-area-inset-top))", false),
            ("calc(var(--t),2px)", false),
            ("min(var(--t),)", false),
            ("clamp(var(--t),2px)", false),
            ("calc(var(--t) + abs(1px))", false),
            ("calc(var(--t) + var(--label))", false),
            ("calc(var(--t) + ())", false),
            ("calc(var(--t) / 0)", false),
            ("calc(var(--t) + 1px)", true),
            ("calc((var(--t) + 1px) * 2)", true),
            ("calc(1px / var(--n))", true),
            ("min(var(--t),4px)", true),
            ("clamp(1px,var(--t),4px)", true),
        ] {
            for (value, reason, conditional) in [
                (expr.to_owned(), "text-decoration-thickness", false),
                (format!("wavy {expr}"), "wavy", false),
                (format!("var(--x,{expr})"), "text-decoration-thickness", true),
            ] {
                let css = format!(".x {{ --t:2px; --n:3; text-decoration:underline {value} }}");
                let result = compile(profile, &css);
                assert_eq!(result.warnings.len(), usize::from(valid), "{profile:?} {css}");
                if valid {
                    let msg = &result.warnings[0].message;
                    assert!(msg.contains(reason), "{css} {msg}");
                    assert_eq!(msg.contains("fallback"), conditional, "{css}");
                }
            }
        }
    }
}

#[test]
fn lite_checks_explicit_box_pairs_and_sizes_even_when_zero() {
    for (layer, warns) in [
        ("padding-box border-box", false), ("left top / auto auto", false),
        ("border-box", true), ("border-box padding-box", true), ("border-box border-box", true),
        ("padding-box padding-box", true), ("left top / 0", true),
        ("left top / 0px", true), ("left top / auto 0%", true),
    ] {
        for color in ["var(--c)", "var(--c,red)"] {
            let css = format!(".x {{ --c:blue; background:{layer} {color} }}");
            let out = compile(TargetProfile::RnLite, &css);
            assert_eq!(out.warnings.len(), usize::from(warns), "{css}");
            assert!(out.warnings.iter().all(|w| !w.message.contains("fallback")), "{css}");
            assert!(styles(&out).iter().any(|s| s.prop() == StyleProp::BackgroundColor));
            assert!(compile(TargetProfile::RnFull, &css).warnings.is_empty(), "{css}");
        }
    }
}

#[test]
fn lite_requires_a_valid_color_before_reporting_a_fixed_layer() {
    for (expr, valid) in [
        ("min(var(--r),bogus)", false), ("min(var(--r),calc(1 + ))", false),
        ("calc(var(--r) / 0)", false), ("calc(var(--r) + 20deg)", false),
        ("min(var(--r),240)", true),
    ] {
        for image in ["none", "var(--img)", "var(--img,none)", "var(--img,url(a.png))"] {
            let css = format!(".x {{ --r:120; --img:none; background:no-repeat {image} rgb({expr} 0 0) }}");
            let out = compile(TargetProfile::RnLite, &css);
            assert_eq!(out.warnings.len(), usize::from(valid), "{css}");
            if valid {
                let message = &out.warnings[0].message;
                assert_eq!(message.contains("fallback"), image.contains("url"), "{css}");
                assert_eq!(message.contains("image URLs"), image.contains("url"), "{css}");
            }
        }
    }
}

#[test]
fn deferred_channel_divisors_use_the_same_precision_as_closed_channels() {
    for profile in RN {
        for d in ["(1 / 41 * 41 - 1)", "(1 / 49 * 49 - 1)", "calc(3 - 3)", "2"] {
            let build = |r: &str| compile(profile, &format!(
                ".x {{ --r:120; text-decoration:underline var(--s,wavy) rgb(calc({r} / {d}) 0 0) }}"
            ));
            assert_eq!(build("var(--r)").warnings.len(), build("120").warnings.len(), "{profile:?} {d}");
        }
    }
}

#[test]
fn lite_respects_the_position_of_a_missing_box_and_rejects_two_colors() {
    for (bg, warns) in [
        ("var(--c) padding-box", true), ("var(--c, red) padding-box", true),
        ("var(--origin, padding-box) border-box red", false),
        ("padding-box var(--clip, border-box) red", false),
        ("no-repeat var(--c, red) blue", false), ("no-repeat bogus var(--c)", false),
        ("no-repeat left top / var(--size, auto) rgb(min(var(--r),bogus) 0 0)", false),
    ] {
        let css = format!(".x {{ --c:red; --size:auto; --r:120; background:{bg} }}");
        let out = compile(TargetProfile::RnLite, &css);
        assert_eq!(out.warnings.len(), usize::from(warns), "{css}");
        assert!(out.warnings.iter().all(|w| !w.message.contains("fallback")), "{css}");
        assert!(compile(TargetProfile::RnFull, &css).warnings.is_empty(), "{css}");
    }
}

#[test]
fn lite_keeps_layer_separators_around_unresolved_layers() {
    for color in ["var(--c)", "var(--c,red)"] {
        for first in ["no-repeat", "left top / 0", "left top / 0px", "none", "var(--b)"] {
            let css = format!(".x {{ --c:red; --b:none; background:{first}, {color} }}");
            let out = compile(TargetProfile::RnLite, &css);
            assert_eq!(out.warnings.len(), 1, "{css}");
            assert!(out.warnings[0].message.contains("background layers"), "{css}");
            assert!(!out.warnings[0].message.contains("fallback"), "{css}");
            assert!(styles(&out).iter().any(|s| s.prop() == StyleProp::BackgroundColor));
            assert!(compile(TargetProfile::RnFull, &css).warnings.is_empty(), "{css}");
        }
        for invalid in ["bogus", "red", "no-repeat,", "left left"] {
            let css = format!(".x {{ --c:red; background:{invalid}, {color} }}");
            assert!(compile(TargetProfile::RnLite, &css).warnings.is_empty(), "{css}");
        }
    }
}

#[test]
fn lite_keeps_a_missing_position_axis_beside_fixed_offsets() {
    for axis in ["var(--p)", "var(--p,top)"] {
        for position in [
            format!("left 10px {axis} 20px"), format!("{axis} 10px left 20px"),
            format!("{axis} 10px left"), format!("left 10px {axis}"),
        ] {
            for bg in [format!("{position} red"), format!("no-repeat {position} / 0 red")] {
                let css = format!(".x {{ --p:top; background:{bg} }}");
                let out = compile(TargetProfile::RnLite, &css);
                assert_eq!(out.warnings.len(), 1, "{css}");
                assert!(out.warnings[0].message.contains("background layers"), "{css}");
                assert!(!out.warnings[0].message.contains("fallback"), "{css}");
                assert!(compile(TargetProfile::RnFull, &css).warnings.is_empty(), "{css}");
            }
        }
    }
}

#[test]
fn a_background_box_cannot_split_a_position_size_or_repeat() {
    for (bg, warns) in [
        ("padding-box left var(--y) / auto red", true),
        ("padding-box left var(--y,top) / auto red", true),
        ("left top / var(--size) auto border-box red", true),
        ("left top / var(--size,auto) auto border-box red", true),
        ("left top / auto var(--gap,) auto border-box red", true),
        ("padding-box repeat var(--gap,) repeat red", true),
        ("padding-box var(--clip,border-box) left top / auto red", false),
        ("left top / auto var(--origin,padding-box) border-box red", false),
    ] {
        let css = format!(".x {{ --y:top; --size:auto; background:{bg} }}");
        let out = compile(TargetProfile::RnLite, &css);
        assert_eq!(out.warnings.len(), usize::from(warns), "{css}");
        assert!(out.warnings.iter().all(|w| !w.message.contains("fallback")), "{css}");
        assert!(styles(&out).iter().any(|s| s.prop() == StyleProp::BackgroundColor));
        assert!(compile(TargetProfile::RnFull, &css).warnings.is_empty(), "{css}");
    }
}

#[test]
fn a_gradient_does_not_hide_an_image_url_in_a_different_layer() {
    for profile in RN {
        for bg in [
            "linear-gradient(red,blue), var(--i,url(a.png)) red",
            "var(--i,url(a.png)), radial-gradient(red,blue) red",
        ] {
            let out = compile(profile, &format!(".x {{ background:{bg} }}"));
            assert_eq!(out.warnings.len(), 1);
            assert!(out.warnings[0].message.contains("image URLs"));
            assert!(out.warnings[0].message.contains("fallback"));
            assert!(styles(&out).iter().any(|s| s.prop() == StyleProp::BackgroundColor));
        }
        let out = compile(profile, ".x { background:linear-gradient(red,blue), var(--i,none) red }");
        assert_eq!(out.warnings.len(), usize::from(profile == TargetProfile::RnLite));
        assert!(out.warnings.iter().all(|w| !w.message.contains("fallback")));
    }
}

#[test]
fn empty_fixed_layers_are_invalid_even_before_substitution() {
    for profile in RN {
        for (name, a, b, prop) in [
            ("background", "url(a.png)", "var(--c,red)", StyleProp::BackgroundColor),
            ("text-shadow", "1px 2px red", "var(--s,1px 2px green)", StyleProp::TextShadow),
        ] {
            for value in [format!("{a},,{b}"), format!(",{a},{b}"), format!("{a},{b},")] {
                let out = compile(profile, &format!(".x {{ {name}:{value} }}"));
                assert!(out.warnings.is_empty(), "{value}");
                assert!(styles(&out).iter().any(|s| matches!(s, Style::Pending { .. }) && s.prop() == prop));
            }
            let valid = compile(profile, &format!(".x {{ {name}:{a},{b} }}"));
            assert_eq!(valid.warnings.len(), 1);
        }
    }
}

#[test]
fn a_variable_in_another_shadow_cannot_repair_a_fixed_shadow() {
    for profile in RN {
        for (part, valid) in [
            ("1px", false), ("none", false), ("1px 2px -3px", false),
            ("1px 2px red blue", false), ("1px 1px", true),
            ("0 0 light-dark(red,blue)", true), ("0 0 var(--label)", true),
        ] {
            for list in [
                format!("{part}, var(--s, 2px 2px red)"),
                format!("var(--s), {part}"),
            ] {
                let css = format!(".x {{ --s:2px 2px red; text-shadow:{list} }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), usize::from(valid), "{profile:?} {list}");
                assert!(styles(&out).iter().any(|s| matches!(s, Style::Pending { prop: StyleProp::TextShadow, .. })));
            }
        }
    }
}

#[test]
fn a_fixed_background_color_is_only_valid_in_the_last_layer() {
    for profile in RN {
        for image in ["url(a.png)", "linear-gradient(red,blue)"] {
            for layer in ["var(--x)", "var(--x,none)"] {
                for bg in [
                    format!("{image} red, {layer}"),
                    format!("red, {image}, {layer}"),
                    format!("{image} left left, {layer}"),
                ] {
                    let css = format!(".x {{ --x:none; background:{bg} }}");
                    let out = compile(profile, &css);
                    assert!(out.warnings.is_empty(), "{profile:?} {bg}");
                    assert!(styles(&out).iter().any(|s| matches!(s, Style::Pending { prop: StyleProp::BackgroundColor, .. })));
                }
                let css = format!(".x {{ --x:none; background:{image}, {layer} red }}");
                let out = compile(profile, &css);
                let warns = profile == TargetProfile::RnLite || image.starts_with("url");
                assert_eq!(out.warnings.len(), usize::from(warns), "{profile:?} {css}");
            }
        }
    }
}

#[test]
fn nested_color_channels_cannot_add_shadow_offsets_or_move_background_colors() {
    for profile in RN {
        for color in [
            "rgb(var(--rgb,255 0 0))",
            "rgb(var(--rgb))",
            "rgb(var(--rgb,bad))",
            "light-dark(rgb(var(--rgb,255 0 0)),blue)",
            "light-dark(blue,rgb(var(--rgb)))",
            "color-mix(in srgb, var(--c), blue)",
        ] {
            let build = |decl: String| compile(profile, &format!(
                ".x {{ --rgb:255 0 0; --c:red; {decl} }}"
            ));
            for (offset, valid) in [("1px", false), ("1px 2px", true)] {
                let out = build(format!("text-shadow: {offset} {color}, 0 0"));
                assert_eq!(out.warnings.len(), usize::from(valid), "{profile:?} {offset} {color}");
                assert!(styles(&out).iter().any(|s| matches!(s, Style::Pending { prop: StyleProp::TextShadow, .. })));
            }
            for image in ["url(a.png)", "linear-gradient(red,blue)"] {
                let invalid = build(format!("background: {image} {color}, none"));
                assert!(invalid.warnings.is_empty(), "{profile:?} {image} {color}");
                assert!(styles(&invalid).iter().any(|s| matches!(s, Style::Pending { prop: StyleProp::BackgroundColor, .. })));
                let valid = build(format!("background: {image}, {color}"));
                let warns = profile == TargetProfile::RnLite || image.starts_with("url");
                assert_eq!(valid.warnings.len(), usize::from(warns), "{profile:?} {image} {color}");
            }
        }
    }
}

#[test]
fn deferred_functions_keep_their_slot_but_a_var_can_supply_an_entire_layer() {
    for profile in RN {
        for (decl, warns) in [
            ("text-shadow:1px 2px light-dark(), var(--s)", false),
            ("background:url(a.png) light-dark(red), var(--img)", false),
            ("background:linear-gradient(red,blue), light-dark(red), var(--img)", false),
            ("text-shadow:1px 2px light-dark(var(--w)), var(--s)", false),
            ("text-shadow:calc(var(--w)), 0 0", false),
            ("text-shadow:calc(var(--w)) 1px, 0 0", true),
            ("text-shadow:var(--s,1px), 0 0", true),
            ("background:image-set(var(--img)) red, none", false),
            ("background:image-set(var(--img)), red", true),
            ("background:linear-gradient(var(--stops)) red, none", false),
        ] {
            let out = compile(profile, &format!(
                ".x {{ --w:1px; --s:1px 1px; --img:url(a.png) 1x; --stops:red,blue; {decl} }}"
            ));
            assert_eq!(out.warnings.len(), usize::from(warns), "{profile:?} {decl}");
            assert!(styles(&out).iter().any(|s| matches!(s, Style::Pending { .. })));
        }
    }
}

#[test]
fn lite_discards_pending_image_longhands_even_on_early_asset_returns() {
    for prop in ["mask", "mask-image", "background-image"] {
        for image in ["url(a.png)", "url(a.png) bogus", "image-set(url(a.png) 1x)"] {
            let css = format!(".x {{ --x:none; {prop}: {image}, var(--x) !important; color: red }}");
            for profile in RN {
                let out = compile(profile, &css);
                let decls = styles(&out);
                assert!(decls.iter().any(|s| s.prop() == StyleProp::Color));
                assert_eq!(decls.iter().any(|s| matches!(s, Style::Pending { .. })),
                    profile == TargetProfile::RnFull, "{profile:?} {css}");
                assert_eq!(out.warnings.len(), usize::from(!image.contains("bogus")));
            }
        }
    }
}

#[test]
fn scheme_branches_keep_their_image_slots_in_deferred_lists() {
    let gradient = "linear-gradient(var(--c,red),blue)";
    for profile in RN {
        for prop in ["background", "background-image", "mask", "mask-image"] {
            for branch in [
                format!("light-dark({gradient},linear-gradient(blue,red))"),
                format!("light-dark(linear-gradient(blue,red),{gradient})"),
                format!("light-dark(red,light-dark(red,{gradient}))"),
                format!("light-dark(light-dark({gradient},red),red)"),
            ] {
                for asset in ["url(a.png)", "image-set(url(a.png) 1x)"] {
                    for value in [format!("{branch},{asset}"), format!("{asset},{branch}")] {
                        let css = format!(".x {{ color:red; {prop}:{value} }}");
                        let out = compile(profile, &css);
                        assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
                        assert!(out.warnings[0].message.contains("image URLs"), "{css}");
                        let pending: Vec<_> = styles(&out).into_iter()
                            .filter(|s| matches!(s, Style::Pending { .. })).map(Style::prop).collect();
                        if profile == TargetProfile::RnFull {
                            assert!(!pending.is_empty(), "{css}");
                        } else if prop == "background" {
                            assert_eq!(pending, [StyleProp::BackgroundColor], "{css}");
                        } else {
                            assert!(pending.is_empty(), "{css}");
                        }
                    }
                }
            }
        }
        // Only inconsistent choices of the inner and outer scheme would yield an image.
        let css = format!(".x {{ mask-image:light-dark(light-dark(red,{gradient}),light-dark({gradient},blue)),url(a.png) }}");
        assert!(compile(profile, &css).warnings.is_empty());
    }
}

#[test]
fn scheme_branches_can_supply_a_shadow_offset_in_either_scheme() {
    for profile in RN {
        for (branch, valid) in [
            ("light-dark(calc(var(--w)),blue)", true),
            ("light-dark(blue,calc(var(--w)))", true),
            ("light-dark(rgb(var(--rgb)),blue)", false),
        ] {
            let css = format!(".x {{ --w:2px; --rgb:255 0 0; text-shadow:1px {branch},0 0 }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), usize::from(valid), "{profile:?} {css}");
            assert!(styles(&out).iter().any(|s| matches!(s, Style::Pending { prop: StyleProp::TextShadow, .. })));
        }
    }
}

#[test]
fn lite_image_hints_distinguish_bundled_assets_from_gradients() {
    for prop in ["mask", "mask-image", "background-image"] {
        for fallback in ["url(a.png)", "image-set(url(a.png) 1x)", "linear-gradient(red,blue)"] {
            let css = format!(".x {{ {prop}:var(--image,{fallback}) }}");
            let out = compile(TargetProfile::RnLite, &css);
            assert!(styles(&out).is_empty());
            assert_eq!(out.warnings.len(), 1, "{css}");
            let help = out.warnings[0].help.as_deref().unwrap();
            assert!(help.contains("gradients") && help.contains("@nucss/rn"), "{help}");
            assert!(help.contains("Metro") && help.contains("require()"), "{help}");
        }
    }
}

#[test]
fn open_image_slots_cannot_move_a_fixed_color_past_a_comma() {
    for profile in RN {
        for image in ["var(--img)", "light-dark(var(--img),none)",
            "light-dark(none,var(--img))", "light-dark(light-dark(var(--img),blue),none)"] {
            for asset in ["url(a.png)", "image-set(url(a.png) 1x)"] {
                for color in ["red", "#ff0000", "rgb(var(--rgb))"] {
                    for (value, valid) in [(format!("{image} {color},{asset}"), false),
                        (format!("{image},{asset} {color}"), true)] {
                        let css = format!(".x {{ --rgb:255 0 0; --img:linear-gradient(red,blue); background:{value} }}");
                        let out = compile(profile, &css);
                        assert_eq!(out.warnings.len(), usize::from(valid), "{profile:?} {css}");
                        assert!(styles(&out).iter().any(|s| matches!(s,
                            Style::Pending { prop: StyleProp::BackgroundColor, .. })));
                    }
                }
            }
        }
    }
}

#[test]
fn a_scheme_image_is_independent_of_a_neighboring_gradient_stop() {
    for profile in RN {
        for prop in ["background", "background-image", "mask", "mask-image"] {
            for asset in ["url(a.png)", "image-set(url(a.png) 1x)"] {
                for c in ["var(--c)", "var(--c,red)"] {
                    let gradient = format!("linear-gradient({c},blue)");
                    let image = format!("light-dark({asset},url(b.png))");
                    for value in [format!("{image},{gradient}"), format!("{gradient},{image}"),
                        format!("light-dark(none,{asset}),light-dark(none,{gradient})")] {
                        let css = format!(".x {{ --c:red; {prop}:{value} }}");
                        let out = compile(profile, &css);
                        assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
                        let message = &out.warnings[0].message;
                        assert!(message.contains("image URLs") && !message.contains("fallback"), "{css} {message}");
                    }
                    let css = format!(".x {{ --c:red; {prop}:light-dark(light-dark(none,{asset}),none),{gradient} }}");
                    assert!(compile(profile, &css).warnings.iter().all(|w| !w.message.contains("image URLs")));
                }
            }
        }
    }
}

#[test]
fn a_fallback_asset_still_warns_beside_a_dynamic_gradient() {
    for profile in RN {
        for prop in ["background", "background-image", "mask", "mask-image"] {
            let css = format!(".x {{ --c:red; {prop}:var(--i,url(a.png)),linear-gradient(var(--c),blue) }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
            let w = &out.warnings[0];
            if profile == TargetProfile::RnLite && prop != "background" {
                assert!(w.help.as_deref().unwrap().contains("require()"));
            } else {
                assert!(w.message.contains("image URLs") && w.message.contains("fallback"), "{css} {w:?}");
            }
        }
    }
}

#[test]
fn asset_condition_belongs_to_the_selected_image() {
    for profile in RN {
        for (value, conditional) in [
            ("light-dark(var(--i,url(a.png)),none),linear-gradient(var(--c),blue)", true),
            ("var(--list,url(a.png),linear-gradient(var(--c),blue))", true),
            ("light-dark(url(a.png),none) var(--c,red)", false),
        ] {
            let css = format!(".x {{ --c:red; background:{value} }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
            let message = &out.warnings[0].message;
            assert!(message.contains("image URLs"), "{css} {message}");
            assert_eq!(message.contains("fallback"), conditional, "{css} {message}");
        }
    }
}

#[test]
fn gradient_stops_and_image_use_the_same_scheme() {
    for profile in RN {
        for prop in ["background", "background-image", "mask", "mask-image"] {
            for asset in ["url(a.png)", "image-set(url(a.png) 1x)"] {
                for (image, stop) in [
                    (format!("light-dark({asset},none)"), "light-dark(red,var(--stops))"),
                    (format!("light-dark(none,{asset})"), "light-dark(var(--stops),red)"),
                ] {
                    for (tail, valid) in [("", false), (",blue", true)] {
                        let g = format!("linear-gradient({stop}{tail})");
                        for list in [format!("{image},{g}"), format!("{g},{image}")] {
                            let css = format!(".x {{ --stops:green,blue; {prop}:{list} }}");
                            let out = compile(profile, &css);
                            let urls = out.warnings.iter().filter(|w| w.message.contains("image URLs")).count();
                            assert_eq!(urls, usize::from(valid), "{profile:?} {css}");
                            assert_eq!(styles(&out).iter().any(|s| matches!(s, Style::Pending { .. })),
                                prop == "background" || profile == TargetProfile::RnFull);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn an_unknown_gradient_stop_cannot_repair_a_fixed_argument() {
    for profile in RN {
        for (stops, ok) in [
            ("var(--c),red blue", false), ("var(--c),blue", true),
            ("var(--c),20%", false), ("var(--c),20%,blue", true),
            ("to right,var(--stops)", true), ("to right,var(--c),blue red", false),
            ("var(--c),blue 10% 20% 30%", false), ("var(--c),blue 10% 20%", true),
        ] {
            let g = format!("linear-gradient({stops})");
            for list in [format!("var(--list,url(a.png),{g})"), format!("{g},var(--img,url(a.png))")] {
                let css = format!(".x {{ --c:red; --stops:red,blue; background:{list} }}");
                let out = compile(profile, &css);
                let urls: Vec<_> = out.warnings.iter().filter(|w| w.message.contains("image URLs")).collect();
                assert_eq!(urls.len(), usize::from(ok), "{profile:?} {css}");
                assert!(urls.iter().all(|w| w.message.contains("fallback")));
                assert!(styles(&out).iter().any(|s| matches!(s, Style::Pending { prop: StyleProp::BackgroundColor, .. })));
            }
        }
    }
}

#[test]
fn a_variable_only_opens_its_own_position_in_a_gradient() {
    for profile in RN {
        for (stops, valid) in [
            ("var(--c,red blue),blue", true),
            ("red blue var(--p),blue", false),
            ("var(--p) red blue,blue", false),
            ("red var(--p) blue,green", true),
            ("red calc(var(--p)),blue", true),
            ("red calc(var(--p)),blue green", false),
        ] {
            let p = if stops == "red var(--p) blue,green" { "20%," } else { "20%" };
            let css = format!(".x {{ --p:{p}; --c:red; background-image:url(a),linear-gradient({stops}) }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), usize::from(valid), "{profile:?} {css}");
        }
    }
}

#[test]
fn explicit_image_in_either_scheme_takes_priority_over_a_fallback() {
    for profile in RN {
        for prop in ["background", "background-image", "mask", "mask-image"] {
            for asset in ["url(b.png)", "image-set(url(b.png) 1x)"] {
                for image in [
                    format!("light-dark(var(--i,url(a.png)),{asset})"),
                    format!("light-dark({asset},var(--i,url(a.png)))"),
                    format!("light-dark(light-dark(var(--i,url(a.png)),none),{asset})"),
                ] {
                    for tail in ["", ",none"] {
                        let css = format!(".x {{ --i:none; {prop}:{image}{tail} }}");
                        let out = compile(profile, &css);
                        assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
                        let message = &out.warnings[0].message;
                        assert!(message.contains("image URLs") && !message.contains("fallback"), "{css} {message}");
                        assert_eq!(styles(&out).iter().any(|s| matches!(s, Style::Pending { .. })),
                            profile == TargetProfile::RnFull || prop == "background");
                    }
                }
            }
        }
    }
}

#[test]
fn one_image_layer_keeps_its_source_with_dynamic_position_or_color() {
    for profile in RN {
        for (prop, tail) in [("background", "var(--c)"), ("mask", "var(--p)"),
            ("background", "calc(var(--x) + 10px) 0")] {
            let css = format!(".x {{ --c:red; --p:no-repeat; --x:5px; {prop}:light-dark(url(a.png),none) {tail} }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
            assert!(out.warnings[0].message.contains("image URLs"));
            if prop == "background" {
                assert!(styles(&out).iter().any(|s| matches!(s, Style::Pending { prop: StyleProp::BackgroundColor, .. })));
            }
        }
        for prop in ["mask", "background-image", "mask-image"] {
            let css = format!(".x {{ --p:no-repeat; {prop}:url(a.png) var(--p) red }}");
            assert!(compile(profile, &css).warnings.is_empty(), "{profile:?} {css}");
        }
    }
}

#[test]
fn a_gradient_channel_fallback_cannot_hide_a_fixed_asset() {
    for profile in RN {
        for prop in ["background", "background-image", "mask", "mask-image"] {
            for channel in ["var(--r,red)", "var(--r,0)", "var(--r)"] {
                let css = format!(".x {{ --r:255; {prop}:url(a.png),linear-gradient(rgb({channel} 0 0),blue) }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
                let message = &out.warnings[0].message;
                assert!(message.contains("image URLs") && !message.contains("fallback"), "{css} {message}");
            }
        }
    }
}

#[test]
fn a_gradient_stop_keeps_all_adjacent_positions() {
    for profile in RN {
        for (positions, valid) in [("10% 20%", true), ("10% 20% 30%", false), ("10% bogus", false)] {
            let g = format!("linear-gradient(red,var(--c,blue) {positions})");
            for value in [format!("var(--list,url(a.png),{g})"), format!("var(--img,url(a.png)),{g}")] {
                let css = format!(".x {{ background:{value} }}");
                let out = compile(profile, &css);
                let urls: Vec<_> = out.warnings.iter().filter(|w| w.message.contains("image URLs")).collect();
                assert_eq!(urls.len(), usize::from(valid), "{profile:?} {css}");
                assert!(urls.iter().all(|w| w.message.contains("fallback")));
            }
        }
    }
}

#[test]
fn an_open_layer_preserves_fixed_colors_and_closed_images() {
    for profile in RN {
        for (asset, stop) in [
            ("light-dark(url(a.png),none)", "light-dark(red,var(--s))"),
            ("light-dark(none,url(a.png))", "light-dark(var(--s),red)"),
        ] {
            for (value, valid) in [
                (format!("{asset} red blue var(--p)"), false),
                (format!("{asset} red var(--p)"), true),
                (format!("{asset},linear-gradient({stop}) var(--p)"), false),
                (format!("{asset},linear-gradient({stop},blue) var(--p)"), true),
            ] {
                let css = format!(".x {{ --s:green,blue; --p:no-repeat; background:{value} }}");
                let out = compile(profile, &css);
                let urls: Vec<_> = out.warnings.iter().filter(|w| w.message.contains("image URLs")).collect();
                assert_eq!(urls.len(), usize::from(valid), "{profile:?} {css}");
                assert!(urls.iter().all(|w| !w.message.contains("fallback")));
                assert!(styles(&out).iter().any(|s| matches!(s, Style::Pending { prop: StyleProp::BackgroundColor, .. })));
            }
        }
    }
}

#[test]
fn an_open_component_can_separate_images_or_colored_shadows() {
    for profile in RN {
        for (value, warning) in [
            ("text-shadow:1px 1px red var(--sep) 2px 2px blue,0 0 green", "one text shadow"),
            ("background:url(a.png) var(--sep) linear-gradient(red,blue)", "image URLs"),
        ] {
            let css = format!(".x {{ --sep:,; {value} }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
            assert!(out.warnings[0].message.contains(warning));
        }
        for (positions, valid) in [("1px 2px 3px", false), ("1px 2px", true)] {
            let css = format!(".x {{ --c:red; background:url(a.png),linear-gradient(var(--c) {positions},green) }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), usize::from(valid), "{profile:?} {css}");
        }
    }
}

#[test]
fn a_channel_fallback_can_change_the_argument_list_of_a_gradient_color() {
    for profile in RN {
        for color in [
            "rgb(255 0 0 var(--alpha,))",
            "rgb(255 0 0 var(--alpha,/ 50%))",
            "rgb(var(--rg,255,0),0)",
            "color-mix(var(--space,in srgb),red,blue)",
            "color-mix(in srgb,rgb(var(--r,bad) 0 0),rgb(255 0 0 var(--a,)))",
            "light-dark(rgb(var(--rg,255,0),0),rgb(255 0 0 var(--alpha,)))",
            "rgb(var(--r,bad) 0 0)",
        ] {
            let gradient = format!("linear-gradient({color},blue)");
            for (value, conditional) in [
                (format!("url(a.png),{gradient}"), false),
                (format!("var(--list,{gradient},image-set(url(a.png) 1x))"), true),
            ] {
                let css = format!(".x {{ --r:255; background:{value} }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
                let message = &out.warnings[0].message;
                assert!(message.contains("image URLs"), "{css} {message}");
                assert_eq!(message.contains("fallback"), conditional, "{css} {message}");
                let pending = |p| styles(&out).iter().any(|s| matches!(s, Style::Pending { prop, .. } if *prop == p));
                assert!(pending(StyleProp::BackgroundColor));
                assert_eq!(pending(StyleProp::BackgroundImage), profile == TargetProfile::RnFull);
            }
            let css = format!(".x {{ --r:255; background:{gradient} green }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), usize::from(profile == TargetProfile::RnLite), "{profile:?} {css}");
        }
        for invalid in ["rgb(255 0 0 bogus var(--a,))", "color-mix(in bogus,var(--c,red),green)"] {
            let css = format!(".x {{ background-image:url(a.png),linear-gradient({invalid},blue) }}");
            assert!(compile(profile, &css).warnings.is_empty(), "{profile:?} {css}");
        }
    }
}

#[test]
fn a_supplied_channel_can_coexist_with_a_fallback_separator() {
    for profile in RN {
        for color in [
            "rgb(var(--r,bad) 0 0 var(--a,/ 50%))",
            "rgb(var(--r,bad) 0 0 var(--a,))",
            "color-mix(var(--space,in srgb),var(--c,bad),green)",
            "color-mix(var(--space,in var(--s,oklab) var(--h,)),var(--c,var()),green)",
        ] {
            let css = format!(".x {{ --r:255; --c:red; background:url(a.png),linear-gradient({color},blue) }}");
            let out = compile(profile, &css);
            assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
            let message = &out.warnings[0].message;
            assert!(message.contains("image URLs") && !message.contains("fallback"), "{message}");
        }
    }
}

#[test]
fn malformed_channel_fallbacks_do_not_bypass_layer_validation() {
    for profile in RN {
        for malformed in ["var(bad)", "var()", "light-dark(red)"] {
            let channel = format!("var(--a,{malformed})");
            let bad = format!("rgb(255 0 0 bogus {channel})");
            let good = "rgb(255 0 0 var(--alpha,/ 50%))";
            for color in [
                format!("color-mix(in bogus,{channel},green)"),
                bad.clone(),
                format!("light-dark({bad},rgb(255 0 0 bogus))"),
            ] {
                for prefix in ["url(a.png),", ""] {
                    let css = format!(".x {{ background:{prefix}linear-gradient({color},blue) }}");
                    assert!(compile(profile, &css).warnings.is_empty(), "{profile:?} {css}");
                }
            }
            let css = format!(".x {{ background:url(a.png),linear-gradient(rgb(255 0 0 {channel}),blue),bogus }}");
            assert!(compile(profile, &css).warnings.is_empty(), "{profile:?} {css}");

            for color in [format!("light-dark({bad},{good})"), format!("rgb({channel} 0 0)")] {
                let css = format!(".x {{ --a:255; background:url(a.png),linear-gradient({color},blue) }}");
                let out = compile(profile, &css);
                assert_eq!(out.warnings.len(), 1, "{profile:?} {css}");
                assert!(out.warnings[0].message.contains("image URLs"));
            }
        }
    }
}

#[test]
fn an_open_gradient_position_preserves_the_color_function_for_validation() {
    for profile in RN {
        for fallback in ["var()", "var(bad)", "light-dark(red)"] {
            let mix = |space| format!("color-mix(in {space},var(--c,{fallback}),green)");
            let bad = mix("bogus");
            let good = mix("srgb");
            for (color, valid) in [
                (bad.clone(), false),
                (good.clone(), true),
                (format!("light-dark({bad},{bad})"), false),
                (format!("light-dark({bad},{good})"), true),
                (format!("light-dark({good},{bad})"), true),
            ] {
                let gradient = format!("linear-gradient({color} var(--p,10%),blue)");
                for (value, asset, conditional) in [
                    (format!("var(--list,url(a.png),{gradient})"), true, true),
                    (format!("var(--list,{gradient})"), false, true),
                    (format!("url(a.png),{gradient}"), true, false),
                ] {
                    let css = format!(".x {{ --c:red; background:{value} }}");
                    let out = compile(profile, &css);
                    let warn = valid && (asset || profile == TargetProfile::RnLite);
                    assert_eq!(out.warnings.len(), usize::from(warn), "{profile:?} {css}");
                    if let Some(w) = out.warnings.first() {
                        assert_eq!(w.message.contains("image URLs"), asset, "{css}");
                        assert_eq!(w.message.contains("fallback"), conditional, "{css}");
                    }
                    let pending = |p| styles(&out).iter().any(|s| matches!(s, Style::Pending { prop, .. } if *prop == p));
                    assert!(pending(StyleProp::BackgroundColor));
                    assert_eq!(pending(StyleProp::BackgroundImage), profile == TargetProfile::RnFull);
                }
            }
        }
    }
}

#[test]
fn a_gradient_color_argument_list_can_leave_its_channels_open() {
    for profile in RN {
        for (args, valid) in [
            ("in srgb,var(--c,var()),green", true),
            ("in srgb,var(--c,var(bad)),green", true),
            ("in srgb,var(--c,red blue),var(--other,light-dark(red))", true),
            ("in bogus,var(--c,var()),green", false),
            ("in srgb,var(--c,var()) 150%,green", false),
            ("in srgb,var(--c,var()),green,blue", false),
            ("in srgb,var(bad,red),green", false),
            ("in srgb,var(--,var()),green", false),
            ("in srgb,var(--,red),green", false),
            ("in srgb,var(--c extra,red),green", false),
            ("in srgb,var(),green", false),
            ("in srgb,light-dark(red),green", false),
        ] {
            for (declaration, position) in [("--c:red;", "10%"), ("", "var(--p,10%)")] {
                let layers = format!("url(a.png),linear-gradient(color-mix(var(--args,{args})) {position},blue)");
                for (value, conditional) in [(layers.clone(), false), (format!("var(--list,{layers})"), true)] {
                    let css = format!(".x {{ {declaration} background:{value} }}");
                    let out = compile(profile, &css);
                    assert_eq!(out.warnings.len(), usize::from(valid), "{profile:?} {css}");
                    if let Some(w) = out.warnings.first() {
                        assert!(w.message.contains("image URLs"), "{css}");
                        assert_eq!(w.message.contains("fallback"), conditional, "{css}");
                    }
                    let pending = |p| styles(&out).iter().any(|s| matches!(s, Style::Pending { prop, .. } if *prop == p));
                    assert!(pending(StyleProp::BackgroundColor));
                    assert_eq!(pending(StyleProp::BackgroundImage), profile == TargetProfile::RnFull);
                }
            }
        }
    }
}

#[test]
fn nested_gradient_argument_lists_keep_supplied_channels_open() {
    for profile in RN {
        for (args, valid) in [
            ("var(--alias,var(--args,in srgb,var(--c,12px),green))", true),
            ("var(--args,in srgb,var(--colors,var(--c,12px),green))", true),
            ("var(--a,var(--b,var(--args,in srgb,var(--pair,var(--c,var()),green))))", true),
            ("var(--args,in var(--tail,srgb,25% var(--c,12px),green))", true),
            ("var(--args,in var(--space,12px),var(--colors,red,green))", true),
            ("var(--alias,var(--args,in srgb,var(--c,var(),junk),green))", true),
            ("var(--alias,var(--args,in bogus,var(--c,12px),green))", false),
            ("var(--args,in srgb,var(--colors,var(--c,12px) 150%,green))", false),
            ("var(--args,in srgb,var(--colors,var(bad,red),green))", false),
            ("var(--alias,var(--,in srgb,var(--c,red),green))", false),
            ("var(--args,in srgb,var(--colors,var(--,red),green))", false),
        ] {
            for (declaration, position) in [("--c:red;", "10%"), ("", "var(--p,10%)")] {
                let layers = format!("url(a.png),linear-gradient(color-mix({args}) {position},blue)");
                for (value, conditional) in [(layers.clone(), false), (format!("var(--list,{layers})"), true)] {
                    let css = format!(".x {{ {declaration} background:{value} }}");
                    let out = compile(profile, &css);
                    assert_eq!(out.warnings.len(), usize::from(valid), "{profile:?} {css}");
                    if let Some(w) = out.warnings.first() {
                        assert!(w.message.contains("image URLs"), "{css}");
                        assert_eq!(w.message.contains("fallback"), conditional, "{css}");
                        assert_eq!(&css[w.offset..w.offset + w.len], value);
                    }
                }
            }
        }
    }
}

#[test]
fn lite_recognizes_legacy_clamp_without_enabling_block_layout() {
    let css = ".a { overflow:hidden; display:-webkit-box; -webkit-box-orient:vertical; -webkit-line-clamp:2 }
               .b { -webkit-line-clamp:3; display: /* legacy */ -WEBKIT-BOX !important }";
    let out = compile(TargetProfile::RnLite, css);
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    let kept = styles(&out);
    assert!(kept.contains(&&Style::LineClamp(2)) && kept.contains(&&Style::LineClamp(3)));
    assert!(!kept.iter().any(|s| matches!(s, Style::Display(_))));
    let out = compile(TargetProfile::RnLite,
        ".a { display:-webkit-box } .b { display:block; -webkit-line-clamp:2 }");
    assert_eq!(out.warnings.len(), 2);
    assert!(out.warnings[0].message.contains("display: -webkit-box"));
    assert!(out.warnings[1].message.contains("display: block"));
    assert!(compile_for(&[("app.css", ".x { display:-webkit-box; -webkit-line-clamp:0 }")],
        TargetProfile::RnLite).is_err());
}

#[test]
fn fabric_prunes_platform_impossibilities_after_validation() {
    let dead = r#"
        @media (platform: web) {
            .web { display:inline-flex; scroll-snap-type:x mandatory; color:red; --web:1 }
            span { width:5px }
            @keyframes fade { to { opacity:0; position:fixed } }
            @font-face { font-family:A; src:url(a.ttf) }
            @container (width > 20px) { .c { display:block } }
        }
        .nested { @media (platform: ios) { @media (platform: android) { display:block; color:red } } }
        @media not ((platform: ios) or (platform: android)) { .x { display:block; color:red } }
        @media (platform: web) and (min-width: 400px), (platform: windows) { .y { color:red } }
    "#;
    for profile in RN {
        let out = compile(profile, dead);
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        assert!(out.sheet.rules.is_empty() && out.sheet.keyframes.is_empty());
        assert!(out.sheet.media.is_empty() && out.custom.is_empty());
        let out = compile_with_for(&[("app.css", "@import 'web.css' (platform:web);")],
            &mut |_, _| Ok(".x { position:fixed; color:red }".into()), profile).unwrap();
        assert!(out.sheet.rules.is_empty() && out.warnings.is_empty());
        for invalid in [".bad { width:12ppx }", ".bad { widht:1px }", ".bad { --a:var(--a) }",
                        "@keyframes bad { to { width:12ppx } }", "@font-face { font-family:A }"] {
            let css = format!("@media (platform:web) {{ {invalid} }}");
            assert!(compile_for(&[("app.css", &css)], profile).is_err(), "{css}");
        }
    }
    assert!(!compile(TargetProfile::Nitro, dead).sheet.rules.is_empty());
}

#[test]
fn native_keeps_possible_platform_branches_and_runtime_conditions() {
    for q in ["(platform: ios)", "not (platform: web)", "(platform: web), (platform: android)",
              "(platform: web) or (min-width: 20px)", "not ((platform: ios) and (min-width: 20px))"] {
        let css = format!("@media {q} {{ .a {{ display:block; color:red }} }}");
        let out = compile(TargetProfile::RnLite, &css);
        assert_eq!(out.sheet.rules.len(), 1, "{css}");
        assert!(out.sheet.rules[0].media.is_some());
        assert_eq!(out.warnings.len(), 1, "{css}");
    }
}

#[test]
fn fabric_omits_dead_selector_branches_but_keeps_diagnostics_and_live_alternatives() {
    for profile in RN {
        let out = compile(profile, ".file::file-selector-button { color: red } .x > span { width: 3px }
            .x[type=text] { opacity:.2 } .ok, .dead::file-selector-button { opacity:.5 }
            .other:not(span) { color:blue }");
        assert_eq!(out.sheet.rules.len(), 2, "{profile:?}");
        for token in ["::file-selector-button", "span", "[type]"] {
            assert!(out.warnings.iter().any(|w| w.message.contains(token)), "{:?}", out.warnings);
        }
        assert!(compile_for(&[("app.css", ".x::file-selector-button { width:12ppx }")], profile).is_err());
    }
}
