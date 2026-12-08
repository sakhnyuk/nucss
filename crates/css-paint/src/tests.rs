//! Tests of the computed visual styles and of their encoding: CSS in, the values the host gets
//! out, on a tree of nodes built by hand. `colors.rs` has a unit test of its own.

use std::sync::Arc;

use css_schema::catalog::component;
use css_schema::{
    ColorRole, ColorSpace, FontGeneric, HueMethod, LineStyle, Material, StyleProp, TextAlign,
    TextStyle,
};

use crate::value::{
    ChannelFn, ChannelOp, ColorFrom, ColorMix, ColorModel, ColorSet, ColorValue, Family, Filter,
    HostColor, Layer, LayerImage, LengthValue, PathCmd, PathValue, Shadow, Stop, Transform3Fn,
    TransformFn, TransformValue,
};
use crate::*;

const RF: f32 = 16.0;

/// `style="…"` as the engine gives it to [`compute`]: compiled by `css-compiler`, `var()`
/// substituted by `css-vars` (an undeclared role stays a role).
fn css(text: &str) -> Vec<css_schema::Style> {
    let (decls, customs) = match css_compiler::parse_inline_all(text, component::BOX) {
        Ok(d) => d,
        Err(e) => panic!("{text}: {e:?}"),
    };
    let vars = css_vars::compute(None, &customs, &[], false);
    css_vars::resolve(&decls, &vars, false).decls.into_owned()
}

/// The lens of a node, as layout makes it: its font size from its declarations and its
/// parent's.
fn lens_of(decls: &[css_schema::Style], parent: &css_values::Lens) -> css_values::Lens {
    let em = css_values::font_size(decls, parent, &|_| None).unwrap_or(parent.em);
    parent.with_em(em)
}

/// A tree of nodes, each computed as the engine would, parent before child.
struct Node {
    styles: Vec<(StyleProp, StyleValue)>,
    inherited: Inherited,
    lens: css_values::Lens,
}

fn root() -> Node {
    Node {
        styles: Vec::new(),
        inherited: Inherited::root(RF),
        lens: css_values::Lens::rf(RF),
    }
}

impl Node {
    fn child(&self, kind: NodeKind, text: &str) -> Node {
        let decls = css(text);
        let lens = lens_of(&decls, &self.lens);
        let (styles, inherited) = compute(kind, &decls, &self.inherited, &PaintEnv { lens });
        Node {
            styles,
            inherited,
            lens,
        }
    }

    fn get(&self, p: StyleProp) -> StyleValue {
        get(&self.styles, p)
    }
}

fn get(styles: &[(StyleProp, StyleValue)], p: StyleProp) -> StyleValue {
    styles
        .iter()
        .find(|(q, _)| *q == p)
        .map_or(StyleValue::Null, |(_, v)| v.clone())
}

