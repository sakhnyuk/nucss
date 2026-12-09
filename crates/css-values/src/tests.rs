//! Tests of `apply` and `layout_style`, and declarations written as CSS laid out by Taffy.

use css_schema::catalog::component;
use css_schema::{self as schema, Style as Decl, StyleProp};
use taffy::style::{
    self as ts, BlockContainerStyle as _, CoreStyle as _, Dimension, FlexboxContainerStyle,
    FlexboxItemStyle as _, LengthPercentage, LengthPercentageAuto, OofItemStyle,
};

use crate::test_tree::Tree;
use crate::*;

/// The longhands of `style="…"`, in order.
fn css(text: &str) -> Vec<Decl> {
    match css_compiler::parse_inline(text, component::BOX) {
        Ok(d) => d,
        Err(e) => panic!("{text}: {e:?}"),
    }
}

fn lens() -> Lens {
    Lens::rf(ROOT_FONT_SIZE)
}

/// The Taffy style of `text` over the CSS initial values.
fn styled(text: &str, lens: &Lens, calcs: &mut Calcs) -> ts::LayoutStyle {
    layout_style(css_initial(), &css(text), lens, calcs)
}

fn node(tree: &mut Tree, text: &str, children: &[usize]) -> usize {
    let s = styled(text, &lens(), &mut tree.calcs);
    tree.add(s, children)
}

#[test]
fn initial_is_block_unlike_taffy() {
    let taffy_default: ts::Style = Default::default();
    assert_eq!(taffy_default.display, ts::Display::Flex);
    assert_eq!(css_initial().display, ts::Display::Block);
    assert_eq!(css_initial().box_sizing, ts::BoxSizing::ContentBox);
    assert_eq!(css_initial().position, ts::Position::Static);
}

/// Lengths in every unit.
#[test]
fn units() {
    let mut s = css_initial();
    let lens = &lens();
    let calcs = &mut Calcs::default();
    assert!(apply(
        &mut s,
        &Decl::Width(schema::Dimension::Percent(50.0)),
        lens,
        calcs
    ));
    assert!(apply(
        &mut s,
        &Decl::PaddingLeft(schema::LengthPercentage::Length(schema::Length::rem(1.5))),
        lens,
        calcs
    ));
    assert!(apply(
        &mut s,
        &Decl::Height(schema::Dimension::Length(schema::Length::px(10.0))),
        lens,
        calcs
    ));
    assert_eq!(s.size.width, Dimension::percent(0.5));
    assert_eq!(s.size.height, Dimension::length(10.0));
    assert_eq!(s.padding.left, LengthPercentage::length(24.0));
}

/// An expression with a percentage is kept for layout: an expression without a
/// percentage is a length when the style is made; with one it is kept, its lengths resolved
/// and what can be folded folded.
#[test]
fn an_expression_with_a_percentage_is_kept_for_layout() {
    use schema::Calc as C;
    let lens = &lens();
    let pct = C::Percent(50.0);
    let rem = C::Length(schema::Length::rem(1.0));
    assert_eq!(
        lens.resolve(&C::sum([pct.clone(), rem.clone().scale(-2.0)])),
        CalcExpr::Linear(-32.0, 0.5)
    );
    assert_eq!(
        lens.resolve(&C::sum([pct.clone(), rem.clone()]).scale(2.0)),
        CalcExpr::Linear(32.0, 1.0)
    );
    assert_eq!(
        lens.resolve(&C::min([pct.clone(), C::max([rem.clone(), C::px(20.0)])])),
        CalcExpr::Min(vec![
            CalcExpr::Linear(0.0, 0.5),
            CalcExpr::Linear(20.0, 0.0)
        ])
    );
    // An unknown variable takes its fallback, which may hold the percentage.
    let unknown = schema::EnvVar::Unknown(99);
    assert_eq!(
        lens.resolve(&C::env_or(unknown, pct.clone())),
        CalcExpr::Linear(0.0, 0.5)
    );

    let mut s = css_initial();
    let calcs = &mut Calcs::default();
    let with = Decl::Calc(StyleProp::Width, C::sum([pct, rem.clone()]));
    assert!(apply(&mut s, &with, lens, calcs));
    assert_ne!(s.size.width, Dimension::length(16.0));
    {
        use taffy::MaybeResolve;
        let width = s
            .size
            .width
            .maybe_resolve(Some(300.0), |h, b| calcs.resolve(h, b));
        assert_eq!(width, Some(166.0));
    }
    let without = Decl::Calc(StyleProp::Height, C::sum([rem.clone(), rem]));
    assert!(apply(&mut s, &without, lens, calcs));
    assert_eq!(s.size.height, Dimension::length(32.0));
}

