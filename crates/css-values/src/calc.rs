//! `calc()` expressions that Taffy resolves while it lays out.
//!
//! A Taffy style holds a [`CalcHandle`], not the expression: an index into [`Calcs`]. The engine
//! keeps one table for all its nodes and answers Taffy's `resolve_calc_value` with
//! [`Calcs::resolve`].
//!
//! Ownership: every handle [`Calcs::add`] makes is *pending* until the engine gives the style
//! that holds it to a node. At that point the engine calls [`Calcs::take_pending`] and stores the
//! returned indices with the node; when the node gets another style (or is removed), it hands
//! its old indices back to [`Calcs::release`]. A style that is made and then thrown away without
//! being given to a node must also have its pending handles released.

#[cfg(feature = "taffy")]
use taffy::CalcHandle;

/// A `calc()` with a percentage, its lengths and `env()` variables resolved: what is left is a
/// function of what the percentage is of, which Taffy knows while it lays out.
#[derive(Clone, Debug, PartialEq)]
pub enum CalcExpr {
    /// `pt + fraction × basis`.
    Linear(f32, f32),
    Sum(Vec<CalcExpr>),
    Scale(Box<CalcExpr>, f32),
    Min(Vec<CalcExpr>),
    Max(Vec<CalcExpr>),
    /// The size a size keyword gives the box (`calc-size()`'s `size`, CSS Values 5): the engine
    /// measures it before each layout ([`Calcs::set_size`]). An expression holds one basis.
    Size(css_schema::SizeBasis),
}

impl CalcExpr {
    /// The value for what its percentages are of; a [`CalcExpr::Size`] is 0.
    pub fn eval(&self, basis: f32) -> f32 {
        self.eval_sized(basis, 0.0)
    }

    /// The value for what its percentages are of, and for the size of its basis keyword.
    pub fn eval_sized(&self, basis: f32, size: f32) -> f32 {
        match self {
            CalcExpr::Linear(pt, fraction) => pt + fraction * basis,
            CalcExpr::Sum(ts) => ts.iter().map(|t| t.eval_sized(basis, size)).sum(),
            CalcExpr::Scale(e, k) => e.eval_sized(basis, size) * k,
            CalcExpr::Min(ts) => ts
                .iter()
                .map(|t| t.eval_sized(basis, size))
                .reduce(f32::min)
                .unwrap_or(0.0),
            CalcExpr::Max(ts) => ts
                .iter()
                .map(|t| t.eval_sized(basis, size))
                .reduce(f32::max)
                .unwrap_or(0.0),
            CalcExpr::Size(_) => size,
        }
    }

    /// The size keyword the expression reads (`calc-size()`), if it reads one.
    pub fn size_basis(&self) -> Option<css_schema::SizeBasis> {
        match self {
            CalcExpr::Linear(..) => None,
            CalcExpr::Size(b) => Some(*b),
            CalcExpr::Scale(e, _) => e.size_basis(),
            CalcExpr::Sum(v) | CalcExpr::Min(v) | CalcExpr::Max(v) => v.iter().find_map(CalcExpr::size_basis),
        }
    }

    /// Whether it reads what its percentages are of.
    pub fn has_fraction(&self) -> bool {
        match self {
            CalcExpr::Linear(_, f) => *f != 0.0,
            CalcExpr::Scale(e, _) => e.has_fraction(),
            CalcExpr::Sum(v) | CalcExpr::Min(v) | CalcExpr::Max(v) => {
                v.iter().any(CalcExpr::has_fraction)
            }
            CalcExpr::Size(_) => false,
        }
    }
}

/// Number of low bits in an opaque owner id used for the slot index (up to 1,048,576 slots).
#[cfg(feature = "taffy")]
const INDEX_BITS: u32 = 20;
#[cfg(feature = "taffy")]
const INDEX_MASK: u32 = (1 << INDEX_BITS) - 1;
/// 12-bit generation tag (`0..=4095`): after 4095 reuses of the same slot the tag wraps and can
/// alias an uncollected stale id/handle from 4096 allocations earlier.
#[cfg(feature = "taffy")]
const GEN_MASK: u32 = (1 << (32 - INDEX_BITS)) - 1;

#[cfg(feature = "taffy")]
#[derive(Debug)]
struct Slot {
    generation: u16,
    expr: Option<CalcExpr>,
}

