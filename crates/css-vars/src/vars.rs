//! A node's custom properties, in one appearance.

use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::rc::Rc;

use css_schema::{Component, CssWide, CustomDecl, Length, PropertyRule};

use crate::subst::{MAX_DEPTH, Subst, reads_light_dark};

/// The computed custom properties of a node, by name (with the two dashes). Cheap to clone: a
/// pointer, shared down every subtree that changes none of them. A name that is absent holds
/// the guaranteed-invalid value (never declared, `initial`, a cycle, a `var()` with no value and
/// no fallback); a `var()` of it takes its fallback.
#[derive(Clone, Debug, Default)]
pub struct Vars(Rc<BTreeMap<String, Rc<[Component]>>>);

/// The same values: a shared map or shared values are equal without comparing their tokens.
impl PartialEq for Vars {
    fn eq(&self, other: &Self) -> bool {
        self.ptr_eq(other)
            || (self.0.len() == other.0.len()
                && self
                    .0
                    .iter()
                    .zip(other.0.iter())
                    .all(|((ka, va), (kb, vb))| ka == kb && (Rc::ptr_eq(va, vb) || va == vb)))
    }
}

impl Vars {
    /// No custom properties.
    pub fn new() -> Self {
        Self::default()
    }

    /// The computed value of `name`; `None` when it has the guaranteed-invalid value. An
    /// unregistered property's value is its tokens with every `var()` substituted (a platform
    /// role, `var(--label)`, stays) and `light-dark()` as written; a registered one with a
    /// syntax has `light-dark()` picked and (when computed with a length resolver, except for
    /// values containing `env()`) canonicalized to computed units.
    pub fn get(&self, name: &str) -> Option<&[Component]> {
        self.0.get(name).map(|v| &**v)
    }

    /// Every property with a value, by name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &[Component])> {
        self.0.iter().map(|(k, v)| (k.as_str(), &**v))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether both are the same shared map: a node whose declarations and `inherits: false`
    /// resets leave the map unchanged shares its parent's. For memoizing work that depends on the
    /// values only.
    pub fn ptr_eq(&self, other: &Vars) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    pub(crate) fn value(&self, name: &str) -> Option<Rc<[Component]>> {
        self.0.get(name).cloned()
    }
}

/// The custom properties of a node from its parent's and what it declares.
///
/// Same as [`compute_with`] without a length resolver (`len = None`): registered properties are
/// validated against their `syntax` and `light-dark()` is picked, while relative lengths stay
/// uncanonicalized.
pub fn compute<D: Borrow<CustomDecl>>(
    parent: Option<&Vars>,
    declared: &[D],
    registered: &[PropertyRule],
    dark: bool,
) -> Vars {
    compute_with(parent, declared, registered, dark, None)
}

