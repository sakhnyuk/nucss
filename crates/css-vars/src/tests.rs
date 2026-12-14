use css_schema::{
    Color, ColorRole, Component, CssWide, CustomDecl, Dimension, Length, LengthPercentage,
    PropertyRule, Style, StyleProp, SyntaxMultiplier, SyntaxTerm, SyntaxType,
};

use crate::{Vars, compute, resolve};

fn decl(name: &str, value: Vec<Component>) -> CustomDecl {
    CustomDecl {
        name: name.into(),
        value,
    }
}

fn var(n: &str, fallback: Option<Component>) -> Component {
    let mut args = vec![vec![Component::Ident(n.into())]];
    args.extend(fallback.map(|f| vec![f]));
    Component::Function("var".into(), args)
}

fn px(v: f32) -> Component {
    Component::Dimension(v, "px".into())
}

fn ident(s: &str) -> Component {
    Component::Ident(s.into())
}

fn hash(s: &str) -> Component {
    Component::Hash(s.into())
}

fn light_dark(light: Component, dark: Component) -> Component {
    Component::Function("light-dark".into(), vec![vec![light], vec![dark]])
}

fn pending(prop: StyleProp, from: &str, value: Vec<Component>) -> Style {
    Style::Pending {
        prop,
        from: from.into(),
        value,
    }
}

fn rgba(r: u8, g: u8, b: u8) -> Color {
    Color::Rgba { r, g, b, a: 255 }
}

fn term(ty: SyntaxType) -> SyntaxTerm {
    SyntaxTerm {
        ty,
        multiplier: SyntaxMultiplier::One,
    }
}

fn reg(name: &str, ty: SyntaxType, inherits: bool, initial: Vec<Component>) -> PropertyRule {
    PropertyRule {
        name: name.into(),
        syntax: vec![term(ty)],
        inherits,
        initial: Some(initial),
    }
}

fn get(v: &Vars, n: &str) -> Option<Vec<Component>> {
    v.get(n).map(<[Component]>::to_vec)
}

#[test]
fn inheritance_shadowing_references_and_cycles() {
    let root_decls = [
        decl("--a", vec![px(4.0)]),
        decl("--b", vec![var("--a", None)]),
    ];
    let root = compute(None, &root_decls, &[], false);
    assert_eq!(get(&root, "--b"), Some(vec![px(4.0)]));
    // A child that redeclares `--a`: its `--b` is the inherited, computed one (CSS).
    let child_decls = [decl("--a", vec![px(8.0)])];
    let child = compute(Some(&root), &child_decls, &[], false);
    assert_eq!(get(&child, "--a"), Some(vec![px(8.0)]));
    assert_eq!(get(&child, "--b"), Some(vec![px(4.0)]));
    // Nothing declared: the parent's, by pointer.
    let same = compute::<CustomDecl>(Some(&root), &[], &[], false);
    assert!(same.ptr_eq(&root));
    // A cycle is guaranteed-invalid; a `var()` of it takes its fallback.
    let cyc = [
        decl("--x", vec![var("--y", None)]),
        decl("--y", vec![var("--x", None)]),
        decl("--z", vec![var("--x", Some(px(1.0)))]),
    ];
    let m = compute(None, &cyc, &[], false);
    assert_eq!(get(&m, "--x"), None);
    assert_eq!(get(&m, "--y"), None);
    assert_eq!(get(&m, "--z"), Some(vec![px(1.0)]));
    // `initial` is guaranteed-invalid; `inherit` the parent's.
    let kw = [
        decl("--a", vec![ident("initial")]),
        decl("--b", vec![ident("inherit")]),
    ];
    let m = compute(Some(&root), &kw, &[], false);
    assert_eq!(get(&m, "--a"), None);
    assert_eq!(get(&m, "--b"), get(&root, "--b"));
}

#[test]
fn declarations_are_substituted_built_or_unset() {
    let root_decls = [
        decl("--pad", vec![px(8.0), px(16.0)]),
        decl("--brand", vec![light_dark(hash("fff"), hash("000"))]),
    ];
    let vars = compute(None, &root_decls, &[], true);
    let decls = vec![
        Style::Opacity(0.5),
        pending(StyleProp::PaddingTop, "padding", vec![var("--pad", None)]),
        pending(StyleProp::PaddingRight, "padding", vec![var("--pad", None)]),
        pending(StyleProp::Color, "color", vec![var("--brand", None)]),
        pending(StyleProp::Width, "width", vec![var("--nope", None)]),
        Style::Wide(StyleProp::Opacity, CssWide::Unset),
    ];
    let out = resolve(&decls, &vars, true);
    assert!(out.reads_vars && out.reads_scheme);
    let props: Vec<StyleProp> = out.decls.iter().map(Style::prop).collect();
    // The opacity is unset; the width is invalid at computed-value time.
    assert_eq!(
        props,
        [
            StyleProp::PaddingTop,
            StyleProp::PaddingRight,
            StyleProp::Color
        ]
    );
    assert_eq!(out.decls[2], Style::Color(rgba(0, 0, 0)));
    assert_eq!(out.invalid, [StyleProp::Width]);
}