fn boxed(text: &str) -> Node {
    root().child(NodeKind::Box, text)
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> StyleValue {
    StyleValue::Rgba { r, g, b, a }
}

fn host(r: u8, g: u8, b: u8, a: u8) -> HostColor {
    HostColor::Rgba { r, g, b, a }
}

const RED: HostColor = HostColor::Rgba {
    r: 255,
    g: 0,
    b: 0,
    a: 255,
};

fn env(lens: css_values::Lens) -> PaintEnv {
    PaintEnv { lens }
}

/// The boxes of a laid out node of `w × h`, no border, padding or margin.
fn geom(w: f32, h: f32) -> Geom {
    Geom {
        size: (w, h),
        border: [0.0; 4],
        padding: [0.0; 4],
        margin: [0.0; 4],
        clips: false,
        scale: 3.0,
    }
}

/// The used radii of `text` in a box of `w × h`, printed `h/v` per corner.
fn radii(text: &str, w: f32, h: f32) -> Vec<String> {
    let decls = css(text);
    let lens = lens_of(&decls, &css_values::Lens::rf(RF));
    let names = ["top-left", "top-right", "bottom-right", "bottom-left"];
    radii_for_size(&decls, &Inherited::root(RF), &env(lens), (w, h))
        .iter()
        .zip(names)
        .filter_map(|((_, v), name)| {
            Some(match v.as_ref()? {
                StyleValue::Number(n) => format!("{name}-radius={n}"),
                StyleValue::Pair(a, b) => format!("{name}-radius={a}/{b}"),
                v => panic!("{v:?}"),
            })
        })
        .collect()
}

fn all(value: &str) -> Vec<String> {
    ["top-left", "top-right", "bottom-right", "bottom-left"]
        .iter()
        .map(|c| format!("{c}-radius={value}"))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Colors

#[test]
fn background_color_and_opacity() {
    let n = boxed("background-color: #ff000080; opacity: 0.5");
    assert_eq!(
        n.styles,
        [
            (StyleProp::BackgroundColor, rgba(255, 0, 0, 128)),
            (StyleProp::Opacity, StyleValue::Number(0.5)),
        ]
    );
    // Out of range: clamped.
    assert_eq!(
        boxed("opacity: 2").get(StyleProp::Opacity),
        StyleValue::Number(1.0)
    );
}

#[test]
fn nothing_declared_is_nothing_sent() {
    let b = boxed("");
    assert!(b.styles.is_empty());
    let t = b.child(NodeKind::Text, "");
    assert!(t.styles.is_empty(), "{:?}", t.styles);
}

#[test]
fn an_undeclared_role_variable_is_a_role() {
    let n = boxed("background-color: var(--label)");
    assert_eq!(
        n.get(StyleProp::BackgroundColor),
        StyleValue::ColorRole(ColorRole::Label)
    );
    // An author's property is substituted (a role's name an author declares is one too: the engine's tests).
    let n = boxed("--brand: #00ff00; background-color: var(--brand)");
    assert_eq!(n.get(StyleProp::BackgroundColor), rgba(0, 255, 0, 255));
}

/// A mix of known colors is one color; a mix that holds a role goes to the host, which knows the
/// role's color.
#[test]
fn color_mix_of_known_colors_is_computed_and_of_a_role_goes_to_the_host() {
    let n = boxed("background-color: color-mix(in srgb, red 50%, white)");
    assert_eq!(n.get(StyleProp::BackgroundColor), rgba(255, 128, 128, 255));
    let n = boxed("background-color: color-mix(in oklab, var(--accent) 30%, white)");
    let StyleValue::Mix(m) = n.get(StyleProp::BackgroundColor) else {
        panic!("{:?}", n.styles)
    };
    assert_eq!(m.space, ColorSpace::Oklab);
    assert_eq!(m.a, HostColor::Role(ColorRole::Accent));
    assert_eq!(m.b, host(255, 255, 255, 255));
    assert!((m.share - 0.7).abs() < 1e-6, "{}", m.share);
    assert_eq!(m.alpha, 1.0);
}

#[test]
fn currentcolor_in_a_mix_is_the_node_s_color() {
    let n = boxed("color: red; border: 2px solid color-mix(in srgb, currentcolor 50%, white)");
    assert_eq!(n.get(StyleProp::BorderTopColor), rgba(255, 128, 128, 255));
    // Of a role: the host mixes.
    let n = boxed(
        "color: var(--secondary-label); background-color: color-mix(in srgb, currentcolor, transparent)",
    );
    let StyleValue::Mix(m) = n.get(StyleProp::BackgroundColor) else {
        panic!("{:?}", n.styles)
    };
    assert_eq!(m.a, HostColor::Role(ColorRole::SecondaryLabel));
}

#[test]
fn a_wide_gamut_color_is_display_p3() {
    let n = boxed("background-color: color(display-p3 1 0 0)");
    let StyleValue::P3(v) = n.get(StyleProp::BackgroundColor) else {
        panic!("{:?}", n.styles)
    };
    assert!(
        (v[0] - 1.0).abs() < 1e-4 && v[1].abs() < 1e-4 && v[3] == 1.0,
        "{v:?}"
    );
    // One inside sRGB stays `Rgba`.
    let n = boxed("background-color: color(display-p3 1 1 1)");
    assert_eq!(n.get(StyleProp::BackgroundColor), rgba(255, 255, 255, 255));
}

#[test]
fn a_relative_color_of_a_role_goes_to_the_host() {
    let n = boxed("background-color: rgb(from var(--accent) r g b / 50%)");
    let StyleValue::From(f) = n.get(StyleProp::BackgroundColor) else {
        panic!("{:?}", n.styles)
    };
    assert_eq!(f.origin, HostColor::Role(ColorRole::Accent));
    assert_eq!(f.model, ColorModel::Rgb);
}

#[test]
fn currentcolor_is_the_node_s_color_and_the_label_color_without_one() {
    let n =
        boxed("color: blue; border: 1px solid currentcolor; box-shadow: 0 1px 2px currentcolor");
    // A box takes no `color` of its own: it is resolved into what reads it.
    assert_eq!(n.get(StyleProp::Color), StyleValue::Null);
    assert_eq!(n.get(StyleProp::BorderLeftColor), rgba(0, 0, 255, 255));
    let StyleValue::Shadows(s) = n.get(StyleProp::BoxShadow) else {
        panic!()
    };
    assert_eq!(s[0].color, ColorValue::Color(host(0, 0, 255, 255)));
    // A border without a color is `currentcolor`; with no color declared above, the label's.
    let n = boxed("border: 1px solid");
    assert_eq!(
        n.get(StyleProp::BorderTopColor),
        StyleValue::ColorRole(ColorRole::Label)
    );
    // `color: currentcolor` is the inherited color.
    let t = boxed("color: green")
        .child(NodeKind::Box, "")
        .child(NodeKind::Text, "color: currentcolor");
    assert_eq!(t.get(StyleProp::Color), rgba(0, 128, 0, 255));
}

#[test]
fn color_inherits_to_a_text_and_not_to_a_box() {
    let card = boxed("color: red; font-size: 20px; font-weight: 600; text-align: center");
    assert!(card.styles.is_empty(), "{:?}", card.styles);
    let inner = card.child(NodeKind::Box, "background-color: white");
    assert_eq!(
        inner.styles,
        [(StyleProp::BackgroundColor, rgba(255, 255, 255, 255))]
    );
    let label = inner.child(NodeKind::Text, "");
    assert_eq!(
        label.styles,
        [
            (StyleProp::Color, rgba(255, 0, 0, 255)),
            (StyleProp::FontSize, StyleValue::Number(20.0)),
            (StyleProp::FontWeight, StyleValue::Number(600.0)),
            (
                StyleProp::TextAlign,
                StyleValue::Keyword(TextAlign::Center.code())
            ),
        ]
    );
    // A text's own declaration wins.
    let label = inner.child(NodeKind::Text, "color: var(--label)");
    assert_eq!(
        label.get(StyleProp::Color),
        StyleValue::ColorRole(ColorRole::Label)
    );
}

#[test]
fn initial_on_an_inherited_property_is_the_root_s() {
    let t = boxed("color: red; font-size: 30px").child(
        NodeKind::Text,
        "color: initial; font-size: initial; line-height: 2; line-height: initial",
    );
    assert_eq!(t.get(StyleProp::Color), ROOT_COLOR);
    assert_eq!(
        t.get(StyleProp::FontSize),
        StyleValue::TextStyle(TextStyle::Body)
    );
    assert_eq!(t.get(StyleProp::LineHeight), StyleValue::Null);
}

#[test]
fn inherit_on_a_property_that_does_not_inherit_is_the_parent_s() {
    let parent = boxed("font-size: 10px; background-color: red; border-top-left-radius: 2em");
    let child = parent.child(
        NodeKind::Box,
        "font-size: 40px; background-color: inherit; border-top-left-radius: inherit; opacity: inherit",
    );
    assert_eq!(child.get(StyleProp::BackgroundColor), rgba(255, 0, 0, 255));
    // The parent's computed value: its `2em` of its own 10 px.
    let decls = css("font-size: 40px; border-top-left-radius: inherit");
    let lens = lens_of(&decls, &parent.lens);
    let r = radii_for_size(&decls, &parent.inherited, &env(lens), (100.0, 100.0));
    assert_eq!(r[0].1, Some(StyleValue::Number(20.0)));
    // Nothing to inherit: the initial value.
    assert_eq!(child.get(StyleProp::Opacity), StyleValue::Null);
    // A grandchild's `inherit` of what its parent inherited.
    let grand = child.child(NodeKind::Box, "background-color: inherit");
    assert_eq!(grand.get(StyleProp::BackgroundColor), rgba(255, 0, 0, 255));
    // A change of a declaration that doesn't inherit changes what children inherit.
    assert_ne!(
        boxed("background-color: red").inherited,
        boxed("background-color: blue").inherited
    );
    assert_eq!(boxed("color: red").inherited, boxed("color: red").inherited);
}

// ---------------------------------------------------------------------------------------------
// Borders and radii

/// A border width without a style draws nothing (and takes no space: layout's side).
#[test]
fn a_width_without_a_style_draws_nothing() {
    let b0 = boxed("border-width: 4px; border-color: red");
    assert_eq!(b0.get(StyleProp::BorderTopWidth), StyleValue::Null);
    assert_eq!(b0.get(StyleProp::BorderTopColor), StyleValue::Null);
    let b1 = boxed("border: 4px solid red");
    assert_eq!(b1.get(StyleProp::BorderTopWidth), StyleValue::Number(4.0));
    // `solid` is the host's own: not sent.
    assert_eq!(b1.get(StyleProp::BorderTopStyle), StyleValue::Null);
    // A style without a width: `medium`.
    let b2 = boxed("border-style: solid");
    assert_eq!(b2.get(StyleProp::BorderLeftWidth), StyleValue::Number(3.0));
}

#[test]
fn each_side_has_its_style() {
    let n = boxed(
        "border: 2px dashed var(--separator); border-left-style: double; border-bottom: none",
    );
    let kw = |s: LineStyle| StyleValue::Keyword(s.code());
    assert_eq!(n.get(StyleProp::BorderTopStyle), kw(LineStyle::Dashed));
    assert_eq!(n.get(StyleProp::BorderLeftStyle), kw(LineStyle::Double));
    assert_eq!(n.get(StyleProp::BorderBottomWidth), StyleValue::Null);
    assert_eq!(n.get(StyleProp::BorderBottomStyle), StyleValue::Null);
    assert_eq!(
        n.get(StyleProp::BorderTopColor),
        StyleValue::ColorRole(ColorRole::Separator)
    );
}

#[test]
fn border_widths_and_colors_per_side() {
    let n = boxed(
        "border-top: 1px solid red; border-right: 2px solid green; border-bottom: 3px dotted blue; \
         border-left: 0 solid black",
    );
    assert_eq!(
        n.styles,
        [
            (StyleProp::BorderTopWidth, StyleValue::Number(1.0)),
            (StyleProp::BorderRightWidth, StyleValue::Number(2.0)),
            (StyleProp::BorderBottomWidth, StyleValue::Number(3.0)),
            (StyleProp::BorderTopColor, rgba(255, 0, 0, 255)),
            (StyleProp::BorderRightColor, rgba(0, 128, 0, 255)),
            (StyleProp::BorderBottomColor, rgba(0, 0, 255, 255)),
            (
                StyleProp::BorderBottomStyle,
                StyleValue::Keyword(LineStyle::Dotted.code())
            ),
        ]
    );
}

#[test]
fn a_percentage_radius_is_of_the_width_and_of_the_height() {
    assert_eq!(radii("border-radius: 50%", 80.0, 80.0), all("40"));
    assert_eq!(radii("border-radius: 50%", 100.0, 60.0), all("50/30"));
    assert_eq!(
        radii("border-top-left-radius: 20% 50%", 100.0, 60.0),
        ["top-left-radius=20/30"]
    );
    // Before layout a radius is left out: the host gets it with the size.
    assert_eq!(boxed("border-radius: 8px").styles, []);
    assert_eq!(box_needs(&css("border-radius: 8px")), BoxNeeds::Radii);
}

#[test]
fn radii_that_do_not_fit_are_scaled_as_css_scales_them() {
    assert_eq!(radii("border-radius: 9999px", 100.0, 40.0), all("20"));
    assert_eq!(radii("border-radius: 12px", 100.0, 40.0), all("12"));
    assert_eq!(
        radii("border-radius: 80px 20px 0 0", 100.0, 40.0),
        [
            "top-left-radius=40",
            "top-right-radius=10",
            "bottom-right-radius=0",
            "bottom-left-radius=0"
        ]
    );
    assert_eq!(
        radii("border-radius: 30px / 60px", 40.0, 100.0),
        all("20/40")
    );
}

/// A box whose size changes gets its radii again.
#[test]
fn radii_follow_the_size() {
    assert_eq!(radii("border-radius: 10% / 50%", 390.0, 40.0), all("39/20"));
    assert_eq!(radii("border-radius: 10% / 50%", 500.0, 40.0), all("50/20"));
}

#[test]
fn radii_in_the_box_are_the_used_ones() {
    let decls = css("border-radius: 50% / 10px; border: 1px solid red");
    let lens = css_values::Lens::rf(RF);
    let paint = Paint {
        geom: geom(200.0, 100.0),
        images: &[],
    };
    let (styles, _) = compute_in_box(
        NodeKind::Box,
        &decls,
        &Inherited::root(RF),
        &env(lens),
        &paint,
    );
    for p in [
        StyleProp::BorderTopLeftRadius,
        StyleProp::BorderBottomLeftRadius,
    ] {
        assert_eq!(get(&styles, p), StyleValue::Pair(100.0, 10.0));
    }
}

/// Where only the radii follow the box, putting the used radii into the list computed before
/// layout gives exactly what computing everything in the box gives (the engine's path after a
/// layout, `with_radii_for_size`).
#[test]
fn radii_put_into_the_list_before_layout_equal_everything_in_the_box() {
    let texts = [
        "border-radius: 12px; background-color: #f0f0f3",
        "border-radius: 50%",
        "border-radius: 10% / 50%",
        "border-radius: 100px; border: 2px solid red",
        "border-top-left-radius: 30px 10px; border-radius: 4px; border-bottom-right-radius: 40%",
        "color: red; border: 1px solid; border-radius: 1em; opacity: 0.5",
        "border-radius: calc(50% - 4px); box-shadow: 0 1px 2px black",
        "border-top-right-radius: 7px",
    ];
    let sizes = [(200.0, 100.0), (40.0, 40.0), (10.0, 300.0), (0.0, 0.0), (390.0, 66.5)];
    for text in texts {
        let decls = css(text);
        assert_eq!(box_needs(&decls), BoxNeeds::Radii, "{text}");
        let parent = Inherited::root(RF);
        let lens = lens_of(&decls, &css_values::Lens::rf(RF));
        for kind in [NodeKind::Box, NodeKind::Text] {
            let (before, _) = compute(kind, &decls, &parent, &env(lens));
            for (w, h) in sizes {
                let paint = Paint { geom: geom(w, h), images: &[] };
                let (all, _) = compute_in_box(kind, &decls, &parent, &env(lens), &paint);
                let fast = with_radii_for_size(&before, &decls, &parent, &env(lens), (w, h));
                assert_eq!(fast, all, "{text} in {w} x {h}");
            }
        }
    }
}

/// An outline's styles, and the platform's focus ring keeping its color.
#[test]
fn an_outline() {
    let n = boxed("color: red; outline: 2px solid; outline-offset: 3px");
    assert_eq!(n.get(StyleProp::OutlineWidth), StyleValue::Number(2.0));
    assert_eq!(n.get(StyleProp::OutlineColor), rgba(255, 0, 0, 255));
    assert_eq!(n.get(StyleProp::OutlineOffset), StyleValue::Number(3.0));
    // No style: no outline.
    assert_eq!(boxed("outline-width: 4px").styles, []);
    // A style and no width: nothing is drawn, and the outline is still told with its style and
    // its color, for a width that animates from there.
    let n = boxed("color: red; outline: 0px solid");
    assert_eq!(n.get(StyleProp::OutlineWidth), StyleValue::Number(0.0));
    assert_eq!(
        n.get(StyleProp::OutlineStyle),
        StyleValue::Keyword(LineStyle::Solid.code())
    );
    assert_eq!(n.get(StyleProp::OutlineColor), rgba(255, 0, 0, 255));
    // `auto` is the platform's ring, with its own color.
    let n = boxed("outline: auto");
    assert_eq!(n.get(StyleProp::OutlineColor), StyleValue::Null);
    assert_eq!(
        n.get(StyleProp::OutlineStyle),
        StyleValue::Keyword(LineStyle::Auto.code())
    );
}

// ---------------------------------------------------------------------------------------------
// Shadows, filters, transforms

#[test]
fn many_shadows_and_expressions() {
    let many = (1..=20)
        .map(|i| format!("0 {i}px {i}px rgb(0 0 0 / 0.05)"))
        .collect::<Vec<_>>()
        .join(", ");
    let StyleValue::Shadows(s) = boxed(&format!("box-shadow: {many}")).get(StyleProp::BoxShadow)
    else {
        panic!()
    };
    assert_eq!(s.len(), 20);
    assert_eq!((s[19].y, s[19].blur), (20.0, 20.0));
    let n = boxed("box-shadow: 0 2px calc(1rem + 2px) red, inset 0 0 0 calc(2px * 2) blue");
    let StyleValue::Shadows(s) = n.get(StyleProp::BoxShadow) else {
        panic!()
    };
    assert_eq!(s[0].blur, 18.0, "1rem is 16 pt");
    assert!(s[1].inset && s[1].spread == 4.0);
}

#[test]
fn a_box_shadow_list() {
    let n = boxed("box-shadow: 0 2px 8px -1px rgb(0 0 0 / 20%), inset 1px 1px var(--separator)");
    assert_eq!(
        n.get(StyleProp::BoxShadow),
        StyleValue::Shadows(Arc::from([
            Shadow {
                x: 0.0,
                y: 2.0,
                blur: 8.0,
                spread: -1.0,
                inset: false,
                color: ColorValue::Color(host(0, 0, 0, 51)),
            },
            Shadow {
                x: 1.0,
                y: 1.0,
                blur: 0.0,
                spread: 0.0,
                inset: true,
                color: ColorValue::Color(HostColor::Role(ColorRole::Separator)),
            },
        ]))
    );
    // `none` sends nothing.
    assert_eq!(boxed("box-shadow: none").styles, []);
}

#[test]
fn text_shadow_inherits_with_each_element_s_color() {
    let card = boxed("text-shadow: 0 1px 2px currentcolor, 1px 1px var(--separator); color: red");
    let shadows = |n: &Node| match n.get(StyleProp::TextShadow) {
        StyleValue::Shadows(s) => s.to_vec(),
        StyleValue::Null => Vec::new(),
        v => panic!("{v:?}"),
    };
    let a = shadows(&card.child(NodeKind::Text, ""));
    assert_eq!(a.len(), 2);
    assert_eq!((a[0].y, a[0].blur, a[0].spread), (1.0, 2.0, 0.0));
    assert_eq!(a[0].color, ColorValue::Color(RED));
    assert_eq!(
        a[1].color,
        ColorValue::Color(HostColor::Role(ColorRole::Separator))
    );
    // `currentcolor` is the color of the element that draws it.
    assert_eq!(
        shadows(&card.child(NodeKind::Text, "color: blue"))[0].color,
        ColorValue::Color(host(0, 0, 255, 255))
    );
    assert!(shadows(&card.child(NodeKind::Text, "text-shadow: none")).is_empty());
    // A box takes no text shadow of its own.
    assert_eq!(card.get(StyleProp::TextShadow), StyleValue::Null);
}

#[test]
fn every_filter_function_reaches_the_host() {
    let n = boxed(
        "color: red; filter: blur(4px) brightness(1.2) contrast(2) grayscale(50%) \
         hue-rotate(0.25turn) invert() opacity(0.5) saturate(200%) sepia(1.5) \
         drop-shadow(0 2px 6px rgb(0 0 0 / 0.3)) drop-shadow(1px 1px)",
    );
    let StyleValue::Filters(f) = n.get(StyleProp::Filter) else {
        panic!("{:?}", n.styles)
    };
    assert_eq!(
        f.to_vec(),
        [
            Filter::Blur(4.0),
            Filter::Brightness(1.2),
            Filter::Contrast(2.0),
            Filter::Grayscale(0.5),
            Filter::HueRotate(90.0),
            Filter::Invert(1.0),
            Filter::Opacity(0.5),
            Filter::Saturate(2.0),
            // An amount CSS clamps at 1.
            Filter::Sepia(1.0),
            Filter::DropShadow {
                x: 0.0,
                y: 2.0,
                blur: 6.0,
                color: ColorValue::Color(host(0, 0, 0, 77)),
            },
            // Twice, and without a color: the node's `color`.
            Filter::DropShadow {
                x: 1.0,
                y: 1.0,
                blur: 0.0,
                color: ColorValue::Color(RED),
            },
        ]
    );
    assert_eq!(
        boxed("filter: none").get(StyleProp::Filter),
        StyleValue::Null
    );
}

#[test]
fn a_transform_before_and_after_layout() {
    let n = boxed("transform: translate(10px, 20px) rotate(45deg) scale(2)");
    assert_eq!(
        n.get(StyleProp::Transform),
        StyleValue::Transform3(Arc::from([
            Transform3Fn::Translate(10.0, 20.0, 0.0),
            Transform3Fn::Rotate(0.0, 0.0, 1.0, 45.0),
            Transform3Fn::Scale(2.0, 2.0, 1.0),
        ]))
    );
    assert_eq!(box_needs(&css("transform: rotate(1deg)")), BoxNeeds::All);
    // A percentage is of the box: left out before layout, resolved in it.
    let decls = css("transform: translate(50%, -50%); transform-origin: top left");
    let lens = css_values::Lens::rf(RF);
    let (before, _) = compute(NodeKind::Box, &decls, &Inherited::root(RF), &env(lens));
    assert_eq!(before, []);
    let paint = Paint {
        geom: geom(200.0, 100.0),
        images: &[],
    };
    let (after, _) = compute_in_box(
        NodeKind::Box,
        &decls,
        &Inherited::root(RF),
        &env(lens),
        &paint,
    );
    assert_eq!(
        get(&after, StyleProp::Transform),
        StyleValue::Transform3(Arc::from([Transform3Fn::Translate(100.0, -50.0, 0.0)]))
    );
    assert_eq!(
        get(&after, StyleProp::TransformOrigin),
        StyleValue::Numbers(Arc::from([0.0, 0.0, 0.0]))
    );
}

#[test]
fn a_background_clipped_to_the_padding_box_is_a_layer_after_layout() {
    let decls = css("background-color: red; background-clip: padding-box; border: 2px solid");
    let lens = css_values::Lens::rf(RF);
    let (before, _) = compute(NodeKind::Box, &decls, &Inherited::root(RF), &env(lens));
    assert_eq!(get(&before, StyleProp::BackgroundColor), StyleValue::Null);
    let mut g = geom(100.0, 50.0);
    g.border = [2.0; 4];
    let (after, _) = compute_in_box(
        NodeKind::Box,
        &decls,
        &Inherited::root(RF),
        &env(lens),
        &Paint {
            geom: g,
            images: &[],
        },
    );
    let StyleValue::Layers(l) = get(&after, StyleProp::BackgroundImage) else {
        panic!("{after:?}")
    };
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].tile, [2.0, 2.0, 96.0, 46.0]);
    assert_eq!(l[0].clip, Layer::CLIP_PADDING);
    assert_eq!(l[0].stops[0].color, ColorValue::Color(RED));
}