/// An unknown keyword is dropped; a visual declaration is not layout's either.
#[test]
fn unknown_keyword_is_dropped() {
    let mut s = css_initial();
    assert!(!apply(
        &mut s,
        &Decl::Display(schema::Display::Unknown(42)),
        &lens(),
        &mut Calcs::default()
    ));
    assert_eq!(s.display, ts::Display::Block);
    let color = css("background-color: red");
    assert!(!apply(&mut s, &color[0], &lens(), &mut Calcs::default()));
}

/// A tree lays out a `calc()`, through `layout_style`.
#[test]
fn a_tree_lays_out_a_calc() {
    let mut tree = Tree::default();
    let child = node(&mut tree, "width: calc(50% - 20px); height: 10px", &[]);
    let root = node(&mut tree, "width: 300px", &[child]);
    tree.compute(root, 390.0, 844.0);
    assert_eq!(tree.frame(child).2, 130.0);
    assert_eq!(tree.frame(root).3, 10.0);
}

#[test]
fn calc_with_a_percentage_resolves_through_taffy() {
    let mut tree = Tree::default();
    let child = node(
        &mut tree,
        "width: calc(50% - 10px); height: calc(25% + 1rem); margin-left: calc(10% - 40px)",
        &[],
    );
    assert_eq!(tree.calcs.live(), 3);
    let root = node(&mut tree, "width: 300px; height: 200px", &[child]);
    tree.compute(root, 390.0, 844.0);
    // 150 - 10; 50 + 16; a margin may be negative: 30 - 40.
    assert_eq!(tree.frame(child), (-10.0, 0.0, 140.0, 66.0));

    // A size below 0 is used as 0: `calc(10% - 50px)` of 300.
    let s = styled("width: calc(10% - 50px)", &lens(), &mut tree.calcs);
    tree.set_style(child, s);
    // The three expressions of the old style are free again; one is live for the new one.
    assert_eq!(tree.calcs.live(), 1);
    tree.compute(root, 390.0, 844.0);
    assert_eq!(tree.frame(child).2, 0.0);
}

#[test]
fn a_grid_of_three_equal_columns() {
    let mut tree = Tree::default();
    let cells: Vec<usize> = (0..4)
        .map(|_| node(&mut tree, "height: 20px", &[]))
        .collect();
    let grid = node(
        &mut tree,
        "display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; width: 320px",
        &cells,
    );
    tree.compute(grid, 390.0, 844.0);
    assert_eq!(tree.frame(cells[0]), (0.0, 0.0, 100.0, 20.0));
    assert_eq!(tree.frame(cells[1]), (110.0, 0.0, 100.0, 20.0));
    assert_eq!(tree.frame(cells[2]), (220.0, 0.0, 100.0, 20.0));
    // The fourth wraps to the second row, under the row gap.
    assert_eq!(tree.frame(cells[3]), (0.0, 30.0, 100.0, 20.0));
    assert_eq!(tree.frame(grid).3, 50.0);
}

#[test]
fn grid_areas_and_placement() {
    let mut tree = Tree::default();
    let header = node(&mut tree, "grid-area: head", &[]);
    let side = node(&mut tree, "grid-column: 1; grid-row: 2", &[]);
    let main = node(&mut tree, "grid-column: 2 / span 1; grid-row: 2", &[]);
    let grid = node(
        &mut tree,
        "display: grid; width: 300px; grid-template-columns: 100px 1fr; \
         grid-template-rows: 40px 60px; grid-template-areas: 'head head' 'side main'",
        &[header, side, main],
    );
    tree.compute(grid, 390.0, 844.0);
    assert_eq!(tree.frame(header), (0.0, 0.0, 300.0, 40.0));
    assert_eq!(tree.frame(side), (0.0, 40.0, 100.0, 60.0));
    assert_eq!(tree.frame(main), (100.0, 40.0, 200.0, 60.0));
}

