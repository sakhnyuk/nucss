//! A CSS value as typed components: the value of a custom
//! property and of a declaration that reads one, as the build read it — never text.
//!
//! The core substitutes `var()`s in these trees and builds the declaration with the value
//! grammar of `css-compiler`. Closed: it always travels inside a style
//! declaration's envelope or a closed stylesheet struct; nesting is depth-guarded.

use serde::{Deserialize, Serialize};

use crate::depth::guarded;

/// One component of a value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Component {
    /// An identifier: `auto`, `red`, `--brand` (inside `var()`).
    Ident(String),
    Number(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    /// A number with a unit, the unit in lowercase: `12px`, `1.5rem`, `90deg`.
    Dimension(
        #[serde(serialize_with = "crate::value::finite_f32")] f32,
        String,
    ),
    /// The CSS number of a percentage: `50%` is 50.
    Percent(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    /// `#0a84ff` without the `#`.
    Hash(String),
    /// A quoted string, unquoted.
    Str(String),
    /// A function by its lowercase name, its arguments split at top-level commas; the empty
    /// name is a parenthesized block.
    Function(
        String,
        #[serde(deserialize_with = "guarded")] Vec<Vec<Component>>,
    ),
    Comma,
    Colon,
    Slash,
    /// Another delimiter: `+`, `-`, `*`.
    Delim(char),
}

impl Component {
    /// The list as CSS text (CSS Syntax 3 serialization, white space normalized): what
    /// `getPropertyValue` gives of a custom property, up to the author's spacing and comments.
    pub fn css_text(list: &[Component]) -> String {
        to_css(list)
    }

    /// Whether the tree reads a custom property: a `var()` anywhere in it.
    pub fn reads_var(list: &[Component]) -> bool {
        list.iter().any(|c| match c {
            Component::Function(name, args) => {
                name == "var" || args.iter().any(|a| Self::reads_var(a))
            }
            _ => false,
        })
    }

    /// The custom properties the tree reads, in order, each once: the names of its `var()`s and
    /// of those in their fallbacks.
    pub fn var_names(list: &[Component], out: &mut Vec<String>) {
        for c in list {
            if let Component::Function(name, args) = c {
                if name == "var"
                    && let Some(Component::Ident(n)) = args.first().and_then(|a| a.first())
                    && !out.contains(n)
                {
                    out.push(n.clone());
                }
                for a in args {
                    Self::var_names(a, out);
                }
            }
        }
    }
}

fn to_css(list: &[Component]) -> String {
    let mut out = String::new();
    write_list(list, &mut out);
    out
}

fn write_list(list: &[Component], out: &mut String) {
    for (i, c) in list.iter().enumerate() {
        let after_comma = i > 0 && matches!(list[i - 1], Component::Comma);
        let space = i > 0 && !matches!(c, Component::Comma) && (after_comma || !out.ends_with(' '));
        if space && !out.is_empty() {
            out.push(' ');
        }
        write_one(c, out);
    }
}

fn number(v: f32, out: &mut String) {
    use std::fmt::Write;
    if v == v.trunc() && v.abs() < 1e9 {
        let _ = write!(out, "{}", v as i64);
    } else {
        let _ = write!(out, "{v}");
    }
}

fn write_one(c: &Component, out: &mut String) {
    match c {
        Component::Ident(s) => out.push_str(s),
        Component::Number(v) => number(*v, out),
        Component::Dimension(v, u) => {
            number(*v, out);
            out.push_str(u);
        }
        Component::Percent(v) => {
            number(*v, out);
            out.push('%');
        }
        Component::Hash(h) => {
            out.push('#');
            out.push_str(h);
        }
        Component::Str(s) => {
            out.push('"');
            for ch in s.chars() {
                match ch {
                    '"' | '\\' => {
                        out.push('\\');
                        out.push(ch);
                    }
                    '\n' => out.push_str("\\a "),
                    _ => out.push(ch),
                }
            }
            out.push('"');
        }
        Component::Function(name, args) => {
            out.push_str(name);
            out.push('(');
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_list(a, out);
            }
            out.push(')');
        }
        Component::Comma => out.push(','),
        Component::Colon => out.push(':'),
        Component::Slash => out.push('/'),
        Component::Delim(d) => out.push(*d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str, fallback: Option<Vec<Component>>) -> Component {
        let mut args = vec![vec![Component::Ident(name.into())]];
        args.extend(fallback);
        Component::Function("var".into(), args)
    }

    #[test]
    fn names_of_vars_and_their_fallbacks() {
        let value = vec![
            Component::Dimension(1.0, "px".into()),
            Component::Ident("solid".into()),
            var("--a", Some(vec![var("--b", None)])),
            var("--a", None),
        ];
        assert!(Component::reads_var(&value));
        let mut names = Vec::new();
        Component::var_names(&value, &mut names);
        assert_eq!(names, ["--a", "--b"]);
        assert!(!Component::reads_var(&value[..2]));
    }

    #[test]
    fn round_trips_and_hostile_nesting_is_rejected() {
        let value = vec![
            Component::Function(
                "rgb".into(),
                vec![vec![
                    Component::Ident("from".into()),
                    var("--x", None),
                    Component::Slash,
                    Component::Percent(50.0),
                ]],
            ),
            Component::Delim('+'),
            Component::Hash("0a84ff".into()),
            Component::Str("Inter".into()),
            Component::Colon,
            Component::Comma,
            Component::Number(2.0),
        ];
        let bin = postcard::to_allocvec(&value).unwrap();
        assert_eq!(postcard::from_bytes::<Vec<Component>>(&bin).unwrap(), value);
        // `Function` (variant 6) with one argument of one component, nested far too deep.
        let mut bytes = Vec::new();
        for _ in 0..10_000 {
            bytes.extend_from_slice(&[6, 0, 1, 1]);
        }
        crate::depth::reset();
        assert!(postcard::from_bytes::<Component>(&bytes).is_err());
        assert!(crate::depth::overflowed());
    }
}
