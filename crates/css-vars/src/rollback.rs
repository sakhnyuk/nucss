//! `revert` and `revert-layer` (CSS Cascade 5 §7.3.3, §7.3.4), which only the cascade can apply:
//! they roll the cascade back to an earlier origin or layer, and only the cascade knows where each
//! declaration comes from.

use std::borrow::Cow;

use css_schema::{Component, CssWide, CustomDecl, Style};

/// Where a declaration comes from: [`USER_AGENT`] for the element's own defaults (a browser's
/// UA stylesheet); any other value is a layer of the author's, numbered in layer order (an
/// earlier layer lower, the unlayered declarations highest), whatever the declaration's
/// importance.
pub type Group = u64;

/// The user-agent origin.
pub const USER_AGENT: Group = 0;

/// Author-origin presentational hints (HTML attributes such as `dir="rtl"`): below every author
/// rule (layered or unlayered), reverted by `revert` (rolls back to [`USER_AGENT`]), and preserved
/// by `revert-layer` from any author layer (CSS Cascade 5 §6.4.4).
pub const PRESENTATIONAL: Group = 1;

/// A node's declarations in cascade order (each with its [`Group`] in `groups`, as long as
/// `decls`) with `revert` and `revert-layer` applied, for [`crate::resolve`]:
///
/// - `revert` drops the author's earlier declarations of its property and itself: what is left
///   is the user-agent origin's, or, without one, `unset`.
/// - `revert-layer` drops the earlier declarations of its property from its own layer and every
///   later layer, normal or `!important`, and itself: the earlier layers' stand. Without any, it
///   rolls back to the user-agent origin, then to `unset`, as `revert` does. Chrome 158 does
///   this: `revert-layer !important` in the first layer drops a later layer's `!important`
///   declaration too, though that one cascades under it (conformance/css `cascade/revert-layer`).
///
/// Later declarations win over what is left, as everywhere in cascade order. Without either
/// keyword the list is returned as it is.
pub fn rollback<'d>(decls: &'d [Style], groups: &[Group]) -> Cow<'d, [Style]> {
    debug_assert_eq!(decls.len(), groups.len());
    let rolls = |d: &Style| matches!(d, Style::Wide(_, CssWide::Revert | CssWide::RevertLayer));
    if !decls.iter().any(rolls) {
        return Cow::Borrowed(decls);
    }
    let mut out: Vec<(Style, Group)> = Vec::with_capacity(decls.len());
    for (d, g) in decls.iter().zip(groups.iter().copied()) {
        match d {
            Style::Wide(p, kw @ (CssWide::Revert | CssWide::RevertLayer)) => {
                let p = *p;
                out.retain(|(o, og)| {
                    o.prop() != p
                        || match kw {
                            CssWide::Revert => *og == USER_AGENT,
                            _ => *og < g,
                        }
                });
                if !out.iter().any(|(o, _)| o.prop() == p) {
                    // Nothing earlier: no value of its own, which `resolve` reads as `unset`.
                    out.push((Style::Wide(p, CssWide::Unset), g));
                }
            }
            d => out.push((d.clone(), g)),
        }
    }
    Cow::Owned(out.into_iter().map(|(d, _)| d).collect())
}

/// The custom property declarations of a node in cascade order (each with its [`Group`]) with
/// `revert` and `revert-layer` applied, for [`crate::compute`]: `revert-layer` drops the earlier
/// declarations of its name in its own and later layers and itself, so an earlier layer's
/// stands; `revert`
/// drops every earlier one and itself (no origin below the author's declares custom properties),
/// so the property inherits, or takes a registered `inherits: false` one's initial value.
pub fn rollback_custom<'d>(customs: &[&'d CustomDecl], groups: &[Group]) -> Vec<&'d CustomDecl> {
    debug_assert_eq!(customs.len(), groups.len());
    let mut out: Vec<(&CustomDecl, Group)> = Vec::with_capacity(customs.len());
    for (c, g) in customs.iter().copied().zip(groups.iter().copied()) {
        match keyword(c) {
            Some(CssWide::Revert) => out.retain(|(o, _)| o.name != c.name),
            Some(CssWide::RevertLayer) => out.retain(|(o, og)| o.name != c.name || *og < g),
            _ => out.push((c, g)),
        }
    }
    out.into_iter().map(|(c, _)| c).collect()
}

/// The CSS-wide keyword a custom property's value is, alone.
fn keyword(c: &CustomDecl) -> Option<CssWide> {
    match c.value.as_slice() {
        [Component::Ident(k)] => CssWide::from_name(&k.to_ascii_lowercase()),
        _ => None,
    }
}
