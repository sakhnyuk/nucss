//! What a node's declarations depend on and what the engine reads of them besides the Taffy
//! style: the environment, `em`, the viewport and container units it reads, whether it hides the
//! node, its `order`, whether it sticks.

use css_schema::{self as schema, Style as Decl};

use crate::facts::decl_facts;
use crate::units::ENV_VARS;

/// The bits of the `env()` variables declarations read (bit `i` is [`schema::EnvVar`] code
/// `i`). An unknown variable reads none.
pub fn env_mask(decls: &[Decl]) -> u16 {
    let mut mask = 0u16;
    for d in decls {
        calcs_of(d, &mut |c| {
            c.visit_env(&mut |v| {
                if v.is_known() && usize::from(v.code()) < ENV_VARS {
                    mask |= 1 << v.code();
                }
            });
        });
    }
    mask
}

/// Whether a declaration reads an `env()` variable this version doesn't know.
pub fn reads_unknown_env(d: &Decl) -> bool {
    let mut unknown = false;
    calcs_of(d, &mut |c| c.visit_env(&mut |v| unknown |= !v.is_known()));
    unknown
}

/// The expressions of a declaration: a length property's, or a grid track list's.
fn calcs_of(d: &Decl, f: &mut dyn FnMut(&schema::Calc)) {
    let track = |t: &schema::Track| match t {
        schema::Track::Calc(c) | schema::Track::FitContentCalc(c) => f(c),
        schema::Track::MinMax(a, b) => {
            for b in [a, b] {
                if let schema::Breadth::Calc(c) = b {
                    f(c);
                }
            }
        }
        _ => {}
    };
    match d {
        Decl::Calc(_, c) | Decl::FitContentCalc(_, c) | Decl::CalcSize(_, _, _, c) => f(c),
        Decl::GridTemplateColumns(t) | Decl::GridTemplateRows(t) => t.every_track().for_each(track),
        Decl::GridAutoRows(ts) | Decl::GridAutoColumns(ts) => ts.iter().for_each(track),
        _ => {}
    }
}

/// Whether a length is in `em`.
fn is_em(l: &schema::Length) -> bool {
    l.unit == schema::LengthUnit::Em
}

/// Whether a track has a length in `em`.
fn track_em(t: &schema::Track) -> bool {
    let breadth = |b: &schema::Breadth| match b {
        schema::Breadth::Length(l) => is_em(l),
        schema::Breadth::Calc(c) => calc_em(c),
        _ => false,
    };
    match t {
        schema::Track::Length(l) => is_em(l),
        schema::Track::MinMax(a, b) => breadth(a) || breadth(b),
        schema::Track::FitContent(schema::LengthPercentage::Length(l)) => is_em(l),
        schema::Track::Calc(c) | schema::Track::FitContentCalc(c) => calc_em(c),
        _ => false,
    }
}

/// Whether an expression has a length in `em`.
fn calc_em(c: &schema::Calc) -> bool {
    match c {
        schema::Calc::Length(l) => is_em(l),
        schema::Calc::Percent(_) => false,
        schema::Calc::Env { fallback, .. } => fallback.as_deref().is_some_and(calc_em),
        schema::Calc::Sum(ts) | schema::Calc::Min(ts) | schema::Calc::Max(ts) => {
            ts.iter().any(calc_em)
        }
        schema::Calc::Scale(c, _) => calc_em(c),
    }
}

/// Whether layout declarations have a length in `em`: the node is laid out again when its
/// font size changes. (`font-size` in `em` reads the parent's: the engine passes a changed
/// font size down the tree.)
pub fn uses_em(decls: &[Decl]) -> bool {
    let calc = calc_em;
    let lp =
        |v: &schema::LengthPercentage| matches!(v, schema::LengthPercentage::Length(l) if is_em(l));
    let dim = |v: &schema::Dimension| match v {
        schema::Dimension::Length(l) => is_em(l),
        schema::Dimension::FitContentOf(v) => lp(v),
        _ => false,
    };
    decls.iter().any(|d| match d {
        Decl::Calc(_, c) | Decl::FitContentCalc(_, c) | Decl::CalcSize(_, _, _, c) => calc(c),
        Decl::RowGap(v)
        | Decl::ColumnGap(v)
        | Decl::PaddingTop(v)
        | Decl::PaddingRight(v)
        | Decl::PaddingBottom(v)
        | Decl::PaddingLeft(v) => lp(v),
        Decl::FlexBasis(v)
        | Decl::Width(v)
        | Decl::Height(v)
        | Decl::MinWidth(v)
        | Decl::MinHeight(v)
        | Decl::MaxWidth(v)
        | Decl::MaxHeight(v)
        | Decl::MarginTop(v)
        | Decl::MarginRight(v)
        | Decl::MarginBottom(v)
        | Decl::MarginLeft(v)
        | Decl::Top(v)
        | Decl::Right(v)
        | Decl::Bottom(v)
        | Decl::Left(v) => dim(v),
        Decl::GridTemplateColumns(t) | Decl::GridTemplateRows(t) => t.every_track().any(track_em),
        Decl::GridAutoRows(ts) | Decl::GridAutoColumns(ts) => ts.iter().any(track_em),
        Decl::BorderTopWidth(l)
        | Decl::BorderRightWidth(l)
        | Decl::BorderBottomWidth(l)
        | Decl::BorderLeftWidth(l) => is_em(l),
        _ => false,
    })
}