/// The `calc()` expressions of the styles of a tree. The handles made since the last
/// [`Calcs::take_pending`] belong to the next style the engine gives a node, and are free again
/// when they are [released](Calcs::release).
///
/// Owner ids returned by [`Calcs::take_pending`] and stored in [`Sized::index`] are opaque `u32`
/// values packing `(generation << 20) | slot_index`. Reusing a freed slot bumps its 12-bit
/// generation so a stale release or stale [`CalcHandle`] will not free or resolve the new
/// expression. Caveat: after 4095 reuses of the same slot the 12-bit generation wraps and can
/// alias again.
#[cfg(feature = "taffy")]
#[derive(Debug, Default)]
pub struct Calcs {
    slots: Vec<Slot>,
    free: Vec<u32>,
    pending: Vec<u32>,
    /// The live expressions that read a size keyword, with the size measured for them and the
    /// node they lay out (an owner the engine gives with [`Calcs::claim`]; 0 until then).
    sized: Vec<Sized>,
    /// The live expressions of values in flight that are laid out a whole number of grid steps
    /// from their end value ([`Calcs::add_stepped`]).
    stepped: Vec<Stepped>,
}

/// A value in flight laid out a whole number of grid steps away from its end value: `end` and
/// the value are resolved against the same basis, and their difference is rounded to `1 / scale`.
#[cfg(feature = "taffy")]
#[derive(Clone, Debug, PartialEq)]
struct Stepped {
    /// Opaque `(generation << 20) | slot_index` id.
    index: u32,
    end: CalcExpr,
    scale: f32,
    /// The least used value (0 for a property that takes no negative value).
    min: f32,
}

/// An expression of [`Calcs`] that reads a size keyword (`calc-size()`).
#[cfg(feature = "taffy")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sized {
    /// Opaque `(generation << 20) | slot_index` id.
    pub index: u32,
    pub owner: usize,
    pub size: f32,
}

#[cfg(feature = "taffy")]
impl Calcs {
    fn encode(slot_index: u32, generation: u16) -> u32 {
        ((u32::from(generation) & GEN_MASK) << INDEX_BITS) | (slot_index & INDEX_MASK)
    }

    fn decode(id: u32) -> (usize, u16) {
        ((id & INDEX_MASK) as usize, ((id >> INDEX_BITS) & GEN_MASK) as u16)
    }

    fn is_live(&self, id: u32) -> bool {
        let (idx, generation) = Self::decode(id);
        self.slots
            .get(idx)
            .is_some_and(|s| s.generation == generation && s.expr.is_some())
    }

    /// Stores an expression and returns the handle a style refers to it by. The handle is
    /// pending until [`Calcs::take_pending`]. The table holds at most `2^20` (1,048,576) slots.
    pub fn add(&mut self, expr: CalcExpr) -> CalcHandle {
        let sized = expr.size_basis().is_some();
        let id = match self.free.pop() {
            Some(idx) => {
                let slot = &mut self.slots[idx as usize];
                slot.generation = (slot.generation + 1) & (GEN_MASK as u16);
                slot.expr = Some(expr);
                Self::encode(idx, slot.generation)
            }
            None => {
                let idx = self.slots.len();
                assert!(idx <= INDEX_MASK as usize, "Calcs table capacity exceeded");
                self.slots.push(Slot {
                    generation: 0,
                    expr: Some(expr),
                });
                Self::encode(idx as u32, 0)
            }
        };
        self.pending.push(id);
        if sized {
            self.sized.push(Sized {
                index: id,
                owner: 0,
                size: 0.0,
            });
        }
        Self::handle(id)
    }

    /// The value of an expression for what its percentages are of; 0 for a handle that is not
    /// of this table. Non-finite results follow CSS Values 4 §10.12: `±∞` clamps to `±f32::MAX`
    /// and `NaN` becomes 0. A percentage is of a size, and a size is not negative: a basis below
    /// 0 counts as 0. An indefinite basis is NaN (Taffy's `resolve_calc_value`): an expression
    /// without a percentage has its value all the same, one with a percentage is NaN, and behaves
    /// as a percentage of an indefinite size does.
    pub fn resolve(&self, handle: CalcHandle, basis: f32) -> f32 {
        self.resolve_inner(handle, basis, None)
    }