#[test]
fn em_and_rem() {
    // rem: the root font size at text scale 1.25.
    let rf = ROOT_FONT_SIZE * 1.25;
    let parent = Lens::rf(rf);
    let decls = css("font-size: 1.5em; width: 2em; padding-left: 1rem; margin-top: -0.5em");
    let em = font_size(&decls, &parent, &|_| None);
    // `font-size: 1.5em` is of the parent's 20pt.
    assert_eq!(em, Some(30.0));
    let lens = parent.with_em(em.unwrap_or(parent.em));
    let s = layout_style(css_initial(), &decls, &lens, &mut Calcs::default());
    assert_eq!(s.size().width, Dimension::length(60.0));
    assert_eq!(s.padding().left, LengthPercentage::length(20.0));
    assert_eq!(s.margin().top, LengthPercentageAuto::length(-15.0));
    assert!(uses_em(&decls));
    assert!(!uses_em(&css("font-size: 2em; width: 2rem")));
    assert!(uses_em(&css("width: calc(100% - 1em)")));
    assert!(uses_em(&css("grid-template-columns: minmax(2em, 1fr)")));
    // An expression in a track.
    assert!(uses_em(&css("grid-template-columns: calc(50% - 1em) 1fr")));
    assert!(uses_em(&css("grid-auto-rows: minmax(max(1em, 10%), auto)")));
    assert!(!uses_em(&css(
        "grid-template-columns: calc(50% - 1rem) 1fr"
    )));
    // `fit-content()` of a length or an expression.
    assert!(uses_em(&css("width: fit-content(2em)")));
    assert!(uses_em(&css("width: fit-content(calc(50% - 1em))")));
    assert!(!uses_em(&css("width: fit-content(calc(50% - 1rem))")));
}

/// `fit-content(calc())` in a size (CSS Sizing 3 §3.2): with a percentage the expression is a
/// Taffy handle resolved against the containing block, without one a length; never negative.
#[test]
fn fit_content_of_an_expression() {
    let lens = &lens();
    let calcs = &mut Calcs::default();
    let s = layout_style(
        css_initial(),
        &css(
            "width: fit-content(calc(50% - 10px)); height: fit-content(calc(2rem + 3px)); flex-basis: fit-content(calc(1px - 5px))",
        ),
        lens,
        calcs,
    );
    assert_eq!(s.size().height, Dimension::fit_content_px(35.0));
    assert_eq!(s.flex_basis(), Dimension::fit_content_px(0.0));
    let w: taffy::CompactLength = s.size().width.into_raw();
    assert!(w.is_fit_content_calc());
    assert_eq!(calcs.resolve(w.calc_value(), 300.0), 140.0);
    // Below 0 at layout time: 0.
    assert_eq!(calcs.resolve(w.calc_value(), 10.0), 0.0);
}

#[test]
fn a_border_takes_space_only_with_a_style() {
    let calcs = &mut Calcs::default();
    let widths = |s: &ts::LayoutStyle| {
        let b = s.border();
        [b.top, b.right, b.bottom, b.left]
    };
    let all = |v: f32| [LengthPercentage::length(v); 4];

    let s = styled("border: 2px solid", &lens(), calcs);
    assert_eq!(widths(&s), all(2.0));
    // The initial style is `none`: a width alone takes no space.
    let s = styled("border-width: 2px", &lens(), calcs);
    assert_eq!(widths(&s), all(0.0));
    // A style without a width is `medium`.
    let s = styled("border-style: dashed", &lens(), calcs);
    assert_eq!(widths(&s), all(MEDIUM));
    let s = styled(
        "border: 2px solid; border-left-style: hidden",
        &lens(),
        calcs,
    );
    assert_eq!(s.border().left, LengthPercentage::length(0.0));
    assert_eq!(s.border().top, LengthPercentage::length(2.0));
    let s = styled("border-top: 4px dotted", &lens(), calcs);
    assert_eq!(s.border().top, LengthPercentage::length(4.0));
    assert_eq!(s.border().bottom, LengthPercentage::length(0.0));

    // The border box of a content-box node grows by it.
    let mut tree = Tree::default();
    let n = node(
        &mut tree,
        "border: 2px solid; width: 10px; height: 10px",
        &[],
    );
    let root = node(&mut tree, "", &[n]);
    tree.compute(root, 390.0, 844.0);
    assert_eq!(tree.frame(n), (0.0, 0.0, 14.0, 14.0));
}

