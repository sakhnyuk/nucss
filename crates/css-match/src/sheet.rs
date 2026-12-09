//! A stylesheet with its rule indexes ([`Sheet`], [`ComplexIndex`]), and the checks that make an
//! untrusted one usable ([`checked`]).

use crate::hash::{FxHashMap, FxHashSet};

use css_schema::{
    Combinator, ComponentId, Compound, MediaFeature, MediaQuery, Pseudo, Selector, State, Style,
    StyleRule, StyleSheet,
};

use crate::media::MAX_MEDIA_DEPTH;

/// The most rules one node keeps: beyond it a stylesheet is hostile, and the node keeps the
/// last ones in cascade order.
pub const MAX_NODE_RULES: usize = 4096;

/// What kind of problem a [`Diagnostic`] reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagKind {
    /// Bytes that are no stylesheet.
    Undecodable,
    /// Part of the stylesheet breaks a limit or names what isn't there: it is dropped or never
    /// holds.
    StylesheetInvalid,
    /// Declarations this version doesn't know were dropped.
    UnknownStyle,
}

/// A problem found in a stylesheet or while matching it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub kind: DiagKind,
    pub message: String,
}

impl Diagnostic {
    pub(crate) fn new(kind: DiagKind, message: impl Into<String>) -> Self {
        Diagnostic {
            kind,
            message: message.into(),
        }
    }
}

/// A stylesheet checked for use ([`checked`]), with its indexes: rules by their subject's first
/// class, by its component, and the rest; the complex rules again ([`ComplexIndex`]); each
/// rule's cascade order.
#[derive(Debug)]
pub struct Sheet {
    sheet: StyleSheet,
    /// Whether each `@media` condition reads `prefers-reduced-motion`.
    motion_conds: Vec<bool>,
    pub(crate) by_class: FxHashMap<String, Vec<u32>>,
    pub(crate) by_component: FxHashMap<ComponentId, Vec<u32>>,
    pub(crate) other: Vec<u32>,
    /// Every class a rule names.
    names: FxHashSet<String>,
    /// The classes a rule reads on a node other than its subject ([`Sheet::class_read_by_others`]).
    others: FxHashSet<String>,
    /// The attributes a rule reads on a node other than its subject
    /// ([`Sheet::attribute_read_by_others`]).
    attribute_others: FxHashSet<String>,
    /// Every compound that names a state, anywhere in a rule: its element, its classes and the
    /// states it names ([`Sheet::states_of`]).
    state_compounds: Vec<(Option<ComponentId>, Vec<String>, u16)>,
    complex: ComplexIndex,
    /// Built at the first change that needs it, not at load: a sheet's load is on an app's start.
    invalidation: std::sync::OnceLock<crate::invalidation::Invalidation>,
    /// Per rule: its layer and specificity, what the cascade sorts by before the source order.
    order: Vec<(u32, (u32, u32))>,
}

impl Sheet {
    /// The stylesheet, checked ([`checked`]) and indexed; with what the check reported.
    pub fn new(sheet: &StyleSheet) -> (Sheet, Vec<Diagnostic>) {
        let mut diag = Vec::new();
        let sheet = Sheet::indexed(checked(sheet, &mut diag));
        (sheet, diag)
    }

    /// An owned stylesheet, checked in-place and indexed; with what the check reported.
    pub fn from_owned(sheet: StyleSheet) -> (Sheet, Vec<Diagnostic>) {
        let mut diag = Vec::new();
        let sheet = Sheet::indexed(checked_owned(sheet, &mut diag));
        (sheet, diag)
    }

    /// A stylesheet from the compiler's postcard bytes (`nuc-css`, `css_compiler::compile`).
    pub fn from_bytes(bytes: &[u8]) -> Result<(Sheet, Vec<Diagnostic>), Diagnostic> {
        css_schema::depth::reset();
        match postcard::from_bytes::<StyleSheet>(bytes) {
            Ok(s) => Ok(Sheet::from_owned(s)),
            Err(e) => Err(Diagnostic::new(
                DiagKind::Undecodable,
                if css_schema::depth::overflowed() {
                    "the stylesheet nests deeper than the decoder's limit".to_owned()
                } else {
                    format!("the bytes are no stylesheet: {e}")
                },
            )),
        }
    }