/// An image layer: the file's intrinsic size or ratio sizes the tile (CSS Backgrounds 3 §3.9, CSS
/// Images 3 §5.3), the layer names its index in the table. The kit's icon: `mask: url(check.svg)
/// center / contain no-repeat` on a 16 × 16 box, the SVG 24 × 24.
#[test]
fn image_layers_are_sized_by_the_file() {
    let images = [
        css_schema::ImageInfo { path: "src/icons/check.svg".into(), scale: 1.0, width: 24.0, height: 24.0, ratio: 0.0 },
        css_schema::ImageInfo { path: "src/wide.svg".into(), scale: 1.0, width: 0.0, height: 0.0, ratio: 2.0 },
        css_schema::ImageInfo { path: "src/none.svg".into(), scale: 1.0, width: 0.0, height: 0.0, ratio: 0.0 },
    ];
    let lens = css_values::Lens::rf(RF);
    let layers = |text: &str, w: f32, h: f32, prop: StyleProp| {
        let decls = css(text);
        let (after, _) = compute_in_box(
            NodeKind::Box,
            &decls,
            &Inherited::root(RF),
            &env(lens),
            &Paint { geom: geom(w, h), images: &images },
        );
        match get(&after, prop) {
            StyleValue::Layers(l) => l.iter().map(|l| (l.image.clone(), l.tile)).collect::<Vec<_>>(),
            other => panic!("{text}: {other:?}"),
        }
    };
    let icon = layers(
        "background-color: red; mask: url(\"src/icons/check.svg\") center / contain no-repeat",
        16.0,
        16.0,
        StyleProp::MaskImage,
    );
    assert_eq!(icon, [(LayerImage::Image { index: 0 }, [0.0, 0.0, 16.0, 16.0])]);
    // `auto`: its own size, at the start.
    let own = layers("background-image: url(\"src/icons/check.svg\")", 100.0, 50.0, StyleProp::BackgroundImage);
    assert_eq!(own[0].1[2..], [24.0, 24.0]);
    // A ratio alone: `contain` in `auto` (100 × 50 for 2:1 in 100 × 80).
    let wide = layers("background-image: url(\"src/wide.svg\"); background-repeat: no-repeat", 100.0, 80.0, StyleProp::BackgroundImage);
    assert_eq!(wide, [(LayerImage::Image { index: 1 }, [0.0, 0.0, 100.0, 50.0])]);
    // Neither: the area, as a gradient.
    let none = layers("background-image: url(\"src/none.svg\")", 30.0, 20.0, StyleProp::BackgroundImage);
    assert_eq!(none[0].1, [0.0, 0.0, 30.0, 20.0]);
}