#[test]
fn inheritance_down_a_tree_shares_unchanged_subtrees() {
    let root = compute(None, &[decl("--a", vec![px(1.0)])], &[], false);
    let mid = compute::<CustomDecl>(Some(&root), &[], &[], false);
    let leaf = compute::<CustomDecl>(Some(&mid), &[], &[], false);
    assert!(mid.ptr_eq(&root) && leaf.ptr_eq(&root));
    assert_eq!(get(&leaf, "--a"), Some(vec![px(1.0)]));
    // A root that declares nothing has nothing.
    let empty = compute::<CustomDecl>(None, &[], &[], false);
    assert!(empty.is_empty());
    // Later declarations of a name win.
    let m = compute(
        None,
        &[decl("--a", vec![px(1.0)]), decl("--a", vec![px(2.0)])],
        &[],
        false,
    );
    assert_eq!(get(&m, "--a"), Some(vec![px(2.0)]));
    // References: `&[&CustomDecl]` works as well.
    let d = decl("--b", vec![var("--a", None), px(3.0)]);
    let child = compute(Some(&m), &[&d], &[], false);
    assert_eq!(get(&child, "--b"), Some(vec![px(2.0), px(3.0)]));
}

#[test]
fn registered_properties_initial_and_inherits_false() {
    let regs = [
        reg("--gap", SyntaxType::Length, false, vec![px(4.0)]),
        reg("--tint", SyntaxType::Color, true, vec![hash("ff0000")]),
    ];
    // At the root both start at their initial values, even with nothing declared.
    let root = compute::<CustomDecl>(None, &[], &regs, false);
    assert_eq!(get(&root, "--gap"), Some(vec![px(4.0)]));
    assert_eq!(get(&root, "--tint"), Some(vec![hash("ff0000")]));
    let mid = compute(
        Some(&root),
        &[
            decl("--gap", vec![px(10.0)]),
            decl("--tint", vec![hash("00ff00")]),
        ],
        &regs,
        false,
    );
    // `inherits: false` starts from its initial value again on the child; the other inherits.
    let child = compute::<CustomDecl>(Some(&mid), &[], &regs, false);
    assert_eq!(get(&child, "--gap"), Some(vec![px(4.0)]));
    assert_eq!(get(&child, "--tint"), Some(vec![hash("00ff00")]));
    // `inherit` on an `inherits: false` property reads the parent's value, not the initial one.
    let child = compute(
        Some(&mid),
        &[decl("--gap", vec![ident("inherit")])],
        &regs,
        false,
    );
    assert_eq!(get(&child, "--gap"), Some(vec![px(10.0)]));
    // `unset` on it is the initial value; `initial` is the registered initial value.
    let child = compute(
        Some(&mid),
        &[
            decl("--gap", vec![ident("unset")]),
            decl("--tint", vec![ident("initial")]),
        ],
        &regs,
        false,
    );
    assert_eq!(get(&child, "--gap"), Some(vec![px(4.0)]));
    assert_eq!(get(&child, "--tint"), Some(vec![hash("ff0000")]));
}

#[test]
fn a_node_that_declares_nothing_shares_its_parents_map_when_the_resets_change_nothing() {
    let regs = [
        reg("--gap", SyntaxType::Length, false, vec![px(4.0)]),
        reg("--tint", SyntaxType::Color, true, vec![hash("ff0000")]),
    ];
    let root = compute::<CustomDecl>(None, &[], &regs, false);
    // The root's `--gap` is its initial value: a child that declares nothing has the same map.
    let child = compute::<CustomDecl>(Some(&root), &[], &regs, false);
    assert!(child.ptr_eq(&root));
    // A parent that declares `--gap`: its child is reset, a map of its own.
    let mid = compute(Some(&root), &[decl("--gap", vec![px(10.0)])], &regs, false);
    let child = compute::<CustomDecl>(Some(&mid), &[], &regs, false);
    assert!(!child.ptr_eq(&mid));
    assert_eq!(get(&child, "--gap"), Some(vec![px(4.0)]));
    // Equal maps compare equal whether shared or not.
    assert_eq!(child, root);
    assert_ne!(child, mid);
}

#[test]
fn registered_syntax_mismatch_falls_back() {
    let regs = [
        reg("--gap", SyntaxType::Length, false, vec![px(4.0)]),
        reg("--tint", SyntaxType::Color, true, vec![hash("ff0000")]),
    ];
    let root = compute(None, &[decl("--tint", vec![hash("00ff00")])], &regs, false);
    let child = compute(
        Some(&root),
        &[
            // Not a length: the initial value (it doesn't inherit).
            decl("--gap", vec![ident("red")]),
            // Not a color after substitution: the inherited value.
            decl("--tint", vec![var("--gap", None)]),
            // A `var()` of a mismatched registered property reads its computed value.
            decl("--copy", vec![var("--gap", None)]),
        ],
        &regs,
        false,
    );
    assert_eq!(get(&child, "--gap"), Some(vec![px(4.0)]));
    assert_eq!(get(&child, "--tint"), Some(vec![hash("00ff00")]));
    assert_eq!(get(&child, "--copy"), Some(vec![px(4.0)]));
    // A value that fits stays.
    let ok = compute(Some(&root), &[decl("--gap", vec![px(2.0)])], &regs, false);
    assert_eq!(get(&ok, "--gap"), Some(vec![px(2.0)]));
}