    fn indexed(sheet: StyleSheet) -> Self {
        let n = sheet.rules.len();
        let mut by_class: FxHashMap<String, Vec<u32>> = FxHashMap::default();
        let mut by_component: FxHashMap<ComponentId, Vec<u32>> = FxHashMap::default();
        let mut other = Vec::new();
        let mut names = FxHashSet::default();
        let mut others = FxHashSet::default();
        let mut attribute_others = FxHashSet::default();
        let mut state_compounds = Vec::new();
        let mut complex = ComplexIndex::with_capacity(n);
        let mut order = Vec::with_capacity(n);

        for (idx, r) in sheet.rules.iter().enumerate() {
            let s = &r.selector;
            selector_classes(s, 0, &mut names);
            for (_, c) in &s.rest {
                for cl in &c.classes {
                    insert_str(&mut others, cl);
                }
                compound_attributes(c, 0, &mut attribute_others);
            }
            for c in std::iter::once(&s.subject).chain(s.rest.iter().map(|(_, c)| c)) {
                pseudo_classes(c, 0, &mut others);
                for p in c.pseudo.iter().filter_map(|p| p.known()) {
                    for l in pseudo_lists(p) {
                        selector_attributes(l, 1, &mut attribute_others);
                    }
                }
            }
            state_compounds_of(s, None, 0, &mut state_compounds);
            let i = u32::try_from(idx).unwrap_or(u32::MAX);
            match (s.subject.classes.first(), s.subject.component) {
                (Some(c), _) => by_class.entry(c.clone()).or_default().push(i),
                (None, Some(k)) => by_component.entry(k).or_default().push(i),
                (None, None) => other.push(i),
            }
            complex.index_rule(i, r);
            order.push((r.layer.map_or(u32::MAX, u32::from), s.specificity()));
        }

        let invalidation = std::sync::OnceLock::new();
        let motion_conds = sheet.media.iter().map(|q| reads_motion(q, 1)).collect();
        Sheet {
            sheet,
            motion_conds,
            by_class,
            by_component,
            other,
            names,
            others,
            attribute_others,
            state_compounds,
            complex,
            invalidation,
            order,
        }
    }

    /// The checked stylesheet: rule indices of this crate index its `rules`.
    pub fn stylesheet(&self) -> &StyleSheet {
        &self.sheet
    }

    /// The rules whose match depends on more than a node's own kind.
    pub fn complex(&self) -> &ComplexIndex {
        &self.complex
    }

    /// What a change of a state, a class or an attribute on a node can restyle elsewhere.
    pub fn invalidation(&self) -> &crate::invalidation::Invalidation {
        self.invalidation
            .get_or_init(|| crate::invalidation::Invalidation::new(&self.sheet))
    }

    /// Whether a rule names the class, in any compound.
    pub fn names_class(&self, class: &str) -> bool {
        self.names.contains(class)
    }

    /// Whether a rule can read the class on a node other than its subject: in a compound other
    /// than its subject (an ancestor, a sibling) or inside a pseudo-class's selectors (`:is()`,
    /// `:not()`, `:where()`, `:has()`, `:nth-child(… of S)`), which can reach other nodes. A
    /// class that isn't changes the match of its node alone.
    pub fn class_read_by_others(&self, class: &str) -> bool {
        self.others.contains(class) || self.attribute_others.contains("class")
    }

    /// As [`Sheet::class_read_by_others`], for an attribute (`data-state`).
    pub fn attribute_read_by_others(&self, name: &str) -> bool {
        self.attribute_others.contains(name)
    }

    /// The states a rule can read on a node of this element and these classes: those of every
    /// compound that names a state and could be the node (its element, its classes among the
    /// node's), wherever it is in its rule (`.group:hover .x` reads `:hover` on a `.group`). A
    /// state no such compound names never changes a match of the node.
    pub fn states_of(&self, component: ComponentId, classes: &[String]) -> u16 {
        self.state_compounds
            .iter()
            .filter(|(k, cs, _)| {
                k.is_none_or(|k| k == component) && cs.iter().all(|c| classes.contains(c))
            })
            .fold(0, |acc, (_, _, s)| acc | s)
    }

    /// Whether `@media` condition `i` reads `prefers-reduced-motion` (the author's own
    /// transitions under reduced motion).
    pub fn cond_reads_motion(&self, i: u16) -> bool {
        self.motion_conds
            .get(usize::from(i))
            .copied()
            .unwrap_or(false)
    }

    /// The cascade order of rule `i`: its layer rank (the unlayered rules, `u32::MAX`, last), its
    /// specificity, its place in the source. Ascending is weakest first for normal
    /// declarations. An `important` rule sorts by the same key; the cascade puts important
    /// declarations above normal ones and reverses the layer order among them — this crate does
    /// not.
    pub fn cascade_key(&self, i: u32) -> (u32, (u32, u32), u32) {
        let (layer, spec) = self.order.get(i as usize).copied().unwrap_or_default();
        (layer, spec, i)
    }
}

/// The rules of a stylesheet whose match depends on more than the node's own kind: those with
/// combinators or pseudo-classes beyond the subject's states.
#[derive(Debug, Default)]
pub struct ComplexIndex {
    pub(crate) by_class: FxHashMap<String, Vec<u32>>,
    pub(crate) by_component: FxHashMap<ComponentId, Vec<u32>>,
    /// Rules whose subject has no class and no element but names a node's own attribute
    /// (`[data-state=open]`), by that attribute: a node without it never looks at them.
    pub(crate) by_attribute: FxHashMap<String, Vec<u32>>,
    pub(crate) other: Vec<u32>,
    /// Per rule of the stylesheet: what its ancestors must have, as bloom bits (zero for a
    /// simple rule).
    pub(crate) ancestors: Vec<[u64; 4]>,
    /// Per rule: whether it reads what a node doesn't know when it is created — the siblings
    /// after it or its children (`:last-child`, `:nth-last-child()`, `:empty`, `:has()`…). What
    /// a rule reads of the siblings before a node (`+`, `~`, `:first-child`, `:nth-child()`)
    /// is known when nodes are created in order.
    pub(crate) late: Vec<bool>,
    /// Whether any rule reads siblings or positions (a change of a child list matches the
    /// children again).
    ///
    /// The combinator a `:has()` argument starts with is not counted:
    /// `.a:has(+ .b)` alone leaves this false (only `late` and `reads_children` are set), though
    /// inserting a `.b` changes the match of the sibling before it. The incremental restyle has
    /// to cover that case itself (or this flag be widened).
    pub structural: bool,
    /// Whether one does so in a compound other than its subject (a change of a child list
    /// matches the children's subtrees again too).
    pub structural_above: bool,
    /// Whether one reads children (`:empty`, `:has()`): a change of a child list matches the
    /// parent and the ancestors again too.
    pub reads_children: bool,
    /// The compounds other than a subject that read children (`:has()`, `:empty`, also inside
    /// `:is()`, `:not()`, `:where()`), as `(rule, index in its selector's rest)`: a node's
    /// match of them ([`crate::Matcher::reader_bits`]) decides how its descendants and later
    /// siblings match. Empty: no node needs to keep such bits.
    pub readers: Vec<(u32, u16)>,
    /// Which state bits rules read beyond a subject's own `states`, by what a change of them on
    /// a node can affect.
    pub states: StateReads,
}

