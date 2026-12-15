//! Selectors: types, classes, `:root`, `*`, state pseudo-classes,
//! structural pseudo-classes, `:not()`, `:is()`, `:where()`, `:has()`, and the combinators
//! descendant, `>`, `+`, `~`.

use std::borrow::Cow;

use css_schema::catalog::component;
use css_schema::{
    AttrCase, AttrOp, AttrSelector, Combinator, Compound, Ext, Nth, Pseudo, Relative, Selector, State,
};

use crate::error::{Problem, did_you_mean};
use crate::profile::TargetProfile;

/// A parsed selector and where it starts in the prelude.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sel {
    pub selector: Selector,
    pub at: usize,
    pub len: usize,
    /// The parts of it that select nothing here (`::before`, an element NitroUI doesn't have),
    /// at their offsets in the prelude: the compiler's warnings.
    pub notes: Vec<Note>,
}

/// A part of a selector that selects nothing here.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Note {
    pub problem: Problem,
    /// A part only a browser has (generated content, the top layer, a shadow host, a browser's
    /// own pseudo-class), which stylesheets written for the web put in a list beside what
    /// applies (`*, ::before, ::after`, `:root, :host`): no warning when the rule applies
    /// through the list's other selectors. A name NitroUI doesn't have (`Buton`) is more
    /// likely a mistake and is always reported.
    pub web_only: bool,
}

#[inline]
fn ascii_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '-' || c == '_' || !c.is_ascii()
}

/// The pseudo-classes a selector may name, for did-you-mean.
const PSEUDO: &[&str] = &[
    "root",
    "pressed",
    "focused",
    "checked",
    "invalid",
    "hover",
    "disabled",
    "first-child",
    "last-child",
    "only-child",
    "empty",
    "nth-child",
    "nth-last-child",
    "first-of-type",
    "last-of-type",
    "only-of-type",
    "nth-of-type",
    "nth-last-of-type",
    "not",
    "is",
    "where",
    "has",
    "active",
    "focus",
    "focus-visible",
    "focus-within",
    "enabled",
    "read-only",
    "read-write",
    "dir",
];

/// The selectors of a rule's prelude, split at top-level commas.
/// Whether a compound has a pseudo-element.
fn has_part(c: &Compound) -> bool {
    c.pseudo
        .iter()
        .any(|p| matches!(p.known(), Some(Pseudo::Part(_))))
}

/// The part a selector styles: its subject's pseudo-element.
pub(crate) fn part_of(sel: &Selector) -> Option<css_schema::StylePart> {
    sel.subject.pseudo.iter().find_map(|p| match p.known() {
        Some(Pseudo::Part(part)) => Some(*part),
        _ => None,
    })
}

#[cfg(test)]
pub(crate) fn selectors(text: &str) -> Result<Vec<Sel>, Problem> {
    selectors_for(text, TargetProfile::Nitro)
}

pub(crate) fn selectors_for(text: &str, profile: TargetProfile) -> Result<Vec<Sel>, Problem> {
    let mut p = Parser::new(text, 0, profile);
    let mut out = Vec::new();
    loop {
        p.skip_ws();
        let start = p.offset();
        if p.peek().is_none_or(|c| c == ',') {
            return Err(Problem::new(start, 1, "an empty selector"));
        }
        let (lead, selector) = p.complex(false, 0)?;
        debug_assert!(lead.is_none());
        let end = p.offset();
        out.push(Sel {
            selector,
            at: start,
            len: text[start..end].trim_end().len().max(1),
            notes: std::mem::take(&mut p.notes),
        });
        p.skip_ws();
        match p.peek() {
            None => return Ok(out),
            Some(',') => p.bump(),
            Some(c) => {
                return Err(Problem::new(
                    p.offset(),
                    1,
                    format!("`{c}` can't be in a selector"),
                ));
            }
        }
    }
}

// States may be on any compound (`.group:hover .x`, `:not(:pressed)`): nucss's engine
// knows every node's states.

struct Parser<'t> {
    text: &'t str,
    pos: usize,
    base: usize,
    profile: TargetProfile,
    /// What selects nothing in the selector read now (see [`Sel::notes`]).
    notes: Vec<Note>,
}

impl<'t> Parser<'t> {
    fn new(text: &'t str, base: usize, profile: TargetProfile) -> Self {
        Parser {
            text,
            pos: 0,
            base,
            profile,
            notes: Vec::new(),
        }
    }

    #[inline]
    fn offset(&self) -> usize {
        self.base + self.pos
    }

    #[inline]
    fn peek(&self) -> Option<char> {
        let b = *self.text.as_bytes().get(self.pos)?;
        if b < 0x80 {
            Some(b as char)
        } else {
            self.text[self.pos..].chars().next()
        }
    }

    #[inline]
    fn peek_next(&self) -> Option<char> {
        let b = *self.text.as_bytes().get(self.pos)?;
        let next_pos = self.pos
            + if b < 0x80 {
                1
            } else {
                self.text[self.pos..].chars().next()?.len_utf8()
            };
        let nb = *self.text.as_bytes().get(next_pos)?;
        if nb < 0x80 {
            Some(nb as char)
        } else {
            self.text[next_pos..].chars().next()
        }
    }

    #[inline]
    fn bump(&mut self) {
        if let Some(&b) = self.text.as_bytes().get(self.pos) {
            self.pos += if b < 0x80 {
                1
            } else {
                self.text[self.pos..].chars().next().map_or(1, char::len_utf8)
            };
        }
    }