#[test]
fn cycles_invalidate_their_members_only() {
    // `--a` sorts before the cycle's members and is resolved first; it only references the
    // cycle, so it takes its fallback.
    let m = compute(
        None,
        &[
            decl("--a", vec![var("--x", Some(px(1.0)))]),
            decl("--x", vec![var("--y", Some(px(2.0)))]),
            decl("--y", vec![var("--x", Some(px(3.0)))]),
            decl("--self", vec![var("--self", Some(px(4.0)))]),
        ],
        &[],
        false,
    );
    assert_eq!(get(&m, "--a"), Some(vec![px(1.0)]));
    // Fallbacks inside a cycle don't save it.
    assert_eq!(get(&m, "--x"), None);
    assert_eq!(get(&m, "--y"), None);
    assert_eq!(get(&m, "--self"), None);
    // A registered property in a cycle is invalid at computed-value time: its initial value.
    let regs = [reg("--len", SyntaxType::Length, true, vec![px(9.0)])];
    let m = compute(
        None,
        &[
            decl("--len", vec![var("--other", None)]),
            decl("--other", vec![var("--len", None)]),
        ],
        &regs,
        false,
    );
    assert_eq!(get(&m, "--len"), Some(vec![px(9.0)]));
    assert_eq!(get(&m, "--other"), None);
}

#[test]
fn fallbacks() {
    let root = compute(None, &[decl("--set", vec![px(5.0)])], &[], false);
    let fb_list = Component::Function(
        "var".into(),
        vec![vec![ident("--none")], vec![px(1.0)], vec![px(2.0)]],
    );
    let nested = Component::Function(
        "var".into(),
        vec![vec![ident("--none")], vec![var("--set", None)]],
    );
    let m = compute(
        Some(&root),
        &[
            decl("--list", vec![fb_list]),
            decl("--nested", vec![nested]),
            decl("--used", vec![var("--set", Some(px(7.0)))]),
            decl("--missing", vec![var("--none", None)]),
        ],
        &[],
        false,
    );
    // The fallback is everything after the first comma, commas included.
    assert_eq!(
        get(&m, "--list"),
        Some(vec![px(1.0), Component::Comma, px(2.0)])
    );
    assert_eq!(get(&m, "--nested"), Some(vec![px(5.0)]));
    assert_eq!(get(&m, "--used"), Some(vec![px(5.0)]));
    assert_eq!(get(&m, "--missing"), None);
    // A declaration with a fallback for a missing property.
    let decls = [pending(
        StyleProp::Width,
        "width",
        vec![var("--none", Some(px(12.0)))],
    )];
    let out = resolve(&decls, &m, false);
    assert_eq!(
        out.decls.as_ref(),
        [Style::Width(Dimension::Length(Length::px(12.0)))]
    );
}

#[test]
fn limits_bound_hostile_values() {
    // A doubling chain: 2^20 components. The budget makes it invalid instead of huge.
    let mut decls = vec![decl("--v0", vec![px(1.0)])];
    for i in 1..=20 {
        let p = format!("--v{}", i - 1);
        decls.push(decl(&format!("--v{i}"), vec![var(&p, None), var(&p, None)]));
    }
    let m = compute(None, &decls, &[], false);
    assert_eq!(get(&m, "--v5").map(|v| v.len()), Some(32));
    assert_eq!(get(&m, "--v20"), None);
    // A chain deeper than the limit, declared on one node, is invalid rather than a deep
    // recursion.
    let mut decls = vec![decl("--c0", vec![px(1.0)])];
    for i in 1..=100 {
        decls.push(decl(
            &format!("--c{i}"),
            vec![var(&format!("--c{}", i - 1), None)],
        ));
    }
    let m = compute(None, &decls, &[], false);
    assert_eq!(get(&m, "--c100"), None);
}

#[test]
fn light_dark_in_unregistered_values_is_picked_where_used() {
    let vars = compute(
        None,
        &[decl(
            "--brand",
            vec![light_dark(hash("ffffff"), hash("000000"))],
        )],
        &[],
        false,
    );
    // The custom property keeps both branches, whatever `dark` is.
    assert_eq!(
        get(&vars, "--brand"),
        Some(vec![light_dark(hash("ffffff"), hash("000000"))])
    );
    let decls = [pending(
        StyleProp::Color,
        "color",
        vec![var("--brand", None)],
    )];
    let light = resolve(&decls, &vars, false);
    let dark = resolve(&decls, &vars, true);
    assert_eq!(light.decls.as_ref(), [Style::Color(rgba(255, 255, 255))]);
    assert_eq!(dark.decls.as_ref(), [Style::Color(rgba(0, 0, 0))]);
    assert!(light.reads_scheme && light.reads_vars);
    // A `light-dark()` the build left pending without any `var()`.
    let decls = [pending(
        StyleProp::BackgroundColor,
        "background-color",
        vec![light_dark(hash("ff0000"), hash("0000ff"))],
    )];
    let out = resolve(&decls, &Vars::new(), true);
    assert_eq!(
        out.decls.as_ref(),
        [Style::BackgroundColor(rgba(0, 0, 255))]
    );
    assert!(out.reads_scheme && !out.reads_vars);
}

#[test]
fn light_dark_in_registered_colors_is_computed_on_the_element() {
    let regs = [reg("--tint", SyntaxType::Color, true, vec![hash("ff0000")])];
    let value = vec![light_dark(hash("ffffff"), hash("000000"))];
    let light = compute(None, &[decl("--tint", value.clone())], &regs, false);
    let dark = compute(None, &[decl("--tint", value)], &regs, true);
    assert_eq!(get(&light, "--tint"), Some(vec![hash("ffffff")]));
    assert_eq!(get(&dark, "--tint"), Some(vec![hash("000000")]));
}

#[test]
fn a_shorthand_pending_builds_its_longhands() {
    let vars = compute(None, &[decl("--p", vec![px(8.0)])], &[], false);
    let sides = [
        StyleProp::PaddingTop,
        StyleProp::PaddingRight,
        StyleProp::PaddingBottom,
        StyleProp::PaddingLeft,
    ];
    let decls: Vec<Style> = sides
        .iter()
        .map(|p| pending(*p, "padding", vec![var("--p", None)]))
        .collect();
    let out = resolve(&decls, &vars, false);
    let eight = LengthPercentage::Length(Length::px(8.0));
    assert_eq!(
        out.decls.as_ref(),
        [
            Style::PaddingTop(eight),
            Style::PaddingRight(eight),
            Style::PaddingBottom(eight),
            Style::PaddingLeft(eight),
        ]
    );
    assert!(out.invalid.is_empty());
}