#[test]
fn margin_auto_centers_a_block() {
    let mut tree = Tree::default();
    let child = node(&mut tree, "width: 100px; height: 10px; margin: 0 auto", &[]);
    let root = node(&mut tree, "width: 300px", &[child]);
    tree.compute(root, 390.0, 844.0);
    assert_eq!(tree.frame(child), (100.0, 0.0, 100.0, 10.0));

    // And in a flex row, both axes.
    let mut tree = Tree::default();
    let child = node(&mut tree, "width: 100px; height: 10px; margin: auto", &[]);
    let root = node(
        &mut tree,
        "display: flex; width: 300px; height: 100px",
        &[child],
    );
    tree.compute(root, 390.0, 844.0);
    assert_eq!(tree.frame(child), (100.0, 45.0, 100.0, 10.0));
}

#[test]
fn display_none_takes_no_space() {
    let decls = css("display: none; height: 50px");
    assert!(is_hidden(&decls));
    assert!(!is_hidden(&css("display: none; display: flex")));
    let mut tree = Tree::default();
    let gone = node(&mut tree, "display: none; height: 50px", &[]);
    let after = node(&mut tree, "height: 10px", &[]);
    let root = node(&mut tree, "width: 300px", &[gone, after]);
    tree.compute(root, 390.0, 844.0);
    assert_eq!(tree.frame(gone), (0.0, 0.0, 0.0, 0.0));
    assert_eq!(tree.frame(after), (0.0, 0.0, 300.0, 10.0));
    assert_eq!(tree.frame(root).3, 10.0);
}

#[test]
fn aspect_ratio() {
    let mut tree = Tree::default();
    let a = node(&mut tree, "width: 100px; aspect-ratio: 2", &[]);
    let b = node(&mut tree, "width: 60px; aspect-ratio: 3 / 2", &[]);
    // The ratio transfers the width after `max-width`: 100 × 100, not 300 × 300.
    let c = node(
        &mut tree,
        "width: 100%; max-width: 100px; aspect-ratio: 1",
        &[],
    );
    let root = node(&mut tree, "width: 300px", &[a, b, c]);
    tree.compute(root, 390.0, 844.0);
    assert_eq!(tree.frame(a), (0.0, 0.0, 100.0, 50.0));
    assert_eq!(tree.frame(b), (0.0, 50.0, 60.0, 40.0));
    assert_eq!(tree.frame(c), (0.0, 90.0, 100.0, 100.0));

    // Without a percentage the clamp is a length now.
    let s = styled(
        "width: 300px; max-width: 100px; aspect-ratio: 1",
        &lens(),
        &mut Calcs::default(),
    );
    assert_eq!(s.size().width, Dimension::length(100.0));
}

