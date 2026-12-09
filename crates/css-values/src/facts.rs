//! Lightweight declaration facts computed without Taffy.

use css_schema::{self as schema, Style as Decl, StyleProp};

/// Last-one-wins declaration facts independent of Taffy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DeclFacts {
    pub order: i32,
    pub z_index: Option<i32>,
    pub contents: bool,
    pub hidden: bool,
    pub contains_oof: bool,
    pub sticky: bool,
    pub overflow_x: schema::Overflow,
    pub overflow_y: schema::Overflow,
}

/// Computes lightweight declaration facts in a single pass.
pub(crate) fn decl_facts(decls: &[Decl]) -> DeclFacts {
    let mut order = 0;
    let mut z_index = None;
    let mut contents = false;
    let mut hidden = false;
    let mut sticky = false;
    let mut oof_bits = 0u8;
    let mut overflow_x = schema::Overflow::Visible;
    let mut overflow_y = schema::Overflow::Visible;

    let set_oof = |bits: &mut u8, bit: u8, set: bool| {
        if set {
            *bits |= 1 << bit;
        } else {
            *bits &= !(1 << bit);
        }
    };

    for d in decls {
        if !d.is_known() {
            continue;
        }
        match d {
            Decl::Display(v) if v.is_known() => {
                contents = *v == schema::Display::Contents;
                hidden = *v == schema::Display::None;
            }
            Decl::Position(v) if v.is_known() => {
                sticky = *v == schema::Position::Sticky;
            }
            Decl::Order(o) => order = *o,
            Decl::ZIndex(z) => z_index = *z,
            Decl::Overflow(v) | Decl::OverflowY(v) => {
                if !matches!(
                    v,
                    schema::Overflow::Visible
                        | schema::Overflow::Hidden
                        | schema::Overflow::Clip
                        | schema::Overflow::Scroll
                ) {
                    continue;
                }
                if matches!(d, Decl::Overflow(_)) {
                    overflow_x = *v;
                } else {
                    overflow_y = *v;
                }
            }
            Decl::Transform(list) => set_oof(&mut oof_bits, 0, !list.is_empty()),
            Decl::Transforms(StyleProp::Transform, list) => {
                set_oof(&mut oof_bits, 0, !list.is_empty())
            }
            Decl::Transforms(StyleProp::Translate, list) => {
                set_oof(&mut oof_bits, 1, !list.is_empty())
            }
            Decl::Transforms(StyleProp::Rotate, list) => {
                set_oof(&mut oof_bits, 2, !list.is_empty())
            }
            Decl::Transforms(StyleProp::Scale, list) => {
                set_oof(&mut oof_bits, 3, !list.is_empty())
            }
            Decl::Perspective(p) => set_oof(&mut oof_bits, 4, p.is_some()),
            Decl::Filters(StyleProp::Filter, list) => set_oof(&mut oof_bits, 5, !list.is_empty()),
            Decl::Filters(StyleProp::BackdropFilter, list) => {
                set_oof(&mut oof_bits, 6, !list.is_empty())
            }
            Decl::Wide(p, _) => match p {
                StyleProp::Display => {
                    contents = false;
                    hidden = false;
                }
                StyleProp::Position => sticky = false,
                StyleProp::Order => order = 0,
                StyleProp::ZIndex => z_index = None,
                StyleProp::OverflowX => overflow_x = schema::Overflow::Visible,
                StyleProp::OverflowY => overflow_y = schema::Overflow::Visible,
                StyleProp::Transform => set_oof(&mut oof_bits, 0, false),
                StyleProp::Translate => set_oof(&mut oof_bits, 1, false),
                StyleProp::Rotate => set_oof(&mut oof_bits, 2, false),
                StyleProp::Scale => set_oof(&mut oof_bits, 3, false),
                StyleProp::Perspective => set_oof(&mut oof_bits, 4, false),
                StyleProp::Filter => set_oof(&mut oof_bits, 5, false),
                StyleProp::BackdropFilter => set_oof(&mut oof_bits, 6, false),
                _ => {}
            },
            _ => {}
        }
    }

    DeclFacts {
        order,
        z_index,
        contents,
        hidden,
        contains_oof: oof_bits != 0,
        sticky,
        overflow_x,
        overflow_y,
    }
}
