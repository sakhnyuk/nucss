//! What matching reads of the host's tree ([`MatchTree`]), and a cache of sibling positions a
//! host can keep ([`Siblings`]).

use std::cell::{Cell, RefCell};
use crate::hash::FxHashMap;
use std::hash::Hash;

use css_schema::ComponentId;
use css_schema::catalog::component::SPAN;

/// What matching reads of the node tree: the component, the classes, the parent, the children
/// and the states of a node.
pub trait MatchTree {
    type Key: Copy + PartialEq;
    fn component(&self, n: Self::Key) -> ComponentId;
    /// The node's classes, in any order; duplicates are harmless.
    fn classes(&self, n: Self::Key) -> &[String];
    fn parent(&self, n: Self::Key) -> Option<Self::Key>;
    fn children(&self, n: Self::Key) -> &[Self::Key];

    /// Every [`css_schema::State`] bit the node is in now: `PRESSED`, `FOCUSED`, `CHECKED`,
    /// `HOVER`, `DISABLED`, `INVALID`, `FOCUS_WITHIN`, `ENABLED`, `READ_WRITE`. The host supplies all
    /// of them (including `FOCUS_WITHIN`, the focus on the node or below it). They match on any compound of a
    /// selector and inside `:not()`, `:is()`, `:where()`, `:has()` and `:nth-child(of S)`.
    fn states(&self, n: Self::Key) -> u16;

    /// The node's own attributes (`data-*`, `aria-*`): names in ASCII lowercase, each once.
    fn attributes(&self, _n: Self::Key) -> &[(Box<str>, Box<str>)] {
        &[]
    }

    /// The value of the node's attribute `name` (ASCII lowercase: `data-state`); `None` when it has
    /// none. By default from [`MatchTree::attributes`]; a host adds the attributes it reflects from
    /// other state (`disabled`). `class` is not asked: the matcher reads it from
    /// [`MatchTree::classes`].
    fn attribute(&self, n: Self::Key, name: &str) -> Option<&str> {
        self.attributes(n)
            .iter()
            .find(|(k, _)| &**k == name)
            .map(|(_, v)| &**v)
    }

    /// Whether the node is an anonymous inline box — a string between spans: as
    /// CSS's text, it matches no selector and has no place among the elements beside it.
    fn is_text(&self, _n: Self::Key) -> bool {
        false
    }

    /// Whether the node has text of its own, which makes it not `:empty` as text does in CSS.
    fn has_text(&self, _n: Self::Key) -> bool {
        false
    }

    /// Whether the node's HTML/tree directionality (from its own or nearest ancestor's `dir`
    /// attribute, never from CSS `direction`) is right-to-left, for `:dir(rtl)` / `:dir(ltr)`.
    fn is_rtl(&self, _n: Self::Key) -> bool {
        false
    }

    /// Counts siblings looked at (tests).
    fn steps(&self, _n: usize) {}

    /// The bloom filter of the node's ancestors' components and classes ([`crate::own_bloom`]
    /// of each, or-ed), which rules out the complex rules whose ancestors can't be there. By
    /// default it walks up to the root; a host that keeps it per node (one or of the parent's
    /// filter and the parent's own bits) answers in O(1).
    fn ancestor_bloom(&self, n: Self::Key) -> [u64; 4] {
        crate::matcher::bloom_of(self, n)
    }

    /// A number the host gives each kind of node (component and set of classes), the same for
    /// nodes of the same kind, so that their simple rules are looked up by it rather than by
    /// their classes; `None`: look up by the classes.
    fn kind_id(&self, _n: Self::Key) -> Option<u32> {
        None
    }

    /// Where a node is among its siblings, by position and among its component. By default
    /// [`scan_position`], in the siblings' number of steps; a host can answer from a
    /// [`Siblings`] cache instead.
    fn position(&self, n: Self::Key) -> Position {
        scan_position(self, n)
    }