#[test]
fn flex_properties() {
    let mut tree = Tree::default();
    let a = node(&mut tree, "flex: 1", &[]);
    let b = node(&mut tree, "flex: 2", &[]);
    let fixed = node(
        &mut tree,
        "width: 60px; flex-shrink: 0; align-self: flex-end; height: 10px",
        &[],
    );
    let row = node(
        &mut tree,
        "display: flex; width: 300px; height: 40px; column-gap: 10px; align-items: flex-start",
        &[a, b, fixed],
    );
    tree.compute(row, 390.0, 844.0);
    // 300 - 60 - 2 × 10 = 220, shared 1 : 2.
    let (ax, _, aw, _) = tree.frame(a);
    let (bx, _, bw, _) = tree.frame(b);
    assert!((aw - 220.0 / 3.0).abs() < 0.01 && (bw - 440.0 / 3.0).abs() < 0.01);
    assert_eq!(ax, 0.0);
    assert!((bx - (aw + 10.0)).abs() < 0.01);
    assert_eq!(tree.frame(fixed), (240.0, 30.0, 60.0, 10.0));

    let s = styled(
        "flex-direction: column-reverse; flex-wrap: wrap; justify-content: space-between; \
         align-content: center; justify-items: end; justify-self: start",
        &lens(),
        &mut Calcs::default(),
    );
    assert_eq!(s.flex_direction(), ts::FlexDirection::ColumnReverse);
    assert_eq!(s.flex_wrap(), ts::FlexWrap::Wrap);
    assert_eq!(s.justify_content(), ts::AlignContent::SPACE_BETWEEN);
    assert_eq!(
        FlexboxContainerStyle::align_content(&s),
        ts::AlignContent::CENTER
    );
    assert_eq!(s.justify_items(), ts::AlignItems::END);
    assert_eq!(OofItemStyle::justify_self(&s), Some(ts::AlignItems::START));
}

#[test]
fn position_and_insets() {
    let mut tree = Tree::default();
    let abs = node(
        &mut tree,
        "position: absolute; top: 10px; right: 20px; width: 50px; height: 5px",
        &[],
    );
    let root = node(
        &mut tree,
        "position: relative; width: 300px; height: 100px",
        &[abs],
    );
    tree.compute(root, 390.0, 844.0);
    assert_eq!(tree.frame(abs), (230.0, 10.0, 50.0, 5.0));

    // Sticky: in flow, no insets for Taffy (nothing pins it yet).
    let decls = css("position: sticky; top: 1rem; left: 5px");
    let s = layout_style(css_initial(), &decls, &lens(), &mut Calcs::default());
    assert_eq!(s.position(), ts::Position::Relative);
    assert_eq!(s.inset().top, LengthPercentageAuto::auto());
    assert_eq!(s.inset().left, LengthPercentageAuto::auto());
    assert!(is_sticky(&decls));
}

#[test]
fn overflow_computes_like_css() {
    let calcs = &mut Calcs::default();
    let s = styled("overflow-y: scroll", &lens(), calcs);
    assert_eq!(
        (s.overflow().x, s.overflow().y),
        (ts::Overflow::Hidden, ts::Overflow::Scroll)
    );
    let s = styled("overflow: clip", &lens(), calcs);
    assert_eq!(
        (s.overflow().x, s.overflow().y),
        (ts::Overflow::Clip, ts::Overflow::Clip)
    );
}

#[test]
fn env_and_viewport_lengths() {
    let env = Env {
        width: 390.0,
        height: 844.0,
        safe_area: Insets {
            top: 47.0,
            right: 0.0,
            bottom: 34.0,
            left: 0.0,
        },
        keyboard_bottom: 0.0,
    };
    let lens = Lens::new(ROOT_FONT_SIZE, &env);
    let decls = css(
        "padding-bottom: env(safe-area-inset-bottom); padding-top: max(env(safe-area-inset-top), 8px); \
         height: 50vh; width: calc(100% - 10vw)",
    );
    assert_eq!(env_mask(&decls), 0b101);
    // `env()` in a grid track's expression.
    assert_eq!(
        env_mask(&css(
            "grid-template-columns: calc(100% - env(safe-area-inset-top)) 1fr"
        )),
        0b1
    );
    assert!(uses_viewport(&css(
        "grid-template-columns: calc(10vw + 5%) 1fr"
    )));
    assert!(uses_viewport(&decls));
    assert!(!uses_container(&decls));
    assert!(uses_container(&css("width: 50cqw")));
    let calcs = &mut Calcs::default();
    let s = layout_style(css_initial(), &decls, &lens, calcs);
    assert_eq!(s.padding().bottom, LengthPercentage::length(34.0));
    assert_eq!(s.padding().top, LengthPercentage::length(47.0));
    assert_eq!(s.size().height, Dimension::length(422.0));
    use taffy::MaybeResolve;
    let w = s
        .size()
        .width
        .maybe_resolve(Some(200.0), |h, b| calcs.resolve(h, b));
    assert_eq!(w, Some(161.0));
}