    /// Resolve with the keyword size supplied by the current formatting context. A flex line or
    /// grid area can change between probes, so this value never replaces the stored measurement.
    pub fn resolve_with_size(&self, handle: CalcHandle, basis: f32, size: f32) -> f32 {
        self.resolve_inner(handle, basis, Some(size))
    }

    fn resolve_inner(&self, handle: CalcHandle, basis: f32, size: Option<f32>) -> f32 {
        let Some(e) = self.expr(handle) else {
            return 0.0;
        };
        let basis = if basis.is_nan() {
            if e.has_fraction() {
                return f32::NAN;
            }
            0.0
        } else {
            basis.max(0.0)
        };
        // No `calc-size()` is live: no expression reads a size, and none is looked through for one.
        let v = if self.sized.is_empty() {
            e.eval(basis)
        } else {
            e.eval_sized(basis, size.unwrap_or_else(|| self.size(handle)))
        };
        let v = match self.stepped(handle) {
            Some(s) => {
                let end = f64::from(s.end.eval(basis));
                let scale = f64::from(s.scale);
                ((end + ((f64::from(v) - end) * scale).round() / scale) as f32).max(s.min)
            }
            None => v,
        };
        clamp_non_finite(v)
    }

    fn stepped(&self, handle: CalcHandle) -> Option<&Stepped> {
        if self.stepped.is_empty() {
            return None;
        }
        let id = Self::index(handle)?;
        if !self.is_live(id) {
            return None;
        }
        self.stepped.iter().find(|s| s.index == id)
    }

    /// Stores the expression of a value in flight toward `end`: it resolves to `end`'s value plus
    /// their difference rounded to a whole number of steps of `1 / scale` (`scale` > 0), and not
    /// below `min`. So what follows a box whose value is in flight moves by whole steps, and two
    /// values in flight with the same timing whose sum stays (one grows as the other shrinks) keep
    /// it: their rounded differences cancel. Pending as [`Calcs::add`]'s handles are.
    pub fn add_stepped(
        &mut self,
        expr: CalcExpr,
        end: CalcExpr,
        scale: f32,
        min: f32,
    ) -> CalcHandle {
        let handle = self.add(expr);
        if let Some(index) = Self::index(handle) {
            self.stepped.push(Stepped {
                index,
                end,
                scale,
                min,
            });
        }
        handle
    }

    fn index(handle: CalcHandle) -> Option<u32> {
        u32::try_from((handle.to_bits() >> 3).checked_sub(1)?).ok()
    }

    /// The size measured for an expression that reads a size keyword; 0 before one is or when
    /// the handle is stale.
    pub fn size(&self, handle: CalcHandle) -> f32 {
        Self::index(handle)
            .filter(|&id| self.is_live(id))
            .and_then(|id| self.sized.iter().find(|s| s.index == id))
            .map_or(0.0, |s| s.size)
    }

    /// Sets the size measured for an expression that reads a size keyword; whether it changed.
    /// Returns `false` if the id is stale.
    pub fn set_size(&mut self, index: u32, size: f32) -> bool {
        if !self.is_live(index) {
            return false;
        }
        match self.sized.iter_mut().find(|s| s.index == index) {
            Some(s) if s.size != size => {
                s.size = size;
                true
            }
            _ => false,
        }
    }

    /// Gives the expressions of `indices` that read a size keyword the node they lay out.
    pub fn claim(&mut self, indices: &[u32], owner: usize) {
        if self.sized.is_empty() {
            return;
        }
        for s in &mut self.sized {
            if indices.contains(&s.index) {
                s.owner = owner;
            }
        }
    }

    /// The live expressions that read a size keyword.
    pub fn sized(&self) -> &[Sized] {
        &self.sized
    }

    /// The handle of an opaque owner id (`(generation << 20) | slot_index`).
    /// A handle is non-zero and its low three bits are zero (reserved by Taffy).
    pub fn handle(index: u32) -> CalcHandle {
        CalcHandle::from_bits((u64::from(index) + 1) << 3)
    }

    /// The expression of a handle of this table; `None` if freed or from a prior generation.
    pub fn expr(&self, handle: CalcHandle) -> Option<&CalcExpr> {
        let id = Self::index(handle)?;
        let (idx, generation) = Self::decode(id);
        let slot = self.slots.get(idx)?;
        if slot.generation != generation {
            return None;
        }
        slot.expr.as_ref()
    }

