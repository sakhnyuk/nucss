//! A node's declarations made ready for computing: `Style::Pending` substituted and built,
//! `Style::Wide` applied.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;

use css_schema::{Component, CssWide, Style, StyleProp};

use crate::Vars;
use crate::subst::Subst;

/// [`resolve`]'s result.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved<'d> {
    /// The declarations in cascade order; for a property, the last one wins. No
    /// `Style::Pending` is left. The only `Style::Wide`s left are `initial` on an inherited
    /// property and `inherit` on a property that doesn't inherit (see the crate docs).
    pub decls: Cow<'d, [Style]>,
    /// The properties whose winning declaration was invalid at computed-value time (its value
    /// didn't build after substitution): each is `unset`, i.e. has no declaration in `decls`.
    /// In cascade order, each once. For diagnostics.
    pub invalid: Vec<StyleProp>,
    /// A declaration read a custom property: the result depends on `vars`.
    pub reads_vars: bool,
    /// A `light-dark()` was picked: the result depends on `dark`.
    pub reads_scheme: bool,
}

/// A node's declarations (`decls`, in cascade order, origin, `!important`, layers and
/// specificity already applied), resolved with its custom properties `vars` and its used color
/// scheme `dark`:
///
/// - `Style::Pending { prop, from, value }`: `value` substituted (`var()`s, `light-dark()`) and
///   built as a declaration of `from` (a longhand or a shorthand) with the value grammar; `prop`
///   takes its longhand from it, and the earlier declarations of `prop` go. A value that doesn't
///   build is invalid at computed-value time: `prop` is `unset` (its earlier declarations go
///   too, and it is listed in [`Resolved::invalid`]).
/// - `Style::Wide(prop, kw)`: the earlier declarations of `prop` go. `initial` on an inherited
///   property and `inherit` on one that doesn't inherit stay, for the caller to replace; every
///   other keyword leaves `prop` without a declaration, which is what `unset` means.
///
/// Without a `Pending` or a `Wide` the list is returned as it is (borrowed).
pub fn resolve<'d>(decls: &'d [Style], vars: &Vars, dark: bool) -> Resolved<'d> {
    let mut res = Resolved {
        decls: Cow::Borrowed(decls),
        invalid: Vec::new(),
        reads_vars: false,
        reads_scheme: false,
    };
    if !decls
        .iter()
        .any(|d| matches!(d, Style::Pending { .. } | Style::Wide(..)))
    {
        return res;
    }
    let mut out: Vec<Style> = Vec::with_capacity(decls.len());
    // A shorthand is built once for its longhands, which follow each other.
    let mut built: Option<(&str, &[Component], Built)> = None;
    for d in decls {
        // A later declaration of a property decides it: an earlier invalid one no longer counts.
        let p = d.prop();
        res.invalid.retain(|x| *x != p);
        match d {
            Style::Pending { prop, from, value } => {
                res.reads_vars |= Component::reads_var(value);
                let longhands = match &built {
                    Some((f, v, b)) if *f == from.as_str() && *v == value.as_slice() => b.clone(),
                    _ => {
                        let mut lookup = |n: &str| vars.value(n);
                        let mut s = Subst::new(&mut lookup, Some(dark));
                        let b = s.run(value).and_then(|comps| build(from, comps));
                        res.reads_scheme |= s.picked;
                        built = Some((from.as_str(), value.as_slice(), b.clone()));
                        b
                    }
                };
                out.retain(|o| o.prop() != *prop);
                match longhands
                    .as_deref()
                    .and_then(|ls| ls.iter().find(|s| s.prop() == *prop))
                {
                    Some(s) => out.push(s.clone()),
                    // A `font` without a family keeps the inherited one: no declaration.
                    None if longhands.is_some()
                        && *prop == StyleProp::FontFamily
                        && from == "font" => {}
                    None => {
                        // Nothing built, or a longhand that built to nothing.
                        if longhands.is_none() || prop.name() == Some(from.as_str()) {
                            res.invalid.push(*prop);
                        }
                    }
                }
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
    res.decls = Cow::Owned(out);
    res
}

/// The longhands of a built declaration; `None`: its value doesn't fit.
type Built = Option<Vec<Style>>;

/// [`build`]'s cache: by property and a hash of the value, the values and what they built.
type BuiltCache = HashMap<(String, u64), Vec<(Vec<Component>, Built)>>;

/// The most built declarations [`build`] keeps; past it, it starts again.
const MAX_BUILT: usize = 4096;

thread_local! {
    /// Built declarations by property and substituted value: a thousand rows with one theme
    /// build theirs once.
    static BUILT: RefCell<BuiltCache> = RefCell::new(HashMap::new());
}

/// A declaration of `from` with its `var()`s substituted, built with the value grammar; `None`
/// when the value doesn't fit.
fn build(from: &str, comps: Vec<Component>) -> Built {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    hash_components(&comps, &mut h);
    let key = (from.to_owned(), h.finish());
    if let Some(hit) = BUILT.with(|b| {
        b.borrow()
            .get(&key)
            .and_then(|v| v.iter().find(|(c, _)| *c == comps).map(|(_, s)| s.clone()))
    }) {
        return hit;
    }
    let ts = css_compiler::grammar::from_wire(&comps);
    let built = css_compiler::grammar::declaration(from, &ts).ok();
    BUILT.with(|b| {
        let mut b = b.borrow_mut();
        if b.len() >= MAX_BUILT {
            b.clear();
        }
        b.entry(key).or_default().push((comps, built.clone()));
    });
    return built;

    fn hash_components(cs: &[Component], h: &mut impl Hasher) {
        cs.len().hash(h);
        for c in cs {
            std::mem::discriminant(c).hash(h);
            match c {
                Component::Ident(s) | Component::Hash(s) | Component::Str(s) => s.hash(h),
                Component::Number(n) | Component::Percent(n) => n.to_bits().hash(h),
                Component::Dimension(n, u) => {
                    n.to_bits().hash(h);
                    u.hash(h);
                }
                Component::Function(f, args) => {
                    f.hash(h);
                    for a in args {
                        hash_components(a, h);
                    }
                }
                Component::Delim(d) => d.hash(h),
                _ => {}
            }
        }
    }
}