/// Where the rules of a stylesheet read state bits, besides the subject compound's own
/// `states` (which [`crate::NodeMatch::states`] lists per node and [`crate::Sheet::applying`]
/// checks without matching again). For a node X whose state bit `b` changed:
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StateReads {
    /// `b & own != 0`: X itself must be matched again — the bit is read inside a list of a
    /// compound that is X (`.x:not(:hover)`, `.x:is(:focus, :hover)`, `:nth-child(of :checked)`).
    pub own: u16,
    /// `b & other != 0`: the nodes that can see X through a combinator or `of S` must be matched
    /// again — X's descendants, X's siblings, and their descendants (`.group:hover .x`,
    /// `.a:checked + .b`, `:nth-child(2 of :checked)`).
    pub other: u16,
    /// `b & has != 0`: the bit is read inside `:has()`: X's ancestors, their siblings and
    /// everything below them must be matched again (`.card:has(:focus)`). Conservative.
    pub has: u16,
}

impl ComplexIndex {
    fn with_capacity(rules: usize) -> Self {
        ComplexIndex {
            ancestors: Vec::with_capacity(rules),
            late: Vec::with_capacity(rules),
            ..ComplexIndex::default()
        }
    }

    fn index_rule(&mut self, i: u32, r: &StyleRule) {
        let simple = r.selector.is_simple();
        self.ancestors.push(if simple {
            [0; 4]
        } else {
            ancestor_bits(&r.selector)
        });
        let shape = shape_of(&r.selector, 0);
        self.late.push(!simple && shape.late);
        if simple {
            return;
        }
        self.structural |= shape.structural;
        self.structural_above |= shape.structural_above;
        self.reads_children |= shape.children;
        state_reads(&r.selector, true, true, false, 0, &mut self.states);
        for (k, (_, c)) in r.selector.rest.iter().enumerate() {
            if compound_reads_children(c, 0) {
                self.readers.push((i, u16::try_from(k).unwrap_or(u16::MAX)));
            }
        }
        let sub = &r.selector.subject;
        if let Some(c) = sub.classes.first() {
            self.by_class.entry(c.clone()).or_default().push(i);
        } else {
            let sets = classes_needed_by_lists(sub, 0);
            if !sets.is_empty() && sets.iter().all(|s| !s.is_empty()) {
                if let Some(common) = sets[0]
                    .iter()
                    .find(|c| sets[1..].iter().all(|other| other.contains(*c)))
                {
                    self.by_class.entry(common.clone()).or_default().push(i);
                } else {
                    let mut seen: Vec<&str> = Vec::with_capacity(sets.len());
                    for s in &sets {
                        let c = s[0].as_str();
                        if !seen.contains(&c) {
                            seen.push(c);
                            self.by_class.entry(c.to_owned()).or_default().push(i);
                        }
                    }
                }
            } else if let Some(k) = sub.component {
                self.by_component.entry(k).or_default().push(i);
            } else if let Some(a) = own_attribute(sub) {
                self.by_attribute.entry(a.to_owned()).or_default().push(i);
            } else {
                self.other.push(i);
            }
        }
    }

    /// Whether the stylesheet has any rule matched per node.
    pub fn is_empty(&self) -> bool {
        self.by_class.is_empty()
            && self.by_component.is_empty()
            && self.by_attribute.is_empty()
            && self.other.is_empty()
    }

    /// Whether rule `i` reads the siblings after a node or its children.
    pub fn is_late(&self, i: u32) -> bool {
        self.late.get(i as usize).copied().unwrap_or(false)
    }