    /// Where a node is among its parent's children; the root is the first of one.
    fn place(&self, n: Self::Key) -> Place<'_, Self::Key> {
        match self.parent(n) {
            Some(p) => {
                let kids = self.children(p);
                let at = kids.iter().position(|k| *k == n);
                self.steps(at.map_or(kids.len(), |i| i + 1));
                match at {
                    Some(i) => Place {
                        before: &kids[..i],
                        after: &kids[i + 1..],
                    },
                    None => Place::ALONE,
                }
            }
            None => Place::ALONE,
        }
    }
}

/// [`MatchTree::position`] by scanning the node's siblings.
pub fn scan_position<T: MatchTree + ?Sized>(t: &T, n: T::Key) -> Position {
    let pl = t.place(n);
    let kind = t.component(n);
    let among_strings = kind == SPAN;
    let elements = |l: &[T::Key]| {
        t.steps(l.len());
        if among_strings {
            l.iter().filter(|k| !t.is_text(**k)).count()
        } else {
            l.len()
        }
    };
    let of_type = |l: &[T::Key]| {
        t.steps(l.len());
        l.iter()
            .filter(|k| t.component(**k) == kind && !t.is_text(**k))
            .count()
    };
    let index = elements(pl.before) + 1;
    let type_index = of_type(pl.before) + 1;
    Position {
        index,
        count: index + elements(pl.after),
        type_index,
        type_count: type_index + of_type(pl.after),
    }
}

/// A node's place among its siblings: the siblings on each side.
pub struct Place<'a, K> {
    pub before: &'a [K],
    pub after: &'a [K],
}

impl<K> Place<'_, K> {
    pub const ALONE: Self = Place {
        before: &[],
        after: &[],
    };
}

/// A node's position among its siblings, 1-based. Beside a span, positions are among elements:
/// the strings between spans aren't counted; `type_*` count the elements of the node's own
/// component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub index: usize,
    pub count: usize,
    pub type_index: usize,
    pub type_count: usize,
}

impl Position {
    pub const ALONE: Self = Position {
        index: 1,
        count: 1,
        type_index: 1,
        type_count: 1,
    };
}

/// One child's place in a [`SiblingIndex`], 1-based.
#[derive(Clone, Copy, Debug)]
struct Slot {
    /// In the list.
    raw: u32,
    /// Among the elements (not the strings between spans).
    element: u32,
    /// Among the elements of its component; 0 for a string.
    of_type: u32,
}

/// The positions in one list of siblings: built once in O(siblings) and reused by
/// every structural match against the list until the list changes.
#[derive(Debug)]
struct SiblingIndex<K> {
    at: FxHashMap<K, Slot>,
    /// The list it was built from: its length and its last child, a cheap check that it still is.
    len: usize,
    last: Option<K>,
    elements: u32,
    of_type: FxHashMap<ComponentId, u32>,
    /// The host reported one or more appends since this index was last synced; cleared once
    /// [`SiblingIndex::extend`] catches up.
    appended: bool,
}

impl<K> Default for SiblingIndex<K> {
    fn default() -> Self {
        SiblingIndex {
            at: FxHashMap::default(),
            len: 0,
            last: None,
            elements: 0,
            of_type: FxHashMap::default(),
            appended: false,
        }
    }
}

impl<K: Copy + Eq + Hash> SiblingIndex<K> {
    /// Adds `kids[self.len..]`, the children after those indexed.
    fn extend<T: MatchTree<Key = K> + ?Sized>(&mut self, t: &T, kids: &[K]) {
        t.steps(kids.len() - self.len);
        for &k in &kids[self.len..] {
            let text = t.is_text(k);
            if !text {
                self.elements += 1;
            }
            let of_type = if text {
                0
            } else {
                let c = self.of_type.entry(t.component(k)).or_default();
                *c += 1;
                *c
            };
            self.len += 1;
            self.at.insert(
                k,
                Slot {
                    raw: u32::try_from(self.len).unwrap_or(u32::MAX),
                    element: self.elements,
                    of_type,
                },
            );
        }
        self.last = kids.last().copied();
        self.appended = false;
    }