// ---------------------------------------------------------------------------------------------
// Text styles

/// A font size in `em` is of the parent's font size; `rem` is the root's.
#[test]
fn font_size_in_em_and_rem() {
    let parent = boxed("font-size: 20px");
    let t = parent.child(NodeKind::Text, "font-size: 1.5em");
    assert_eq!(t.get(StyleProp::FontSize), StyleValue::Number(30.0));
    let t = parent.child(NodeKind::Text, "font-size: 2rem");
    assert_eq!(t.get(StyleProp::FontSize), StyleValue::Number(32.0));
    // `em` in another property is of the node's own font size.
    let t = parent.child(
        NodeKind::Text,
        "font-size: 10px; letter-spacing: 3px; padding: 1em",
    );
    assert_eq!(t.get(StyleProp::LetterSpacing), StyleValue::Number(3.0));
    let n = parent.child(NodeKind::Box, "font-size: 10px; border: 0.5em solid red");
    assert_eq!(n.get(StyleProp::BorderTopWidth), StyleValue::Number(5.0));
    // A child's em is of the parent's computed size, through a box that sets none.
    let t = parent
        .child(NodeKind::Box, "font-size: 2em")
        .child(NodeKind::Box, "")
        .child(NodeKind::Text, "font-size: 0.5em");
    assert_eq!(t.get(StyleProp::FontSize), StyleValue::Number(20.0));
    // A text style stays the host's.
    let t = parent.child(NodeKind::Text, "font: var(--font-headline)");
    assert_eq!(
        t.get(StyleProp::FontSize),
        StyleValue::TextStyle(TextStyle::Headline)
    );
}

