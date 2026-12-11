//! Pure-Rust Taffy layout helpers shared between `nucss-engine` (NitroUI) and
//! `nucss-rn` (`@nucss/rn`, `--features full`).
//!
//! Zero `unsafe` code, zero `thread_local!` state, and zero platform/NitroUI FFI dependencies.
//! CSS declaration-to-Taffy conversion lives in `css-values` (`features = ["taffy"]`) and is
//! re-exported here alongside shared Taffy container, size-containment, ordering, and pixel-grid
//! primitives.

pub mod container;
pub mod pixel;

pub use container::{
    CONTAINER_PASSES, ContainerStyle, apply_size_containment, available_space,
    can_canonicalize_auto_height, can_speculate_style, container_box_eq, container_content_box,
};
pub use css_values::{
    CalcExpr, Calcs, Facts, LayoutFacts, Lens, apply, css_initial, declared_overflow, facts,
    layout_facts, layout_style, scroll_locks,
};

/// Base CSS box style for a Taffy-managed box (`display: block`, `box-sizing: content-box`,
/// with `direction: rtl` when `rtl` is true).
#[inline]
pub fn css_box_base(rtl: bool) -> taffy::Style {
    let mut base = css_values::css_initial();
    if rtl {
        base.direction = taffy::Direction::Rtl;
    }
    base
}

/// Stably sorts layout children by CSS `order` (ascending), skipping sorting in O(N) when all
/// children have `order == 0`.
pub fn sort_by_order<T: Copy>(items: &mut [T], order_of: impl Fn(T) -> i32) {
    if items.len() <= 1 || items.iter().all(|&item| order_of(item) == 0) {
        return;
    }
    items.sort_by_key(|&item| order_of(item));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_box_base_sets_direction() {
        let ltr = css_box_base(false);
        assert_eq!(ltr.display, taffy::Display::Block);
        assert_eq!(ltr.box_sizing, taffy::BoxSizing::ContentBox);
        assert_eq!(ltr.direction, taffy::Direction::Ltr);

        let rtl = css_box_base(true);
        assert_eq!(rtl.direction, taffy::Direction::Rtl);
    }

    #[test]
    fn sort_by_order_is_stable_and_noop_for_zero() {
        let mut plain = [10u32, 20, 30];
        sort_by_order(&mut plain, |_| 0);
        assert_eq!(plain, [10, 20, 30]);

        let mut items = [(0u32, 2i32), (1, -1), (2, 0), (3, -1), (4, 2)];
        sort_by_order(&mut items, |x| x.1);
        let ids: Vec<u32> = items.iter().map(|x| x.0).collect();
        assert_eq!(ids, vec![1, 3, 2, 0, 4]);
    }
}
