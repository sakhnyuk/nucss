//! A node's declarations made ready for computing: `Style::Pending` substituted and built,
//! `Style::Wide` applied.

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use css_schema::{Component, CssWide, Style, StyleProp};

use crate::Vars;
use crate::hash::{FxHashMap, FxHasher};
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
    resolve_with_dir(decls, vars, dark, false)
}

/// As [`resolve`], also resolving any flow-relative logical longhands produced by `var()`
/// substitution according to `rtl` (`true` when the element's computed `direction` is `rtl`).
pub fn resolve_with_dir<'d>(decls: &'d [Style], vars: &Vars, dark: bool, rtl: bool) -> Resolved<'d> {
    resolve_with_dir_filtered(decls, vars, dark, rtl, |_, _, _| true)
}

/// As [`resolve_with_dir`], with a host support check on successfully built
/// pending declarations. A rejected longhand leaves the earlier winner (or
/// invalid value) intact. Invalid substitutions still unset the property.
pub fn resolve_with_dir_filtered<'d>(
    decls: &'d [Style],
    vars: &Vars,
    dark: bool,
    rtl: bool,
    accept: impl Fn(StyleProp, &[Component], &[Style]) -> bool,
) -> Resolved<'d> {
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
    if decls.len() <= 16 {
        return resolve_small(decls, vars, dark, rtl, res, accept);
    }
    let mut out: Vec<Style> = Vec::with_capacity(decls.len());
    // Linked list per property of live positions in `out`, plus tombstones compacted once at
    // the end: each entry is removed at most once, keeping `resolve` linear.
    let mut prev_same: Vec<u32> = Vec::with_capacity(decls.len());
    let mut alive: Vec<bool> = Vec::with_capacity(decls.len());
    let mut heads = PropHead::new();
    let mut any_removed = false;
    // At most one live entry per property in `invalid`, in cascade order of the winning invalid
    // declaration.
    let mut invalid_log: Vec<Option<StyleProp>> = Vec::new();
    let mut invalid_pos: FxHashMap<StyleProp, usize> = FxHashMap::default();
    // A shorthand is built once for its longhands, which follow each other.
    let mut built = None;
    for d in decls {
        // A later declaration of a property decides it: an earlier invalid one no longer counts.
        let p = d.prop();
        let declaration = substitute(d, vars, dark, &mut res, &mut built);
        let longhands = declaration.and_then(|b| b.longhands.as_deref());
        if let (Some(b), Some(styles)) = (declaration, longhands)
            && !accept(p, &b.value, styles)
        {
            continue;
        }
        if !invalid_pos.is_empty()
            && let Some(pos) = invalid_pos.remove(&p)
        {
            invalid_log[pos] = None;
        }
        match d {
            Style::Pending { prop, from, .. } => {
                let mut cur = heads.take(*prop);
                while cur != PropHead::NONE {
                    let i = cur as usize;
                    alive[i] = false;
                    any_removed = true;
                    cur = prev_same[i];
                }
                match longhands
                    .and_then(|ls| ls.iter().find(|s| s.prop().to_physical(rtl) == *prop))
                {
                    Some(s) => {
                        let s = s.clone().resolve_logical(rtl);
                        let idx = out.len() as u32;
                        let prev = heads.replace(*prop, idx);
                        out.push(s);
                        prev_same.push(prev);
                        alive.push(true);
                    }
                    // A `font` without a family keeps the inherited one: no declaration.
                    None if longhands.is_some()
                        && *prop == StyleProp::FontFamily
                        && from == "font" => {}
                    None => {
                        // Nothing built, or a longhand (physical or logical) that built to nothing.
                        let same_longhand = prop.name() == Some(from.as_str())
                            || StyleProp::from_name(from.as_str())
                                .is_some_and(|fp| fp.to_physical(rtl) == *prop);
                        if longhands.is_none() || same_longhand {
                            let pos = invalid_log.len();
                            invalid_log.push(Some(*prop));
                            invalid_pos.insert(*prop, pos);
                        }
                    }
                }
            }
            Style::Wide(p, k) => {
                let mut cur = heads.take(*p);
                while cur != PropHead::NONE {
                    let i = cur as usize;
                    alive[i] = false;
                    any_removed = true;
                    cur = prev_same[i];
                }
                if matches!(
                    (k, p.inherits()),
                    (CssWide::Initial, true) | (CssWide::Inherit, false)
                ) {
                    let idx = out.len() as u32;
                    let prev = heads.replace(*p, idx);
                    out.push(d.clone());
                    prev_same.push(prev);
                    alive.push(true);
                }
            }
            other => {
                let idx = out.len() as u32;
                let prev = heads.replace(p, idx);
                out.push(other.clone());
                prev_same.push(prev);
                alive.push(true);
            }
        }
    }
    if any_removed {
        let mut i = 0;
        out.retain(|_| {
            let keep = alive[i];
            i += 1;
            keep
        });
    }
    if !invalid_pos.is_empty() {
        res.invalid = invalid_log.into_iter().flatten().collect();
    }
    res.decls = Cow::Owned(out);
    res
}