/// The custom properties of a node from its parent's and what it declares.
///
/// - `parent`: the parent's `Vars`; `None` at the root.
/// - `declared`: the node's custom property declarations in cascade order (a later one of a name
///   wins). The caller has already applied origin, `!important`, layers and specificity.
/// - `registered`: the stylesheet's `@property` rules. At the root each starts at its initial
///   value; one with `inherits: false` starts there again on every node; a declared value that
///   doesn't fit `syntax` (after substitution) is invalid at computed-value time and the property
///   keeps what it has without the declaration (inherited, or initial).
/// - `dark`: the node's used color scheme. It picks `light-dark()` in the values of registered
///   properties with a syntax (their computed value is the picked color); unregistered values
///   keep `light-dark()` as tokens, picked where they are used ([`crate::resolve`]).
/// - `len`: when `Some`, registered properties with a non-universal `syntax` are canonicalized
///   on the declaring element via `css_compiler::grammar::computed` (lengths → `px`, angles →
///   `deg`, times → `ms`, colors → RGBA; CSS Properties and Values API 1 §2.4), so children
///   inherit the computed value rather than raw tokens.
///
/// Values that read other custom properties are resolved here, as CSS computes them on the
/// element: a name the node declares resolves on the node, another one is the parent's.
pub fn compute_with<D: Borrow<CustomDecl>>(
    parent: Option<&Vars>,
    declared: &[D],
    registered: &[PropertyRule],
    dark: bool,
    len: Option<&dyn Fn(Length) -> f32>,
) -> Vars {
    let trivial =
        registered.is_empty() || (parent.is_some() && registered.iter().all(|p| p.inherits));
    if declared.is_empty() && trivial {
        return parent.cloned().unwrap_or_default();
    }
    // What the node has before its own declarations: its parent's values, the registered
    // initial ones at the root and for the properties that don't inherit.
    let base: Vars = if trivial {
        parent.cloned().unwrap_or_default()
    } else if let Some(p) = parent
        && registered
            .iter()
            .all(|r| r.inherits || holds_initial(p, r, dark))
    {
        // The resets change nothing (the parent was reset the same way): its map is shared.
        p.clone()
    } else {
        let mut map = parent.map(|p| clone_map(&p.0)).unwrap_or_default();
        for p in registered {
            if parent.is_none() || !p.inherits {
                match initial_of(p, dark) {
                    Some(v) => map.insert(p.name.clone(), v),
                    None => map.remove(&p.name),
                };
            }
        }
        Vars(Rc::new(map))
    };
    if declared.is_empty() {
        return base;
    }
    let small = declared.len() <= 8;
    let own = if small {
        let mut entries: Vec<(&str, &CustomDecl)> = Vec::with_capacity(declared.len());
        for d in declared {
            let d = d.borrow();
            let name = d.name.as_str();
            if let Some(slot) = entries.iter_mut().find(|(k, _)| *k == name) {
                slot.1 = d;
            } else {
                entries.push((name, d));
            }
        }
        OwnDecls::Small(entries)
    } else {
        let mut map: BTreeMap<&str, &CustomDecl> = BTreeMap::new();
        for d in declared {
            let d = d.borrow();
            map.insert(d.name.as_str(), d);
        }
        OwnDecls::Large(map)
    };
    let delta: Vec<(&str, Option<Rc<[Component]>>)> = {
        let done = if small {
            DoneMap::Small(Vec::with_capacity(own.len()))
        } else {
            DoneMap::Large(BTreeMap::new())
        };
        let mut r = Resolver {
            own: &own,
            parent,
            base: &base,
            registered,
            dark,
            len,
            done,
            stack: Vec::new(),
        };
        own.for_each_key(|name| {
            r.value(name);
        });
        r.done
            .into_vec()
            .into_iter()
            .filter(|(name, val)| match (base.0.get(*name), val) {
                (None, None) => false,
                (Some(a), Some(b)) => !(Rc::ptr_eq(a, b) || a == b),
                _ => true,
            })
            .collect()
    };
    if delta.is_empty() {
        return base;
    }
    let mut map = Rc::try_unwrap(base.0).unwrap_or_else(|rc| clone_map(&rc));
    for (name, val) in delta {
        match val {
            Some(v) => {
                if let Some(slot) = map.get_mut(name) {
                    *slot = v;
                } else {
                    map.insert(name.to_owned(), v);
                }
            }
            None => {
                map.remove(name);
            }
        }
    }
    Vars(Rc::new(map))
}

#[cfg(test)]
std::thread_local! {
    static MAP_CLONES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn clone_map(map: &BTreeMap<String, Rc<[Component]>>) -> BTreeMap<String, Rc<[Component]>> {
    #[cfg(test)]
    MAP_CLONES.with(|c| c.set(c.get() + 1));
    map.clone()
}

#[cfg(test)]
pub(crate) fn take_map_clones() -> usize {
    MAP_CLONES.with(|c| c.replace(0))
}

/// Whether `vars` has a registered property at its initial value (absent when it has none).
pub(crate) fn holds_initial(vars: &Vars, p: &PropertyRule, dark: bool) -> bool {
    let have = vars.get(&p.name);
    let Some(init) = p.initial.as_deref() else {
        return have.is_none();
    };
    let init_rc;
    let init = if reads_light_dark(init) {
        init_rc = initial_of(p, dark);
        match init_rc.as_deref() {
            Some(v) => v,
            None => return have.is_none(),
        }
    } else {
        init
    };
    if have == Some(init) {
        return true;
    }
    if !p.syntax.is_empty()
        && let Some(have) = have
    {
        // Registered `initial-value` is computationally independent (no relative units); compare
        // canonicalized computed forms when `have` is already in absolute units. Relative units
        // map to NaN so an uncanonicalized `2em` never falsely equals `2px`.
        let px = |l: Length| match l.unit {
            css_schema::LengthUnit::Px => l.value,
            _ => f32::NAN,
        };
        if let (Some(a), Some(b)) = (
            css_compiler::grammar::computed(&p.syntax, have, &px),
            css_compiler::grammar::computed(&p.syntax, init, &px),
        ) {
            return a == b;
        }
    }
    false
}

/// Whether `cs` contains a CSS `env(...)` call (at top level or nested inside a function).
fn reads_env(cs: &[Component]) -> bool {
    cs.iter().any(|c| match c {
        Component::Function(name, args) => {
            name.eq_ignore_ascii_case("env") || args.iter().any(|a| reads_env(a))
        }
        _ => false,
    })
}

/// A registered property's initial value, its `light-dark()` picked.
fn initial_of(p: &PropertyRule, dark: bool) -> Option<Rc<[Component]>> {
    let v = p.initial.as_deref()?;
    if !reads_light_dark(v) {
        return Some(Rc::from(v));
    }
    let mut none = |_: &str| None;
    Subst::new(&mut none, Some(dark)).run(v).map(Rc::from)
}

/// A node's own custom property declarations: linear slice for `<= 8` entries, `BTreeMap` above.
enum OwnDecls<'d> {
    Small(Vec<(&'d str, &'d CustomDecl)>),
    Large(BTreeMap<&'d str, &'d CustomDecl>),
}

