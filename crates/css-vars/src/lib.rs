//! Custom properties (`--x`, `var()`, `@property`) and the declarations that read them.
//!
//! Two steps per node, parent before child:
//!
//! 1. [`compute`]: the node's [`Vars`] from its parent's and its custom property declarations.
//! 2. [`resolve`]: its ordinary declarations with every `Style::Pending` (a value that reads a
//!    `var()` or a `light-dark()`) substituted and built with `css-compiler`'s value grammar, and the
//!    CSS-wide keywords applied.
//!
//! There is one environment: `light-dark()` takes the branch of the `dark` the caller passes, the
//! node's used color scheme (after `color-scheme`). A theme switch means computing again.
//!
//! # CSS-wide keywords on ordinary properties
//!
//! A `Style::Wide(prop, kw)` in [`resolve`]'s input drops the earlier declarations of `prop`.
//! What is left for the caller, when it computes the node's values from [`Resolved::decls`]
//! applying them in order:
//!
//! - `inherit`: on an inherited property nothing is left, and the property inherits as it does
//!   with no declaration. On a property that doesn't inherit `Wide(prop, Inherit)` stays: the
//!   caller gives `prop` the parent's computed value (none at the root: the initial value).
//! - `initial`: on an inherited property `Wide(prop, Initial)` stays: the caller gives `prop`
//!   its initial value instead of the inherited one. On another property nothing is left, which
//!   is the initial value.
//! - `unset`: nothing is left: inherited properties inherit, others are initial.
//! - `revert` and `revert-layer` roll the cascade back to an earlier origin or layer, which only
//!   the cascade knows: it applies them with [`rollback`] before [`resolve`] (and
//!   [`rollback_custom`] before [`compute`]). One that still reaches [`resolve`] acts as
//!   `unset`.
//!
//! A `Style::Pending` whose value doesn't build is invalid at computed-value time: as `unset`
//! (nothing is left for `prop`), and `prop` is listed in [`Resolved::invalid`].
//!
//! # Custom properties
//!
//! In a custom property's declaration a CSS-wide keyword alone means: `initial` the
//! guaranteed-invalid value (a registered property's initial value); `inherit` the parent's;
//! `unset` and `revert` the parent's (a registered `inherits: false` one's initial value).
//! `revert-layer` that reaches [`compute`] is treated as `revert`; [`rollback_custom`] applies
//! both with the layers first.
//!
//! # Platform roles
//!
//! A `var(--label)` (a `ColorRole`) or `var(--font-body)` (a `TextStyle`) that nothing declares
//! stays as written through substitution; the value grammar builds it into `Color::Role(…)` or a
//! text style, which the host maps to a system color or font. A role the author declares takes
//! the author's value.

mod hash;
mod query;
mod resolve;
mod rollback;
mod subst;
mod vars;

pub use css_compiler::grammar::{is_default_bg_layer_style, parse_components};

/// Whether a substituted `background` value supplied its own color.
pub fn has_background_color(value: &[css_schema::Component]) -> bool {
    css_compiler::grammar::has_background_color(&css_compiler::grammar::from_wire(value))
}
pub use query::style_query_holds;
pub use resolve::{Resolved, resolve, resolve_with_dir, resolve_with_dir_filtered};
pub use rollback::{Group, PRESENTATIONAL, USER_AGENT, rollback, rollback_custom};
pub use vars::{Vars, compute, compute_with};

#[cfg(test)]
mod tests;