    /// Whether it was built from `kids`, or from the start of them (as far as one look tells).
    fn fits(&self, kids: &[K]) -> bool {
        self.len <= kids.len() && (self.len == 0 || kids.get(self.len - 1) == self.last.as_ref())
    }

    /// `n`'s position, as an element of `kind`; `None` when `n` isn't in the list.
    fn position(&self, n: K, kind: ComponentId) -> Option<Position> {
        let at = self.at.get(&n)?;
        let type_count = self.of_type.get(&kind).copied().unwrap_or(0) as usize;
        let span = kind == SPAN;
        Some(Position {
            index: if span { at.element } else { at.raw } as usize,
            count: if span {
                self.elements as usize
            } else {
                self.len
            },
            type_index: at.of_type as usize,
            type_count,
        })
    }
}

/// The sibling indexes of a tree, by parent: what a host keeps to answer
/// [`MatchTree::position`] in O(1) after one O(siblings) pass per list. The host calls
/// [`Siblings::appended`] when a child is appended to `parent`'s list, and [`Siblings::forget`]
/// on any other change (insert before the end, remove, move) and when a node is removed.
///
/// A list is indexed as the host's tree has it.
#[derive(Debug)]
pub struct Siblings<K> {
    lists: RefCell<FxHashMap<K, SiblingIndex<K>>>,
    non_empty: Cell<bool>,
}

impl<K> Default for Siblings<K> {
    fn default() -> Self {
        Siblings {
            lists: RefCell::new(FxHashMap::default()),
            non_empty: Cell::new(false),
        }
    }
}

impl<K: Copy + Eq + Hash> Siblings<K> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drops what is known of `parent`'s children.
    #[inline]
    pub fn forget(&self, parent: K) {
        if !self.non_empty.get() {
            return;
        }
        let mut map = self.lists.borrow_mut();
        map.remove(&parent);
        if map.is_empty() {
            self.non_empty.set(false);
        }
    }

    /// Marks `parent`'s indexed list as having had a child appended at the end, so the next
    /// [`Siblings::position`] extends the existing index instead of rebuilding it.
    #[inline]
    pub fn appended(&self, parent: K) {
        if !self.non_empty.get() {
            return;
        }
        if let Some(index) = self.lists.borrow_mut().get_mut(&parent) {
            index.appended = true;
        }
    }

    /// How many parents' lists are indexed.
    #[inline]
    pub fn len(&self) -> usize {
        if !self.non_empty.get() {
            return 0;
        }
        self.lists.borrow().len()
    }

    /// Whether no list is indexed.
    #[inline]
    pub fn is_empty(&self) -> bool {
        !self.non_empty.get()
    }

    /// Drops every index.
    #[inline]
    pub fn clear(&self) {
        if !self.non_empty.get() {
            return;
        }
        self.lists.borrow_mut().clear();
        self.non_empty.set(false);
    }

    /// `n`'s position among its siblings in `t`, from the index of its parent's children (built
    /// or extended first).
    pub fn position<T: MatchTree<Key = K> + ?Sized>(&self, t: &T, n: K) -> Position {
        let Some(p) = t.parent(n) else {
            return Position::ALONE;
        };
        let kind = t.component(n);
        let kids = t.children(p);
        let mut map = self.lists.borrow_mut();
        let index = map.entry(p).or_default();
        self.non_empty.set(true);
        // A list that changed without `forget` (or `appended` for a pure append) is a bug of the
        // host: debug builds fail here, release builds build the index again.
        let stale = !index.fits(kids)
            || (index.len > 0 && index.len != kids.len() && !index.appended);
        if stale {
            debug_assert!(false, "a sibling index outlived its list");
            *index = SiblingIndex::default();
        }
        if index.len < kids.len() {
            index.extend(t, kids);
        } else {
            index.appended = false;
        }
        index.position(n, kind).unwrap_or(Position::ALONE)
    }
}