impl<'d> OwnDecls<'d> {
    fn len(&self) -> usize {
        match self {
            OwnDecls::Small(v) => v.len(),
            OwnDecls::Large(m) => m.len(),
        }
    }

    fn get_key(&self, name: &str) -> Option<&'d str> {
        match self {
            OwnDecls::Small(v) => v.iter().find(|(k, _)| *k == name).map(|(k, _)| *k),
            OwnDecls::Large(m) => m.get_key_value(name).map(|(&k, _)| k),
        }
    }

    fn get(&self, name: &str) -> &'d CustomDecl {
        match self {
            OwnDecls::Small(v) => v.iter().find(|(k, _)| *k == name).expect("declared").1,
            OwnDecls::Large(m) => m[name],
        }
    }

    fn for_each_key(&self, mut f: impl FnMut(&'d str)) {
        match self {
            OwnDecls::Small(v) => {
                for &(k, _) in v {
                    f(k);
                }
            }
            OwnDecls::Large(m) => {
                for &k in m.keys() {
                    f(k);
                }
            }
        }
    }
}

/// Resolved custom properties for one node: linear vec for `<= 8` entries, `BTreeMap` above.
enum DoneMap<'d> {
    Small(Vec<(&'d str, Option<Rc<[Component]>>)>),
    Large(BTreeMap<&'d str, Option<Rc<[Component]>>>),
}

impl<'d> DoneMap<'d> {
    fn get(&self, name: &str) -> Option<&Option<Rc<[Component]>>> {
        match self {
            DoneMap::Small(v) => v.iter().find(|(k, _)| *k == name).map(|(_, val)| val),
            DoneMap::Large(m) => m.get(name),
        }
    }

    fn insert(&mut self, name: &'d str, val: Option<Rc<[Component]>>) {
        match self {
            DoneMap::Small(v) => {
                if let Some(slot) = v.iter_mut().find(|(k, _)| *k == name) {
                    slot.1 = val;
                } else {
                    v.push((name, val));
                }
            }
            DoneMap::Large(m) => {
                m.insert(name, val);
            }
        }
    }

    fn extend_marks(&mut self, marks: Vec<(&'d str, Option<Rc<[Component]>>)>) {
        match self {
            DoneMap::Small(_) => {
                for (k, v) in marks {
                    self.insert(k, v);
                }
            }
            DoneMap::Large(m) => {
                m.extend(marks);
            }
        }
    }

    fn into_vec(self) -> Vec<(&'d str, Option<Rc<[Component]>>)> {
        match self {
            DoneMap::Small(v) => v,
            DoneMap::Large(m) => m.into_iter().collect(),
        }
    }
}

/// The resolution of one node's declarations.
struct Resolver<'d, 'v> {
    own: &'v OwnDecls<'d>,
    /// The real parent: what `inherit` reads.
    parent: Option<&'v Vars>,
    /// The parent's values with the registered resets: what an undeclared name reads, and what a
    /// registered property falls back to.
    base: &'v Vars,
    registered: &'v [PropertyRule],
    dark: bool,
    len: Option<&'v dyn Fn(Length) -> f32>,
    /// Names resolved so far; `None` is the guaranteed-invalid value.
    done: DoneMap<'d>,
    /// The names being resolved, outermost first.
    stack: Vec<&'d str>,
}

impl<'d> Resolver<'d, '_> {
    fn registration(&self, name: &str) -> Option<&PropertyRule> {
        self.registered.iter().find(|p| p.name == name)
    }

    /// What a property has when its declaration is invalid at computed-value time: `unset`,
    /// which for a registered property is the inherited value or the initial one (`base`), and
    /// for an unregistered one the guaranteed-invalid value (CSS Variables 1 §2.3, Properties
    /// and Values API 1 §2.6).
    fn invalid(&self, name: &str) -> Option<Rc<[Component]>> {
        self.registration(name).and_then(|_| self.base.value(name))
    }

    /// The parent's value, for `inherit`: at the root, a registered property's initial value.
    fn inherited(&self, name: &str) -> Option<Rc<[Component]>> {
        match self.parent {
            Some(p) => p.value(name),
            None => self
                .registration(name)
                .and_then(|r| initial_of(r, self.dark)),
        }
    }

    /// The value of a name referenced by a `var()` on this node.
    fn lookup(&mut self, name: &str) -> Option<Rc<[Component]>> {
        match self.own.get_key(name) {
            Some(n) => self.value(n),
            None => self.base.value(name),
        }
    }

    /// The computed value of `name`, which the node declares.
    fn value(&mut self, name: &'d str) -> Option<Rc<[Component]>> {
        if let Some(v) = self.done.get(name) {
            return v.clone();
        }
        if let Some(at) = self.stack.iter().position(|n| *n == name) {
            // A cycle: every property in it is invalid at computed-value time; the ones that
            // only reference it (below `at` on the stack) are not.
            let marks: Vec<_> = self.stack[at..]
                .iter()
                .map(|n| (*n, self.invalid(n)))
                .collect();
            self.done.extend_marks(marks);
            return self.done.get(name).cloned().flatten();
        }
        if self.stack.len() >= MAX_DEPTH {
            // A chain too long to follow: every property on it is invalid.
            let marks: Vec<_> = self.stack.iter().map(|n| (*n, self.invalid(n))).collect();
            self.done.extend_marks(marks);
            return self.invalid(name);
        }
        let decl = self.own.get(name);
        let reg = self.registration(name).cloned();
        // A CSS-wide keyword alone (CSS Cascade 5 §7.3).
        if let [Component::Ident(k)] = decl.value.as_slice()
            && let Some(kw) = CssWide::from_name(&k.to_ascii_lowercase())
        {
            let v = match kw {
                // An unregistered property's initial value is the guaranteed-invalid one.
                CssWide::Initial => reg.as_ref().and_then(|r| initial_of(r, self.dark)),
                CssWide::Inherit => self.inherited(name),
                // `unset`: inherit, or initial for a registered `inherits: false`. No origin
                // below the author's declares custom properties, so `revert` is `unset`; and
                // `revert-layer` is too here (a shortcut: see the crate docs).
                _ => match &reg {
                    Some(r) if !r.inherits => initial_of(r, self.dark),
                    _ => self.inherited(name),
                },
            };
            self.done.insert(name, v.clone());
            return v;
        }
        // A registered property with a syntax computes `light-dark()` to its branch.
        let scheme = reg
            .as_ref()
            .filter(|r| !r.syntax.is_empty())
            .map(|_| self.dark);
        self.stack.push(name);
        let out = {
            let mut lookup = |n: &str| self.lookup(n);
            Subst::new(&mut lookup, scheme).run(&decl.value)
        };
        self.stack.pop();
        // A cycle found below marked this one already.
        if let Some(v) = self.done.get(name) {
            return v.clone();
        }
        let mut v = out.map(Rc::from);
        if let Some(r) = &reg {
            if v.as_ref()
                .is_none_or(|v| !css_compiler::grammar::fits(&r.syntax, v))
            {
                v = self.invalid(name);
            } else if !r.syntax.is_empty()
                && let Some(len) = self.len
                && let Some(raw) = v.as_deref()
                && !reads_env(raw)
                && let Some(computed) = css_compiler::grammar::computed(&r.syntax, raw, len)
            {
                v = Some(Rc::from(computed));
            }
        }
        self.done.insert(name, v.clone());
        v
    }
}