#[test]
fn invalid_at_computed_value_time_is_unset() {
    let vars = compute(None, &[decl("--c", vec![ident("red")])], &[], false);
    let width = || Style::Width(Dimension::Length(Length::px(10.0)));
    // The winning declaration is the invalid one: the earlier `10px` doesn't come back.
    let decls = [
        width(),
        pending(StyleProp::Width, "width", vec![var("--c", None)]),
    ];
    let out = resolve(&decls, &vars, false);
    assert!(out.decls.is_empty(), "{:?}", out.decls);
    assert_eq!(out.invalid, [StyleProp::Width]);
    // A later valid declaration wins over the invalid one.
    let decls = [
        pending(StyleProp::Width, "width", vec![var("--c", None)]),
        width(),
    ];
    let out = resolve(&decls, &vars, false);
    assert_eq!(out.decls.as_ref(), [width()]);
    assert!(out.invalid.is_empty());
    // So does a later CSS-wide keyword.
    let decls = [
        pending(StyleProp::Width, "width", vec![var("--c", None)]),
        Style::Wide(StyleProp::Width, CssWide::Unset),
    ];
    let out = resolve(&decls, &vars, false);
    assert!(out.decls.is_empty() && out.invalid.is_empty());
    // An inherited property invalid at computed-value time: also no declaration (it inherits).
    let decls = [pending(
        StyleProp::Color,
        "color",
        vec![var("--none", None)],
    )];
    let out = resolve(&decls, &vars, false);
    assert!(out.decls.is_empty());
    assert_eq!(out.invalid, [StyleProp::Color]);
}

#[test]
fn css_wide_keywords() {
    let red = || Style::Color(rgba(255, 0, 0));
    let wide = |p, k| Style::Wide(p, k);
    let vars = Vars::new();
    // `initial` on an inherited property stays for the caller; on another it leaves nothing.
    let decls = [
        red(),
        wide(StyleProp::Color, CssWide::Initial),
        Style::Opacity(0.5),
        wide(StyleProp::Opacity, CssWide::Initial),
    ];
    let out = resolve(&decls, &vars, false);
    assert_eq!(
        out.decls.as_ref(),
        [wide(StyleProp::Color, CssWide::Initial)]
    );
    // `inherit` on a property that doesn't inherit stays; on an inherited one it leaves nothing.
    let decls = [
        Style::Opacity(0.5),
        wide(StyleProp::Opacity, CssWide::Inherit),
        red(),
        wide(StyleProp::Color, CssWide::Inherit),
    ];
    let out = resolve(&decls, &vars, false);
    assert_eq!(
        out.decls.as_ref(),
        [wide(StyleProp::Opacity, CssWide::Inherit)]
    );
    // `unset`, `revert`, `revert-layer` leave nothing; a later declaration wins again.
    for k in [CssWide::Unset, CssWide::Revert, CssWide::RevertLayer] {
        let decls = [red(), wide(StyleProp::Color, k), Style::Opacity(0.5)];
        let out = resolve(&decls, &vars, false);
        assert_eq!(out.decls.as_ref(), [Style::Opacity(0.5)], "{k:?}");
        let decls = [wide(StyleProp::Color, k), red()];
        assert_eq!(resolve(&decls, &vars, false).decls.as_ref(), [red()]);
    }
    // Nothing to do: the list is borrowed as it is.
    let plain = [red(), Style::Opacity(0.5)];
    assert!(matches!(
        resolve(&plain, &vars, false).decls,
        std::borrow::Cow::Borrowed(_)
    ));
}

#[test]
fn platform_roles_stay_roles_unless_declared() {
    let decls = [pending(
        StyleProp::Color,
        "color",
        vec![var("--label", None)],
    )];
    let out = resolve(&decls, &Vars::new(), false);
    assert_eq!(
        out.decls.as_ref(),
        [Style::Color(Color::Role(ColorRole::Label))]
    );
    // Through a custom property too.
    let vars = compute(
        None,
        &[decl("--fg", vec![var("--label", None)])],
        &[],
        false,
    );
    assert_eq!(get(&vars, "--fg"), Some(vec![var("--label", None)]));
    let decls = [pending(StyleProp::Color, "color", vec![var("--fg", None)])];
    let out = resolve(&decls, &vars, false);
    assert_eq!(
        out.decls.as_ref(),
        [Style::Color(Color::Role(ColorRole::Label))]
    );
    // The author's `--label` wins over the role.
    let vars = compute(None, &[decl("--label", vec![hash("00ff00")])], &[], false);
    let decls = [pending(
        StyleProp::Color,
        "color",
        vec![var("--label", None)],
    )];
    let out = resolve(&decls, &vars, false);
    assert_eq!(out.decls.as_ref(), [Style::Color(rgba(0, 255, 0))]);
}