    /// Skips from an opening `(` or `[` to past its closing one, over nested ones and strings;
    /// false if it never closes.
    fn skip_balanced(&mut self) -> bool {
        let mut depth = 0usize;
        let mut quote: Option<char> = None;
        while let Some(c) = self.peek() {
            self.bump();
            match (quote, c) {
                (Some(_), '\\') => self.bump(),
                (Some(q), c) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(c),
                (None, '(' | '[') => depth += 1,
                (None, ')' | ']') => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// A part of a selector that is CSS and can match nothing here: noted, and `:not(*)` in its
    /// place, so that `:not()` around it, or another selector of the list, still does its work.
    fn nothing(&mut self, sel: &mut Compound, at: usize, len: usize, message: String, web_only: bool) {
        self.notes.push(Note {
            problem: Problem::new(at, len, message),
            web_only,
        });
        sel.pseudo.push(Ext::Known(never()));
    }

    #[inline]
    fn skip_ws(&mut self) -> bool {
        let start = self.pos;
        let bytes = self.text.as_bytes();
        while let Some(&b) = bytes.get(self.pos) {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else if b >= 0x80
                && let Some(c) = self.text[self.pos..].chars().next()
                && c.is_whitespace()
            {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        self.pos > start
    }

    /// An identifier, with CSS escapes (CSS Syntax 3 §4.3.7): `\:` is `:`, `\31 ` is `1`. Utility
    /// class names are written with them: `.md\:flex`, `.w-1\/2`, `.p-\[10px\]`.
    fn word(&mut self) -> Cow<'t, str> {
        let start = self.pos;
        let bytes = self.text.as_bytes();
        while let Some(&b) = bytes.get(self.pos) {
            if ascii_ident_byte(b) {
                self.pos += 1;
            } else if b == b'\\' {
                let mut s = String::from(&self.text[start..self.pos]);
                self.word_escaped(&mut s);
                return Cow::Owned(s);
            } else if b >= 0x80 {
                let c = self.text[self.pos..].chars().next().unwrap();
                if ident_char(c) {
                    self.pos += c.len_utf8();
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        Cow::Borrowed(&self.text[start..self.pos])
    }

    fn word_escaped(&mut self, s: &mut String) {
        loop {
            match self.peek() {
                Some('\\') => match self.peek_next() {
                    None | Some('\n' | '\r' | '\u{c}') => break,
                    Some(h) if h.is_ascii_hexdigit() => {
                        self.pos += 1;
                        let mut v = 0u32;
                        let mut n = 0;
                        while n < 6
                            && let Some(d) = self.peek().and_then(|c| c.to_digit(16))
                        {
                            v = v * 16 + d;
                            self.pos += 1;
                            n += 1;
                        }
                        if self.peek().is_some_and(char::is_whitespace) {
                            self.bump();
                        }
                        let c = char::from_u32(v).filter(|c| *c != '\0');
                        s.push(c.unwrap_or('\u{fffd}'));
                    }
                    Some(c) => {
                        self.pos += 1 + c.len_utf8();
                        s.push(c);
                    }
                },
                Some(c) if ident_char(c) => {
                    s.push(c);
                    self.pos += c.len_utf8();
                }
                _ => break,
            }
        }
    }

    /// A complex selector, up to a top-level `,` or `)`; `relative` (inside `:has()`) allows a
    /// leading combinator, which is returned.
    fn complex(
        &mut self,
        relative: bool,
        depth: u32,
    ) -> Result<(Option<Combinator>, Selector), Problem> {
        if depth > Selector::MAX_NESTING {
            return Err(Problem::new(
                self.offset(),
                1,
                format!("selectors nest deeper than {}", Selector::MAX_NESTING),
            ));
        }
        self.skip_ws();
        let lead = if relative {
            let c = self.combinator_char();
            if c.is_some() {
                self.bump();
                self.skip_ws();
            }
            c
        } else {
            None
        };
        let mut compounds = vec![self.compound(depth)?];
        let mut combs = Vec::new();
        loop {
            let ws = self.skip_ws();
            match self.peek() {
                None | Some(',' | ')') => break,
                _ => {}
            }
            let comb = match self.combinator_char() {
                Some(c) => {
                    self.bump();
                    self.skip_ws();
                    c
                }
                None if ws => Combinator::Descendant,
                None => {
                    let c = self.peek().unwrap_or(' ');
                    return Err(Problem::new(
                        self.offset(),
                        1,
                        format!("`{c}` can't be in a selector"),
                    ));
                }
            };
            if self.peek().is_none_or(|c| matches!(c, ',' | ')')) {
                return Err(Problem::new(
                    self.offset(),
                    1,
                    "a combinator needs a selector after it",
                ));
            }
            combs.push(comb);
            compounds.push(self.compound(depth)?);
        }
        // A part is of the subject: nothing comes after it.
        if compounds[..compounds.len().saturating_sub(1)]
            .iter()
            .any(has_part)
            || (depth > 0 && compounds.iter().any(has_part))
        {
            return Err(Problem::new(
                self.offset(),
                1,
                "`::placeholder` ends a selector, outside `:is()` and the like",
            ));
        }
        // Left to right `c0 k1 c1 k2 c2` is the subject `c2`, then `(k2, c1)`, then `(k1, c0)`.
        let subject = compounds.pop().unwrap_or_default();
        let rest = combs
            .into_iter()
            .rev()
            .zip(compounds.into_iter().rev())
            .collect();
        Ok((lead, Selector { subject, rest }))
    }

    fn combinator_char(&self) -> Option<Combinator> {
        match self.peek() {
            Some('>') => Some(Combinator::Child),
            Some('+') => Some(Combinator::Next),
            Some('~') => Some(Combinator::Later),
            _ => None,
        }
    }

    /// A list of complex selectors inside `(…)`, up to and past its `)`.
    fn list(&mut self, depth: u32) -> Result<Vec<Selector>, Problem> {
        let mut out = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(')') && out.is_empty() {
                return Err(Problem::new(self.offset(), 1, "an empty selector list"));
            }
            let (_, s) = self.complex(false, depth + 1)?;
            out.push(s);
            self.skip_ws();
            match self.peek() {
                Some(',') => self.bump(),
                Some(')') => {
                    self.bump();
                    return Ok(out);
                }
                _ => return Err(Problem::new(self.offset(), 1, "`)` is missing")),
            }
        }
    }

    fn compound(&mut self, depth: u32) -> Result<Compound, Problem> {
        let mut sel = Compound::default();
        let first = self.pos;
        while let Some(c) = self.peek() {
            let at = self.offset();
            match c {
                '.' => {
                    self.bump();
                    let name = self.word();
                    if name.is_empty() {
                        return Err(Problem::new(at, 1, "a class needs a name"));
                    }
                    if !sel.classes.iter().any(|c| c == name.as_ref()) {
                        sel.classes.push(name.into_owned());
                    }
                }
                '*' if self.pos == first => self.bump(),
                ':' if self.peek_next() == Some(':') => {
                    self.pos += 2;
                    let name = self.word();
                    // Generated content and the top layer don't exist here: such a selector
                    // selects nothing (`*, ::before, ::after { … }` still styles `*`).
                    // SHORTCUT: `content` is not rendered.
                    if let Some(problem) = pseudo_element_of_nothing(&name, at) {
                        // A functional one (`::part(label)`, `::highlight(x)`): its argument too.
                        if self.peek() == Some('(') && !self.skip_balanced() {
                            return Err(Problem::new(self.offset(), 1, "`)` is missing"));
                        }
                        self.notes.push(Note {
                            problem,
                            web_only: true,
                        });
                        sel.pseudo.push(Ext::Known(never()));
                        continue;
                    }
                    let part = match name.as_ref() {
                        "placeholder" => css_schema::StylePart::Placeholder,
                        // A selectable text's selection.
                        "selection" => css_schema::StylePart::Selection,
                        // The parts of a drawn toggle or slider, CSS Form Control Styling 1's
                        // names.
                        "slider-track" => css_schema::StylePart::SliderTrack,
                        "slider-fill" => css_schema::StylePart::SliderFill,
                        "slider-thumb" => css_schema::StylePart::SliderThumb,
                        _ => css_schema::StylePart::Unknown(255),
                    };
                    if matches!(part, css_schema::StylePart::Unknown(_)) {
                        let standard = match name.as_ref() {
                            "-webkit-slider-thumb" | "-moz-range-thumb" | "thumb" => {
                                Some("CSS Form Control Styling's name is `::slider-thumb`")
                            }
                            "-webkit-slider-runnable-track" | "-moz-range-track" | "track" => {
                                Some("CSS Form Control Styling's name is `::slider-track`")
                            }
                            "-moz-range-progress" | "fill" => {
                                Some("CSS Form Control Styling's name is `::slider-fill`")
                            }
                            _ => None,
                        };
                        return Err(Problem::new(
                            at,
                            name.len() + 2,
                            format!("unknown pseudo-element `::{name}`"),
                        )
                        .maybe_help(standard.map(str::to_owned)));
                    }
                    // A field's placeholder, a text's selection: the end of its compound.
                    sel.pseudo.push(Ext::Known(Pseudo::Part(part)));
                    if self
                        .peek()
                        .is_some_and(|c| !(c.is_whitespace() || matches!(c, ',' | ')')))
                    {
                        return Err(Problem::new(
                            self.offset(),
                            1,
                            format!("`::{name}` ends its selector"),
                        )
                        .help("write the states before it: `TextInput:focused::placeholder`"));
                    }
                }
                ':' => {
                    self.bump();
                    let name = self.word();
                    let len = name.len() + 1;
                    self.pseudo(&mut sel, &name, at, len, depth)?;
                }
                // An attribute selector (Selectors 4 §6).
                '[' => self.attribute(&mut sel, at)?,
                // An id selector is CSS; elements have no ids here.
                '#' => {
                    self.bump();
                    let name = self.word();
                    if name.is_empty() {
                        return Err(Problem::new(at, 1, "an id selector needs a name"));
                    }
                    self.nothing(
                        &mut sel,
                        at,
                        name.len() + 1,
                        format!("`#{name}` selects nothing here: elements have no ids"),
                        false,
                    );
                }
                c if (ident_char(c) || c == '\\') && self.pos == first => {
                    let name = self.word();
                    match component_of(&name, at, self.profile)? {
                        Some(id) => sel.component = Some(id),
                        // An element that doesn't exist here (`button`, `img` of an HTML reset)
                        // is a valid type selector that selects nothing, as in CSS.
                        None => {
                            let tags = ELEMENTS.iter().map(|(t, _)| *t);
                            let help = did_you_mean(&name, tags).unwrap_or_else(|| {
                                format!(
                                    "type selectors are {}: `View`, `Text`, `ScrollView`, `Image`, `TextInput`",
                                    component_names(self.profile)
                                )
                            });
                            self.notes.push(Note {
                                problem: Problem::new(
                                    at,
                                    self.offset() - at,
                                    format!(
                                        "element `{name}` doesn't exist here: it selects nothing"
                                    ),
                                )
                                .help(help),
                                web_only: false,
                            });
                            sel.pseudo.push(Ext::Known(never()));
                        }
                    }
                }
                c if c.is_whitespace() || matches!(c, '>' | '+' | '~' | ',' | ')') => break,
                _ => {
                    return Err(Problem::new(at, 1, format!("`{c}` can't be in a selector")));
                }
            }
        }
        if self.pos == first {
            return Err(Problem::new(self.offset(), 1, "a selector is missing"));
        }
        sel.classes.sort();
        Ok(sel)
    }

    /// An attribute selector, from its `[` (at `at`) to past its `]`. An attribute no element here
    /// has selects nothing, noted.
    fn attribute(&mut self, sel: &mut Compound, at: usize) -> Result<(), Problem> {
        self.bump();
        self.skip_ws();
        // `[ns|a]`, `[*|a]`, `[|a]`: there are no namespaces here, so any namespace is no
        // namespace; a prefix is CSS only once `@namespace` declares it.
        let mut name = if self.peek() == Some('*') {
            self.bump();
            Cow::Borrowed("*")
        } else {
            self.word()
        };
        if self.peek() == Some('|') && self.peek_next() != Some('=') {
            self.bump();
            if !(name.is_empty() || name == "*") {
                return Err(Problem::new(at, 1, format!("the namespace prefix `{name}` is not declared"))
                    .help("this compiler has no `@namespace`: write the attribute alone, `[data-x]`"));
            }
            name = self.word();
        } else if name == "*" {
            return Err(Problem::new(self.offset(), 1, "`*|` needs an attribute after it"));
        }
        if name.is_empty() {
            return Err(Problem::new(self.offset(), 1, "an attribute selector needs a name: `[data-state]`"));
        }
        let name = if name.bytes().any(|b| b.is_ascii_uppercase()) {
            name.to_ascii_lowercase()
        } else {
            name.into_owned()
        };
        self.skip_ws();
        let op = match (self.peek(), self.peek_next()) {
            (Some(']'), _) => None,
            (Some('='), _) => Some((AttrOp::Equals, 1)),
            (Some('~'), Some('=')) => Some((AttrOp::Includes, 2)),
            (Some('|'), Some('=')) => Some((AttrOp::DashMatch, 2)),
            (Some('^'), Some('=')) => Some((AttrOp::Prefix, 2)),
            (Some('$'), Some('=')) => Some((AttrOp::Suffix, 2)),
            (Some('*'), Some('=')) => Some((AttrOp::Substring, 2)),
            (None, _) => return Err(Problem::new(at, 1, "`]` is missing")),
            (Some(c), _) => {
                return Err(Problem::new(self.offset(), 1, format!("`{c}` can't be in an attribute selector"))
                    .help("write `[name]`, `[name=value]`, or `~=`, `|=`, `^=`, `$=`, `*=`"));
            }
        };
        let (op, value, case) = match op {
            None => (AttrOp::Exists, String::new(), AttrCase::Default),
            Some((op, len)) => {
                self.pos += len;
                self.skip_ws();
                let value_at = self.offset();
                let value = match self.peek() {
                    Some(q @ ('"' | '\'')) => self.string(q, value_at)?,
                    Some(c) if c.is_ascii_digit() || (c == '-' && self.peek_next().is_some_and(|d| d.is_ascii_digit())) => {
                        return Err(Problem::new(value_at, 1, "an attribute's value is an identifier or a string")
                            .help("quote it: `[data-n=\"1\"]`"));
                    }
                    _ => {
                        let v = self.word();
                        if v.is_empty() {
                            return Err(Problem::new(value_at, 1, "an attribute selector needs a value after its operator")
                                .help("quote it: `[data-state=\"open\"]`"));
                        }
                        v.into_owned()
                    }
                };
                self.skip_ws();
                let case = match self.peek() {
                    Some(']') => AttrCase::Default,
                    _ => {
                        let flag_at = self.offset();
                        let flag = self.word();
                        self.skip_ws();
                        if flag.eq_ignore_ascii_case("i") {
                            AttrCase::Insensitive
                        } else if flag.eq_ignore_ascii_case("s") {
                            AttrCase::Sensitive
                        } else if flag.is_empty() {
                            let c = self.peek().unwrap_or(' ');
                            return Err(Problem::new(flag_at, 1, format!("`{c}` can't be in an attribute selector")));
                        } else {
                            return Err(Problem::new(flag_at, flag.len(), format!("unknown attribute selector flag `{flag}`"))
                                .help("the flags are `i` (any case) and `s` (as written)"));
                        }
                    }
                };
                (op, value, case)
            }
        };
        if self.peek() != Some(']') {
            return Err(Problem::new(at, 1, "`]` is missing"));
        }
        self.bump();
        let len = self.offset() - at;
        if !known_attribute(&name) {
            self.nothing(
                sel,
                at,
                len,
                format!("`[{name}]` selects nothing here: no element has the attribute `{name}`"),
                false,
            );
            if let Some(n) = self.notes.last_mut() {
                n.problem = n.problem.clone().help(
                    "the attributes here are `data-*`, `aria-*`, `role`, `class`, and `disabled`, `readonly`, `inert` from props",
                );
            }
            return Ok(());
        }
        sel.pseudo.push(Ext::Known(Pseudo::Attr(AttrSelector { name, op, value, case })));
        Ok(())
    }

    /// A string from its opening quote `q` (at `at`) to past its closing one, its escapes read.
    fn string(&mut self, q: char, at: usize) -> Result<String, Problem> {
        self.bump();
        let mut s = String::new();
        loop {
            match self.peek() {
                None | Some('\n' | '\r' | '\u{c}') => {
                    return Err(Problem::new(at, 1, "the string doesn't end on its line"));
                }
                Some(c) if c == q => {
                    self.bump();
                    return Ok(s);
                }
                Some('\\') => match self.peek_next() {
                    // An escaped newline continues the string.
                    Some('\n' | '\r' | '\u{c}') => self.pos += 2,
                    None => self.pos += 1,
                    Some(_) => {
                        let w = self.word();
                        if w.is_empty() {
                            let c = self.peek_next().unwrap_or(' ');
                            self.pos += 1 + c.len_utf8();
                            s.push(c);
                        } else {
                            s.push_str(&w);
                        }
                    }
                },
                Some(c) => {
                    s.push(c);
                    self.bump();
                }
            }
        }
    }

    fn pseudo(
        &mut self,
        sel: &mut Compound,
        name: &str,
        at: usize,
        len: usize,
        depth: u32,
    ) -> Result<(), Problem> {
        let p = |m: &str| Problem::new(at, len, m.to_owned());
        let args = self.peek() == Some('(');
        let plain = |s: &mut Self, v: Pseudo, sel: &mut Compound| {
            if args {
                return Err(Problem::new(
                    s.offset(),
                    1,
                    format!("`:{name}` takes no arguments"),
                ));
            }
            sel.pseudo.push(Ext::Known(v));
            Ok(())
        };
        match name {
            "root" | "pressed" | "focused" | "disabled" | "read-write" | "read-only" if args => Err(Problem::new(
                self.offset(),
                1,
                format!("`:{name}` takes no arguments"),
            )),
            "checked" | "invalid"
                if args && matches!(self.profile, TargetProfile::RnLite | TargetProfile::RnFull) =>
            {
                Err(Problem::new(
                    self.offset(),
                    1,
                    format!("`:{name}` takes no arguments"),
                ))
            }
            "checked"
                if !args && matches!(self.profile, TargetProfile::RnLite | TargetProfile::RnFull) =>
            {
                sel.states |= State::CHECKED;
                Ok(())
            }
            "invalid"
                if !args && matches!(self.profile, TargetProfile::RnLite | TargetProfile::RnFull) =>
            {
                sel.states |= State::INVALID;
                Ok(())
            }
            "root" => {
                sel.root = true;
                Ok(())
            }
            // A shadow host: there is no shadow DOM here, so it selects nothing
            // (Tailwind's theme is on `:root, :host`). Both `:host` and `:host(<selector>)`
            // are valid CSS.
            "host" => {
                if args && !self.skip_balanced() {
                    return Err(Problem::new(self.offset(), 1, "`)` is missing"));
                }
                self.notes.push(Note {
                    problem: Problem::new(
                        at,
                        len,
                        "`:host` selects nothing here: there is no shadow DOM",
                    ),
                    web_only: true,
                });
                sel.pseudo.push(Ext::Known(never()));
                Ok(())
            }
            "pressed" => {
                sel.states |= State::PRESSED;
                Ok(())
            }
            "focused" => {
                sel.states |= State::FOCUSED;
                Ok(())
            }
            // A pointer over the view, switched by the host.
            "hover" => {
                sel.states |= State::HOVER;
                Ok(())
            }
            // A control (a `TextInput`, a `View` given `disabled`) that is disabled: the engine's.
            "disabled" => {
                sel.states |= State::DISABLED;
                Ok(())
            }
            // A text field that can be edited: the engine's; `:read-only` is every other element,
            // with the specificity of one pseudo-class.
            "read-write" => {
                sel.states |= State::READ_WRITE;
                Ok(())
            }
            "read-only" => {
                let rw = Compound {
                    states: State::READ_WRITE,
                    ..Compound::default()
                };
                sel.pseudo.push(Ext::Known(Pseudo::Not(vec![Selector::compound(rw)])));
                Ok(())
            }
            // States of form controls no element here has: no checkbox, radio or option, no
            // constraint validation (`aria-checked`, `aria-invalid`, `data-state` say these).
            "checked" | "indeterminate" | "invalid" | "valid" | "user-invalid" | "user-valid" | "default"
            | "in-range" | "out-of-range" | "required" | "optional" | "placeholder-shown" | "autofill"
                if !args =>
            {
                self.nothing(
                    sel,
                    at,
                    len,
                    format!("`:{name}` selects nothing here: no element of nucss is in that state"),
                    false,
                );
                if let Some(n) = self.notes.last_mut()
                    && matches!(name, "checked" | "indeterminate" | "invalid" | "valid" | "user-invalid" | "user-valid")
                {
                    n.problem = n.problem.clone().help(
                        "write the state as an attribute: `[aria-checked=\"true\"]`, `[aria-invalid=\"true\"]`, `[data-state=\"checked\"]`",
                    );
                }
                Ok(())
            }
            "first-child" => plain(self, Pseudo::FirstChild, sel),
            "last-child" => plain(self, Pseudo::LastChild, sel),
            "only-child" => plain(self, Pseudo::OnlyChild, sel),
            "empty" => plain(self, Pseudo::Empty, sel),
            "first-of-type" => plain(self, Pseudo::FirstOfType, sel),
            "last-of-type" => plain(self, Pseudo::LastOfType, sel),
            "only-of-type" => plain(self, Pseudo::OnlyOfType, sel),
            "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                if !args {
                    return Err(p(&format!(
                        "`:{name}()` needs an argument: `:{name}(2n + 1)`"
                    )));
                }
                self.bump();
                let of_allowed = name.ends_with("child");
                let nth = self.nth(of_allowed, depth)?;
                sel.pseudo.push(Ext::Known(match name {
                    "nth-child" => Pseudo::NthChild(nth),
                    "nth-last-child" => Pseudo::NthLastChild(nth),
                    "nth-of-type" => Pseudo::NthOfType(nth),
                    _ => Pseudo::NthLastOfType(nth),
                }));
                Ok(())
            }
            "not" | "is" | "where" | "matches" | "any" => {
                if !args {
                    return Err(p(&format!(
                        "`:{name}()` needs selectors: `:{name}(.a, .b)`"
                    )));
                }
                self.bump();
                let list = self.list(depth)?;
                sel.pseudo.push(Ext::Known(match name {
                    "not" => Pseudo::Not(list),
                    "where" => Pseudo::Where(list),
                    _ => Pseudo::Is(list),
                }));
                Ok(())
            }
            "has" => {
                if !args {
                    return Err(p("`:has()` needs selectors: `:has(> .badge)`"));
                }
                self.bump();
                let mut list = Vec::new();
                loop {
                    let (lead, s) = self.complex(true, depth + 1)?;
                    if lists_have_has(&s) {
                        return Err(Problem::new(at, len, "`:has()` inside `:has()` is not CSS"));
                    }
                    list.push(Relative {
                        combinator: lead.unwrap_or(Combinator::Descendant),
                        selector: s,
                    });
                    self.skip_ws();
                    match self.peek() {
                        Some(',') => self.bump(),
                        Some(')') => {
                            self.bump();
                            break;
                        }
                        _ => return Err(Problem::new(self.offset(), 1, "`)` is missing")),
                    }
                }
                sel.pseudo.push(Ext::Known(Pseudo::Has(list)));
                Ok(())
            }
            // CSS's names for the states (nucss takes CSS as written). On a touch screen
            // `:active` is the press; `:focus-visible` is the focus, which a touch screen shows.
            "active" | "focus" | "focus-visible" | "focus-within" | "enabled" if args => {
                Err(Problem::new(self.offset(), 1, format!("`:{name}` takes no arguments")))
            }
            "active" => {
                sel.states |= State::PRESSED;
                Ok(())
            }
            "focus" | "focus-visible" => {
                sel.states |= State::FOCUSED;
                Ok(())
            }
            "focus-within" => {
                sel.states |= State::FOCUS_WITHIN;
                Ok(())
            }
            // A control that is not disabled: the engine's (an element that can't be disabled is
            // neither `:enabled` nor `:disabled`).
            "enabled" => {
                sel.states |= State::ENABLED;
                Ok(())
            }
            // A browser's own pseudo-class (`:-moz-focusring`, `:-webkit-autofill`) selects
            // nothing here.
            _ if name.starts_with('-') => {
                if args {
                    let notes = self.notes.len();
                    let _ = self.list(depth);
                    self.notes.truncate(notes);
                }
                self.notes.push(Note {
                    problem: Problem::new(
                        at,
                        len,
                        format!(
                            "`:{name}` is a browser's own pseudo-class: it selects nothing here"
                        ),
                    ),
                    web_only: true,
                });
                sel.pseudo.push(Ext::Known(never()));
                Ok(())
            }
            // `:dir(<ident>)` (Selectors 4 §7.1): matches the element's inherited `dir` attribute
            // directionality (`ltr` or `rtl`); any other `<ident>` is valid syntax that matches
            // nothing.
            "dir" if args => {
                self.bump(); // '('
                self.skip_ws();
                let arg_at = self.offset();
                let direction = self.word();
                self.skip_ws();
                if direction.is_empty()
                    || direction.starts_with(|c: char| c.is_ascii_digit())
                    || direction == "-"
                    || self.peek() != Some(')')
                {
                    return Err(Problem::new(
                        arg_at,
                        direction.len().max(1),
                        "`:dir()` takes a single direction keyword: `ltr` or `rtl`",
                    ));
                }
                self.bump(); // ')'
                if direction.eq_ignore_ascii_case("ltr") {
                    sel.pseudo.push(Ext::Known(Pseudo::Dir(true)));
                } else if direction.eq_ignore_ascii_case("rtl") {
                    sel.pseudo.push(Ext::Known(Pseudo::Dir(false)));
                } else {
                    sel.pseudo.push(Ext::Known(never()));
                }
                Ok(())
            }
            // Any other pseudo-class of CSS: a state or a kind of element nothing here has (a
            // visited link, a target, an autofilled field). It matches nothing.
            _ if crate::standing::pseudo_class(name) => {
                if args && !self.skip_balanced() {
                    return Err(Problem::new(self.offset(), 1, "`)` is missing"));
                }
                self.nothing(
                    sel,
                    at,
                    len,
                    format!("`:{name}` selects nothing here: no element of nucss is in that state"),
                    false,
                );
                Ok(())
            }
            _ => Err(p(&format!("unknown pseudo-class `:{name}`"))
                .maybe_help(did_you_mean(name, PSEUDO.iter().copied()))),
        }
    }

    /// `an+b`, `odd`, `even`, then `of S` where allowed, up to and past the `)`.
    fn nth(&mut self, of_allowed: bool, depth: u32) -> Result<Nth, Problem> {
        self.skip_ws();
        let start = self.pos;
        // The end of the argument, and where a top-level `of` starts.
        let bytes = self.text.as_bytes();
        let mut j = self.pos;
        let mut level = 0usize;
        let mut of_at = None;
        let mut prev_ws = false;
        while j < bytes.len() {
            let b = bytes[j];
            match b {
                b'(' => {
                    level += 1;
                    prev_ws = false;
                    j += 1;
                }
                b')' if level == 0 => break,
                b')' => {
                    level -= 1;
                    prev_ws = false;
                    j += 1;
                }
                b'o' if level == 0
                    && of_at.is_none()
                    && prev_ws
                    && bytes.get(j + 1) == Some(&b'f')
                    && self.text[j + 2..]
                        .chars()
                        .next()
                        .is_some_and(char::is_whitespace) =>
                {
                    of_at = Some(j);
                    prev_ws = false;
                    j += 1;
                }
                b if b < 0x80 => {
                    prev_ws = b.is_ascii_whitespace();
                    j += 1;
                }
                _ => {
                    let c = self.text[j..].chars().next().unwrap();
                    prev_ws = c.is_whitespace();
                    j += c.len_utf8();
                }
            }
        }
        if j >= bytes.len() {
            return Err(Problem::new(self.offset(), 1, "`)` is missing"));
        }
        let end = of_at.unwrap_or(j);
        let raw = &self.text[start..end];
        let text: Cow<'_, str> = if raw.contains(char::is_whitespace) {
            Cow::Owned(raw.chars().filter(|c| !c.is_whitespace()).collect())
        } else {
            Cow::Borrowed(raw)
        };
        let at = self.offset();
        let (a, b) = anb(&text).ok_or_else(|| {
            Problem::new(at, text.len().max(1), format!("`{text}` is not `an+b`"))
                .help("write `2n + 1`, `odd`, `even`, `3`, or `-n + 3`")
        })?;
        let of = match of_at {
            Some(o) => {
                if !of_allowed {
                    self.pos = o;
                    return Err(Problem::new(
                        self.offset(),
                        2,
                        "`of` is only for `:nth-child()` and `:nth-last-child()`",
                    ));
                }
                self.pos = o + 2;
                Some(self.list(depth)?)
            }
            None => {
                self.pos = j + 1;
                None
            }
        };
        Ok(Nth { a, b, of })
    }
}

/// Whether an element here can have the attribute (a name in ASCII lowercase): `data-*`,
/// `aria-*`, and `role` (component props), `class`, and the booleans props reflect.
fn known_attribute(name: &str) -> bool {
    name.starts_with("data-")
        || name.starts_with("aria-")
        || matches!(
            name,
            "role" | "dir" | "class" | "disabled" | "readonly" | "inert"
        )
}

/// A pseudo-class that matches no element: `:not(*)`.
fn never() -> Pseudo {
    Pseudo::Not(vec![Selector::default()])
}

/// The warning for a pseudo-element that selects nothing here, at `at` (its `::`); `None` for
/// one that is a part of an element (`::placeholder`) or unknown.
///
/// Generated content and the top layer don't exist here: such a selector selects nothing, as a
/// browser's selector of a pseudo-element it doesn't have (`*, ::before, ::after { … }` still
/// styles `*`).
fn pseudo_element_of_nothing(name: &str, at: usize) -> Option<Problem> {
    let len = name.len() + 2;
    let (why, help) = match name {
        // SHORTCUT: `content` is not rendered.
        "before" | "after" => (
            "nucss doesn't render generated content (`content`)",
            Some("add an element before or after it: a `<Text>` or a `<View>`"),
        ),
        "backdrop" => ("there is no top layer", None),
        "marker" => ("there are no list items", None),
        "first-line" | "first-letter" => (
            "a text's lines and letters aren't styled on their own",
            Some("wrap the part in its own `<Text>`"),
        ),
        "file-selector-button" => ("there is no file input", None),
        _ if name.starts_with('-') => ("it is a browser's own pseudo-element", None),
        // The parts this compiler styles are read by the caller.
        "placeholder" | "selection" | "slider-track" | "slider-fill" | "slider-thumb" => return None,
        // Any other pseudo-element of CSS.
        _ if crate::standing::pseudo_element(name) => ("nucss has no such part", None),
        _ => return None,
    };
    Some(
        Problem::new(at, len, format!("`::{name}` selects nothing here: {why}"))
            .maybe_help(help.map(str::to_owned)),
    )
}

/// Whether a selector can match no element: a compound of it has `:not(*)` — what the parser
/// puts for a part that selects nothing here — or an `:is()` / `:where()` none of whose
/// selectors can match.
pub(crate) fn never_matches(s: &Selector) -> bool {
    let nothing = Pseudo::Not(vec![Selector::default()]);
    std::iter::once(&s.subject)
        .chain(s.rest.iter().map(|(_, c)| c))
        .any(|c| {
            c.pseudo.iter().filter_map(|p| p.known()).any(|p| match p {
                Pseudo::Is(l) | Pseudo::Where(l) => l.iter().all(never_matches),
                p => *p == nothing,
            })
        })
}

fn lists_have_has(s: &Selector) -> bool {
    std::iter::once(&s.subject)
        .chain(s.rest.iter().map(|(_, c)| c))
        .any(|c| {
            c.pseudo.iter().filter_map(|p| p.known()).any(|p| match p {
                Pseudo::Has(_) => true,
                Pseudo::Not(l) | Pseudo::Is(l) | Pseudo::Where(l) => l.iter().any(lists_have_has),
                _ => false,
            })
        })
}

/// `an+b` (CSS Syntax 3 §6), white space already removed: `2n+1`, `-n+3`, `odd`, `5`.
fn anb(text: &str) -> Option<(i32, i32)> {
    let t = text.to_ascii_lowercase();
    match t.as_str() {
        "odd" => return Some((2, 1)),
        "even" => return Some((2, 0)),
        _ => {}
    }
    let Some(n) = t.find('n') else {
        return t.parse::<i32>().ok().map(|b| (0, b));
    };
    let a = match &t[..n] {
        "" | "+" => 1,
        "-" => -1,
        s => s.parse::<i32>().ok()?,
    };
    let rest = &t[n + 1..];
    let b = if rest.is_empty() {
        0
    } else {
        let (sign, digits) = rest.split_at(1);
        let v: i32 = digits.parse().ok()?;
        match sign {
            "+" => v,
            "-" => -v,
            _ => return None,
        }
    };
    Some((a, b))
}

fn component_names(profile: TargetProfile) -> &'static str {
    if profile.is_rn() {
        "React Native host component names"
    } else {
        "NitroUI's component names"
    }
}

/// Case-sensitive type selectors and their engine component ids, shared by all profiles.
pub const ELEMENTS: &[(&str, css_schema::ComponentId)] = &[
    ("View", component::BOX),
    ("Text", component::TEXT),
    ("ScrollView", component::SCROLL),
    ("Image", component::IMAGE),
    ("TextInput", component::TEXT_FIELD),
];

/// The element a type selector names; `None` for a name no element here has, which selects
/// nothing. A name that is one of ours in another case is a mistake: `text` for `Text`.
fn component_of(
    name: &str,
    at: usize,
    profile: TargetProfile,
) -> Result<Option<css_schema::ComponentId>, Problem> {
    if let Some((_, id)) = ELEMENTS.iter().find(|(tag, _)| *tag == name) {
        return Ok(Some(*id));
    }
    let lower = name.to_ascii_lowercase();
    if let Some((t, _)) = ELEMENTS
        .iter()
        .find(|(t, _)| t.to_ascii_lowercase() == lower)
    {
        return Err(
            Problem::new(at, name.len(), format!("unknown element `{name}`")).help(format!(
                "type selectors are {}, case-sensitive: `{t}`",
                component_names(profile)
            )),
        );
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(c: &str) -> Compound {
        Compound {
            classes: vec![c.into()],
            ..Compound::default()
        }
    }

    #[test]
    fn the_subset() {
        let s = selectors("View.primary:pressed, .b.a, :root, *").unwrap();
        assert_eq!(s[0].selector.subject.component, Some(component::BOX));
        assert_eq!(s[0].selector.subject.states, State::PRESSED);
        assert_eq!(s[1].selector.subject.classes, ["a", "b"]);
        assert!(s[2].selector.subject.root);
        assert_eq!(s[3].selector, Selector::default());
        assert_eq!(s[1].at, 22);
    }

    #[test]
    fn combinators() {
        let s = selectors(".list > .row  .title, .a+.b ~ Text").unwrap();
        assert_eq!(
            s[0].selector,
            Selector {
                subject: class("title"),
                rest: vec![
                    (Combinator::Descendant, class("row")),
                    (Combinator::Child, class("list")),
                ],
            }
        );
        assert_eq!(s[0].len, ".list > .row  .title".len());
        let t = &s[1].selector;
        assert_eq!(t.subject.component, Some(component::TEXT));
        assert_eq!(
            t.rest,
            [
                (Combinator::Later, class("b")),
                (Combinator::Next, class("a"))
            ]
        );
    }

    #[test]
    fn pseudo_classes() {
        let s = selectors(
            ".row:nth-child(2n + 1 of .unread):not(.a, .b .c), :is(.x):has(> .badge, + .next)",
        )
        .unwrap();
        let p = &s[0].selector.subject.pseudo;
        assert_eq!(
            p[0],
            Ext::Known(Pseudo::NthChild(Nth {
                a: 2,
                b: 1,
                of: Some(vec![Selector::compound(class("unread"))])
            }))
        );
        let Ext::Known(Pseudo::Not(not)) = &p[1] else {
            panic!("{p:?}")
        };
        assert_eq!(not.len(), 2);
        assert_eq!(not[1].rest, [(Combinator::Descendant, class("b"))]);
        let q = &s[1].selector.subject.pseudo;
        let Ext::Known(Pseudo::Has(has)) = &q[1] else {
            panic!("{q:?}")
        };
        assert_eq!(has[0].combinator, Combinator::Child);
        assert_eq!(has[1].combinator, Combinator::Next);
        for (t, ab) in [
            ("odd", (2, 1)),
            ("even", (2, 0)),
            ("-n+3", (-1, 3)),
            ("n", (1, 0)),
            ("3", (0, 3)),
            ("-2n-1", (-2, -1)),
        ] {
            assert_eq!(anb(t), Some(ab), "{t}");
        }
        assert_eq!(anb("2x"), None);
    }

    #[test]
    fn selector_help_matches_target_profile() {
        for profile in [TargetProfile::Nitro, TargetProfile::RnLite, TargetProfile::RnFull] {
            let expected = if profile.is_rn() { "React Native" } else { "NitroUI" };
            let unknown = selectors_for("button", profile).unwrap();
            let help = unknown[0].notes[0].problem.help.as_deref().unwrap();
            let case = selectors_for("text", profile).unwrap_err().help.unwrap();
            for hint in [help, &case] {
                assert!(hint.contains(expected), "{hint}");
                assert_eq!(hint.contains("NitroUI"), !profile.is_rn(), "{hint}");
            }
            assert!(case.contains("case-sensitive") && case.contains("`Text`"));
            let typo = selectors_for("ScrollVew", profile).unwrap();
            assert_eq!(
                typo[0].notes[0].problem.help.as_deref(),
                Some("did you mean `ScrollView`?")
            );
            for &(name, id) in ELEMENTS {
                assert!(help.contains(name), "{help}");
                let valid = selectors_for(name, profile).unwrap();
                assert!(valid[0].notes.is_empty());
                assert_eq!(valid[0].selector.subject.component, Some(id));
            }
        }
    }

    #[test]
    fn mistakes() {
        let e = |t: &str| selectors(t).unwrap_err();
        assert_eq!(
            e("text").help.unwrap(),
            "type selectors are NitroUI's component names, case-sensitive: `Text`"
        );
        // An element that isn't ours selects nothing, as in CSS.
        assert!(selectors("button, img.x").is_ok());
        assert_eq!(e(".x:presed").help.unwrap(), "did you mean `pressed`?");
        assert!(e(".a >").message.contains("needs a selector"));
        assert!(e(".x:hoover").message.contains("unknown pseudo-class"));
        assert!(e(".x::befor").message.contains("unknown pseudo-element"));
        assert!(e("[disabled").message.contains("`]` is missing"));
        assert!(e(".a:nth-child(2x)").help.unwrap().contains("2n + 1"));
        assert!(e(".a:has(:has(.b))").message.contains("inside `:has()`"));
        assert!(e(".a:first-child(2)").message.contains("no arguments"));
        // `:disabled` of an ancestor is the core's: allowed.
        assert!(selectors(".form:disabled .field").is_ok());
    }

    /// CSS that can match nothing here is read, noted, and matches nothing; `:not()` around it
    /// matches everything, and the other selectors of a list still match (`crate::standing`).
    #[test]
    fn css_that_selects_nothing_here() {
        let nothing = |t: &str| {
            let s = selectors(t).unwrap();
            assert_eq!(s.len(), 1, "{t}");
            assert!(never_matches(&s[0].selector), "{t}");
            s[0].notes.iter().map(|n| n.problem.message.clone()).collect::<Vec<_>>().join("; ")
        };
        assert!(nothing("[type=checkbox]").contains("no element has the attribute `type`"));
        assert!(nothing(".a[HREF]").contains("`[href]`"));
        assert!(nothing(".a:checked").contains("`:checked` selects nothing here"));
        assert!(nothing(".a:invalid").contains("`:invalid` selects nothing here"));
        assert!(nothing(".a:indeterminate").contains("selects nothing here"));
        assert!(nothing("#main").contains("`#main` selects nothing here"));
        assert!(nothing(".a:visited").contains("`:visited` selects nothing here"));
        assert!(nothing(".a:lang(en)").contains("`:lang` selects nothing here"));
        assert!(nothing(".a:user-invalid").contains("`:user-invalid` selects nothing here"));
        assert!(nothing(".a::details-content").contains("no such part"));
        assert!(nothing(".a::part(label)").contains("no such part"));
        // `:dir(ltr)` and `:dir(rtl)` each carry the specificity of one pseudo-class.
        let ltr = selectors(".a:dir(ltr)").unwrap();
        assert!(ltr[0].notes.is_empty());
        assert_eq!(ltr[0].selector.subject.pseudo, [Ext::Known(Pseudo::Dir(true))]);
        assert_eq!(ltr[0].selector.specificity(), (2, 0));
        let rtl = selectors(".a:dir(RTL)").unwrap();
        assert!(rtl[0].notes.is_empty());
        assert_eq!(rtl[0].selector.subject.pseudo, [Ext::Known(Pseudo::Dir(false))]);
        assert_eq!(rtl[0].selector.specificity(), (2, 0));
        // Another `<ident>` is valid CSS and matches nothing; non-ident / empty is a parse error.
        let other = selectors(".a:dir(auto)").unwrap();
        assert!(other[0].notes.is_empty());
        assert!(never_matches(&other[0].selector));
        assert!(selectors(".a:dir()").is_err());
        assert!(selectors(".a:dir(123)").is_err());
        assert!(selectors(".a:dir(\"rtl\")").is_err());
        assert!(selectors(".a:dir(ltr rtl)").is_err());
        // `[dir="rtl"]` is a known attribute and compiles without warning.
        let dir_attr = selectors("[dir=\"rtl\"]").unwrap();
        assert!(dir_attr[0].notes.is_empty());
        assert!(!never_matches(&dir_attr[0].selector));
        // Inside `:not()` it is the opposite: the selector can match.
        let not = selectors(".a:not([hidden]), .b:not(:visited)").unwrap();
        assert!(not.iter().all(|s| !never_matches(&s.selector) && s.notes.len() == 1));
        // In a list the others are untouched.
        let list = selectors(".a, .b[open]").unwrap();
        assert!(!never_matches(&list[0].selector) && never_matches(&list[1].selector));
    }

    #[test]
    fn css_as_written() {
        // States on any compound.
        let s = selectors(".group:hover .x, .x:not(:pressed)").unwrap();
        assert_eq!(s[0].selector.rest[0].1.states, State::HOVER);
        // CSS's state names.
        let s = selectors(".a:active, .b:focus, .c:focus-visible, .d:focus-within, .e:enabled")
            .unwrap();
        assert_eq!(s[0].selector.subject.states, State::PRESSED);
        assert_eq!(s[1].selector.subject.states, State::FOCUSED);
        assert_eq!(s[2].selector.subject.states, State::FOCUSED);
        assert_eq!(s[3].selector.subject.states, State::FOCUS_WITHIN);
        assert_eq!(s[4].selector.subject.states, State::ENABLED);
        // Form states: the engine's.
        let s = selectors(".a:disabled, .b:read-write, .c:read-only").unwrap();
        assert_eq!(s[0].selector.subject.states, State::DISABLED);
        assert_eq!(s[1].selector.subject.states, State::READ_WRITE);
        let Some(Pseudo::Not(rw)) = s[2].selector.subject.pseudo[0].known() else {
            panic!("{s:?}")
        };
        assert_eq!(rw[0].subject.states, State::READ_WRITE);
        assert_eq!(s[2].selector.specificity(), s[1].selector.specificity());
        // Escaped class names, as utility frameworks write them.
        let s =
            selectors(r".md\:flex, .w-1\/2, .p-\[10px\], .\31 0, .hover\:bg-red:hover").unwrap();
        let class = |i: usize| s[i].selector.subject.classes[0].clone();
        assert_eq!(class(0), "md:flex");
        assert_eq!(class(1), "w-1/2");
        assert_eq!(class(2), "p-[10px]");
        assert_eq!(class(3), "10");
        assert_eq!(class(4), "hover:bg-red");
        assert_eq!(s[4].selector.subject.states, State::HOVER);
    }

    fn attr(t: &str) -> AttrSelector {
        let s = selectors(t).unwrap_or_else(|e| panic!("{t}: {e:?}"));
        assert!(s[0].notes.is_empty(), "{t}: {:?}", s[0].notes);
        match s[0].selector.subject.pseudo.last().and_then(|p| p.known()) {
            Some(Pseudo::Attr(a)) => a.clone(),
            p => panic!("{t}: {p:?}"),
        }
    }

    #[test]
    fn attribute_selectors() {
        let a = attr("[data-state]");
        assert_eq!((a.name.as_str(), a.op, a.value.as_str(), a.case), ("data-state", AttrOp::Exists, "", AttrCase::Default));
        let a = attr(".x[ DATA-State = \"open\" i ]");
        assert_eq!((a.name.as_str(), a.op, a.value.as_str(), a.case), ("data-state", AttrOp::Equals, "open", AttrCase::Insensitive));
        for (t, op) in [
            ("[aria-x~=a]", AttrOp::Includes),
            ("[aria-x|=en]", AttrOp::DashMatch),
            ("[aria-x^='a']", AttrOp::Prefix),
            ("[aria-x$=a]", AttrOp::Suffix),
            ("[aria-x*=a s]", AttrOp::Substring),
        ] {
            assert_eq!(attr(t).op, op, "{t}");
        }
        assert_eq!(attr("[aria-x*=a S]").case, AttrCase::Sensitive);
        // Escapes, in identifiers and strings.
        assert_eq!(attr(r#"[data-x="a\"b"]"#).value, "a\"b");
        assert_eq!(attr(r"[data-x=a\31 b]").value, "a1b");
        assert_eq!(attr(r#"[data-x="\31 0"]"#).value, "10");
        // No namespaces: any namespace is none.
        assert_eq!(attr("[*|data-x]").name, "data-x");
        assert_eq!(attr("[|data-x=a]").name, "data-x");
        // Reflected booleans, `role`, and `class`.
        for t in ["[disabled]", "[readonly]", "[inert]", "[class~=a]", "[role=\"button\"]", "[ROLE=\"tab\" i]"] {
            attr(t);
        }
        let r = attr("[ROLE=\"tab\" i]");
        assert_eq!((r.name.as_str(), r.op, r.value.as_str(), r.case), ("role", AttrOp::Equals, "tab", AttrCase::Insensitive));
        // Inside lists, and a class's specificity.
        let s = selectors(":is([data-a], .b) [aria-c=\"true\"]").unwrap();
        assert!(s[0].notes.is_empty() && !never_matches(&s[0].selector));
        assert_eq!(selectors("[data-a]").unwrap()[0].selector.specificity(), (1, 0));
    }

    #[test]
    fn attribute_selector_mistakes() {
        let e = |t: &str| selectors(t).unwrap_err();
        assert!(e("[data-n=1]").help.unwrap().contains("quote it"));
        assert!(e("[=a]").message.contains("needs a name"));
        assert!(e("[data-a b]").message.contains("`b` can't be in an attribute selector"));
        assert!(e("[data-a=b x]").message.contains("unknown attribute selector flag `x`"));
        assert!(e("[data-a=]").message.contains("needs a value"));
        assert!(e("[data-a!=b]").message.contains("`!` can't be in an attribute selector"));
        assert!(e("[svg|data-a]").message.contains("namespace prefix `svg`"));
        assert!(e("[data-a=\"b]").message.contains("doesn't end"));
        assert!(e("[data-a").message.contains("`]` is missing"));
    }

    #[test]
    fn escaped_class_identifiers() {
        let classes = |s: &str| {
            let mut list = selectors(s).unwrap();
            assert_eq!(list.len(), 1);
            std::mem::take(&mut list[0].selector.subject.classes)
        };
        assert_eq!(classes(r".md\:flex"), ["md:flex"]);
        assert_eq!(classes(r".\31 a"), ["1a"]);
        assert_eq!(classes(r".b\,c"), ["b,c"]);
        assert_eq!(classes(r".b\&c"), ["b&c"]);
        assert_eq!(classes(r".p-\[10px\]"), ["p-[10px]"]);
    }

    #[test]
    fn checked_and_invalid_depend_on_target_profile() {
        for profile in [TargetProfile::RnLite, TargetProfile::RnFull] {
            let s = selectors_for(".a:checked, .b:invalid, .row:has(:checked), .c:not(:invalid)", profile)
                .unwrap();
            assert!(s.iter().all(|sel| sel.notes.is_empty()), "{s:?}");
            assert_eq!(s[0].selector.subject.states, State::CHECKED);
            assert_eq!(s[1].selector.subject.states, State::INVALID);
            assert!(!never_matches(&s[0].selector));
            assert!(!never_matches(&s[1].selector));
            assert!(!never_matches(&s[2].selector));
            assert!(!never_matches(&s[3].selector));

            let err_checked = selectors_for(".a:checked()", profile).unwrap_err();
            assert!(err_checked.message.contains("takes no arguments"), "{err_checked:?}");
            let err_invalid = selectors_for(".a:invalid(foo)", profile).unwrap_err();
            assert!(err_invalid.message.contains("takes no arguments"), "{err_invalid:?}");
        }

        // Nitro keeps the existing "selects nothing" behavior + attribute hint.
        let nitro = selectors_for(".a:checked, .b:invalid", TargetProfile::Nitro).unwrap();
        assert!(never_matches(&nitro[0].selector));
        assert!(never_matches(&nitro[1].selector));
        assert_eq!(nitro[0].notes.len(), 1);
        assert_eq!(nitro[1].notes.len(), 1);
        assert!(nitro[0].notes[0].problem.help.as_deref().is_some_and(|h| h.contains("aria-checked")));
        assert!(nitro[1].notes[0].problem.help.as_deref().is_some_and(|h| h.contains("aria-invalid")));
    }
}