#[test]
fn line_height_and_letter_spacing_relative_to_the_font() {
    let card = boxed("line-height: 1.4; letter-spacing: 0.1em");
    // A box takes neither; its texts inherit them as declared.
    assert_eq!(card.styles, []);
    let t = card.child(NodeKind::Text, "font-size: 20px");
    assert_eq!(t.get(StyleProp::LineHeight), StyleValue::Em(1.4));
    assert_eq!(t.get(StyleProp::LetterSpacing), StyleValue::Em(0.1));
    let t = card.child(NodeKind::Text, "line-height: 150%; letter-spacing: normal");
    assert_eq!(t.get(StyleProp::LineHeight), StyleValue::Em(1.5));
    assert_eq!(t.get(StyleProp::LetterSpacing), StyleValue::Null);
    let t = card.child(NodeKind::Text, "line-height: 24px");
    assert_eq!(t.get(StyleProp::LineHeight), StyleValue::Number(24.0));
}

#[test]
fn text_styles_reach_texts_through_boxes() {
    let card = boxed(
        "font-family: Inter, ui-rounded; font-style: italic; text-transform: uppercase; \
         text-decoration: underline; -webkit-line-clamp: 2",
    );
    let t = card.child(NodeKind::Box, "").child(NodeKind::Text, "");
    assert_eq!(
        t.get(StyleProp::FontFamily),
        StyleValue::Families(Arc::from([
            Family::Named("Inter".into()),
            Family::Generic(FontGeneric::UiRounded),
        ]))
    );
    assert_ne!(t.get(StyleProp::FontStyle), StyleValue::Null);
    assert_ne!(t.get(StyleProp::TextTransform), StyleValue::Null);
    assert_ne!(t.get(StyleProp::TextDecorationLine), StyleValue::Null);
    // The decoration's color is the color of the box that declares it: the label's here.
    assert_eq!(t.get(StyleProp::TextDecorationColor), ROOT_COLOR);
    // `line-clamp` doesn't inherit: the box had it, the text doesn't.
    assert_eq!(t.get(StyleProp::LineClamp), StyleValue::Null);
    let t = root().child(NodeKind::Text, "-webkit-line-clamp: 2");
    assert_eq!(t.get(StyleProp::LineClamp), StyleValue::Int(2));
}

#[test]
fn a_text_field_takes_the_text_styles_it_draws() {
    let f = boxed("color: red; font-size: 18px").child(NodeKind::TextField, "");
    assert_eq!(f.get(StyleProp::Color), rgba(255, 0, 0, 255));
    assert_eq!(f.get(StyleProp::FontSize), StyleValue::Number(18.0));
    // A field the author gives a border draws it, as a browser's devolvable field (CSS UI 4
    // §7.2.1) and React Native's `TextInput` do; so does one with `appearance: none`.
    let f = root().child(NodeKind::TextField, "border: 1px solid red");
    assert_eq!(f.get(StyleProp::BorderTopWidth), StyleValue::Number(1.0));
    // Radii are the box's (used after layout): a field's in its box, on both paths.
    let decls = css("border-radius: 6px");
    let lens = css_values::Lens::rf(RF);
    let paint = Paint { geom: geom(200.0, 44.0), images: &[] };
    let parent = Inherited::root(RF);
    let (all, _) = compute_in_box(NodeKind::TextField, &decls, &parent, &env(lens), &paint);
    assert_ne!(get(&all, StyleProp::BorderTopLeftRadius), StyleValue::Null);
    let (before, _) = compute(NodeKind::TextField, &decls, &parent, &env(lens));
    assert_eq!(with_radii_for_size(&before, &decls, &parent, &env(lens), (200.0, 44.0)), all);
    let f = root().child(
        NodeKind::TextField,
        "appearance: none; border: 1px solid red",
    );
    assert_eq!(f.get(StyleProp::BorderTopWidth), StyleValue::Number(1.0));
}

#[test]
fn color_scheme_goes_where_it_changes() {
    let dark = boxed("color-scheme: dark");
    assert_eq!(
        dark.get(StyleProp::ColorScheme),
        StyleValue::Keyword(css_schema::ViewScheme::Dark.code())
    );
    // Its children follow it: nothing sent.
    assert_eq!(dark.child(NodeKind::Box, "").styles, []);
}