/// Whether declarations have a viewport or container length: the node is styled again when
/// the surface's size, insets or keyboard change.
pub fn uses_viewport(decls: &[Decl]) -> bool {
    let mut any = false;
    for d in decls {
        d.lengths(&mut |l| any |= l.unit.is_viewport() || l.unit.is_container());
    }
    any
}

/// Whether declarations have a container length (`cq*`): the node is styled again when its
/// query container's content box changes.
pub fn uses_container(decls: &[Decl]) -> bool {
    let mut any = false;
    for d in decls {
        d.lengths(&mut |l| any |= l.unit.is_container());
    }
    any
}

/// Whether the node's last `display` is `none`: the node and its subtree are not laid out.
pub fn is_hidden(decls: &[Decl]) -> bool {
    decl_facts(decls).hidden
}

/// Whether the node's last `display` is `contents`: it has no box, its children are laid out as its parent's (the
/// engine's tree mapping; Taffy has no such display).
pub fn is_contents(decls: &[Decl]) -> bool {
    decl_facts(decls).contents
}

/// Whether the node establishes the containing block of its out-of-flow descendants, `fixed` ones too, by something
/// other than `position` (CSS Position 3 §2.1, Transforms 1 §2, Filter Effects 1 §5, Filter Effects 2): a `transform`
/// or one of `translate`, `rotate`, `scale`, a `perspective`, a `filter`, a `backdrop-filter` (each by its last
/// declaration, `none` not counting). Not `container-type`: it is size and style containment, not layout containment
/// (Chrome lays a `fixed` box inside an `inline-size` container out against the viewport).
pub fn contains_out_of_flow(decls: &[Decl]) -> bool {
    decl_facts(decls).contains_oof
}

/// Whether the node's last `position` is `sticky`.
pub fn is_sticky(decls: &[Decl]) -> bool {
    decl_facts(decls).sticky
}

/// The node's last `z-index` (`None`: `auto`, or no declaration): the engine orders a parent's views by it
/// where CSS applies it (a positioned box, a flex or grid item; `crates/nucss-engine/src/stacking.rs`).
pub fn z_index(decls: &[Decl]) -> Option<i32> {
    decl_facts(decls).z_index
}

/// The node's last `order` (0 when none): Taffy has none, so the engine gives Taffy a flex or
/// grid container's children sorted by it, stably (order-modified document order).
pub fn order(decls: &[Decl]) -> i32 {
    decl_facts(decls).order
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::{Env, Insets, Lens, len};

    #[test]
    fn deps_and_units_work_without_taffy() {
        let decls = [
            Decl::Display(schema::Display::None),
            Decl::Position(schema::Position::Sticky),
            Decl::ZIndex(Some(42)),
            Decl::Order(-3),
            Decl::Width(schema::Dimension::Length(schema::Length {
                value: 2.0,
                unit: schema::LengthUnit::Em,
            })),
            Decl::Height(schema::Dimension::Length(schema::Length {
                value: 50.0,
                unit: schema::LengthUnit::Vh,
            })),
        ];
        assert!(is_hidden(&decls));
        assert!(!is_contents(&decls));
        assert!(is_sticky(&decls));
        assert_eq!(z_index(&decls), Some(42));
        assert_eq!(order(&decls), -3);
        assert!(uses_em(&decls));
        assert!(uses_viewport(&decls));
        assert!(!uses_container(&decls));

        let env = Env {
            width: 400.0,
            height: 800.0,
            safe_area: Insets {
                top: 44.0,
                right: 0.0,
                bottom: 34.0,
                left: 0.0,
            },
            keyboard_bottom: 0.0,
        };
        let mut lens = Lens::new(16.0, &env);
        lens.em = 14.0;
        assert_eq!(
            len(
                schema::Length {
                    value: 2.0,
                    unit: schema::LengthUnit::Em,
                },
                &lens
            ),
            28.0
        );
        assert_eq!(
            len(
                schema::Length {
                    value: 50.0,
                    unit: schema::LengthUnit::Vh,
                },
                &lens
            ),
            400.0
        );
    }
}