#[test]
fn a_substituted_comma_separates_function_arguments() {
    // `--stops: red, blue` read as all of a function's arguments: `linear-gradient(var(--stops))`
    // is `linear-gradient(red, blue)`, two arguments (Tailwind's gradients are built this way).
    let vars = compute(
        None,
        &[decl(
            "--stops",
            vec![ident("red"), Component::Comma, ident("blue")],
        )],
        &[],
        false,
    );
    let mut lookup = |n: &str| vars.value(n);
    let mut s = crate::subst::Subst::new(&mut lookup, None);
    let out = s
        .run(&[Component::Function(
            "f".into(),
            vec![vec![var("--stops", None)], vec![ident("green")]],
        )])
        .unwrap();
    assert_eq!(
        out,
        [Component::Function(
            "f".into(),
            vec![
                vec![ident("red")],
                vec![ident("blue")],
                vec![ident("green")]
            ]
        )]
    );
}

fn width(v: f32) -> Style {
    Style::Width(Dimension::Length(Length::px(v)))
}

#[test]
fn revert_goes_back_to_the_user_agent_origin() {
    use crate::{USER_AGENT, rollback};
    // UA, then two author groups.
    let ua = Style::Width(Dimension::Auto);
    let decls = [
        ua.clone(),
        width(10.0),
        width(20.0),
        Style::Wide(StyleProp::Width, CssWide::Revert),
    ];
    assert_eq!(&*rollback(&decls, &[USER_AGENT, 1, 2, 2]), &[ua]);
    // No user-agent value: unset.
    let decls = [
        width(10.0),
        Style::Wide(StyleProp::Width, CssWide::Revert),
        width(5.0),
    ];
    assert_eq!(
        &*rollback(&decls, &[1, 1, 1]),
        &[Style::Wide(StyleProp::Width, CssWide::Unset), width(5.0)]
    );
    // Nothing to do: borrowed as it is.
    let plain = [width(1.0)];
    assert!(matches!(
        rollback(&plain, &[1]),
        std::borrow::Cow::Borrowed(_)
    ));
}

#[test]
fn revert_layer_drops_its_own_and_later_layers() {
    use crate::rollback;
    let rl = Style::Wide(StyleProp::Width, CssWide::RevertLayer);
    // Layer 1 says 80, layer 2 says 120 then reverts: 80 stands.
    let decls = [
        width(80.0),
        width(120.0),
        rl.clone(),
        Style::Height(Dimension::Auto),
    ];
    assert_eq!(
        &*rollback(&decls, &[1, 2, 2, 2]),
        &[width(80.0), Style::Height(Dimension::Auto)]
    );
    // Alone in its group with nothing earlier: unset.
    assert_eq!(
        &*rollback(&[width(80.0), rl.clone()], &[3, 3]),
        &[Style::Wide(StyleProp::Width, CssWide::Unset)]
    );
    // `!important` in layer 1: a later layer's important declaration, earlier in cascade order,
    // goes too (Chrome); a later declaration in cascade order still wins.
    let decls = [width(60.0), width(30.0), rl.clone(), width(7.0)];
    assert_eq!(
        &*rollback(&decls, &[2, 1, 1, 0]),
        &[Style::Wide(StyleProp::Width, CssWide::Unset), width(7.0)]
    );
    // An unlayered `revert-layer` keeps the layers' declarations, not the unlayered ones.
    let decls = [width(30.0), width(20.0), rl.clone()];
    assert_eq!(&*rollback(&decls, &[1, 9, 9]), &[width(30.0)]);
    // Another property of the same group stays.
    let decls = [Style::Height(Dimension::Auto), rl];
    assert_eq!(
        &*rollback(&decls, &[2, 2]),
        &[
            Style::Height(Dimension::Auto),
            Style::Wide(StyleProp::Width, CssWide::Unset)
        ]
    );
}

#[test]
fn revert_layer_and_revert_on_custom_properties() {
    use crate::rollback_custom;
    let a = decl("--x", vec![px(1.0)]);
    let b = decl("--x", vec![px(2.0)]);
    let rl = decl("--x", vec![ident("revert-layer")]);
    let rv = decl("--x", vec![ident("revert")]);
    let y = decl("--y", vec![px(3.0)]);
    assert_eq!(rollback_custom(&[&a, &b, &rl, &y], &[1, 2, 2, 2]), [&a, &y]);
    assert_eq!(rollback_custom(&[&a, &y, &rv], &[1, 1, 2]), [&y]);
    // The values computed: --x from layer 1, --y as declared.
    let vars = compute(
        None,
        &rollback_custom(&[&a, &b, &rl, &y], &[1, 2, 2, 2]),
        &[],
        false,
    );
    assert_eq!(vars.value("--x"), Some(vec![px(1.0)].into()));
}

