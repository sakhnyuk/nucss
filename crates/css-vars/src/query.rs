//! `@container style()` queries of custom properties (CSS Contain 3 §5.2) against a query
//! container's computed custom properties.

use css_schema::{Component, Length, PropertyRule};

use crate::subst::Subst;
use crate::vars::{Vars, holds_initial};

/// Whether `style(name)` (`value` `None`) or `style(name: value)` holds for a container whose
/// computed custom properties are `vars`.
///
/// - `style(--x)`: `--x`'s computed value is not its initial value (the guaranteed-invalid one
///   for an unregistered property, the registered initial value for a registered one).
/// - `style(--x: v)`: `v`, computed on the container (its `var()`s substituted with the
///   container's values), equals `--x`'s computed value. An unregistered property compares
///   tokens, a registered one with a syntax compares computed values (`1em` against the
///   container's font size, `calc()` folded), through `css_compiler::grammar::computed`; `len` gives
///   a length in pt on the container. A property without a value matches no `v`.
///
/// `registered`: the stylesheet's `@property` rules; `dark`: the container's used color scheme,
/// which picks `light-dark()` in a registered property's value as its computed value does.
pub fn style_query_holds(
    vars: &Vars,
    name: &str,
    value: Option<&[Component]>,
    registered: &[PropertyRule],
    dark: bool,
    len: &dyn Fn(Length) -> f32,
) -> bool {
    let reg = registered.iter().find(|p| p.name == name);
    let Some(value) = value else {
        return match reg {
            Some(p) => !holds_initial(vars, p, dark),
            None => vars.get(name).is_some(),
        };
    };
    let Some(have) = vars.get(name) else {
        return false;
    };
    let typed = reg.filter(|p| !p.syntax.is_empty());
    let mut lookup = |n: &str| vars.value(n);
    let Some(want) = Subst::new(&mut lookup, typed.map(|_| dark)).run(value) else {
        return false;
    };
    match typed {
        Some(p) => {
            let computed = |v: &[Component]| css_compiler::grammar::computed(&p.syntax, v, len);
            computed(have).is_some_and(|a| computed(&want).is_some_and(|b| a == b))
        }
        None => have == want.as_slice(),
    }
}
