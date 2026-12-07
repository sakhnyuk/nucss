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

/// The `calc()` expressions of the styles of a tree. The handles made since the last
/// [`Calcs::take_pending`] belong to the next style the engine gives a node, and are free again
/// when they are [released](Calcs::release).
#[derive(Debug, Default)]
pub struct Calcs {
    slots: Vec<Option<CalcExpr>>,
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
#[derive(Clone, Debug, PartialEq)]
struct Stepped {
    index: u32,
    end: CalcExpr,
    scale: f32,
    /// The least used value (0 for a property that takes no negative value).
    min: f32,
}

/// An expression of [`Calcs`] that reads a size keyword (`calc-size()`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sized {
    pub index: u32,
    pub owner: usize,
    pub size: f32,
}

impl Calcs {
    /// Stores an expression and returns the handle a style refers to it by. The handle is
    /// pending until [`Calcs::take_pending`].
    pub fn add(&mut self, expr: CalcExpr) -> CalcHandle {
        let sized = expr.size_basis().is_some();
        let i = match self.free.pop() {
            Some(i) => {
                self.slots[i as usize] = Some(expr);
                i
            }
            None => {
                self.slots.push(Some(expr));
                u32::try_from(self.slots.len() - 1).unwrap_or(u32::MAX)
            }
        };
        self.pending.push(i);
        if sized {
            self.sized.push(Sized { index: i, owner: 0, size: 0.0 });
        }
        // A handle is not zero and its low three bits are Taffy's.
        CalcHandle::from_bits((u64::from(i) + 1) << 3)
    }

    /// The value of an expression for what its percentages are of; 0 for a handle that is not
    /// of this table. Non-finite results follow CSS Values 4 §10.12: `±∞` clamps to `±f32::MAX`
    /// and `NaN` becomes 0. A percentage is of a size, and a size is not negative: a basis below
    /// 0 counts as 0. An indefinite basis is NaN (Taffy's `resolve_calc_value`): an expression
    /// without a percentage has its value all the same, one with a percentage is NaN, and behaves
    /// as a percentage of an indefinite size does.
    pub fn resolve(&self, handle: CalcHandle, basis: f32) -> f32 {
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
            e.eval_sized(basis, self.size(handle))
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
        let i = Self::index(handle)?;
        self.stepped.iter().find(|s| s.index == i)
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

    /// The size measured for an expression that reads a size keyword; 0 before one is.
    pub fn size(&self, handle: CalcHandle) -> f32 {
        Self::index(handle)
            .and_then(|i| self.sized.iter().find(|s| s.index == i))
            .map_or(0.0, |s| s.size)
    }

    /// Sets the size measured for an expression that reads a size keyword; whether it changed.
    pub fn set_size(&mut self, index: u32, size: f32) -> bool {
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

    /// The handle of an index.
    pub fn handle(index: u32) -> CalcHandle {
        CalcHandle::from_bits((u64::from(index) + 1) << 3)
    }

    /// The expression of a handle of this table.
    pub fn expr(&self, handle: CalcHandle) -> Option<&CalcExpr> {
        let i = (handle.to_bits() >> 3).checked_sub(1)?;
        self.slots.get(usize::try_from(i).ok()?)?.as_ref()
    }

    /// The handles made since the last call, as indices: the node that gets the style holding
    /// them owns them from now on.
    pub fn take_pending(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.pending)
    }

    /// Frees the expressions a node owned: its style was replaced or the node was removed.
    /// Releasing an index twice is harmless.
    pub fn release(&mut self, owned: Vec<u32>) {
        for i in owned {
            if let Some(slot) = self.slots.get_mut(i as usize)
                && slot.take().is_some()
            {
                self.free.push(i);
                self.sized.retain(|s| s.index != i);
                self.stepped.retain(|s| s.index != i);
            }
        }
    }

    /// The number of expressions stored, owned or pending.
    pub fn live(&self) -> usize {
        self.slots.iter().flatten().count()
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

        // Another style for `a`: its old expression goes, and the slot is used again.
        let third = calcs.add(half_minus(40.0));
        let a2 = calcs.take_pending();
        calcs.release(a);
        assert_eq!(calcs.live(), 2);
        assert_eq!(calcs.resolve(third, 300.0), 110.0);
        let fourth = calcs.add(half_minus(50.0));
        assert_eq!(fourth, first);
        let b2 = calcs.take_pending();
        calcs.release(b);
        assert_eq!(calcs.live(), 2);

        calcs.release(a2.clone());
        calcs.release(b2);
        // Twice is harmless.
        calcs.release(a2);
        assert_eq!(calcs.live(), 0);
        assert_eq!(calcs.resolve(third, 300.0), 0.0);
        assert_eq!(calcs.resolve(CalcHandle::from_bits(1 << 20), 300.0), 0.0);
        assert!(calcs.take_pending().is_empty());
    }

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