#[test]
fn affects_text_size_is_the_list_of_text_metrics() {
    for p in [
        StyleProp::FontSize,
        StyleProp::FontWeight,
        StyleProp::FontFamily,
        StyleProp::LineHeight,
        StyleProp::LetterSpacing,
        StyleProp::LineClamp,
        StyleProp::TextTransform,
    ] {
        assert!(affects_text_size(p), "{p:?}");
    }
    for p in [
        StyleProp::Color,
        StyleProp::TextAlign,
        StyleProp::BackgroundColor,
        StyleProp::TextDecorationLine,
    ] {
        assert!(!affects_text_size(p), "{p:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// Diff and wire

#[test]
fn diff_sends_changes_and_resets_what_went() {
    let old = boxed("background-color: red; opacity: 0.5; border: 1px solid blue").styles;
    let new = boxed("background-color: red; opacity: 0.8; box-shadow: 0 1px red").styles;
    let d = diff(&old, &new);
    let codes: Vec<u16> = d.iter().map(|(p, _)| p.code()).collect();
    assert!(codes.windows(2).all(|w| w[0] < w[1]), "{codes:?}");
    assert_eq!(get(&d, StyleProp::Opacity), StyleValue::Number(0.8));
    assert_eq!(
        d.iter().find(|(p, _)| *p == StyleProp::BorderTopWidth),
        Some(&(StyleProp::BorderTopWidth, StyleValue::Null))
    );
    assert!(matches!(
        get(&d, StyleProp::BoxShadow),
        StyleValue::Shadows(_)
    ));
    assert!(!d.iter().any(|(p, _)| *p == StyleProp::BackgroundColor));
    assert_eq!(diff(&new, &new), []);
    // Applying the diff to the old gives the new.
    let mut applied = old.clone();
    for (p, v) in d {
        applied.retain(|(q, _)| *q != p);
        if v != StyleValue::Null {
            applied.push((p, v));
        }
    }
    applied.sort_by_key(|(p, _)| p.code());
    assert_eq!(applied, new);
}

#[test]
fn a_record_is_the_style_code_and_its_value() {
    let bytes = encode(&[
        (StyleProp::BackgroundColor, rgba(1, 2, 3, 4)),
        (StyleProp::Opacity, StyleValue::Number(0.5)),
        (StyleProp::Color, StyleValue::Null),
    ]);
    let bg = StyleProp::BackgroundColor.code().to_le_bytes();
    let op = StyleProp::Opacity.code().to_le_bytes();
    let co = StyleProp::Color.code().to_le_bytes();
    let half = 0.5f32.to_le_bytes();
    let expected: Vec<u8> = [&bg[..], &[4, 1, 2, 3, 4], &op, &[1], &half, &co, &[0]].concat();
    assert_eq!(bytes, expected);
}

/// One value of every tag, each a little unusual.
fn every_value() -> Vec<StyleValue> {
    let role = HostColor::Role(ColorRole::Accent);
    let mix = HostColor::Mix(Arc::new(ColorMix {
        space: ColorSpace::Oklch,
        hue: HueMethod::Longer,
        share: 0.25,
        alpha: 0.5,
        a: role.clone(),
        b: host(1, 2, 3, 4),
    }));
    let from = HostColor::From(Arc::new(ColorFrom {
        model: ColorModel::Hsl,
        origin: mix.clone(),
        channels: [
            vec![ChannelOp::Channel(0)],
            vec![
                ChannelOp::Channel(1),
                ChannelOp::Number(css_schema::Num(2.0)),
                ChannelOp::Apply(ChannelFn::from_code(4).unwrap()),
            ],
            vec![ChannelOp::Channel(2)],
            vec![],
        ],
    }));
    let set = ColorSet::new([
        host(0, 0, 0, 255),
        host(0, 0, 0, 255),
        host(0, 0, 0, 255),
        host(255, 255, 255, 255),
        role.clone(),
        host(255, 255, 255, 255),
    ]);
    let layer = |image, stops| Layer {
        image,
        repeating: true,
        tile: [1.0, 2.0, 3.0, 4.0],
        spacing: [0.5, 0.25],
        repeat: [Layer::REPEAT, Layer::NO_REPEAT],
        clip: Layer::CLIP_CONTENT,
        blend: 3,
        mode: 1,
        composite: 2,
        space: ColorSpace::DisplayP3,
        hue: HueMethod::Increasing,
        stops,
    };
    vec![
        StyleValue::Null,
        StyleValue::Number(12.5),
        StyleValue::Int(-3),
        StyleValue::Keyword(TextAlign::Center.code()),
        rgba(255, 0, 16, 128),
        StyleValue::ColorRole(ColorRole::Separator),
        StyleValue::TextStyle(TextStyle::Body),
        StyleValue::Transform(
            TransformValue::new(&[
                TransformFn::Translate(1.0, -2.0),
                TransformFn::Scale(2.0, 0.5),
                TransformFn::Rotate(90.0),
            ])
            .unwrap(),
        ),
        StyleValue::ColorSet(set.clone()),
        StyleValue::Em(1.4),
        StyleValue::Pair(24.0, 12.0),
        StyleValue::Shadows(Arc::from([
            Shadow {
                x: 0.0,
                y: 2.5,
                blur: 8.0,
                spread: -1.0,
                inset: true,
                color: ColorValue::Set(set.clone()),
            },
            Shadow {
                x: 1.0,
                y: 1.0,
                blur: 0.0,
                spread: 0.0,
                inset: false,
                color: ColorValue::Color(mix.clone()),
            },
        ])),
        StyleValue::Shadows(Arc::from([])),
        StyleValue::Families(Arc::from([
            Family::Named("Séance \"Display\"".into()),
            Family::Generic(FontGeneric::UiRounded),
        ])),
        StyleValue::P3([1.0, 0.0, 0.25, 0.5]),
        StyleValue::Mix(match &mix {
            HostColor::Mix(m) => m.clone(),
            _ => unreachable!(),
        }),
        StyleValue::from_color(from),
        StyleValue::Layers(Arc::from([
            layer(
                LayerImage::Linear {
                    x1: 0.0,
                    y1: 1.0,
                    x2: 2.0,
                    y2: 3.0,
                },
                vec![
                    Stop {
                        position: 0.0,
                        color: ColorValue::Color(role.clone()),
                    },
                    Stop {
                        position: 1.5,
                        color: ColorValue::Set(set.clone()),
                    },
                ],
            ),
            layer(
                LayerImage::Radial {
                    cx: 1.0,
                    cy: 2.0,
                    rx: 3.0,
                    ry: 4.0,
                },
                vec![],
            ),
            layer(
                LayerImage::Conic {
                    cx: 1.0,
                    cy: 2.0,
                    from: 45.0,
                },
                vec![],
            ),
            Layer {
                repeating: false,
                space: ColorSpace::Srgb,
                hue: HueMethod::Shorter,
                ..layer(LayerImage::Image { index: 7 }, vec![])
            },
        ])),
        StyleValue::Transform3(Arc::from([
            Transform3Fn::Translate(1.0, 2.0, 3.0),
            Transform3Fn::Scale(1.0, 2.0, 3.0),
            Transform3Fn::Rotate(0.0, 1.0, 0.0, 30.0),
            Transform3Fn::Skew(10.0, 20.0),
            Transform3Fn::Perspective(500.0),
            Transform3Fn::Matrix([1.0, 2.0, 3.0, 4.0, 5.0, 6.0]),
            Transform3Fn::Matrix3d(std::array::from_fn(|i| i as f32)),
        ])),
        StyleValue::Numbers(Arc::from([1.0, 2.0, 0.0])),
        StyleValue::Path(Arc::new(PathValue {
            even_odd: true,
            commands: vec![
                PathCmd::Move(0.0, 0.0),
                PathCmd::Line(10.0, 0.0),
                PathCmd::Cubic([1.0, 2.0, 3.0, 4.0, 5.0, 6.0]),
                PathCmd::Close,
            ],
        })),
        StyleValue::TagValues(Arc::from([(*b"wght", 650.0), (*b"liga", 0.0)])),
        StyleValue::Lengths(Arc::from([
            LengthValue::Pt(3.0),
            LengthValue::Percent(25.0),
        ])),
        StyleValue::Filters(Arc::from([
            Filter::Blur(2.0),
            Filter::Brightness(1.2),
            Filter::Contrast(0.5),
            Filter::DropShadow {
                x: 1.0,
                y: 2.0,
                blur: 3.0,
                color: ColorValue::Set(set),
            },
            Filter::Grayscale(1.0),
            Filter::HueRotate(90.0),
            Filter::Invert(0.5),
            Filter::Opacity(0.25),
            Filter::Saturate(2.0),
            Filter::Sepia(0.75),
            Filter::Material {
                material: Material::Glass,
                tint: Some(ColorValue::Color(role)),
            },
            Filter::Material {
                material: Material::Thin,
                tint: None,
            },
        ])),
        StyleValue::Records(Arc::from([
            (StyleProp::Color, StyleValue::ColorRole(ColorRole::Label)),
            (StyleProp::Opacity, StyleValue::Number(0.5)),
            (StyleProp::FontSize, StyleValue::Number(15.0)),
        ])),
        StyleValue::Runs(Arc::new(crate::Runs {
            flags: crate::Runs::TOUCHES,
            dropped: vec![StyleProp::PaddingTop, StyleProp::TextAlign],
            spans: vec![
                crate::RunSpan {
                    start: 13,
                    end: 18,
                    styles: vec![(StyleProp::FontWeight, StyleValue::Number(700.0))],
                },
                crate::RunSpan {
                    start: 22,
                    end: 70_000,
                    styles: vec![
                        (StyleProp::Color, StyleValue::ColorRole(ColorRole::Link)),
                        (StyleProp::LetterSpacing, StyleValue::Null),
                    ],
                },
            ],
        })),
        StyleValue::Runs(Arc::new(crate::Runs::default())),
    ]
}

#[test]
fn every_style_value_round_trips() {
    let values = every_value();
    // Every tag of the value encoding, in order.
    let tags: Vec<u8> = values
        .iter()
        .map(|v| {
            let mut b = Vec::new();
            write_style_value(&mut b, v);
            b[0]
        })
        .collect();
    let mut seen = tags.clone();
    seen.dedup();
    assert_eq!(seen, (0..=24).collect::<Vec<u8>>());
    let changes: Vec<(StyleProp, StyleValue)> = values
        .into_iter()
        .enumerate()
        .map(|(i, v)| (StyleProp::from_code(u16::try_from(i).unwrap() * 7), v))
        .collect();
    let bytes = encode(&changes);
    assert_eq!(decode(&bytes).unwrap(), changes);
    // Each value alone, as a host's reader reads one.
    for (_, v) in &changes {
        let mut b = Vec::new();
        write_style_value(&mut b, v);
        b.extend_from_slice(&[9, 9]);
        assert_eq!(
            wire::read_style_value_prefix(&b).unwrap(),
            Some((v.clone(), b.len() - 2))
        );
    }
}

#[test]
fn computed_values_round_trip() {
    let n = boxed(
        "background-color: color-mix(in srgb, var(--accent), red); border: 2px dashed red; \
         box-shadow: 0 1px 2px red; filter: blur(2px); transform: rotate(10deg); \
         font-family: serif; line-height: 1.2",
    )
    .child(NodeKind::Text, "color: var(--label); opacity: 0.3");
    let bytes = encode(&n.styles);
    assert_eq!(decode(&bytes).unwrap(), n.styles);
}

/// For the changes buffer: a reader never panics, and rejects what is cut short.
#[test]
fn every_truncation_and_flip_is_handled() {
    let changes: Vec<(StyleProp, StyleValue)> = every_value()
        .into_iter()
        .map(|v| (StyleProp::BoxShadow, v))
        .collect();
    let bytes = encode(&changes);
    for cut in 0..bytes.len() {
        let r = decode(&bytes[..cut]);
        if cut > 0 {
            // A cut inside a record is never a whole buffer of fewer records with the same bytes.
            if let Ok(v) = &r {
                assert_eq!(encode(v), &bytes[..cut]);
            }
        }
    }
    for i in 0..bytes.len() {
        let mut b = bytes.clone();
        b[i] ^= 0xA5;
        let _ = decode(&b);
    }
    assert!(matches!(
        decode(&[2, 0, 200]),
        Err(DecodeError::Unknown { offset: 2 })
    ));
    assert!(matches!(
        decode(&[2, 0, 1, 0]),
        Err(DecodeError::Corrupt(_))
    ));
    assert!(matches!(decode(&[2]), Err(DecodeError::Corrupt(_))));
}

#[test]
fn an_explicit_object_fit_fill_is_sent() {
    // CSS's initial `fill` is not the image view's default, so a declared `fill` goes out as such;
    // only an undeclared `object-fit` is the platform's.
    let image = root().child(NodeKind::Image, "object-fit: fill");
    assert_eq!(image.get(StyleProp::ObjectFit), StyleValue::Keyword(0));
    let cover = root().child(NodeKind::Image, "object-fit: cover");
    assert_eq!(cover.get(StyleProp::ObjectFit), StyleValue::Keyword(2));
    let none = root().child(NodeKind::Image, "width: 10px");
    assert_eq!(none.get(StyleProp::ObjectFit), StyleValue::Null);
}

/// `bolder` / `lighter` follow CSS Fonts 4's table of relative weights.
#[test]
fn relative_weights_follow_the_table() {
    use css_schema::FontWeight::{Bolder, Lighter};
    let table = [
        (50.0, 400.0, 50.0),
        (100.0, 400.0, 100.0),
        (300.0, 400.0, 100.0),
        (350.0, 700.0, 100.0),
        (400.0, 700.0, 100.0),
        (549.0, 700.0, 100.0),
        (550.0, 900.0, 400.0),
        (700.0, 900.0, 400.0),
        (750.0, 900.0, 700.0),
        (899.0, 900.0, 700.0),
        (900.0, 900.0, 700.0),
        (950.0, 950.0, 700.0),
    ];
    for (parent, bolder, lighter) in table {
        assert_eq!(
            crate::style::relative_weight(parent, Bolder),
            bolder,
            "{parent}"
        );
        assert_eq!(
            crate::style::relative_weight(parent, Lighter),
            lighter,
            "{parent}"
        );
    }
}

/// `bolder` / `lighter` take the parent's computed weight: a number, a text style's (UIKit's:
/// `headline` semibold, the rest regular), regular without one. Its children inherit the number.
#[test]
fn bolder_and_lighter_are_relative_to_the_parent() {
    let weight = |n: &Node| n.get(StyleProp::FontWeight);
    let t = boxed("font-weight: 300").child(NodeKind::Text, "font-weight: bolder");
    assert_eq!(weight(&t), StyleValue::Number(400.0));
    let t = boxed("").child(NodeKind::Text, "font-weight: bolder");
    assert_eq!(weight(&t), StyleValue::Number(700.0));
    let headline = boxed("font: var(--font-headline)");
    let t = headline.child(NodeKind::Text, "font-weight: bolder");
    assert_eq!(weight(&t), StyleValue::Number(900.0));
    let t = headline.child(NodeKind::Text, "font-weight: lighter");
    assert_eq!(weight(&t), StyleValue::Number(400.0));
    // Two levels: 400 → 700 → 900, and a child inherits 900.
    let mid = boxed("font-weight: 400").child(NodeKind::Box, "font-weight: bolder");
    let t = mid
        .child(NodeKind::Box, "font-weight: bolder")
        .child(NodeKind::Text, "");
    assert_eq!(weight(&t), StyleValue::Number(900.0));
}

/// `display` is the layout engine's: no painter is ever told it. The codes of
/// `css_schema::Display` (the inline-level ones among them) are therefore none
/// of the Swift or Kotlin decoders' business, and a new one cannot reach them.
#[test]
fn display_is_never_sent_to_a_painter() {
    for value in ["block", "flex", "grid", "flow-root", "inline", "inline-block", "inline-flex", "inline-grid", "none"] {
        let node = root().child(NodeKind::Box, &format!("display: {value}; background-color: red; opacity: 0.5"));
        assert!(
            node.styles.iter().all(|(p, _)| *p != StyleProp::Display),
            "display: {value} is among the paint records"
        );
        assert_eq!(node.styles.len(), 2, "display: {value}");
    }
    assert!(!StyleProp::Display.is_visual());
}

#[test]
fn wire_encoding_without_intermediates_matches_direct_forms() {
    // Transform3Fn::write_args matches args().
    let ops = [
        Transform3Fn::Translate(1.0, 2.0, 3.0),
        Transform3Fn::Scale(4.0, 5.0, 6.0),
        Transform3Fn::Rotate(0.0, 1.0, 0.0, 45.0),
        Transform3Fn::Skew(10.0, 20.0),
        Transform3Fn::Perspective(300.0),
        Transform3Fn::Matrix([1.0, 2.0, 3.0, 4.0, 5.0, 6.0]),
        Transform3Fn::Matrix3d(std::array::from_fn(|i| i as f32)),
    ];
    for op in ops {
        let mut buf = Vec::new();
        op.write_args(&mut buf);
        let expected: Vec<u8> = op
            .args()
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        assert_eq!(buf, expected);
    }

    // Nested Records/Runs are dropped while encoding without losing sibling records.
    let nested = StyleValue::Records(Arc::from([
        (StyleProp::Opacity, StyleValue::Number(0.5)),
        (StyleProp::Placeholder, StyleValue::Records(Arc::from([]))),
        (StyleProp::Color, StyleValue::ColorRole(ColorRole::Label)),
    ]));
    let bytes = encode(&[(StyleProp::Placeholder, nested)]);
    assert_eq!(
        decode(&bytes).unwrap(),
        vec![(
            StyleProp::Placeholder,
            StyleValue::Records(Arc::from([
                (StyleProp::Opacity, StyleValue::Number(0.5)),
                (StyleProp::Color, StyleValue::ColorRole(ColorRole::Label)),
            ]))
        )]
    );
}

#[test]
fn wire_decoder_rejects_out_of_range_channel_and_unknown_color_model() {
    let origin = HostColor::Role(ColorRole::Accent);

    // Channel(4) is out of the 0..=3 range: rejected as Unknown (skip record), not Corrupt.
    let bad_channel = StyleValue::From(Arc::new(ColorFrom {
        model: ColorModel::Rgb,
        origin: origin.clone(),
        channels: [
            vec![ChannelOp::Channel(4)],
            vec![ChannelOp::Channel(1)],
            vec![ChannelOp::Channel(2)],
            vec![ChannelOp::Channel(3)],
        ],
    }));
    let bytes = encode(&[(StyleProp::Color, bad_channel)]);
    assert_eq!(decode(&bytes), Err(DecodeError::Unknown { offset: 2 }));

    // ColorModel::Color(ColorSpace::Unknown(_)) is rejected as Unknown, not Corrupt.
    let bad_space = StyleValue::From(Arc::new(ColorFrom {
        model: ColorModel::Color(ColorSpace::Unknown(99)),
        origin: origin.clone(),
        channels: [
            vec![ChannelOp::Channel(0)],
            vec![ChannelOp::Channel(1)],
            vec![ChannelOp::Channel(2)],
            vec![ChannelOp::Channel(3)],
        ],
    }));
    let bytes = encode(&[(StyleProp::Color, bad_space)]);
    assert_eq!(decode(&bytes), Err(DecodeError::Unknown { offset: 2 }));

    // ColorModel::Unknown(_) is also rejected as Unknown.
    let bad_model = StyleValue::From(Arc::new(ColorFrom {
        model: ColorModel::Unknown(9),
        origin,
        channels: [
            vec![ChannelOp::Channel(0)],
            vec![ChannelOp::Channel(1)],
            vec![ChannelOp::Channel(2)],
            vec![ChannelOp::Channel(3)],
        ],
    }));
    let bytes = encode(&[(StyleProp::Color, bad_model)]);
    assert_eq!(decode(&bytes), Err(DecodeError::Unknown { offset: 2 }));
}

#[test]
fn families_encode_caps_at_max_families_and_short_lists_round_trip() {
    let nine: Vec<Family> = (0..9)
        .map(|i| Family::Named(format!("Font{i}").into()))
        .collect();
    let bytes = encode(&[(StyleProp::FontFamily, StyleValue::Families(Arc::from(nine.clone())))]);
    assert_eq!(
        decode(&bytes).unwrap(),
        vec![(
            StyleProp::FontFamily,
            StyleValue::Families(Arc::from(&nine[..css_schema::Limits::MAX_FAMILIES]))
        )]
    );

    // Lists of <= MAX_FAMILIES round-trip unchanged.
    for len in 0..=css_schema::Limits::MAX_FAMILIES {
        let val = StyleValue::Families(Arc::from(&nine[..len]));
        let bytes = encode(&[(StyleProp::FontFamily, val.clone())]);
        assert_eq!(decode(&bytes).unwrap(), vec![(StyleProp::FontFamily, val)]);
    }
}

#[test]
fn huge_percentage_border_radius_on_huge_box_is_finite() {
    let decls = css("border-radius: 1e38%");
    let lens = css_values::Lens::rf(RF);
    let (after, _) = compute_in_box(
        NodeKind::Box,
        &decls,
        &Inherited::root(RF),
        &env(lens),
        &Paint {
            geom: geom(f32::MAX, 10.0),
            images: &[],
        },
    );
    for (p, v) in after {
        if p.is_radius() {
            match v {
                StyleValue::Number(r) => assert!(r.is_finite(), "{p:?}: {r}"),
                StyleValue::Pair(x, y) => assert!(x.is_finite() && y.is_finite(), "{p:?}: ({x}, {y})"),
                other => panic!("{p:?}: unexpected {other:?}"),
            }
        }
    }
}

#[test]
fn with_radii_for_size_merges_and_replaces_in_sorted_code_order() {
    let decls = css("background-color: red; border-top-left-radius: 50%; border-bottom-right-radius: 10px; box-shadow: 0 2px 4px black");
    let lens = css_values::Lens::rf(RF);
    let root = Inherited::root(RF);
    let (before, _) = compute(NodeKind::Box, &decls, &root, &env(lens));
    let merged = with_radii_for_size(&before, &decls, &root, &env(lens), (100.0, 40.0));
    let (in_box, _) = compute_in_box(
        NodeKind::Box,
        &decls,
        &root,
        &env(lens),
        &Paint {
            geom: geom(100.0, 40.0),
            images: &[],
        },
    );
    assert_eq!(merged, in_box);
    assert!(merged.windows(2).all(|w| w[0].0.code() < w[1].0.code()));

    // Replacing existing radii in `before` with a new box size keeps sorted order and no duplicates.
    let resized = with_radii_for_size(&merged, &decls, &root, &env(lens), (20.0, 20.0));
    let (in_small, _) = compute_in_box(
        NodeKind::Box,
        &decls,
        &root,
        &env(lens),
        &Paint {
            geom: geom(20.0, 20.0),
            images: &[],
        },
    );
    assert_eq!(resized, in_small);
    assert!(resized.windows(2).all(|w| w[0].0.code() < w[1].0.code()));
}

#[test]
fn mask_clip_no_clip_emits_border_box_clip_code() {
    let decls = css("mask-image: linear-gradient(black, transparent); mask-clip: no-clip");
    let lens = css_values::Lens::rf(RF);
    let (after, _) = compute_in_box(
        NodeKind::Box,
        &decls,
        &Inherited::root(RF),
        &env(lens),
        &Paint {
            geom: geom(100.0, 50.0),
            images: &[],
        },
    );
    let StyleValue::Layers(layers) = get(&after, StyleProp::MaskImage) else {
        panic!("expected MaskImage layers, got {after:?}");
    };
    assert_eq!(layers.len(), 1);
    assert_eq!(layers[0].clip, Layer::CLIP_BORDER);
}
mod vectors;