#[test]
fn order_is_read_not_applied() {
    let decls = css("order: 2; order: -1");
    assert_eq!(order(&decls), -1);
    assert_eq!(order(&[]), 0);
    let mut s = css_initial();
    assert!(apply(&mut s, &decls[0], &lens(), &mut Calcs::default()));
    assert_eq!(s, css_initial());
}

/// `stretch` in a smallest or largest size (CSS Sizing 4 §3.1): the containing block's size
/// less the box's margins (`auto` ones as 0), as a border box; a percentage of the same
/// containing block, so an expression of it. In the block axis a percentage margin or padding is
/// of the width: no expression of the height can say it, and the bound stays unset.
#[test]
fn stretch_limits() {
    let lens = &lens();
    let calcs = &mut Calcs::default();
    let lim = |c: taffy::CompactLength, basis: f32, calcs: &Calcs| -> Option<f32> {
        if c.is_auto() {
            None
        } else {
            Some(calcs.resolve(c.calc_value(), basis))
        }
    };
    let s = layout_style(
        css_initial(),
        &css(
            "min-width: stretch; max-height: stretch; margin: 10px auto 5px 10%; box-sizing: border-box",
        ),
        lens,
        calcs,
    );
    // 400 - 10% - 0 (auto).
    assert_eq!(lim(s.min_size().width.into_raw(), 400.0, calcs), Some(360.0));
    // 300 - 10 - 5.
    assert_eq!(lim(s.max_size().height.into_raw(), 300.0, calcs), Some(285.0));
    // Never below 0.
    assert_eq!(lim(s.min_size().width.into_raw(), 0.0, calcs), Some(0.0));
    // Content box: less padding and border too.
    let s = layout_style(
        css_initial(),
        &css("min-width: stretch; padding: 0 4px 0 6px; border: 2px solid; margin-left: 8px"),
        lens,
        calcs,
    );
    assert_eq!(
        lim(s.min_size().width.into_raw(), 100.0, calcs),
        Some(100.0 - 8.0 - 10.0 - 4.0)
    );
    // A percentage in the block axis: unset.
    let s = layout_style(
        css_initial(),
        &css("min-height: stretch; padding-top: 5%"),
        lens,
        calcs,
    );
    assert!(s.min_size().height.is_auto());
    // A later declaration wins as always.
    let s = layout_style(
        css_initial(),
        &css("min-width: stretch; min-width: 7px"),
        lens,
        calcs,
    );
    assert_eq!(s.min_size().width, LengthPercentageAuto::length(7.0));
}

/// An inline-level box (`inline-block`, `inline-flex`, `inline-grid`, `inline`) is its
/// block-level twin inside; outside, block layout sizes it shrink-to-fit (Taffy's flag for an
/// item that is not stretched), unless it is out of flow. The last `display` decides.
#[test]
fn inline_level_boxes() {
    let s = |text: &str| styled(text, &lens(), &mut Calcs::default());
    for (text, display, shrinks) in [
        ("display: inline-flex", ts::Display::Flex, true),
        ("display: inline-grid", ts::Display::Grid, true),
        ("display: inline-block", ts::Display::Block, true),
        ("display: inline", ts::Display::Block, true),
        ("display: flex", ts::Display::Flex, false),
        ("display: inline-flex; display: block", ts::Display::Block, false),
        ("display: block; display: inline-grid", ts::Display::Grid, true),
        ("display: inline-flex; position: absolute", ts::Display::Flex, false),
    ] {
        let style = s(text);
        assert_eq!(style.display(), display, "{text}");
        assert_eq!(OofItemStyle::is_table(&style), shrinks, "{text}");
    }
}