/// `@container style()` (CSS Contain 3 §5.2) against a container's computed custom properties.
#[test]
fn style_queries() {
    use crate::style_query_holds;
    let regs = [reg("--size", SyntaxType::Length, true, vec![px(0.0)])];
    let decls = [
        decl("--mode", vec![ident("dense")]),
        decl("--pair", vec![ident("a"), ident("b")]),
        decl("--ref", vec![var("--mode", None)]),
        decl("--size", vec![Component::Dimension(2.0, "em".into())]),
    ];
    let vars = compute(None, &decls, &regs, false);
    // `em` is the container's 10 pt.
    let len = |l: Length| match l.unit {
        css_schema::LengthUnit::Em => l.value * 10.0,
        _ => l.value,
    };
    let q = |name: &str, value: Option<Vec<Component>>| {
        style_query_holds(&vars, name, value.as_deref(), &regs, false, &len)
    };
    // Unregistered: tokens, a `var()` of the query substituted on the container.
    assert!(q("--mode", Some(vec![ident("dense")])));
    assert!(!q("--mode", Some(vec![ident("roomy")])));
    assert!(q("--pair", Some(vec![ident("a"), ident("b")])));
    assert!(!q("--pair", Some(vec![ident("a")])));
    assert!(q("--ref", Some(vec![ident("dense")])));
    assert!(q(
        "--pair",
        Some(vec![ident("a"), var("--b-part", Some(ident("b")))])
    ));
    assert!(q("--mode", Some(vec![var("--ref", None)])));
    // A query value whose `var()` has no value matches nothing.
    assert!(!q("--mode", Some(vec![var("--none", None)])));
    // Registered: computed values, `2em` = 20 pt.
    assert!(q("--size", Some(vec![px(20.0)])));
    assert!(q(
        "--size",
        Some(vec![Component::Function(
            "calc".into(),
            vec![vec![
                px(10.0),
                Component::Delim('*'),
                Component::Number(2.0)
            ]]
        )])
    ));
    assert!(!q("--size", Some(vec![px(21.0)])));
    assert!(!q("--size", Some(vec![ident("dense")])));
    // `style(--x)`: a value other than the initial one.
    assert!(q("--mode", None));
    assert!(!q("--none", None));
    assert!(q("--size", None));
    let initial = compute::<CustomDecl>(None, &[], &regs, false);
    assert!(!style_query_holds(
        &initial, "--size", None, &regs, false, &len
    ));
    // A property without a value matches no value.
    assert!(!q("--none", Some(vec![ident("dense")])));
}

#[test]
fn compute_clones_map_at_most_once() {
    use crate::vars::take_map_clones;

    let regs = [
        reg("--gap", SyntaxType::Length, false, vec![px(4.0)]),
        reg("--tint", SyntaxType::Color, true, vec![hash("ff0000")]),
    ];
    let root = compute::<CustomDecl>(None, &[], &regs, false);
    let mid = compute(
        Some(&root),
        &[
            decl("--gap", vec![px(10.0)]),
            decl("--tint", vec![hash("00ff00")]),
            decl("--keep", vec![px(1.0)]),
        ],
        &regs,
        false,
    );

    // Non-trivial reset (`--gap` differs from initial on `mid`) + own declarations:
    // at most one map clone is needed across the reset and own declarations.
    let _ = take_map_clones();
    let child = compute(
        Some(&mid),
        &[
            decl("--gap", vec![px(20.0)]),
            decl("--extra", vec![px(2.0)]),
            decl("--keep", vec![ident("initial")]),
        ],
        &regs,
        false,
    );
    assert_eq!(take_map_clones(), 1);
    assert_eq!(get(&child, "--gap"), Some(vec![px(20.0)]));
    assert_eq!(get(&child, "--tint"), Some(vec![hash("00ff00")]));
    assert_eq!(get(&child, "--extra"), Some(vec![px(2.0)]));
    assert_eq!(get(&child, "--keep"), None);
    // Parent map is unchanged.
    assert_eq!(get(&mid, "--gap"), Some(vec![px(10.0)]));
    assert_eq!(get(&mid, "--extra"), None);
    assert_eq!(get(&mid, "--keep"), Some(vec![px(1.0)]));

    // Own declarations that produce no net change over a shared `base`: 0 clones, shared `Rc`.
    let _ = take_map_clones();
    let unchanged = compute(
        Some(&root),
        &[
            decl("--tint", vec![hash("ff0000")]),
            decl("--gap", vec![ident("red")]), // invalid -> falls back to initial 4px
            decl("--absent", vec![ident("initial")]),
        ],
        &regs,
        false,
    );
    assert_eq!(take_map_clones(), 0);
    assert!(unchanged.ptr_eq(&root));
}

#[test]
fn resolve_matches_naive_retain_on_large_alternating_input() {
    // Reference implementation matching the original `retain`-based algorithm.
    fn naive_resolve(decls: &[Style], vars: &Vars, dark: bool) -> (Vec<Style>, Vec<StyleProp>) {
        let mut out: Vec<Style> = Vec::new();
        let mut invalid: Vec<StyleProp> = Vec::new();
        for d in decls {
            let p = d.prop();
            invalid.retain(|x| *x != p);
            match d {
                Style::Pending { prop, .. } => {
                    out.retain(|o| o.prop() != *prop);
                    let single = resolve(std::slice::from_ref(d), vars, dark);
                    out.extend(single.decls.iter().cloned());
                    invalid.extend(single.invalid);
                }
                Style::Wide(p, k) => {
                    out.retain(|o| o.prop() != *p);
                    if matches!(
                        (k, p.inherits()),
                        (CssWide::Initial, true) | (CssWide::Inherit, false)
                    ) {
                        out.push(d.clone());
                    }
                }
                other => out.push(other.clone()),
            }
        }
        (out, invalid)
    }

    let vars = compute(
        None,
        &[
            decl("--w", vec![px(12.0)]),
            decl("--bad", vec![ident("not-a-length")]),
            decl("--c", vec![hash("112233")]),
        ],
        &[],
        false,
    );
    let mut decls = Vec::with_capacity(3000);
    for i in 0..500u32 {
        decls.push(width(i as f32));
        decls.push(Style::Opacity((i % 10) as f32 / 10.0));
        decls.push(Style::Color(rgba((i % 256) as u8, 0, 0)));
        match i % 6 {
            0 => {
                decls.push(pending(StyleProp::Width, "width", vec![var("--w", None)]));
                decls.push(pending(StyleProp::Height, "height", vec![var("--bad", None)]));
            }
            1 => {
                decls.push(Style::Wide(StyleProp::Width, CssWide::Inherit));
                decls.push(Style::Wide(StyleProp::Color, CssWide::Initial));
                decls.push(Style::Wide(StyleProp::Opacity, CssWide::Unset));
            }
            2 => {
                decls.push(pending(StyleProp::Width, "width", vec![var("--bad", None)]));
                decls.push(pending(StyleProp::Color, "color", vec![var("--c", None)]));
            }
            3 => {
                decls.push(Style::Height(Dimension::Length(Length::px(i as f32))));
                decls.push(pending(StyleProp::Opacity, "opacity", vec![var("--bad", None)]));
            }
            4 => {
                decls.push(Style::Wide(StyleProp::Height, CssWide::Initial));
                decls.push(Style::Wide(StyleProp::Color, CssWide::Inherit));
                decls.push(pending(StyleProp::PaddingTop, "padding", vec![var("--w", None)]));
                decls.push(pending(StyleProp::PaddingLeft, "padding", vec![var("--w", None)]));
            }
            _ => {
                decls.push(Style::Wide(StyleProp::Unknown(900), CssWide::Inherit));
                decls.push(pending(StyleProp::Opacity, "opacity", vec![var("--bad", None)]));
                decls.push(pending(StyleProp::Height, "height", vec![var("--bad", None)]));
            }
        }
    }

    let got = resolve(&decls, &vars, false);
    let (expected_decls, expected_invalid) = naive_resolve(&decls, &vars, false);
    assert_eq!(got.decls.as_ref(), expected_decls.as_slice());
    assert_eq!(got.invalid, expected_invalid);
    assert!(!got.invalid.is_empty());
}