    /// The handles made since the last call, as opaque owner ids: the node that gets the style
    /// holding them owns them from now on.
    pub fn take_pending(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.pending)
    }

    /// Frees the expressions a node owned: its style was replaced or the node was removed.
    /// Releasing an id twice (even after the slot has been reused) is harmless unless the 12-bit
    /// generation tag has wrapped after 4095 reuses.
    pub fn release(&mut self, owned: Vec<u32>) {
        for id in owned {
            let (idx, generation) = Self::decode(id);
            if let Some(slot) = self.slots.get_mut(idx)
                && slot.generation == generation
                && slot.expr.take().is_some()
            {
                self.free.push(idx as u32);
                self.sized.retain(|s| s.index != id);
                self.stepped.retain(|s| s.index != id);
            }
        }
    }

    /// The number of expressions stored, owned or pending.
    pub fn live(&self) -> usize {
        self.slots.iter().filter(|s| s.expr.is_some()).count()
    }
}

/// Clamps non-finite `calc()` results per CSS Values 4 §10.12: `±∞` becomes `±f32::MAX` and
/// `NaN` becomes `0.0`.
pub(crate) fn clamp_non_finite(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else if v.is_nan() {
        0.0
    } else if v.is_sign_positive() {
        f32::MAX
    } else {
        -f32::MAX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn half_minus(pt: f32) -> CalcExpr {
        CalcExpr::Linear(-pt, 0.5)
    }

    #[test]
    fn an_expression_is_of_its_basis() {
        assert_eq!(half_minus(20.0).eval(300.0), 130.0);
        let clamp = CalcExpr::Max(vec![
            CalcExpr::Linear(40.0, 0.0),
            CalcExpr::Min(vec![
                CalcExpr::Linear(0.0, 0.1),
                CalcExpr::Linear(60.0, 0.0),
            ]),
        ]);
        assert_eq!(clamp.eval(300.0), 40.0);
        assert_eq!(clamp.eval(500.0), 50.0);
        assert_eq!(clamp.eval(900.0), 60.0);
        let scaled = CalcExpr::Scale(Box::new(CalcExpr::Sum(vec![clamp, half_minus(0.0)])), 2.0);
        assert_eq!(scaled.eval(500.0), 600.0);
    }

    /// A value in flight is laid out a whole number of steps from its end, both of one basis; its
    /// slot taken again by another expression is exact again.
    #[cfg(feature = "taffy")]
    #[test]
    fn a_stepped_expression_is_whole_steps_from_its_end() {
        let mut calcs = Calcs::default();
        // calc(10px + 33.33%) toward 10%: 110.19 toward 30 of 300 pt.
        let h = calcs.add_stepped(
            CalcExpr::Linear(10.2, 0.3333),
            CalcExpr::Linear(0.0, 0.1),
            1.0,
            f32::NEG_INFINITY,
        );
        assert_eq!(calcs.resolve(h, 300.0), 110.0);
        assert_eq!(calcs.resolve(h, 600.0), 60.0 + 150.0);
        let thirds = calcs.add_stepped(
            CalcExpr::Linear(10.2, 0.3333),
            CalcExpr::Linear(0.0, 0.1),
            3.0,
            f32::NEG_INFINITY,
        );
        assert_eq!(calcs.resolve(thirds, 300.0), (30.0 + 241.0 / 3.0) as f32);
        // Not below its least value; an indefinite basis is NaN as for any percentage.
        let floor = calcs.add_stepped(
            CalcExpr::Linear(0.2, 0.0),
            CalcExpr::Linear(0.0, 0.0),
            1.0,
            0.0,
        );
        assert_eq!(calcs.resolve(floor, 100.0), 0.0);
        assert!(calcs.resolve(h, f32::NAN).is_nan());
        let owned = calcs.take_pending();
        calcs.release(owned);
        let again = calcs.add(CalcExpr::Linear(10.2, 0.3333));
        assert_eq!(calcs.resolve(again, 300.0), 10.2 + 0.3333 * 300.0);
    }

    /// A style owns the expressions made for it, with the node's bookkeeping done by hand: a
    /// handle is free again when its owner releases it, and a handle that is of no
    /// expression resolves to 0.
    #[cfg(feature = "taffy")]
    #[test]
    fn a_style_owns_the_expressions_made_for_it() {
        let mut calcs = Calcs::default();
        let first = calcs.add(half_minus(20.0));
        let a = calcs.take_pending();
        let second = calcs.add(half_minus(30.0));
        let b = calcs.take_pending();
        assert_eq!(calcs.resolve(first, 300.0), 130.0);
        assert_eq!(calcs.resolve(second, 300.0), 120.0);
        assert_eq!(calcs.live(), 2);

        // Another style for `a`: its old expression goes, and the slot is reused with a bumped
        // generation so `fourth` does not alias `first`.
        let third = calcs.add(half_minus(40.0));
        let a2 = calcs.take_pending();
        calcs.release(a.clone());
        assert_eq!(calcs.live(), 2);
        assert_eq!(calcs.resolve(third, 300.0), 110.0);
        let fourth = calcs.add(half_minus(50.0));
        assert_ne!(fourth, first);
        assert_eq!(
            Calcs::decode(Calcs::index(fourth).unwrap()).0,
            Calcs::decode(Calcs::index(first).unwrap()).0
        );
        assert_eq!(fourth.to_bits() & 0b111, 0);
        // Stale release of `a` after its slot was reused by `fourth` is harmless: `fourth` stays
        // live and still resolves, while `first` does not resolve `fourth`'s value.
        calcs.release(a);
        assert_eq!(calcs.live(), 3);
        assert_eq!(calcs.resolve(fourth, 300.0), 100.0);
        assert_eq!(calcs.resolve(first, 300.0), 0.0);
        let b2 = calcs.take_pending();
        calcs.release(b);
        assert_eq!(calcs.live(), 2);

        calcs.release(a2.clone());
        calcs.release(b2);
        // Releasing an already-freed id again is harmless (even after reuse, thanks to the
        // generation tag).
        calcs.release(a2);
        assert_eq!(calcs.live(), 0);
        assert_eq!(calcs.resolve(third, 300.0), 0.0);
        assert_eq!(calcs.resolve(CalcHandle::from_bits(1 << 20), 300.0), 0.0);
        assert!(calcs.take_pending().is_empty());
    }

    #[cfg(feature = "taffy")]
    #[test]
    fn stale_release_and_handle_do_not_affect_reused_slot() {
        let mut calcs = Calcs::default();
        let h_a = calcs.add(CalcExpr::Linear(10.0, 0.5));
        let id_a = calcs.take_pending();
        calcs.release(id_a.clone());

        // Reuse the freed slot for `b`.
        let h_b = calcs.add(CalcExpr::Linear(25.0, 0.25));
        let id_b = calcs.take_pending();
        assert_eq!(Calcs::decode(id_a[0]).0, Calcs::decode(id_b[0]).0);
        assert_ne!(id_a[0], id_b[0]);
        assert_ne!(h_a, h_b);
        assert_eq!(h_b.to_bits() & 0b111, 0);

        // Stale release of `a` must not free `b`.
        calcs.release(id_a);
        assert_eq!(calcs.live(), 1);
        assert_eq!(calcs.resolve(h_b, 200.0), 75.0);
        // Stale handle `h_a` must not resolve `b`'s expression.
        assert!(calcs.expr(h_a).is_none());
        assert_eq!(calcs.resolve(h_a, 200.0), 0.0);

        // Sized (`calc-size()`) expressions reject stale ids and handles too.
        calcs.release(id_b);
        let s_a = calcs.add(CalcExpr::Size(css_schema::SizeBasis::Auto));
        let sid_a = calcs.take_pending();
        assert!(calcs.set_size(sid_a[0], 80.0));
        assert_eq!(calcs.resolve_with_size(s_a, f32::NAN, 42.0), 42.0);
        assert_eq!(calcs.size(s_a), 80.0);
        calcs.release(sid_a.clone());

        let s_b = calcs.add(CalcExpr::Size(css_schema::SizeBasis::Auto));
        let sid_b = calcs.take_pending();
        assert!(calcs.set_size(sid_b[0], 120.0));
        // Stale id cannot overwrite `s_b`'s size or free `s_b`.
        assert!(!calcs.set_size(sid_a[0], 999.0));
        calcs.release(sid_a);
        assert_eq!(calcs.size(s_a), 0.0);
        assert_eq!(calcs.size(s_b), 120.0);
        assert_eq!(calcs.resolve(s_a, 0.0), 0.0);
        assert_eq!(calcs.resolve_with_size(s_a, 100.0, 42.0), 0.0);
        assert_eq!(calcs.resolve(s_b, 0.0), 120.0);
        calcs.release(sid_b);

        // Stepped expressions preserve generation isolation as well.
        let st_a = calcs.add_stepped(
            CalcExpr::Linear(10.2, 0.0),
            CalcExpr::Linear(0.0, 0.0),
            1.0,
            0.0,
        );
        let stid_a = calcs.take_pending();
        assert_eq!(calcs.resolve(st_a, 100.0), 10.0);
        calcs.release(stid_a.clone());
        let st_b = calcs.add_stepped(
            CalcExpr::Linear(20.4, 0.0),
            CalcExpr::Linear(0.0, 0.0),
            1.0,
            0.0,
        );
        let stid_b = calcs.take_pending();
        calcs.release(stid_a);
        assert_eq!(calcs.resolve(st_a, 100.0), 0.0);
        assert_eq!(calcs.resolve(st_b, 100.0), 20.0);
        calcs.release(stid_b);
        assert_eq!(calcs.live(), 0);
    }

    #[cfg(feature = "taffy")]
    #[test]
    fn a_negative_basis_counts_as_zero() {
        let mut calcs = Calcs::default();
        let h = calcs.add(CalcExpr::Linear(10.0, 0.5));
        assert_eq!(calcs.resolve(h, -100.0), 10.0);
        // CSS Values 4 §10.12: ±∞ clamps to ±f32::MAX, NaN becomes 0.
        let pos_inf = calcs.add(CalcExpr::Linear(f32::INFINITY, 0.0));
        assert_eq!(calcs.resolve(pos_inf, 100.0), f32::MAX);
        let neg_inf = calcs.add(CalcExpr::Linear(f32::NEG_INFINITY, 0.0));
        assert_eq!(calcs.resolve(neg_inf, 100.0), -f32::MAX);
        let overflow_sum = calcs.add(CalcExpr::Sum(vec![
            CalcExpr::Linear(2e38, 0.0),
            CalcExpr::Linear(2e38, 0.0),
        ]));
        assert_eq!(calcs.resolve(overflow_sum, 100.0), f32::MAX);
        let neg_overflow_sum = calcs.add(CalcExpr::Sum(vec![
            CalcExpr::Linear(-2e38, 0.0),
            CalcExpr::Linear(-2e38, 0.0),
        ]));
        assert_eq!(calcs.resolve(neg_overflow_sum, 100.0), -f32::MAX);
        let nan_expr = calcs.add(CalcExpr::Sum(vec![
            CalcExpr::Linear(f32::INFINITY, 0.0),
            CalcExpr::Linear(f32::NEG_INFINITY, 0.0),
        ]));
        assert_eq!(calcs.resolve(nan_expr, 100.0), 0.0);
    }

    /// An indefinite basis (NaN): an expression without a percentage has its value, a size
    /// keyword's measured size included; one with a percentage is NaN.
    #[cfg(feature = "taffy")]
    #[test]
    fn an_indefinite_basis_is_read_only_by_percentages() {
        let mut calcs = Calcs::default();
        let fixed = calcs.add(CalcExpr::Max(vec![CalcExpr::Linear(10.0, 0.0), CalcExpr::Linear(4.0, 0.0)]));
        let relative = calcs.add(CalcExpr::Sum(vec![CalcExpr::Linear(10.0, 0.0), CalcExpr::Linear(0.0, 0.5)]));
        let sized = calcs.add(CalcExpr::Scale(Box::new(CalcExpr::Size(css_schema::SizeBasis::Auto)), 0.25));
        let index = |h: CalcHandle| u32::try_from((h.to_bits() >> 3) - 1).unwrap();
        calcs.set_size(index(sized), 100.0);
        assert_eq!(calcs.resolve(fixed, f32::NAN), 10.0);
        assert!(calcs.resolve(relative, f32::NAN).is_nan());
        assert_eq!(calcs.resolve(sized, f32::NAN), 25.0);
        assert_eq!(calcs.resolve(CalcHandle::from_bits(1 << 20), f32::NAN), 0.0);
    }
}