/// Fast path of [`resolve_with_dir`] for small declaration lists (`<= 16`), avoiding the 1 KB
/// `PropHead` table and auxiliary tombstone vectors.
fn resolve_small<'d>(
    decls: &'d [Style],
    vars: &Vars,
    dark: bool,
    rtl: bool,
    mut res: Resolved<'d>,
    accept: impl Fn(StyleProp, &[Component], &[Style]) -> bool,
) -> Resolved<'d> {
    let mut out: Vec<Style> = Vec::with_capacity(decls.len());
    let mut invalid: Vec<StyleProp> = Vec::new();
    let mut built = None;
    for d in decls {
        let p = d.prop();
        let declaration = substitute(d, vars, dark, &mut res, &mut built);
        let longhands = declaration.and_then(|b| b.longhands.as_deref());
        if let (Some(b), Some(styles)) = (declaration, longhands)
            && !accept(p, &b.value, styles)
        {
            continue;
        }
        if !invalid.is_empty() {
            invalid.retain(|x| *x != p);
        }
        match d {
            Style::Pending { prop, from, .. } => {
                out.retain(|s| s.prop() != *prop);
                match longhands
                    .and_then(|ls| ls.iter().find(|s| s.prop().to_physical(rtl) == *prop))
                {
                    Some(s) => {
                        let s = s.clone().resolve_logical(rtl);
                        debug_assert_eq!(s.prop(), *prop);
                        out.push(s);
                    }
                    None if longhands.is_some()
                        && *prop == StyleProp::FontFamily
                        && from == "font" => {}
                    None => {
                        let same_longhand = prop.name() == Some(from.as_str())
                            || StyleProp::from_name(from.as_str())
                                .is_some_and(|fp| fp.to_physical(rtl) == *prop);
                        if longhands.is_none() || same_longhand {
                            invalid.push(*prop);
                        }
                    }
                }
            }
            Style::Wide(p, k) => {
                out.retain(|s| s.prop() != *p);
                if matches!(
                    (k, p.inherits()),
                    (CssWide::Initial, true) | (CssWide::Inherit, false)
                ) {
                    out.push(d.clone());
                }
            }
            other => {
                out.push(other.clone());
            }
        }
    }
    res.invalid = invalid;
    res.decls = Cow::Owned(out);
    res
}

/// Latest live position in `out` for each property: flat table for known codes, map fallback
/// for unknown or future codes.
struct PropHead {
    known: [u32; 256],
    other: FxHashMap<StyleProp, u32>,
}

impl PropHead {
    const NONE: u32 = u32::MAX;

    fn new() -> Self {
        Self {
            known: [Self::NONE; 256],
            other: FxHashMap::default(),
        }
    }

    fn slot(&mut self, p: StyleProp) -> Option<&mut u32> {
        if !matches!(p, StyleProp::Unknown(_)) {
            self.known.get_mut(usize::from(p.code()))
        } else {
            None
        }
    }

