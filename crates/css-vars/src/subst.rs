//! `var()` and `light-dark()` substitution over typed components.

use std::rc::Rc;

use css_schema::Component;

/// The most nested `var()`s and functions a substitution follows, and the most components it
/// makes: a hostile stylesheet can't make the engine build a huge value.
pub(crate) const MAX_DEPTH: usize = 32;
pub(crate) const MAX_COMPONENTS: usize = 4096;

/// One substitution: how names are looked up, which `light-dark()` branch is taken, and what it
/// learned on the way.
pub(crate) struct Subst<'l> {
    /// The value of a custom property, `None` for the guaranteed-invalid value (or none).
    pub lookup: &'l mut dyn FnMut(&str) -> Option<Rc<[Component]>>,
    /// `Some(dark)`: every `light-dark()` becomes its branch for that scheme. `None` keeps it as
    /// written (an unregistered custom property's value is tokens; it is picked where used).
    pub scheme: Option<bool>,
    /// Components still allowed.
    pub budget: usize,
    /// Whether a `light-dark()` was picked: the result depends on the scheme.
    pub picked: bool,
}

impl<'l> Subst<'l> {
    pub(crate) fn new(
        lookup: &'l mut dyn FnMut(&str) -> Option<Rc<[Component]>>,
        scheme: Option<bool>,
    ) -> Self {
        Subst {
            lookup,
            scheme,
            budget: MAX_COMPONENTS,
            picked: false,
        }
    }

    /// `value` with every `var()` replaced by its value — or its fallback, when the property has
    /// none — and, with a scheme, every `light-dark()` by its branch. `None`: a `var()` without a
    /// value or a fallback (the guaranteed-invalid value), a malformed `var()`, or a limit hit.
    pub(crate) fn run(&mut self, value: &[Component]) -> Option<Vec<Component>> {
        self.go(value, 0)
    }

    fn go(&mut self, value: &[Component], depth: usize) -> Option<Vec<Component>> {
        if depth > MAX_DEPTH {
            return None;
        }
        let mut out = Vec::with_capacity(value.len());
        for c in value {
            match c {
                Component::Function(f, args) if f == "var" => {
                    let name = match args.first().map(Vec::as_slice) {
                        Some([Component::Ident(n)]) => n.as_str(),
                        _ => return None,
                    };
                    match (self.lookup)(name) {
                        // A computed value holds no `var()` but a platform role; substituting
                        // it again resolves `light-dark()` and counts its components.
                        Some(v) => out.extend(self.go(&v, depth + 1)?),
                        // A role of the platform (`--label`, `--font-body`) that nothing
                        // declares stays the role; the value grammar turns it into
                        // `Color::Role` / a text style the host resolves.
                        None if is_role(name) => out.push(Component::Function(
                            f.clone(),
                            vec![vec![Component::Ident(name.to_owned())]],
                        )),
                        None if args.len() > 1 => {
                            // The fallback is everything after the first comma, commas included.
                            let mut fb = Vec::new();
                            for (i, a) in args[1..].iter().enumerate() {
                                if i > 0 {
                                    fb.push(Component::Comma);
                                }
                                fb.extend(a.iter().cloned());
                            }
                            out.extend(self.go(&fb, depth + 1)?);
                        }
                        None => return None,
                    }
                }
                Component::Function(f, args) if f == "light-dark" && self.scheme.is_some() => {
                    let pick = args.get(usize::from(self.scheme == Some(true)))?;
                    self.picked = true;
                    out.extend(self.go(pick, depth + 1)?);
                }
                Component::Function(f, args) => {
                    // Substitution is token by token (CSS Variables 1 §3): a comma a `var()`
                    // brings in separates arguments, as `linear-gradient(var(--stops))` needs.
                    // An argument held no top-level comma before (the parser split there).
                    let mut subs = Vec::with_capacity(args.len());
                    for a in args {
                        let sub = self.go(a, depth + 1)?;
                        let mut arg = Vec::with_capacity(sub.len());
                        for c in sub {
                            if c == Component::Comma {
                                subs.push(std::mem::take(&mut arg));
                            } else {
                                arg.push(c);
                            }
                        }
                        subs.push(arg);
                    }
                    out.push(Component::Function(f.clone(), subs));
                }
                other => out.push(other.clone()),
            }
            self.budget = self.budget.checked_sub(1)?;
        }
        Some(out)
    }
}

/// Whether `name` is a role variable of the platform: a color role or a text style.
pub(crate) fn is_role(name: &str) -> bool {
    name.strip_prefix("--").is_some_and(|n| {
        css_schema::ColorRole::from_name(n).is_some()
            || n.strip_prefix("font-")
                .is_some_and(|t| css_schema::TextStyle::from_name(t).is_some())
    })
}

/// Whether a value holds `light-dark()` anywhere.
pub(crate) fn reads_light_dark(value: &[Component]) -> bool {
    value.iter().any(|c| match c {
        Component::Function(f, args) => {
            f == "light-dark" || args.iter().any(|a| reads_light_dark(a))
        }
        _ => false,
    })
}