    /// The complex rules that match node `n` (subject states aside, see
    /// [`crate::Matcher::fits`]): their indices, ascending. `late` false leaves out the rules
    /// that read what the node doesn't know when it is created, and says whether one of them
    /// could match (the node is to be matched again once its children and later siblings are
    /// there).
    pub fn matching<T: crate::MatchTree>(
        &self,
        sheet: &StyleSheet,
        m: &mut crate::Matcher<'_, T>,
        n: T::Key,
        late: bool,
    ) -> (Vec<u32>, bool) {
        let t = m.tree;
        let classes = t.classes(n);
        let component = t.component(n);
        let bloom = t.ancestor_bloom(n);
        let mut out: Vec<u32> = Vec::new();
        let mut later = false;
        let by_attribute = (!self.by_attribute.is_empty())
            .then(|| t.attributes(n))
            .unwrap_or_default();
        let lists = classes
            .iter()
            .filter_map(|c| self.by_class.get(c))
            .chain(self.by_component.get(&component))
            .chain(by_attribute.iter().filter_map(|(k, _)| self.by_attribute.get(&**k)))
            .chain(std::iter::once(&self.other));
        for list in lists {
            for &i in list {
                if out.contains(&i) {
                    continue;
                }
                let need = &self.ancestors[i as usize];
                if (0..4).any(|k| need[k] & !bloom[k] != 0) {
                    continue;
                }
                let Some(r) = sheet.rules.get(i as usize) else {
                    continue;
                };
                if !late && self.late[i as usize] {
                    let s = &r.selector.subject;
                    later |= s.component.is_none_or(|k| k == component)
                        && s.classes.iter().all(|c| classes.iter().any(|x| x == c));
                    continue;
                }
                if m.fits(&r.selector, n) {
                    out.push(i);
                }
            }
        }
        out.sort_unstable();
        (out, later)
    }

    /// Matches a pre-deduplicated slice of `(rule_idx, ancestors_bloom)` candidates for a node
    /// with no own attributes (from [`crate::Sheet::kind_complex_candidates`]).
    pub(crate) fn matching_candidates<T: crate::MatchTree>(
        &self,
        sheet: &StyleSheet,
        m: &mut crate::Matcher<'_, T>,
        n: T::Key,
        late: bool,
        candidates: &[(u32, [u64; 4])],
    ) -> (Vec<u32>, bool) {
        let t = m.tree;
        let bloom = t.ancestor_bloom(n);
        let mut out: Vec<u32> = Vec::new();
        let mut later = false;
        for &(i, need) in candidates {
            if (0..4).any(|k| need[k] & !bloom[k] != 0) {
                continue;
            }
            let Some(r) = sheet.rules.get(i as usize) else {
                continue;
            };
            if !late && self.late[i as usize] {
                let s = &r.selector.subject;
                let component = t.component(n);
                let classes = t.classes(n);
                later |= s.component.is_none_or(|k| k == component)
                    && s.classes.iter().all(|c| classes.iter().any(|x| x == c));
                continue;
            }
            if m.fits(&r.selector, n) {
                out.push(i);
            }
        }
        out.sort_unstable();
        (out, later)
    }
}

