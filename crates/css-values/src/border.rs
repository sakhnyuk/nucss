//! Border style and width declaration helpers independent of Taffy.

use css_schema::{self as schema, Style as Decl, StyleProp};

/// `medium`, the initial `border-width`, in pt.
pub const MEDIUM: f32 = 3.0;

/// The last `border-*-style` of each side (top, right, bottom, left) — `None` for a side
/// without one, or whose last is a CSS-wide keyword (none of them inherits: the initial value,
/// `none`) — and whether its last width declaration is a width (a CSS-wide keyword puts back
/// the initial `medium`).
pub fn border_decls(decls: &[Decl]) -> ([Option<schema::LineStyle>; 4], [bool; 4]) {
    let (mut styles, mut widths) = ([None; 4], [false; 4]);
    for d in decls {
        match d {
            Decl::BorderTopStyle(k) => styles[0] = Some(*k),
            Decl::BorderRightStyle(k) => styles[1] = Some(*k),
            Decl::BorderBottomStyle(k) => styles[2] = Some(*k),
            Decl::BorderLeftStyle(k) => styles[3] = Some(*k),
            Decl::BorderTopWidth(_) => widths[0] = true,
            Decl::BorderRightWidth(_) => widths[1] = true,
            Decl::BorderBottomWidth(_) => widths[2] = true,
            Decl::BorderLeftWidth(_) => widths[3] = true,
            Decl::Wide(p, _) => match p {
                StyleProp::BorderTopStyle => styles[0] = None,
                StyleProp::BorderRightStyle => styles[1] = None,
                StyleProp::BorderBottomStyle => styles[2] = None,
                StyleProp::BorderLeftStyle => styles[3] = None,
                StyleProp::BorderTopWidth => widths[0] = false,
                StyleProp::BorderRightWidth => widths[1] = false,
                StyleProp::BorderBottomWidth => widths[2] = false,
                StyleProp::BorderLeftWidth => widths[3] = false,
                _ => {}
            },
            _ => {}
        }
    }
    (styles, widths)
}

/// Whether a border style draws nothing (its side's width computes to 0).
pub fn no_border(s: schema::LineStyle) -> bool {
    matches!(s, schema::LineStyle::None | schema::LineStyle::Hidden)
}

#[cfg(test)]
mod tests {
    use super::*;
    use css_schema::{CssWide, Length, LengthUnit};

    #[test]
    fn border_decls_tracks_last_style_and_width() {
        let decls = [
            Decl::BorderTopStyle(schema::LineStyle::Solid),
            Decl::BorderTopWidth(Length {
                value: 2.0,
                unit: LengthUnit::Px,
            }),
            Decl::BorderRightStyle(schema::LineStyle::Dashed),
            Decl::Wide(StyleProp::BorderRightStyle, CssWide::Initial),
        ];
        let (styles, widths) = border_decls(&decls);
        assert_eq!(styles, [Some(schema::LineStyle::Solid), None, None, None]);
        assert_eq!(widths, [true, false, false, false]);
        assert!(no_border(schema::LineStyle::None));
        assert!(no_border(schema::LineStyle::Hidden));
        assert!(!no_border(schema::LineStyle::Solid));
        assert_eq!(MEDIUM, 3.0);
    }
}