    fn replace(&mut self, p: StyleProp, idx: u32) -> u32 {
        match self.slot(p) {
            Some(s) => std::mem::replace(s, idx),
            None => self.other.insert(p, idx).unwrap_or(Self::NONE),
        }
    }

    fn take(&mut self, p: StyleProp) -> u32 {
        match self.slot(p) {
            Some(s) => std::mem::replace(s, Self::NONE),
            None => self.other.remove(&p).unwrap_or(Self::NONE),
        }
    }
}

/// Keep the substituted components beside the grammar result. For example,
/// an omitted background color and an explicit transparent color build to
/// identical longhands, but a host dropping image layers may need the latter.
pub(crate) struct Declaration {
    value: Vec<Component>,
    longhands: Option<Vec<Style>>,
}

type LastBuilt<'d> = Option<(&'d str, &'d [Component], Option<Rc<Declaration>>)>;

fn substitute<'d, 'b>(
    decl: &'d Style,
    vars: &Vars,
    dark: bool,
    res: &mut Resolved<'_>,
    last: &'b mut LastBuilt<'d>,
) -> Option<&'b Declaration> {
    let Style::Pending { from, value, .. } = decl else { return None };
    if !matches!(last, Some((f, v, _)) if *f == from && *v == value.as_slice()) {
        res.reads_vars |= Component::reads_var(value);
        let mut lookup = |n: &str| vars.value(n);
        let mut s = Subst::new(&mut lookup, Some(dark));
        let built = s.run(value).map(|comps| build(from, comps));
        res.reads_scheme |= s.picked;
        *last = Some((from, value, built));
    }
    last.as_ref()?.2.as_deref()
}

/// [`build`]'s cache: by property and a hash of the value, the values and what they built.
#[derive(Default)]
struct BuiltCache {
    by_prop: FxHashMap<String, FxHashMap<u64, Vec<Rc<Declaration>>>>,
    entries: usize,
}

/// The most built declarations [`build`] keeps; past it, it starts again.
const MAX_BUILT: usize = 4096;

thread_local! {
    /// Built declarations by property and substituted value: a thousand rows with one theme
    /// build theirs once.
    static BUILT: RefCell<BuiltCache> = RefCell::new(BuiltCache::default());
}

#[cfg(test)]
thread_local! {
    static BUILD_MISSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn build_cached(from: &str, comps: Vec<Component>) -> Option<Rc<Declaration>> {
    let declaration = build(from, comps);
    declaration.longhands.is_some().then_some(declaration)
}

#[cfg(test)]
pub(crate) fn take_build_misses() -> usize {
    BUILD_MISSES.with(|c| c.replace(0))
}

#[cfg(test)]
pub(crate) fn clear_built_cache() {
    BUILT.with(|b| {
        let mut b = b.borrow_mut();
        b.by_prop.clear();
        b.entries = 0;
    });
}

/// Cache the substituted declaration and its grammar result, including failures.
fn build(from: &str, comps: Vec<Component>) -> Rc<Declaration> {
    use std::hash::{Hash, Hasher};
    let mut h = FxHasher::default();
    hash_components(&comps, &mut h);
    let hash = h.finish();
    if let Some(hit) = BUILT.with(|b| {
        b.borrow()
            .by_prop
            .get(from)
            .and_then(|by_hash| by_hash.get(&hash))
            .and_then(|v| v.iter().find(|d| d.value == comps).cloned())
    }) {
        return hit;
    }
    #[cfg(test)]
    BUILD_MISSES.with(|c| c.set(c.get() + 1));
    let ts = css_compiler::grammar::from_wire(&comps);
    let longhands = css_compiler::grammar::declaration(from, &ts).ok();
    let built = Rc::new(Declaration { value: comps, longhands });
    BUILT.with(|b| {
        let mut b = b.borrow_mut();
        if b.entries >= MAX_BUILT {
            b.by_prop.clear();
            b.entries = 0;
        }
        let by_hash = match b.by_prop.get_mut(from) {
            Some(m) => m,
            None => b.by_prop.entry(from.to_owned()).or_default(),
        };
        by_hash.entry(hash).or_default().push(built.clone());
        b.entries += 1;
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