/// Collects where a selector reads states (see [`StateReads`]). `top`: it is a rule's selector,
/// whose subject's own `states` are the node's match's (not collected). `own`: its subject is
/// the node being matched. `in_has`: inside `:has()`.
fn state_reads(
    sel: &Selector,
    top: bool,
    own: bool,
    in_has: bool,
    depth: u32,
    out: &mut StateReads,
) {
    if depth > Selector::MAX_NESTING {
        return;
    }
    let compounds =
        std::iter::once((true, &sel.subject)).chain(sel.rest.iter().map(|(_, c)| (false, c)));
    for (subject, c) in compounds {
        let is_own = own && subject;
        if !(top && subject) {
            if in_has {
                out.has |= c.states;
            } else if is_own {
                out.own |= c.states;
            } else {
                out.other |= c.states;
            }
        }
        for p in c.pseudo.iter().filter_map(|p| p.known()) {
            match p {
                Pseudo::Not(l) | Pseudo::Is(l) | Pseudo::Where(l) => {
                    for s in l {
                        state_reads(s, false, is_own, in_has, depth + 1, out);
                    }
                }
                Pseudo::Has(l) => {
                    for r in l {
                        state_reads(&r.selector, false, false, true, depth + 1, out);
                    }
                }
                // `of S` is matched against the node and against its siblings.
                Pseudo::NthChild(n) | Pseudo::NthLastChild(n) => {
                    for s in n.of.iter().flatten() {
                        state_reads(s, false, is_own, in_has, depth + 1, out);
                        state_reads(s, false, false, in_has, depth + 1, out);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Whether a compound reads children: `:empty`, `:has()`, or a selector list that does.
fn compound_reads_children(c: &Compound, depth: u32) -> bool {
    if depth > Selector::MAX_NESTING {
        return false;
    }
    c.pseudo.iter().filter_map(|p| p.known()).any(|p| match p {
        Pseudo::Empty | Pseudo::Has(_) => true,
        Pseudo::Not(l) | Pseudo::Is(l) | Pseudo::Where(l) => l.iter().any(|s| {
            std::iter::once(&s.subject)
                .chain(s.rest.iter().map(|(_, c)| c))
                .any(|c| compound_reads_children(c, depth + 1))
        }),
        _ => false,
    })
}

/// The classes a compound's `:is()` / `:where()` lists need on the node itself (an alternative's subject
/// compound), one set per choice of alternatives: `:is(.a, .b):where(.c)` gives `[a, c]` and `[b, c]`. A list
/// with an alternative that needs no class adds nothing (any node may match it); `:not()` adds nothing. Past
/// [`MAX_CHOICES`] sets, nothing is added: a wider answer is still a right one (a state observer too many,
/// never one too few).
pub(crate) fn classes_needed_by_lists(c: &Compound, depth: u32) -> Vec<Vec<String>> {
    const MAX_CHOICES: usize = 32;
    let mut sets: Vec<Vec<String>> = vec![Vec::new()];
    if depth > Selector::MAX_NESTING {
        return sets;
    }
    for p in c.pseudo.iter().filter_map(|p| p.known()) {
        let (Pseudo::Is(l) | Pseudo::Where(l)) = p else { continue };
        let mut options: Vec<Vec<String>> = Vec::new();
        for s in l {
            for extra in classes_needed_by_lists(&s.subject, depth + 1) {
                let mut option = s.subject.classes.clone();
                option.extend(extra.into_iter().filter(|x| !s.subject.classes.contains(x)));
                options.push(option);
            }
        }
        if options.is_empty() || options.iter().any(Vec::is_empty) {
            continue;
        }
        if sets.len().saturating_mul(options.len()) > MAX_CHOICES {
            return vec![Vec::new()];
        }
        sets = sets
            .iter()
            .flat_map(|set| {
                options.iter().map(move |option| {
                    let mut both = set.clone();
                    both.extend(option.iter().filter(|x| !set.contains(x)).cloned());
                    both
                })
            })
            .collect();
    }
    sets
}

/// The compounds of a selector that name a state, in any compound and any list. `same`: the
/// element and classes of the compound the selector is an argument of when its subject is that
/// same node (`:not()`, `:is()`, `:where()`): the subject has them too.
fn state_compounds_of(
    s: &Selector,
    same: Option<(Option<ComponentId>, &[String])>,
    depth: u32,
    out: &mut Vec<(Option<ComponentId>, Vec<String>, u16)>,
) {
    if depth > Selector::MAX_NESTING {
        return;
    }
    let compounds =
        std::iter::once((&s.subject, same)).chain(s.rest.iter().map(|(_, c)| (c, None)));
    for (c, same) in compounds {
        let mut component = c.component;
        let mut classes = c.classes.clone();
        if let Some((k, cs)) = same {
            component = component.or(k);
            classes.extend(cs.iter().filter(|x| !c.classes.contains(x)).cloned());
        }
        if c.states != 0 {
            // The classes `:is()` / `:where()` lists put on this same node are needed too: one entry per
            // choice of alternatives (Tailwind's `group-active:` reads `:where(.group):active`).
            for extra in classes_needed_by_lists(c, depth) {
                let mut needed = classes.clone();
                needed.extend(extra.into_iter().filter(|x| !classes.contains(x)));
                out.push((component, needed, c.states));
            }
        }
        for p in c.pseudo.iter().filter_map(|p| p.known()) {
            match p {
                Pseudo::Not(l) | Pseudo::Is(l) | Pseudo::Where(l) => l.iter().for_each(|s| {
                    state_compounds_of(s, Some((component, &classes)), depth + 1, out)
                }),
                Pseudo::Has(l) => l
                    .iter()
                    .for_each(|r| state_compounds_of(&r.selector, None, depth + 1, out)),
                Pseudo::NthChild(n)
                | Pseudo::NthLastChild(n)
                | Pseudo::NthOfType(n)
                | Pseudo::NthLastOfType(n) => {
                    n.of.iter()
                        .flatten()
                        .for_each(|s| state_compounds_of(s, None, depth + 1, out))
                }
                _ => {}
            }
        }
    }
}

/// The selector lists of a pseudo-class (`:is()`, `:not()`, `:where()`, `:has()`, `of S`).
fn pseudo_lists(p: &Pseudo) -> Vec<&Selector> {
    match p {
        Pseudo::Not(l) | Pseudo::Is(l) | Pseudo::Where(l) => l.iter().collect(),
        Pseudo::Has(l) => l.iter().map(|r| &r.selector).collect(),
        Pseudo::NthChild(n) | Pseudo::NthLastChild(n) | Pseudo::NthOfType(n) | Pseudo::NthLastOfType(n) => {
            n.of.iter().flatten().collect()
        }
        _ => Vec::new(),
    }
}

#[inline]
fn insert_str(set: &mut FxHashSet<String>, s: &str) {
    if !set.contains(s) {
        set.insert(s.to_owned());
    }
}

/// The attributes a compound names, its lists' included.
fn compound_attributes(c: &Compound, depth: u32, out: &mut FxHashSet<String>) {
    for p in c.pseudo.iter().filter_map(|p| p.known()) {
        match p {
            Pseudo::Attr(a) => insert_str(out, &a.name),
            Pseudo::Dir(_) => insert_str(out, "dir"),
            _ => {}
        }
        for l in pseudo_lists(p) {
            selector_attributes(l, depth + 1, out);
        }
    }
}

/// Every attribute a selector names, in any compound and any list.
fn selector_attributes(s: &Selector, depth: u32, out: &mut FxHashSet<String>) {
    if depth > Selector::MAX_NESTING {
        return;
    }
    for c in std::iter::once(&s.subject).chain(s.rest.iter().map(|(_, c)| c)) {
        compound_attributes(c, depth, out);
    }
}

/// Every class named inside a compound's pseudo-classes' selectors.
fn pseudo_classes(c: &Compound, depth: u32, out: &mut FxHashSet<String>) {
    for p in c.pseudo.iter().filter_map(|p| p.known()) {
        match p {
            Pseudo::Not(l) | Pseudo::Is(l) | Pseudo::Where(l) => {
                l.iter().for_each(|s| selector_classes(s, depth + 1, out));
            }
            Pseudo::Has(l) => l
                .iter()
                .for_each(|r| selector_classes(&r.selector, depth + 1, out)),
            Pseudo::NthChild(n)
            | Pseudo::NthLastChild(n)
            | Pseudo::NthOfType(n)
            | Pseudo::NthLastOfType(n) => {
                n.of.iter()
                    .flatten()
                    .for_each(|s| selector_classes(s, depth + 1, out))
            }
            _ => {}
        }
    }
}

/// Every class a selector names, in any compound and any list.
fn selector_classes(s: &Selector, depth: u32, out: &mut FxHashSet<String>) {
    if depth > Selector::MAX_NESTING {
        return;
    }
    for c in std::iter::once(&s.subject).chain(s.rest.iter().map(|(_, c)| c)) {
        for cl in &c.classes {
            insert_str(out, cl);
        }
        for p in c.pseudo.iter().filter_map(|p| p.known()) {
            match p {
                Pseudo::Not(l) | Pseudo::Is(l) | Pseudo::Where(l) => {
                    l.iter().for_each(|s| selector_classes(s, depth + 1, out));
                }
                Pseudo::Has(l) => l
                    .iter()
                    .for_each(|r| selector_classes(&r.selector, depth + 1, out)),
                Pseudo::NthChild(n) | Pseudo::NthLastChild(n) => {
                    n.of.iter()
                        .flatten()
                        .for_each(|s| selector_classes(s, depth + 1, out))
                }
                _ => {}
            }
        }
    }
}

/// What a selector reads beyond its subject's own kind.
#[derive(Clone, Copy, Debug, Default)]
struct SelShape {
    /// The siblings after a node, or its children.
    late: bool,
    /// Siblings or positions at all; and in a compound that isn't the subject.
    structural: bool,
    structural_above: bool,
    children: bool,
}

fn shape_of(sel: &Selector, depth: u32) -> SelShape {
    let mut out = SelShape::default();
    if depth > Selector::MAX_NESTING {
        return out;
    }
    let compounds =
        std::iter::once((true, &sel.subject)).chain(sel.rest.iter().map(|(_, c)| (false, c)));
    for (subject, c) in compounds {
        let mut structural = false;
        for p in c.pseudo.iter().filter_map(|p| p.known()) {
            match p {
                Pseudo::Empty => {
                    out.late = true;
                    out.children = true;
                }
                Pseudo::Has(list) => {
                    out.late = true;
                    out.children = true;
                    absorb(
                        &mut out,
                        &mut structural,
                        list.iter().map(|r| &r.selector),
                        depth,
                    );
                }
                Pseudo::Not(list) | Pseudo::Is(list) | Pseudo::Where(list) => {
                    absorb(&mut out, &mut structural, list.iter(), depth);
                }
                Pseudo::LastChild
                | Pseudo::OnlyChild
                | Pseudo::LastOfType
                | Pseudo::OnlyOfType
                | Pseudo::NthLastOfType(_) => {
                    out.late = true;
                    structural = true;
                }
                Pseudo::NthLastChild(n) => {
                    out.late = true;
                    structural = true;
                    absorb(&mut out, &mut structural, n.of.iter().flatten(), depth);
                }
                Pseudo::NthChild(n) => {
                    structural = true;
                    absorb(&mut out, &mut structural, n.of.iter().flatten(), depth);
                }
                Pseudo::FirstChild | Pseudo::FirstOfType | Pseudo::NthOfType(_) => {
                    structural = true;
                }
                // The node's own part: it matches as the node does. An attribute is the node's own.
                Pseudo::Part(_) | Pseudo::Attr(_) | Pseudo::Dir(_) => {}
            }
        }
        out.structural |= structural;
        if structural && !subject {
            out.structural_above = true;
        }
    }
    if sel
        .rest
        .iter()
        .any(|(k, _)| matches!(k, Combinator::Next | Combinator::Later))
    {
        out.structural = true;
        out.structural_above = true;
    }
    out
}

/// What the selectors of a list read, into the shape of the selector they are in.
fn absorb<'s>(
    out: &mut SelShape,
    structural: &mut bool,
    list: impl Iterator<Item = &'s Selector>,
    depth: u32,
) {
    for s in list {
        let i = shape_of(s, depth + 1);
        out.late |= i.late;
        out.children |= i.children;
        *structural |= i.structural;
        out.structural_above |= i.structural_above;
    }
}

/// Two bloom bits of a class, component, or attribute: two of the filter's 256,
/// from the top two bytes of the key's mixed hash (the word from the upper two bits,
/// the bit from the lower six).
#[inline]
pub(crate) fn bloom_bits(key: u64) -> ((usize, u64), (usize, u64)) {
    let h = key.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let b1 = h >> 56;
    let b2 = (h >> 48) & 0xff;
    (
        ((b1 >> 6) as usize, 1u64 << (b1 & 63)),
        ((b2 >> 6) as usize, 1u64 << (b2 & 63)),
    )
}

#[inline]
pub(crate) fn bloom_add(out: &mut [u64; 4], key: u64) {
    let ((i1, m1), (i2, m2)) = bloom_bits(key);
    out[i1] |= m1;
    out[i2] |= m2;
}

pub(crate) fn class_key(c: &str) -> u64 {
    // FNV-1a.
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in c.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub(crate) fn component_key(k: ComponentId) -> u64 {
    0x8000_0000_0000_0000 | (u64::from(k.catalog) << 16) | u64::from(k.index)
}

/// The bloom bits a node gives its descendants' ancestor filter ([`crate::MatchTree::ancestor_bloom`]):
/// its component and its classes.
pub fn own_bloom(component: ComponentId, classes: &[String]) -> [u64; 4] {
    own_bloom_with(component, classes, &[])
}

/// [`own_bloom`] with the node's own attributes ([`crate::MatchTree::attributes`]).
pub fn own_bloom_with(
    component: ComponentId,
    classes: &[String],
    attributes: &[(Box<str>, Box<str>)],
) -> [u64; 4] {
    let mut out = [0u64; 4];
    bloom_add(&mut out, component_key(component));
    for c in classes {
        bloom_add(&mut out, class_key(c));
    }
    for (a, _) in attributes {
        bloom_add(&mut out, attribute_key(a));
    }
    out
}

/// A bloom key of an attribute name, apart from a class of the same name.
pub(crate) fn attribute_key(name: &str) -> u64 {
    class_key(name) ^ 0x5bd1_e995_7f4a_7c15
}

/// The first of a compound's own attributes (`data-*`, `aria-*`, `role`: those a node keeps, not
/// those a host reflects from other state), outside its lists.
fn own_attribute(c: &Compound) -> Option<&str> {
    own_attributes(c).next()
}

fn own_attributes(c: &Compound) -> impl Iterator<Item = &str> {
    c.pseudo.iter().filter_map(|p| match p.known() {
        Some(Pseudo::Attr(a))
            if a.name.starts_with("data-")
                || a.name.starts_with("aria-")
                || matches!(a.name.as_str(), "role" | "dir") =>
        {
            Some(a.name.as_str())
        }
        _ => None,
    })
}

/// The bloom bits of what a node's ancestors must have for the selector to match: every
/// compound joined to the one on its right by `>` or a descendant combinator. That compound is
/// the subject, an ancestor of it, or a sibling of one of them, so its parent and ancestors are
/// the subject's ancestors: `.list > .on ~ *` needs a `.list` above the subject, though `.on`
/// is a sibling (one before it, or one before an ancestor).
fn ancestor_bits(sel: &Selector) -> [u64; 4] {
    let mut out = [0u64; 4];
    for (k, c) in &sel.rest {
        if !matches!(k, Combinator::Descendant | Combinator::Child) {
            continue;
        }
        if let Some(comp) = c.component {
            bloom_add(&mut out, component_key(comp));
        }
        for cl in &c.classes {
            bloom_add(&mut out, class_key(cl));
        }
        for a in own_attributes(c) {
            bloom_add(&mut out, attribute_key(a));
        }
    }
    out
}

/// Whether a condition reads `prefers-reduced-motion`.
fn reads_motion(q: &MediaQuery, depth: u32) -> bool {
    if depth > MAX_MEDIA_DEPTH {
        return false;
    }
    match q {
        MediaQuery::All(qs) | MediaQuery::Any(qs) => qs.iter().any(|q| reads_motion(q, depth + 1)),
        MediaQuery::Not(q) => reads_motion(q, depth + 1),
        MediaQuery::Supports(_) | MediaQuery::Style { .. } => false,
        MediaQuery::Feature(f) => matches!(f.known(), Some(MediaFeature::ReducedMotion(_))),
    }
}

fn depth_ok(q: &MediaQuery, depth: u32) -> bool {
    if depth > MAX_MEDIA_DEPTH {
        return false;
    }
    match q {
        MediaQuery::All(qs) | MediaQuery::Any(qs) => qs.iter().all(|q| depth_ok(q, depth + 1)),
        MediaQuery::Not(q) => depth_ok(q, depth + 1),
        MediaQuery::Feature(_) | MediaQuery::Supports(_) | MediaQuery::Style { .. } => true,
    }
}

/// A copy of `sheet` that can be used: too many rules drop the stylesheet; a rule whose
/// condition index is out of range, whose selector breaks a limit or names a state this version
/// doesn't know is dropped; a condition nested too deep never holds; a declaration this version
/// doesn't know is dropped. Classes are sorted and distinct.
pub fn checked(sheet: &StyleSheet, diag: &mut Vec<Diagnostic>) -> StyleSheet {
    if sheet.rules.len() > StyleSheet::MAX_RULES {
        diag.push(Diagnostic::new(
            DiagKind::StylesheetInvalid,
            format!(
                "{} rules, more than {}: the stylesheet is not used",
                sheet.rules.len(),
                StyleSheet::MAX_RULES
            ),
        ));
        return StyleSheet::default();
    }
    checked_owned(sheet.clone(), diag)
}

/// Validates and normalizes an owned [`StyleSheet`] in-place without cloning rules, declarations,
/// properties, or images. Produces the same diagnostics and output as [`checked`].
fn checked_owned(mut sheet: StyleSheet, diag: &mut Vec<Diagnostic>) -> StyleSheet {
    let mut bad = |what: String| diag.push(Diagnostic::new(DiagKind::StylesheetInvalid, what));
    if sheet.rules.len() > StyleSheet::MAX_RULES {
        bad(format!(
            "{} rules, more than {}: the stylesheet is not used",
            sheet.rules.len(),
            StyleSheet::MAX_RULES
        ));
        return StyleSheet::default();
    }
    for (i, q) in sheet.media.iter_mut().enumerate() {
        if !depth_ok(q, 1) {
            bad(format!("condition {i} is nested too deep: it never holds"));
            *q = MediaQuery::Any(Vec::new());
        }
    }
    let media_len = sheet.media.len();
    let containers_len = sheet.containers.len();
    let mut dropped = 0usize;
    let mut idx = 0usize;
    sheet.rules.retain_mut(|rule| {
        let i = idx;
        idx += 1;
        if rule.media.is_some_and(|m| usize::from(m) >= media_len) {
            bad(format!("rule {i} names a condition that isn't there"));
            return false;
        }
        if rule
            .container
            .is_some_and(|c| usize::from(c) >= containers_len)
        {
            bad(format!(
                "rule {i} names a container condition that isn't there"
            ));
            return false;
        }
        match normalize(&mut rule.selector, 0) {
            Ok(()) => {}
            Err(Shape::TooLarge(what)) => {
                bad(format!("rule {i} {what}"));
                return false;
            }
            // A state this version doesn't know never happens: the rule can't match.
            Err(Shape::Never) => return false,
        }
        // A declaration this version doesn't know — an unknown property, keyword, role or unit,
        // a number that isn't finite — is dropped, as CSS drops an invalid one.
        let before = rule.decls.len();
        rule.decls
            .retain(|d| d.known().is_some_and(Style::is_known));
        dropped += before - rule.decls.len();
        true
    });
    for (i, c) in sheet.containers.iter_mut().enumerate() {
        if !c.queries.iter().all(|q| depth_ok(&q.condition, 1)) {
            bad(format!(
                "container condition {i} is nested too deep: it never holds"
            ));
            *c = css_schema::ContainerCondition {
                queries: vec![css_schema::ContainerQuery {
                    name: None,
                    condition: MediaQuery::Any(Vec::new()),
                }],
            };
        }
    }
    if dropped > 0 {
        diag.push(Diagnostic::new(
            DiagKind::UnknownStyle,
            format!(
                "{dropped} declarations of the stylesheet this version doesn't know were dropped"
            ),
        ));
    }
    let ok = |m: u16| usize::from(m) < media_len;
    sheet.keyframes.retain_mut(|k| {
        if !k.media.is_none_or(ok) {
            return false;
        }
        for f in &mut k.frames {
            f.offsets
                .retain(|o| o.is_finite() && (0.0..=1.0).contains(o));
            f.decls.retain(|d| d.known().is_some_and(Style::is_known));
            f.conditional.retain(|(m, _)| ok(*m));
            for (_, decls) in &mut f.conditional {
                decls.retain(|d| d.known().is_some_and(Style::is_known));
            }
        }
        true
    });
    sheet
}

/// Why a selector can't be used as it came.
enum Shape {
    /// Past a limit: the rule is dropped, with a diagnostic.
    TooLarge(String),
    /// It names a state this version doesn't know: it never matches.
    Never,
}

/// Checks a selector against the limits and sorts the classes of every compound.
fn normalize(sel: &mut Selector, depth: u32) -> Result<(), Shape> {
    if depth > Selector::MAX_NESTING {
        return Err(Shape::TooLarge(format!(
            "nests selector lists deeper than {}",
            Selector::MAX_NESTING
        )));
    }
    if sel.rest.len() + 1 > Selector::MAX_COMPOUNDS {
        return Err(Shape::TooLarge(format!(
            "has more than {} compounds",
            Selector::MAX_COMPOUNDS
        )));
    }
    let compounds = std::iter::once(&mut sel.subject).chain(sel.rest.iter_mut().map(|(_, c)| c));
    for c in compounds {
        if c.classes.len() > Selector::MAX_CLASSES {
            return Err(Shape::TooLarge(format!(
                "has more than {} classes",
                Selector::MAX_CLASSES
            )));
        }
        if c.states & !State::ALL != 0 {
            return Err(Shape::Never);
        }
        c.classes.sort();
        c.classes.dedup();
        for p in &mut c.pseudo {
            let Some(p) = p.known_mut() else { continue };
            let lists: Vec<&mut Selector> = match p {
                Pseudo::Not(l) | Pseudo::Is(l) | Pseudo::Where(l) => l.iter_mut().collect(),
                Pseudo::Has(l) => l.iter_mut().map(|r| &mut r.selector).collect(),
                Pseudo::NthChild(n) | Pseudo::NthLastChild(n) => {
                    n.of.iter_mut().flatten().collect()
                }
                _ => Vec::new(),
            };
            for s in lists {
                normalize(s, depth + 1)?;
            }
        }
    }
    Ok(())
}