#[test]
fn build_cache_shares_rc_and_caches_invalid_without_rebuilding() {
    use std::rc::Rc;
    use crate::resolve::{build_cached, clear_built_cache, take_build_misses};

    clear_built_cache();
    let _ = take_build_misses();

    let first = build_cached("padding", vec![px(8.0), px(16.0)]);
    let second = build_cached("padding", vec![px(8.0), px(16.0)]);
    assert_eq!(take_build_misses(), 1);
    assert!(Rc::ptr_eq(first.as_ref().unwrap(), second.as_ref().unwrap()));

    let bad_first = build_cached("width", vec![ident("not-a-width")]);
    let bad_second = build_cached("width", vec![ident("not-a-width")]);
    assert!(bad_first.is_none() && bad_second.is_none());
    assert_eq!(take_build_misses(), 1);

    // Repeating an identical `Pending` across separate `resolve` calls hits the cache too.
    let vars = compute(
        None,
        &[decl("--p", vec![px(8.0), px(16.0)]), decl("--bad", vec![ident("not-a-width")])],
        &[],
        false,
    );
    let decls = [
        pending(StyleProp::PaddingTop, "padding", vec![var("--p", None)]),
        pending(StyleProp::Width, "width", vec![var("--bad", None)]),
    ];
    let out = resolve(&decls, &vars, false);
    assert_eq!(take_build_misses(), 0);
    assert_eq!(out.invalid, [StyleProp::Width]);
}

#[test]
fn registered_properties_compute_on_the_declaring_element() {
    use crate::{compute_with, style_query_holds};

    let regs = [
        reg("--gap", SyntaxType::Length, true, vec![px(0.0)]),
        reg("--turn", SyntaxType::Angle, true, vec![Component::Dimension(0.0, "deg".into())]),
        reg("--dur", SyntaxType::Time, true, vec![Component::Dimension(0.0, "ms".into())]),
        reg("--tint", SyntaxType::Color, true, vec![ident("red")]),
    ];
    let em_at = |em: f32| {
        move |l: Length| match l.unit {
            css_schema::LengthUnit::Em => l.value * em,
            _ => l.value,
        }
    };
    let parent_len = em_at(10.0);
    let child_len = em_at(20.0);

    let parent = compute_with(
        None,
        &[
            decl("--gap", vec![Component::Dimension(2.0, "em".into())]),
            decl("--raw", vec![Component::Dimension(2.0, "em".into())]),
            decl("--turn", vec![Component::Dimension(0.5, "turn".into())]),
            decl("--dur", vec![Component::Dimension(1.0, "s".into())]),
            decl("--tint", vec![ident("red")]),
        ],
        &regs,
        false,
        Some(&parent_len),
    );
    // Registered properties are canonicalized on the declaring element; unregistered stay raw.
    assert_eq!(get(&parent, "--gap"), Some(vec![px(20.0)]));
    assert_eq!(get(&parent, "--raw"), Some(vec![Component::Dimension(2.0, "em".into())]));
    assert_eq!(get(&parent, "--turn"), Some(vec![Component::Dimension(180.0, "deg".into())]));
    assert_eq!(get(&parent, "--dur"), Some(vec![Component::Dimension(1000.0, "ms".into())]));
    assert_eq!(get(&parent, "--tint"), Some(vec![hash("ff0000ff")]));
    // Canonicalized `--tint: red` (`#ff0000ff`) is still recognized as holding its initial value.
    assert!(!style_query_holds(&parent, "--tint", None, &regs, false, &parent_len));

    // A child with a different `em` inherits `--gap` as `20px` (not `2em` → `40px`).
    let child = compute_with::<CustomDecl>(Some(&parent), &[], &regs, false, Some(&child_len));
    assert!(child.ptr_eq(&parent));
    assert_eq!(get(&child, "--gap"), Some(vec![px(20.0)]));
}

