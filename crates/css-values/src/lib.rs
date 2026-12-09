//! CSS layout declarations applied to Taffy styles: units, `calc()`, the box model, flex, grid
//! and alignment. No components, platform stylesheet or tree here: the engine supplies the base
//! style, the lengths' inputs ([`Lens`]) and the one [`Calcs`] its Taffy tree resolves `calc()`
//! from.
//!
//! The declarations are `css_schema::Style` values as the cascade leaves them: the final
//! declarations of one node, in cascade order, custom properties substituted and CSS-wide
//! keywords resolved.

mod border;
mod calc;
mod deps;
mod facts;
#[cfg(feature = "taffy")]
mod style;
mod units;

#[cfg(all(test, feature = "taffy"))]
mod test_tree;
#[cfg(all(test, feature = "taffy"))]
mod tests;

pub use border::{MEDIUM, border_decls, no_border};
pub use calc::CalcExpr;
#[cfg(feature = "taffy")]
pub use calc::Calcs;
pub use deps::{
    contains_out_of_flow, env_mask, is_contents, is_hidden, is_sticky, order, reads_unknown_env,
    uses_container, uses_em, uses_viewport, z_index,
};
#[cfg(feature = "taffy")]
pub use style::{
    Facts, LayoutFacts, apply, css_initial, declared_overflow, facts, layout_facts, layout_style,
    scroll_locks,
};
pub use units::{
    ALL_ENV, ENV_VARS, Env, Insets, Lens, ROOT_FONT_SIZE, Viewport, calc_at, changed_vars,
    env_vars, font_size, len, take_container_read, take_env_read,
};