/// The axes of a scroll container the user can't scroll, from the `overflow` as declared.
#[test]
fn the_axes_overflow_closes_to_the_user() {
    use ts::Overflow as O;
    let locks = |text: &str| scroll_locks(declared_overflow(&css(text)));
    // No declaration: `visible` on both, not a scroll container.
    assert_eq!(locks("width: 1px"), (true, true));
    assert_eq!(locks("overflow: auto"), (false, false));
    assert_eq!(locks("overflow: scroll"), (false, false));
    assert_eq!(locks("overflow: hidden"), (true, true));
    assert_eq!(locks("overflow: clip"), (true, true));
    // `visible` beside a scrolling or a hidden axis computes to `auto`.
    assert_eq!(locks("overflow-x: auto"), (false, false));
    assert_eq!(locks("overflow-x: hidden"), (true, false));
    assert_eq!(locks("overflow-y: hidden"), (false, true));
    // … and beside `clip` it stays `visible`.
    assert_eq!(locks("overflow-x: clip"), (true, true));
    assert_eq!(locks("overflow: auto; overflow-y: hidden"), (false, true));
    assert_eq!(locks("overflow: auto; overflow-x: clip"), (true, false));
    // The last declaration of an axis decides.
    assert_eq!(locks("overflow-x: hidden; overflow: scroll"), (false, false));
    assert_eq!(
        declared_overflow(&css("overflow: hidden auto")),
        taffy::geometry::Point { x: O::Hidden, y: O::Scroll }
    );
}

#[test]
fn layout_facts_matches_separate_functions_over_corpus() {
    let corpus: &[&str] = &[
        "",
        "display: contents; order: 3; z-index: 5",
        "display: contents; display: flex; z-index: 5; z-index: auto",
        "display: none; height: 20px",
        "display: none; display: inline-flex; position: sticky; top: 10px; left: 5px",
        "position: sticky; position: relative; top: 10px",
        "order: 4; order: -2; z-index: auto; z-index: -7",
        "overflow-x: hidden; overflow-y: visible",
        "overflow: scroll clip; border: 2px solid; border-left-style: none",
        "border-style: dashed; border-top-width: 6px; min-width: stretch; max-width: 120px",
        "min-width: stretch; min-width: calc(50% - 10px); aspect-ratio: 2; width: 100%",
        "transform: translateX(10px)",
        "transform: translateX(10px); transform: none",
        "translate: 5px 10px; rotate: 45deg; translate: none",
        "scale: 1.5; scale: none; perspective: 400px",
        "perspective: 400px; perspective: none",
        "filter: blur(2px); backdrop-filter: blur(4px); filter: none",
        "filter: blur(2px); filter: none; backdrop-filter: none",
    ];
    let l = lens();
    for text in corpus {
        let decls = css(text);
        assert_layout_facts_eq(text, &decls, &l);
    }

    // Explicit `Wide(Display, _)` and `Wide(ZIndex, _)` cases (as left by `css-vars::resolve`).
    let mut wide_contents = css("display: contents; z-index: 9");
    wide_contents.push(Decl::Wide(StyleProp::Display, schema::CssWide::Inherit));
    let lf = layout_facts(css_initial(), &wide_contents, &l, &mut Calcs::default());
    assert!(!lf.contents);
    assert!(!lf.hidden);
    assert!(!OofItemStyle::is_table(&lf.style));
    assert_eq!(lf.z_index, Some(9));
    assert_layout_facts_eq("wide_contents", &wide_contents, &l);

    let mut wide_inline = css("display: inline-flex; display: none");
    wide_inline.push(Decl::Wide(StyleProp::Display, schema::CssWide::Inherit));
    let lf = layout_facts(css_initial(), &wide_inline, &l, &mut Calcs::default());
    assert!(!lf.hidden);
    assert!(!OofItemStyle::is_table(&lf.style));
    assert_layout_facts_eq("wide_inline", &wide_inline, &l);

    let mut wide_border = css("border: 4px solid");
    wide_border.push(Decl::Wide(StyleProp::BorderTopWidth, schema::CssWide::Initial));
    wide_border.push(Decl::Wide(StyleProp::BorderLeftStyle, schema::CssWide::Initial));
    let lf = layout_facts(css_initial(), &wide_border, &l, &mut Calcs::default());
    assert_eq!(lf.style.border().top, LengthPercentage::length(MEDIUM));
    assert_eq!(lf.style.border().left, LengthPercentage::length(0.0));
    assert_eq!(lf.style.border().right, LengthPercentage::length(4.0));
    assert_layout_facts_eq("wide_border", &wide_border, &l);

    fn assert_layout_facts_eq(label: &str, decls: &[Decl], l: &Lens) {
        let mut calcs_a = Calcs::default();
        let mut calcs_b = Calcs::default();
        let lf = layout_facts(css_initial(), decls, l, &mut calcs_a);
        let style = layout_style(css_initial(), decls, l, &mut calcs_b);
        let f = facts(decls);
        assert_eq!(lf.style, style, "{label}: style");
        assert_eq!(lf.order, order(decls), "{label}: order");
        assert_eq!(lf.z_index, z_index(decls), "{label}: z_index");
        assert_eq!(lf.contents, is_contents(decls), "{label}: contents");
        assert_eq!(lf.hidden, is_hidden(decls), "{label}: hidden");
        assert_eq!(
            lf.contains_oof,
            contains_out_of_flow(decls),
            "{label}: contains_oof"
        );
        assert_eq!(lf.sticky, is_sticky(decls), "{label}: sticky");
        assert_eq!(
            lf.declared_overflow,
            declared_overflow(decls),
            "{label}: declared_overflow"
        );
        assert_eq!(lf.into_parts().1, f, "{label}: facts");
    }
}