#[test]
fn registered_length_with_env_is_not_folded_to_zero() {
    use crate::compute_with;

    let regs = [reg("--top", SyntaxType::Length, true, vec![px(0.0)])];
    let env_call = Component::Function(
        "env".into(),
        vec![vec![ident("safe-area-inset-top")]],
    );
    let len = |l: Length| l.value;
    let computed = compute_with(
        None,
        &[decl("--top", vec![env_call.clone()])],
        &regs,
        false,
        Some(&len),
    );
    assert_eq!(get(&computed, "--top"), Some(vec![env_call]));
}

#[test]
fn raw_relative_length_is_not_confused_with_px_initial() {
    let regs = [reg("--gap", SyntaxType::Length, false, vec![px(2.0)])];
    let root = compute::<CustomDecl>(None, &[], &regs, false);
    // Without a length resolver (`compute`), `--gap: 2em` stays raw and must NOT be treated as
    // equal to `2px`, so an `inherits: false` child resets it to `2px`.
    let parent = compute(
        Some(&root),
        &[decl("--gap", vec![Component::Dimension(2.0, "em".into())])],
        &regs,
        false,
    );
    let child = compute::<CustomDecl>(Some(&parent), &[], &regs, false);
    assert!(!child.ptr_eq(&parent));
    assert_eq!(get(&child, "--gap"), Some(vec![px(2.0)]));
}

#[test]
fn small_and_large_resolve_paths_are_equivalent() {
    let vars = compute(
        None,
        &[
            decl("--a", vec![px(12.0)]),
            decl("--bad", vec![ident("nope")]),
            decl("--b", vec![var("--a", None)]),
        ],
        &[],
        false,
    );
    let base_decls = vec![
        Style::Opacity(0.5),
        pending(StyleProp::Width, "width", vec![var("--bad", None)]),
        pending(StyleProp::Height, "height", vec![var("--bad", None)]),
        pending(StyleProp::Width, "width", vec![var("--b", None)]),
        Style::Wide(StyleProp::Opacity, CssWide::Unset),
        Style::Wide(StyleProp::Color, CssWide::Initial),
        Style::Wide(StyleProp::BackgroundColor, CssWide::Inherit),
    ];
    assert!(base_decls.len() <= 16);
    let small = resolve(&base_decls, &vars, false);

    // Pad with 16 unrelated declarations so `decls.len() > 16` takes the `PropHead` path.
    let mut padded = Vec::with_capacity(base_decls.len() + 16);
    for i in 0..16 {
        padded.push(Style::ZIndex(Some(i)));
    }
    padded.extend(base_decls.iter().cloned());
    let large = resolve(&padded, &vars, false);

    assert_eq!(&large.decls[16..], small.decls.as_ref());
    assert_eq!(large.invalid, small.invalid);
    assert_eq!(large.reads_vars, small.reads_vars);
    assert_eq!(large.reads_scheme, small.reads_scheme);
    assert_eq!(small.invalid, [StyleProp::Height]);
}

#[test]
fn small_and_large_vars_compute_paths_are_equivalent() {
    let mut decls_small = vec![
        decl("--a", vec![px(4.0)]),
        decl("--b", vec![var("--a", None)]),
        decl("--a", vec![px(8.0)]),
        decl("--cyc1", vec![var("--cyc2", None)]),
        decl("--cyc2", vec![var("--cyc1", None)]),
    ];
    let small = compute(None, &decls_small, &[], false);
    assert_eq!(get(&small, "--a"), Some(vec![px(8.0)]));
    assert_eq!(get(&small, "--b"), Some(vec![px(8.0)]));
    assert_eq!(get(&small, "--cyc1"), None);
    assert_eq!(get(&small, "--cyc2"), None);

    // Force `Large` (> 8 declarations) with extra unrelated variables and verify identical values.
    for i in 0..6 {
        decls_small.push(decl(&format!("--extra-{i}"), vec![px(i as f32)]));
    }
    let large = compute(None, &decls_small, &[], false);
    assert_eq!(get(&large, "--a"), get(&small, "--a"));
    assert_eq!(get(&large, "--b"), get(&small, "--b"));
    assert_eq!(get(&large, "--cyc1"), get(&small, "--cyc1"));
    assert_eq!(get(&large, "--cyc2"), get(&small, "--cyc2"));
}

#[test]
fn host_filter_keeps_previous_winners_and_invalid_values_after_substitution() {
    let vars = compute(None, &[
        decl("--tone", vec![light_dark(ident("red"), ident("blue"))]),
        decl("--cycle", vec![var("--cycle", None)]),
        decl("--bad", vec![px(1.)]),
    ], &[], false);
    let color_var = |name| pending(StyleProp::Color, "color", vec![var(name, None)]);
    let green = Style::Color(rgba(0, 128, 0));
    let red = Style::Color(rgba(255, 0, 0));
    for count in [0, 18] {
        for invalid in [None, Some("--bad"), Some("--missing"), Some("--cycle")] {
            let mut decls = vec![Style::Opacity(0.5); count];
            decls.push(green.clone());
            decls.extend(invalid.map(color_var));
            decls.push(color_var("--tone"));
            let filtered = crate::resolve_with_dir_filtered(&decls, &vars, false, false, |_, _, styles| {
                styles != [red.clone()]
            });
            assert!(filtered.reads_vars && filtered.reads_scheme);
            if invalid.is_some() {
                assert_eq!(filtered.invalid, [StyleProp::Color]);
                assert_eq!(filtered.decls.len(), count);
            } else {
                assert_eq!(filtered.decls.last(), Some(&green));
                assert!(filtered.invalid.is_empty());
            }
            // The cache contains grammar results only, independent of host policy.
            assert_eq!(resolve(&decls, &vars, false).decls.last(), Some(&red));
        }
    }
}