#[test]
fn non_finite_calc_respects_property_range_clamp() {
    use schema::Calc as C;
    let l = lens();
    let calcs = &mut Calcs::default();
    let decls = [
        Decl::Calc(StyleProp::Width, C::px(1e38).scale(10.0)),
        Decl::Calc(StyleProp::Height, C::px(-1e38).scale(10.0)),
        Decl::Calc(StyleProp::MarginLeft, C::px(-1e38).scale(10.0)),
    ];
    let s = layout_style(css_initial(), &decls, &l, calcs);
    assert_eq!(s.size().width, Dimension::length(f32::MAX));
    assert_eq!(s.size().height, Dimension::length(0.0));
    assert_eq!(s.margin().left, LengthPercentageAuto::length(-f32::MAX));
}

#[test]
fn fit_content_calc_on_min_max_makes_no_handle() {
    use schema::Calc as C;
    let l = lens();
    let mut calcs = Calcs::default();
    let decls = [
        Decl::FitContentCalc(StyleProp::MinWidth, C::Percent(50.0)),
        Decl::FitContentCalc(StyleProp::MaxHeight, C::Percent(25.0)),
    ];
    let s = layout_style(css_initial(), &decls, &l, &mut calcs);
    assert_eq!(s.min_size().width, LengthPercentageAuto::auto());
    assert_eq!(s.max_size().height, LengthPercentageAuto::auto());
    assert_eq!(calcs.live(), 0);
    assert!(calcs.take_pending().is_empty());

    // Also via compiled CSS `fit-content(calc(...))` on `min-*` / `max-*`.
    let compiled = css("min-width: fit-content(calc(50% - 4px)); max-height: fit-content(calc(25% + 2px))");
    let s = layout_style(css_initial(), &compiled, &l, &mut calcs);
    assert_eq!(s.min_size().width, LengthPercentageAuto::auto());
    assert_eq!(s.max_size().height, LengthPercentageAuto::auto());
    assert_eq!(calcs.live(), 0);
    assert!(calcs.take_pending().is_empty());

    // `width: fit-content(calc(...))` still adds exactly one handle and lays out.
    let mut tree = Tree::default();
    let a = node(&mut tree, "width: 100px; height: 10px", &[]);
    let b = node(&mut tree, "width: 100px; height: 10px", &[]);
    let mut fit_decls = css("display: flex; flex-wrap: wrap");
    fit_decls.push(Decl::FitContentCalc(StyleProp::Width, C::Percent(50.0)));
    let fit_style = layout_style(css_initial(), &fit_decls, &l, &mut tree.calcs);
    assert_eq!(tree.calcs.live(), 1);
    let fit = tree.add(fit_style, &[a, b]);
    let root = node(&mut tree, "width: 300px", &[fit]);
    tree.compute(root, 390.0, 844.0);
    // min-content = 100, max-content = 200, limit = 50% of 300 = 150.
    assert_eq!(tree.frame(fit).2, 150.0);
}
