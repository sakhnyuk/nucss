//! The compiler: CSS text to a [`StyleSheet`].
//!
//! `cssparser` walks rules, at-rules and declarations; selectors, conditions and values are read
//! by this crate's own parsers, so every mistake has a position. Custom properties and
//! `light-dark()` are expanded here, at build time: the stylesheet holds
//! typed declarations under typed conditions only.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser,
};
use css_schema::{
    ColorScheme, ComponentId, Ext, MediaFeature, MediaQuery, Platform, Selector, State, Style, StyleProp,
    StyleRule, StyleSheet,
};

use crate::error::{CssError, CssWarning, LineIndex, Problem, did_you_mean, utf16_col_to_byte};
use crate::fonts::{FontFaceDecl, RawFace};
use crate::media;
use crate::profile::TargetProfile;
use crate::props;
use crate::select::{self, Sel};
use crate::standing;
use crate::value::{self, role_names};

/// The most rules one source rule may expand into through `var()` and `light-dark()`.
const MAX_VARIANTS: usize = 64;

/// Maximum nesting depth of rules and conditional blocks, matching the decoder's limit.
const MAX_DEPTH: usize = css_schema::depth::MAX_DEPTH as usize;

/// A compiled stylesheet and what the build may want to know of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Compiled {
    pub sheet: StyleSheet,
    /// The `@font-face` rules, in source order.
    pub fonts: Vec<FontFaceDecl>,
    /// The image files of the values, by their index in `sheet.images`.
    pub images: Vec<ImageDecl>,
    /// Every file of the stylesheet in cascade order: the listed ones and what they import.
    pub files: Vec<String>,
    /// The custom properties the stylesheet declares or reads, sorted.
    pub custom: Vec<String>,
    /// What compiles but selects or does nothing in nucss (`::before`, an element it
    /// doesn't have, a property it doesn't apply yet), by file in cascade order and by place.
    pub warnings: Vec<CssWarning>,
}

/// A declaration as read: its name and value text with their offsets in the file.
#[derive(Clone, Debug)]
pub(crate) struct RawDecl<'t> {
    pub name: CowRcStr<'t>,
    pub name_at: usize,
    /// The value without its `!important`.
    pub value: &'t str,
    pub value_at: usize,
    pub important: bool,
}

/// Skips leading whitespace and CSS comments (`/* … */`, including an unclosed comment at EOF).
fn skip_ws_and_comments(mut s: &str) -> &str {
    loop {
        s = s.trim_start();
        if let Some(rest) = s.strip_prefix("/*") {
            match rest.find("*/") {
                Some(end) => s = &rest[end + 2..],
                None => return "",
            }
        } else {
            return s;
        }
    }
}

/// A declaration's value text and whether it ends with `!important` (CSS Cascade 5 §6.4:
/// `!` and `important`, any case, white space and comments allowed between or after them,
/// outside strings and comments).
fn split_important(value: &str) -> (&str, bool) {
    let trimmed = value.trim();
    if !trimmed.as_bytes().contains(&b'!') {
        return (trimmed, false);
    }
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    let mut bang = None;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => {
                let q = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 1;
                        if i < bytes.len() {
                            i += trimmed[i..].chars().next().map_or(1, char::len_utf8);
                        }
                    } else if bytes[i] == q {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                match trimmed[i..].find("*/") {
                    Some(end) => i += end + 2,
                    None => i = bytes.len(),
                }
            }
            b'\\' => {
                i += 1;
                if i < bytes.len() {
                    i += trimmed[i..].chars().next().map_or(1, char::len_utf8);
                }
            }
            b'!' => {
                bang = Some(i);
                i += 1;
            }
            _ => i += 1,
        }
    }
    if let Some(bang) = bang {
        let after = skip_ws_and_comments(&trimmed[bang + 1..]);
        if after.len() >= 9
            && after.is_char_boundary(9)
            && after[..9].eq_ignore_ascii_case("important")
            && skip_ws_and_comments(&after[9..]).is_empty()
        {
            return (trimmed[..bang].trim_end(), true);
        }
    }
    (trimmed, false)
}

/// A style rule as read, with the `@media` and `@starting-style` blocks around it.
#[derive(Clone, Debug)]
pub(crate) struct RawRule<'t> {
    pub(crate) file: usize,
    prelude: Cow<'t, str>,
    prelude_at: usize,
    /// A selector made by nesting: the length of what was written at `prelude_at`,
    /// where its mistakes are reported.
    prelude_len: Option<usize>,
    pub(crate) decls: Vec<RawDecl<'t>>,
    media: Vec<MediaQuery>,
    /// The `@container` queries around it, outermost first.
    pub(crate) containers: Vec<css_schema::ContainerQuery>,
    /// The cascade layer it is in, by its full name (`a.b`); `None` outside every layer.
    layer: Option<String>,
    starting: bool,
    pub(crate) exit: bool,
}

impl RawRule<'_> {
    /// Where a selector of the rule is written: its own place, or — for a selector made by
    /// nesting — the nested selector as written.
    pub(crate) fn span(&self, sel: &select::Sel) -> (usize, usize) {
        match self.prelude_len {
            Some(len) => (self.prelude_at, len),
            None => (self.prelude_at + sel.at, sel.len),
        }
    }
}

/// An `@property` block as read.
#[derive(Clone, Debug)]
struct RawProperty<'t> {
    file: usize,
    /// Where `@property` starts, and the name after it.
    at: usize,
    name: &'t str,
    name_at: usize,
    decls: Vec<RawDecl<'t>>,
}

/// Whether `name` is read as the platform's role here: a role's name that the stylesheet doesn't
/// declare. A role is the platform's declaration at the root (as a user agent's stylesheet would make
/// it); a stylesheet that declares the name gives it an author's value where its rules reach, by the
/// cascade and inheritance, and the role stays elsewhere, so a `var()` of it is read at run time
/// (css-vars substitutes the author's value, or the role where none reaches).
fn role_here(name: &str, declared: Option<&std::collections::HashSet<String>>) -> bool {
    is_role(name) && !declared.is_some_and(|d| d.contains(name))
}

/// Whether a value reads an author's custom property: a `var()` of a name that isn't a role here
/// ([`role_here`]).
fn reads_author_var(ts: &[value::T], declared: Option<&std::collections::HashSet<String>>) -> bool {
    ts.iter().any(|t| match &t.tok {
        value::Tok::Func(name, args) => {
            (name == "var"
                && args
                    .first()
                    .and_then(|a| a.first())
                    .and_then(value::T::ident)
                    .is_some_and(|n| !role_here(n, declared)))
                || args.iter().any(|a| reads_author_var(a, declared))
        }
        _ => false,
    })
}

/// Only references that must be read can make the entire declaration unset.
/// css-vars chooses a var() fallback and a light-dark() arm on the node.
/// This walk is independent of cycle detection in custom properties.
fn bare_vars(ts: &[value::T], out: &mut Vec<(String, usize, usize)>) {
    for t in ts {
        if let value::Tok::Func(name, args) = &t.tok {
            if name == "var" {
                if let [arg] = args.as_slice()
                    && let Some(n) = arg.first().and_then(value::T::ident)
                    && !is_role(n)
                {
                    out.push((n.to_owned(), t.at, t.len));
                }
                continue;
            }
            if name == "light-dark" {
                continue;
            }
            for a in args {
                bare_vars(a, out);
            }
        }
    }
}

/// Errors already recorded: skip the item without a second report.
#[derive(Clone, Debug)]
struct Reported;

fn reported() -> ParseError<Reported> {
    ParseError {
        kind: cssparser::ParseErrorKind::Custom(Reported),
    }
}

struct Reader<'t> {
    file: usize,
    name: &'t str,
    text: &'t str,
    lines: Option<LineIndex>,
    rules: Vec<RawRule<'t>>,
    faces: Vec<RawFace<'t>>,
    properties: Vec<RawProperty<'t>>,
    errors: Vec<CssError>,
    /// CSS that is read and does nothing here (`crate::standing`): a media feature with no
    /// answer, an at-rule nucss has none of.
    warnings: Vec<CssWarning>,
    media: Vec<MediaQuery>,
    containers: Vec<css_schema::ContainerQuery>,
    /// The layer the rules read now are in, and every layer named so far in the order CSS
    /// orders them by: where each was first named.
    layer: Option<String>,
    layers: Vec<String>,
    anonymous: u32,
    starting: bool,
    exit: bool,
    depth: usize,
    keyframes: Vec<RawKeyframes<'t>>,
    platform: Option<Platform>,
    profile: TargetProfile,
}

/// An `@keyframes` block as read.
#[derive(Clone, Debug)]
struct RawKeyframes<'t> {
    file: usize,
    name: &'t str,
    media: Vec<MediaQuery>,
    layer: Option<String>,
    blocks: Vec<RawKfBlock<'t>>,
}

/// One block of an `@keyframes`: its offsets (0 … 1) and declarations.
#[derive(Clone, Debug)]
struct RawKfBlock<'t> {
    offsets: Vec<f32>,
    decls: Vec<RawDecl<'t>>,
}

impl Reader<'_> {
    /// A layer named here, its full name inside the current one; noted where first named.
    fn name_layer(&mut self, name: Option<&str>) -> String {
        let own = match name {
            Some(n) => n.to_owned(),
            None => {
                self.anonymous += 1;
                format!("\u{1}{}:{}", self.file, self.anonymous)
            }
        };
        let full = match &self.layer {
            Some(outer) => format!("{outer}.{own}"),
            None => own,
        };
        // Every prefix is a layer too: `@layer a.b` names `a`.
        for (i, c) in full.char_indices() {
            if c == '.' {
                let prefix = full[..i].to_owned();
                if !self.layers.contains(&prefix) {
                    self.layers.push(prefix);
                }
            }
        }
        if !self.layers.contains(&full) {
            self.layers.push(full.clone());
        }
        full
    }
}

impl Reader<'_> {
    fn line_index(&mut self) -> &LineIndex {
        let text = self.text;
        self.lines.get_or_insert_with(|| LineIndex::new(text))
    }

    fn utf16_offset(&mut self, line: u32, column: u32) -> usize {
        let text = self.text;
        self.line_index().utf16_offset(text, line, column)
    }

    fn error(&mut self, at: usize, len: usize, message: String, help: Option<String>) {
        let text = self.text;
        let name = self.name;
        let idx = self.lines.get_or_insert_with(|| LineIndex::new(text));
        self.errors
            .push(CssError::at_indexed(name, text, idx, at, len, message).help(help));
    }

    fn problem(&mut self, base: usize, p: Problem) {
        self.error(base + p.offset, p.len, p.message, p.help);
    }

    fn warn(&mut self, at: usize, len: usize, message: String, help: Option<String>) {
        if self.profile.is_rn() && media::unreachable_on_fabric(&self.media, self.platform) {
            return;
        }
        let text = self.text;
        let name = self.name;
        let idx = self.lines.get_or_insert_with(|| LineIndex::new(text));
        self.warnings
            .push(CssWarning::at_indexed(name, text, idx, at, len, message).help(help));
    }

    /// `@media`'s condition, with what is CSS and false here as warnings.
    fn media_query(&mut self, p: &Prelude<'_>) -> Result<MediaQuery, Problem> {
        let mut notes = Vec::new();
        // Both Fabric engines receive the device pixel ratio.
        let resolution = self.profile.is_rn();
        let q = media::parse_noting(p.text, &mut notes, resolution)?;
        for note in notes {
            self.warn(p.at + note.offset, note.len, note.message, note.help);
        }
        Ok(q)
    }
}

/// The prelude of a rule or at-rule: its text and where it starts.
struct Prelude<'i> {
    text: &'i str,
    at: usize,
}

fn rest<'i>(input: &mut Parser<'i>) -> Prelude<'i> {
    let start = input.position();
    while input.next_including_whitespace_and_comments().is_ok() {}
    Prelude {
        text: input.slice_from(start),
        at: start.byte_index(),
    }
}

enum AtKind<'i> {
    Media(Prelude<'i>),
    /// `@import`: the files were taken in before.
    Import,
    Starting,
    /// `@font-face`, and where it starts.
    FontFace(usize),
    /// `@property <name>`, where it starts.
    Property(Prelude<'i>, usize),
    /// `@container name? <condition>`, where it starts.
    Container(Prelude<'i>, usize),
    /// `@supports <condition>`.
    Supports(Prelude<'i>),
    /// `@layer <names>?`: a block of a layer, or the statement that orders layers.
    Layer(Prelude<'i>),
    /// `@-nuc-exit-style`.
    Exit,
    /// `@keyframes <name>`, where it starts.
    Keyframes(Prelude<'i>, usize),
    /// An at-rule of CSS that nucss has none of (`@scope`, `@page`, `@counter-style`): read
    /// past, with a warning.
    Unsupported,
}

/// The at-rules this compiler reads: what it says of the others doesn't apply to them.
const HANDLED_AT_RULES: [&str; 10] = [
    "media",
    "container",
    "supports",
    "layer",
    "starting-style",
    "-nuc-exit-style",
    "keyframes",
    "font-face",
    "import",
    "property",
];

impl<'i> QualifiedRuleParser<'i> for Reader<'i> {
    type Prelude = Prelude<'i>;
    type QualifiedRule = ();
    type Error = Reported;

    fn parse_prelude(
        &mut self,
        input: &mut Parser<'i>,
    ) -> Result<Prelude<'i>, ParseError<Reported>> {
        Ok(rest(input))
    }

    fn parse_block(
        &mut self,
        prelude: Prelude<'i>,
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<Reported>> {
        self.rule_body(Cow::Borrowed(prelude.text.trim()), prelude.at, None, input);
        Ok(())
    }
}

impl<'t> Reader<'t> {
    /// The body of a rule of `selector`: its declarations, and the rules and conditional
    /// blocks nested in it (CSS Nesting), each in its own place after the rule.
    /// `exact` is the length of the selector as written when `selector` was made from it.
    fn rule_body(
        &mut self,
        selector: Cow<'t, str>,
        at: usize,
        exact: Option<usize>,
        input: &mut Parser<'t>,
    ) {
        if self.depth >= MAX_DEPTH {
            self.error(
                at,
                exact.unwrap_or_else(|| selector.len()).max(1),
                format!("rule nesting exceeds the limit of {MAX_DEPTH}"),
                None,
            );
            while input.next().is_ok() {}
            return;
        }
        self.depth += 1;
        let index = self.rules.len();
        self.rules.push(RawRule {
            file: self.file,
            prelude: selector.clone(),
            prelude_at: at,
            prelude_len: exact,
            decls: Vec::new(),
            media: self.media.clone(),
            containers: self.containers.clone(),
            layer: self.layer.clone(),
            starting: self.starting,
            exit: self.exit,
        });
        let mut nest = Nest {
            r: self,
            selector,
            rule: index,
            after_nested: false,
        };
        let mut items = Vec::new();
        for item in RuleBodyParser::new(input, &mut nest) {
            if let Err((e, slice, loc)) = item
                && !matches!(e.kind, cssparser::ParseErrorKind::Custom(Reported))
            {
                items.push((slice, loc));
            }
        }
        self.depth -= 1;
        for (slice, loc) in items {
            let trimmed = slice.trim();
            if !trimmed.is_empty() {
                let at = self.utf16_offset(loc.line, loc.column);
                self.error(
                    at,
                    trimmed.len().min(40),
                    format!("`{}` is not a declaration", short(trimmed)),
                    Some("write `property: value;`".into()),
                );
            }
        }
    }
}

/// Replaces unescaped `&` outside strings with `replacement`; returns `None` if no such `&`
/// appears in `text`.
fn replace_ampersand(text: &str, replacement: &str) -> Option<String> {
    if !text.as_bytes().contains(&b'&') {
        return None;
    }
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut last = 0usize;
    let mut i = 0usize;
    let mut found = false;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 1;
                if i < bytes.len() {
                    i += text[i..].chars().next().map_or(1, char::len_utf8);
                }
            }
            b'"' | b'\'' => {
                let q = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 1;
                        if i < bytes.len() {
                            i += text[i..].chars().next().map_or(1, char::len_utf8);
                        }
                    } else if bytes[i] == q {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
            }
            b'&' => {
                if !found {
                    out.reserve(text.len() + replacement.len());
                    found = true;
                }
                out.push_str(&text[last..i]);
                out.push_str(replacement);
                i += 1;
                last = i;
            }
            _ => i += 1,
        }
    }
    if found {
        out.push_str(&text[last..]);
        Some(out)
    } else {
        None
    }
}

/// `child` nested in a rule of `parent` (CSS Nesting): `&` is the parent — the parent itself
/// when it is one compound, else `:is(<parent>)` — and a selector without `&` is a
/// descendant of it (or the combinator it starts with).
fn nest_selector(parent: &str, child: &str) -> String {
    let parent = parent.trim();
    let one_compound = !parent.contains(',')
        && !parent.contains(char::is_whitespace)
        && !parent.contains(['>', '+', '~', '(']);
    let p = if one_compound {
        parent.to_owned()
    } else {
        format!(":is({parent})")
    };
    split_top(child)
        .into_iter()
        .map(|c| {
            let c = c.trim();
            replace_ampersand(c, &p).unwrap_or_else(|| format!("{p} {c}"))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A selector list split at its top-level commas, respecting `()`, `[]`, `{}`, strings, and
/// backslash escapes.
fn split_top(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let (mut depth, mut from, mut i) = (0i32, 0usize, 0usize);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 1;
                if i < bytes.len() {
                    i += text[i..].chars().next().map_or(1, char::len_utf8);
                }
            }
            b'"' | b'\'' => {
                let q = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 1;
                        if i < bytes.len() {
                            i += text[i..].chars().next().map_or(1, char::len_utf8);
                        }
                    } else if bytes[i] == q {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth -= 1;
                i += 1;
            }
            b',' if depth == 0 => {
                out.push(&text[from..i]);
                from = i + 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    out.push(&text[from..]);
    out
}

/// The body of a rule while it is read: its declarations here, its nested rules into the
/// reader.
struct Nest<'a, 't> {
    r: &'a mut Reader<'t>,
    selector: Cow<'t, str>,
    /// The rule the declarations read now go to: the parent's until a nested rule, then —
    /// CSS Nesting's nested declarations — a rule of the parent's selector after it.
    rule: usize,
    after_nested: bool,
}

impl<'i> DeclarationParser<'i> for Nest<'_, 'i> {
    type Declaration = ();
    type Error = Reported;

    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
        start: &ParserState,
    ) -> Result<(), ParseError<Reported>> {
        let v = rest(input);
        let lead = v.text.len() - v.text.trim_start().len();
        if std::mem::take(&mut self.after_nested) {
            // Declarations after a nested rule keep their place: a rule of the parent's
            // selector — its specificity — after the nested one (CSS Nesting §3.2).
            let parent = &self.r.rules[self.rule];
            let next = RawRule {
                file: parent.file,
                prelude: parent.prelude.clone(),
                prelude_at: parent.prelude_at,
                prelude_len: parent.prelude_len,
                decls: Vec::new(),
                media: parent.media.clone(),
                containers: parent.containers.clone(),
                layer: parent.layer.clone(),
                starting: parent.starting,
                exit: parent.exit,
            };
            self.rule = self.r.rules.len();
            self.r.rules.push(next);
        }
        let (value, important) = split_important(v.text);
        self.r.rules[self.rule].decls.push(RawDecl {
            name,
            name_at: start.position().byte_index(),
            value,
            value_at: v.at + lead,
            important,
        });
        Ok(())
    }
}

impl<'i> QualifiedRuleParser<'i> for Nest<'_, 'i> {
    type Prelude = Prelude<'i>;
    type QualifiedRule = ();
    type Error = Reported;

    fn parse_prelude(
        &mut self,
        input: &mut Parser<'i>,
    ) -> Result<Prelude<'i>, ParseError<Reported>> {
        Ok(rest(input))
    }

    fn parse_block(
        &mut self,
        prelude: Prelude<'i>,
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<Reported>> {
        let lead = prelude.text.len() - prelude.text.trim_start().len();
        let written = prelude.text.trim();
        let selector = nest_selector(&self.selector, written);
        self.r.rule_body(
            Cow::Owned(selector),
            prelude.at + lead,
            Some(written.len().max(1)),
            input,
        );
        self.after_nested = true;
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for Nest<'_, 'i> {
    type Prelude = (CowRcStr<'i>, Prelude<'i>, usize);
    type AtRule = ();
    type Error = Reported;

    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<(CowRcStr<'i>, Prelude<'i>, usize), ParseError<Reported>> {
        let at = input.position().byte_index().saturating_sub(name.len() + 1);
        Ok((name, rest(input), at))
    }

    fn parse_block(
        &mut self,
        (name, p, at): (CowRcStr<'i>, Prelude<'i>, usize),
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<Reported>> {
        // A conditional block inside a rule: its declarations are the rule's, under it.
        let selector = self.selector.clone();
        self.after_nested = true;
        let lower: Cow<'_, str> = if name.bytes().any(|b| b.is_ascii_uppercase()) {
            Cow::Owned(name.to_ascii_lowercase())
        } else {
            Cow::Borrowed(&*name)
        };
        match lower.as_ref() {
            "media" => match self.r.media_query(&p) {
                Ok(q) => {
                    self.r.media.push(q);
                    self.r.rule_body(selector, at, Some(name.len() + 1), input);
                    self.r.media.pop();
                }
                Err(e) => self.r.problem(p.at, e),
            },
            "supports" => match supports_for(p.text, self.r.profile) {
                Ok(q) => {
                    self.r.media.push(q);
                    self.r.rule_body(selector, at, Some(name.len() + 1), input);
                    self.r.media.pop();
                }
                Err(e) => self.r.problem(p.at, e),
            },
            "container" => match media::parse_container(p.text) {
                Ok(q) => {
                    if self.r.profile == TargetProfile::RnLite {
                        self.r.warn(
                            at,
                            name.len() + 1,
                            "`@container` queries are not supported in `@nucss/rn-lite` and are dropped".into(),
                            Some("use `@media` queries or upgrade to `@nucss/rn` (full profile)".into()),
                        );
                    }
                    self.r.containers.push(q);
                    self.r.rule_body(selector, at, Some(name.len() + 1), input);
                    self.r.containers.pop();
                }
                Err(e) => self.r.problem(p.at, e),
            },
            "layer" => {
                let n = p.text.trim();
                let full = self.r.name_layer((!n.is_empty()).then_some(n));
                let outer = self.r.layer.replace(full);
                self.r.rule_body(selector, at, Some(name.len() + 1), input);
                self.r.layer = outer;
            }
            "starting-style" => {
                let was = std::mem::replace(&mut self.r.starting, true);
                self.r.rule_body(selector, at, Some(name.len() + 1), input);
                self.r.starting = was;
            }
            "-nuc-exit-style" => {
                let was = std::mem::replace(&mut self.r.exit, true);
                self.r.rule_body(selector, at, Some(name.len() + 1), input);
                self.r.exit = was;
            }
            // An at-rule of CSS that nucss has none of: its block is skipped.
            other if standing::at_rule(other) && !HANDLED_AT_RULES.contains(&other) => {
                self.r.warn(
                    at,
                    other.len() + 1,
                    format!("`@{other}` has no effect: nucss doesn't support the at-rule, and its block is skipped"),
                    None,
                );
                while input.next().is_ok() {}
            }
            other => {
                self.r.error(
                    at,
                    other.len() + 1,
                    format!("`@{other}` can't be inside a rule"),
                    Some(
                        "nest `@media`, `@container`, `@supports`, `@layer`, `@starting-style` or \
                         `@-nuc-exit-style`"
                            .into(),
                    ),
                );
                while input.next().is_ok() {}
            }
        }
        Ok(())
    }
}

impl<'i> RuleBodyItemParser<'i, (), Reported> for Nest<'_, 'i> {
    fn parse_declarations(&self) -> bool {
        true
    }
    fn parse_qualified(&self) -> bool {
        true
    }
}

fn short(s: &str) -> &str {
    let end = s.char_indices().nth(30).map_or(s.len(), |(i, _)| i);
    &s[..end]
}

impl<'i> AtRuleParser<'i> for Reader<'i> {
    type Prelude = AtKind<'i>;
    type AtRule = ();
    type Error = Reported;

    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<AtKind<'i>, ParseError<Reported>> {
        let start = input.position().byte_index();
        let at = start.saturating_sub(name.len() + 1);
        let prelude = rest(input);
        let lower: Cow<'_, str> = if name.bytes().any(|b| b.is_ascii_uppercase()) {
            Cow::Owned(name.to_ascii_lowercase())
        } else {
            Cow::Borrowed(&*name)
        };
        let hint = match lower.as_ref() {
            "media" => return Ok(AtKind::Media(prelude)),
            "container" => return Ok(AtKind::Container(prelude, at)),
            "supports" => return Ok(AtKind::Supports(prelude)),
            "layer" => return Ok(AtKind::Layer(prelude)),
            "starting-style" => return Ok(AtKind::Starting),
            "-nuc-exit-style" => return Ok(AtKind::Exit),
            "keyframes" => return Ok(AtKind::Keyframes(prelude, at)),
            "font-face" => return Ok(AtKind::FontFace(at)),
            "import" => return Ok(AtKind::Import),
            "property" => return Ok(AtKind::Property(prelude, at)),
            "scope" => Some("not supported yet: write plain rules"),
            "-webkit-keyframes" | "-moz-keyframes" => Some("write `@keyframes`"),
            _ => None,
        };
        // An at-rule of CSS that nucss has none of is read past (`crate::standing`).
        if standing::at_rule(&lower) {
            self.warn(
                at,
                name.len() + 1,
                format!("`@{name}` has no effect: nucss doesn't support the at-rule, and its block is skipped"),
                hint.map(str::to_owned),
            );
            return Ok(AtKind::Unsupported);
        }
        let known = [
            "media",
            "starting-style",
            "font-face",
            "keyframes",
            "-nuc-exit-style",
        ];
        self.error(
            at,
            name.len() + 1,
            format!("`@{name}` is not in nucss's CSS"),
            hint.map(str::to_owned)
                .or_else(|| did_you_mean(&lower, known)),
        );
        Err(reported())
    }

    fn rule_without_block(&mut self, prelude: AtKind<'i>, start: &ParserState) -> Result<(), ()> {
        if matches!(prelude, AtKind::Import | AtKind::Unsupported) {
            return Ok(());
        }
        // `@layer a, b;`: the order of the layers, before their rules.
        if let AtKind::Layer(p) = prelude {
            if p.text.split(',').any(|n| !layer_name_ok(n.trim())) {
                self.error(
                    p.at,
                    p.text.len().max(1),
                    "`@layer` names layers: `@layer base, components;`".into(),
                    None,
                );
                return Err(());
            }
            for n in p.text.split(',') {
                self.name_layer(Some(n.trim()));
            }
            return Ok(());
        }
        self.error(
            start.position().byte_index(),
            1,
            "this at-rule needs a block".into(),
            None,
        );
        Err(())
    }

    fn parse_block(
        &mut self,
        prelude: AtKind<'i>,
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<Reported>> {
        if matches!(prelude, AtKind::Unsupported) {
            while input.next().is_ok() {}
            return Ok(());
        }
        if let AtKind::Property(p, at) = prelude {
            if !self.media.is_empty() || self.starting {
                self.error(
                    at,
                    "@property".len(),
                    "`@property` stands at the top of a stylesheet".into(),
                    Some(
                        "a registration doesn't depend on a condition: move it out of the block"
                            .into(),
                    ),
                );
                return Err(reported());
            }
            let mut body = Body {
                decls: Vec::new(),
                nested: Vec::new(),
            };
            for item in RuleBodyParser::new(input, &mut body) {
                let _ = item;
            }
            for nested_at in body.nested {
                self.error(
                    nested_at,
                    1,
                    "`@property` takes descriptors, not rules".into(),
                    Some("`@property` takes `syntax`, `inherits` and `initial-value`".into()),
                );
            }
            let lead = p.text.len() - p.text.trim_start().len();
            self.properties.push(RawProperty {
                file: self.file,
                at,
                name: p.text.trim(),
                name_at: p.at + lead,
                decls: body.decls,
            });
            return Ok(());
        }
        if let AtKind::Keyframes(p, at) = prelude {
            return self.keyframes_block(p, at, input);
        }
        if let AtKind::FontFace(at) = prelude {
            // Inside `@media` / `@supports`: CSS, a face that holds under a condition; an app's fonts don't change
            // with one here, so the face is dropped with a warning.
            // Fabric validates the descriptors first and reports the same
            // native registration requirement inside and outside conditions.
            if !self.profile.is_rn() && !self.media.is_empty() && !self.starting {
                self.warn(
                    at,
                    "@font-face".len(),
                    "this `@font-face` has no effect: a face under a condition (`@media`, `@supports`) isn't supported yet"
                        .into(),
                    Some("an app's fonts don't depend on a condition: move it out of the block".into()),
                );
                while input.next().is_ok() {}
                return Ok(());
            }
            if self.starting {
                self.error(
                    at,
                    "@font-face".len(),
                    "`@font-face` stands at the top of a stylesheet".into(),
                    Some(
                        "an app's fonts don't depend on a condition: move it out of the block"
                            .into(),
                    ),
                );
                return Err(reported());
            }
            let mut body = Body {
                decls: Vec::new(),
                nested: Vec::new(),
            };
            for item in RuleBodyParser::new(input, &mut body) {
                // What isn't a declaration is reported as its descriptor is missed.
                let _ = item;
            }
            for nested_at in body.nested {
                self.error(
                    nested_at,
                    1,
                    "`@font-face` takes descriptors, not rules".into(),
                    Some(
                        "write descriptors like `font-family` and `src` directly in `@font-face`"
                            .into(),
                    ),
                );
            }
            self.faces.push(RawFace {
                unreachable: self.profile.is_rn() && media::unreachable_on_fabric(&self.media, self.platform),
                file: self.file,
                at,
                decls: body.decls,
            });
            return Ok(());
        }
        let block_at = _start.position().byte_index();
        let (pushed, was_starting) = match prelude {
            // `@supports` is a condition among the `@media` ones.
            AtKind::Supports(p) => match supports_for(&p.text, self.profile) {
                Ok(q) => {
                    self.media.push(q);
                    (true, self.starting)
                }
                Err(e) => {
                    self.problem(p.at, e);
                    return Err(reported());
                }
            },
            AtKind::Media(p) => match self.media_query(&p) {
                Ok(q) => {
                    self.media.push(q);
                    (true, self.starting)
                }
                Err(e) => {
                    self.problem(p.at, e);
                    return Err(reported());
                }
            },
            AtKind::Starting | AtKind::Exit => {
                let exit = matches!(prelude, AtKind::Exit);
                if (exit && self.starting) || (!exit && self.exit) {
                    self.error(
                        block_at,
                        1,
                        "`@starting-style` and `@-nuc-exit-style` don't nest in each other".into(),
                        None,
                    );
                    return Err(reported());
                }
                let was = (self.starting, self.exit);
                if exit {
                    self.exit = true;
                } else {
                    self.starting = true;
                }
                let r = self.nested_rules(block_at, input);
                (self.starting, self.exit) = was;
                return r;
            }
            AtKind::Layer(p) => {
                let name = p.text.trim();
                if !name.is_empty() && !layer_name_ok(name) {
                    self.error(
                        p.at,
                        p.text.len().max(1),
                        "a layer block has one name, or none: `@layer components { … }`".into(),
                        None,
                    );
                    return Err(reported());
                }
                let full = self.name_layer((!name.is_empty()).then_some(name));
                let outer = self.layer.replace(full);
                let r = self.nested_rules(block_at, input);
                self.layer = outer;
                return r;
            }
            AtKind::Container(p, at) => match media::parse_container(&p.text) {
                Ok(q) => {
                    if self.profile == TargetProfile::RnLite {
                        self.warn(
                            at,
                            "@container".len(),
                            "`@container` queries are not supported in `@nucss/rn-lite` and are dropped".into(),
                            Some("use `@media` queries or upgrade to `@nucss/rn` (full profile)".into()),
                        );
                    }
                    self.containers.push(q);
                    let r = self.nested_rules(block_at, input);
                    self.containers.pop();
                    return r;
                }
                Err(e) => {
                    self.problem(p.at, e);
                    return Err(reported());
                }
            },
            AtKind::FontFace(_) | AtKind::Import | AtKind::Property(..) | AtKind::Keyframes(..) | AtKind::Unsupported => {
                return Ok(());
            }
        };
        let r = self.nested_rules(block_at, input);
        if pushed {
            self.media.pop();
        }
        self.starting = was_starting;
        r
    }
}

impl<'t> Reader<'t> {
    /// The rules of a block, read with the conditions around it.
    fn nested_rules(
        &mut self,
        at: usize,
        input: &mut Parser<'t>,
    ) -> Result<(), ParseError<Reported>> {
        if self.depth >= MAX_DEPTH {
            self.error(
                at,
                1,
                format!("rule nesting exceeds the limit of {MAX_DEPTH}"),
                None,
            );
            while input.next().is_ok() {}
            return Ok(());
        }
        self.depth += 1;
        let mut failed = Vec::new();
        for item in StyleSheetParser::new(input, self) {
            if let Err((e, slice, loc)) = item
                && !matches!(e.kind, cssparser::ParseErrorKind::Custom(Reported))
            {
                failed.push((slice, loc));
            }
        }
        self.depth -= 1;
        for (slice, loc) in failed {
            let at = self.utf16_offset(loc.line, loc.column);
            self.error(
                at,
                slice.trim().len().clamp(1, 40),
                format!("`{}` can't be read", short(slice.trim())),
                None,
            );
        }
        Ok(())
    }
}

impl<'t> Reader<'t> {
    /// The blocks of `@keyframes <name> { … }`.
    fn keyframes_block(
        &mut self,
        p: Prelude<'t>,
        at: usize,
        input: &mut Parser<'t>,
    ) -> Result<(), ParseError<Reported>> {
        let name = p.text.trim().trim_matches(['"', '\'']);
        let ok = !name.is_empty()
            && !name.contains(char::is_whitespace)
            && !matches!(
                name,
                "none" | "initial" | "inherit" | "unset" | "default" | "revert" | "revert-layer"
            );
        if !ok || self.starting || self.exit {
            self.error(
                at,
                "@keyframes".len(),
                if ok {
                    "`@keyframes` can't be in `@starting-style` or `@-nuc-exit-style`".into()
                } else {
                    "`@keyframes` takes a name: `@keyframes pop { … }`".into()
                },
                None,
            );
            while input.next().is_ok() {}
            return Err(reported());
        }
        let mut list = KfList {
            blocks: Vec::new(),
            errors: Vec::new(),
        };
        let mut failed = Vec::new();
        for item in RuleBodyParser::new(input, &mut list) {
            if let Err((e, slice, loc)) = item
                && !matches!(e.kind, cssparser::ParseErrorKind::Custom(Reported))
            {
                let slice = slice.trim();
                if !slice.is_empty() {
                    failed.push((
                        self.utf16_offset(loc.line, loc.column),
                        format!(
                            "`{}` is not a keyframe: `30% {{ scale: 1.2 }}`",
                            short(slice)
                        ),
                    ));
                }
            }
        }
        list.errors.extend(failed);
        for (e_at, msg) in std::mem::take(&mut list.errors) {
            self.error(e_at, 1, msg, None);
        }
        self.keyframes.push(RawKeyframes {
            file: self.file,
            name,
            media: self.media.clone(),
            layer: self.layer.clone(),
            blocks: list.blocks,
        });
        Ok(())
    }
}

/// The blocks of an `@keyframes`.
struct KfList<'t> {
    blocks: Vec<RawKfBlock<'t>>,
    /// `(offset, message)` of what isn't a keyframe.
    errors: Vec<(usize, String)>,
}

/// The offsets of a keyframe selector: `from`, `to`, percentages, separated by commas.
fn keyframe_offsets(text: &str) -> Option<Vec<f32>> {
    let mut out = Vec::new();
    for part in text.split(',') {
        let p = part.trim().to_ascii_lowercase();
        let v = match p.as_str() {
            "from" => 0.0,
            "to" => 1.0,
            _ => {
                let n: f32 = p.strip_suffix('%')?.trim().parse().ok()?;
                if !(0.0..=100.0).contains(&n) {
                    return None;
                }
                n / 100.0
            }
        };
        out.push(v);
    }
    Some(out)
}

impl<'i> QualifiedRuleParser<'i> for KfList<'i> {
    type Prelude = Prelude<'i>;
    type QualifiedRule = ();
    type Error = Reported;

    fn parse_prelude(
        &mut self,
        input: &mut Parser<'i>,
    ) -> Result<Prelude<'i>, ParseError<Reported>> {
        Ok(rest(input))
    }

    fn parse_block(
        &mut self,
        prelude: Prelude<'i>,
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<Reported>> {
        let mut body = Body {
            decls: Vec::new(),
            nested: Vec::new(),
        };
        for item in RuleBodyParser::new(input, &mut body) {
            let _ = item;
        }
        for at in body.nested {
            self.errors
                .push((at, "a keyframe takes declarations, not rules".into()));
        }
        match keyframe_offsets(prelude.text) {
            Some(offsets) => self.blocks.push(RawKfBlock {
                offsets,
                decls: body.decls,
            }),
            None => self.errors.push((
                prelude.at,
                format!(
                    "`{}` is not a keyframe selector: `from`, `to` or a percentage from 0% to 100%",
                    short(prelude.text.trim())
                ),
            )),
        }
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for KfList<'i> {
    type Prelude = ();
    type AtRule = ();
    type Error = Reported;

    fn parse_prelude(
        &mut self,
        _name: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<Reported>> {
        self.errors.push((
            input.position().byte_index(),
            "an `@keyframes` takes keyframe blocks, not at-rules".into(),
        ));
        Err(reported())
    }
}

impl<'i> DeclarationParser<'i> for KfList<'i> {
    type Declaration = ();
    type Error = Reported;
}

impl<'i> RuleBodyItemParser<'i, (), Reported> for KfList<'i> {
    fn parse_declarations(&self) -> bool {
        false
    }
    fn parse_qualified(&self) -> bool {
        true
    }
}

/// Declarations of one rule body.
struct Body<'t> {
    decls: Vec<RawDecl<'t>>,
    /// Where a nested rule starts.
    nested: Vec<usize>,
}

impl<'i> DeclarationParser<'i> for Body<'i> {
    type Declaration = ();
    type Error = Reported;

    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
        start: &ParserState,
    ) -> Result<(), ParseError<Reported>> {
        let v = rest(input);
        let lead = v.text.len() - v.text.trim_start().len();
        let (value, important) = split_important(v.text);
        self.decls.push(RawDecl {
            name,
            name_at: start.position().byte_index(),
            value,
            value_at: v.at + lead,
            important,
        });
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for Body<'i> {
    type Prelude = ();
    type AtRule = ();
    type Error = Reported;

    fn parse_prelude(
        &mut self,
        _name: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<Reported>> {
        self.nested.push(input.position().byte_index());
        Err(reported())
    }
}

impl<'i> QualifiedRuleParser<'i> for Body<'i> {
    type Prelude = ();
    type QualifiedRule = ();
    type Error = Reported;

    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> Result<(), ParseError<Reported>> {
        self.nested.push(input.position().byte_index());
        Err(reported())
    }
}

impl<'i> RuleBodyItemParser<'i, (), Reported> for Body<'i> {
    fn parse_declarations(&self) -> bool {
        true
    }
    fn parse_qualified(&self) -> bool {
        true
    }
}

/// What one file holds: its rules, `@font-face` and `@property` blocks, layer names and
/// `@keyframes`.
type Read<'t> = (
    Vec<RawRule<'t>>,
    Vec<RawFace<'t>>,
    Vec<RawProperty<'t>>,
    Vec<String>,
    Vec<RawKeyframes<'t>>,
);

/// Reads one file into raw rules and `@font-face` blocks.
fn read<'t>(
    file: usize,
    name: &'t str,
    text: &'t str,
    (media, import_layers): (Vec<MediaQuery>, &[Option<String>]),
    (errors, warnings, lines): (&mut Vec<CssError>, &mut Vec<CssWarning>, &mut Option<LineIndex>),
    profile: TargetProfile,
    platform: Option<Platform>,
) -> Read<'t> {
    let mut reader = Reader {
        file,
        name,
        text,
        lines: lines.take(),
        rules: Vec::new(),
        faces: Vec::new(),
        properties: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
        media,
        containers: Vec::new(),
        layer: None,
        layers: Vec::new(),
        anonymous: 0,
        starting: false,
        exit: false,
        depth: 0,
        keyframes: Vec::new(),
        platform,
        profile,
    };
    // The layers of the `@import`s that brought the file in: its rules are in them.
    for l in import_layers {
        let full = reader.name_layer(l.as_deref());
        reader.layer = Some(full);
    }
    let mut input = Parser::new(text);
    input.set_nested_block_limit((MAX_DEPTH + 1) as u8);
    let mut failed = Vec::new();
    for item in StyleSheetParser::new(&mut input, &mut reader) {
        if let Err((e, slice, loc)) = item
            && !matches!(e.kind, cssparser::ParseErrorKind::Custom(Reported))
        {
            failed.push((slice, loc));
        }
    }
    for (slice, loc) in failed {
        let at = reader.utf16_offset(loc.line, loc.column);
        reader.error(
            at,
            slice.trim().len().clamp(1, 40),
            format!("`{}` can't be read", short(slice.trim())),
            None,
        );
    }
    *lines = reader.lines;
    errors.append(&mut reader.errors);
    warnings.append(&mut reader.warnings);
    (
        reader.rules,
        reader.faces,
        reader.properties,
        reader.layers,
        reader.keyframes,
    )
}

/// The `@keyframes` rules of the sheet, with their declarations checked: animatable styles
/// only, `animation-timing-function` for the segment.
#[allow(clippy::too_many_arguments)]
fn keyframes(
    ctx: &mut Ctx<'_>,
    raw: &[RawKeyframes<'_>],
    defs: &HashMap<String, Vec<Def>>,
    declared: &HashSet<String>,
    ranks: &HashMap<String, u16>,
    media: &mut Vec<MediaQuery>,
    media_index: &mut MediaIndex,
    profile: TargetProfile,
) -> Vec<css_schema::KeyframesRule> {
    let mut out = Vec::new();
    for k in raw {
        let mut frames = Vec::new();
        for b in &k.blocks {
            let mut decls = Vec::new();
            let mut conditional: Vec<(u16, Vec<css_schema::StyleDecl>)> = Vec::new();
            for d in &b.decls {
                if d.name.starts_with("--") {
                    ctx.err(
                        k.file,
                        d.name_at,
                        d.name.len(),
                        "a keyframe can't declare a custom property".into(),
                        Some("declare it on the element, and read it here with `var()`".into()),
                    );
                    continue;
                }
                if d.important {
                    ctx.err(
                        k.file,
                        d.value_at,
                        d.value.len(),
                        "`!important` in a keyframe makes CSS ignore the declaration".into(),
                        Some(
                            "remove `!important`: a keyframe's values are not part of the cascade"
                                .into(),
                        ),
                    );
                    continue;
                }
                let Some(mut variants) = parse_decl(ctx, k.file, d, defs, Some(declared)) else {
                    continue;
                };
                if profile.is_rn()
                    && !crate::profile::filter_rn_decl(ctx, k.file, d, &b.decls, &mut variants)
                {
                    continue;
                }
                let mut bad = None;
                for st in variants.iter().flat_map(|(_, st)| st.iter()) {
                    let p = match st {
                        Style::Pending { prop, .. } | Style::Wide(prop, _) => *prop,
                        other => other.prop(),
                    };
                    // A layout property animates by a layout at every frame, or switches at
                    // its segment's middle when its values don't interpolate (docs/internals/MOTION.md).
                    let layout =
                        p.kind() == css_schema::StyleKind::Layout && p != StyleProp::Display;
                    // The text properties that size a text are stepped the same way.
                    let metric = matches!(
                        p,
                        StyleProp::FontSize | StyleProp::LineHeight | StyleProp::LetterSpacing
                    );
                    if !(p.animatable()
                        || p == StyleProp::AnimationTimingFunction
                        || layout
                        || metric)
                    {
                        bad = Some(p);
                        break;
                    }
                }
                if let Some(p) = bad {
                    // Valid CSS that isn't animated here yet: the declaration is left out and
                    // the rest of the rule animates.
                    let help = if p == StyleProp::Display {
                        "show and hide an element with a transition: \
                         `transition: display 300ms allow-discrete`"
                            .to_owned()
                    } else {
                        "key frames animate layout properties, opacity, transforms and \
                         `translate`, `rotate`, `scale`, colors, radii, shadows, filters so far"
                            .to_owned()
                    };
                    ctx.warn(
                        k.file,
                        d.name_at,
                        d.name.len(),
                        format!("`{}` in `@keyframes` isn't animated yet", d.name),
                        Some(help),
                    );
                    continue;
                }
                for (cond, styles) in variants {
                    let styles: Vec<css_schema::StyleDecl> =
                        styles.into_iter().map(Ext::Known).collect();
                    match and(cond) {
                        None => decls.extend(styles),
                        Some(q) => {
                            let i = media_index.index_of(media, q);
                            match conditional.iter_mut().find(|(c, _)| *c == i) {
                                Some((_, v)) => v.extend(styles),
                                None => conditional.push((i, styles)),
                            }
                        }
                    }
                }
            }
            frames.push(css_schema::KeyframeBlock {
                offsets: b.offsets.clone(),
                decls,
                conditional,
            });
        }
        out.push(css_schema::KeyframesRule {
            name: k.name.to_owned(),
            media: and(k.media.clone()).map(|q| media_index.index_of(media, q)),
            layer: k.layer.as_ref().and_then(|l| ranks.get(l)).copied(),
            frames,
        });
    }
    out
}

/// A layer's name: identifiers joined by dots, `base` or `ui.forms`.
fn layer_name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.split('.').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                && !part.starts_with(|c: char| c.is_ascii_digit())
        })
}

/// The ranks of the layers, a later one above an earlier (CSS Cascade 5 §6.4): in the order
/// they were first named, a layer's sublayers below its own rules.
fn layer_ranks(names: &[String]) -> HashMap<String, u16> {
    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut seen: HashSet<&str> = HashSet::with_capacity(names.len());
    for n in names {
        let n = n.as_str();
        if n.is_empty() || !seen.insert(n) {
            continue;
        }
        let parent = n.rsplit_once('.').map_or("", |(p, _)| p);
        children.entry(parent).or_default().push(n);
    }
    fn visit(
        at: &str,
        children: &HashMap<&str, Vec<&str>>,
        out: &mut HashMap<String, u16>,
    ) {
        if let Some(kids) = children.get(at) {
            for &k in kids {
                visit(k, children, out);
                let rank = u16::try_from(out.len()).unwrap_or(u16::MAX);
                out.insert(k.to_owned(), rank);
            }
        }
    }
    let mut out = HashMap::with_capacity(seen.len());
    visit("", &children, &mut out);
    out
}

/// The `@property` rules: each checked — a name, a syntax the compiler takes,
/// `inherits`, an initial value that fits the syntax and depends on nothing — a later one of a
/// name replacing an earlier, as CSS registers.
fn properties(ctx: &mut Ctx<'_>, raw: &[RawProperty<'_>]) -> Vec<css_schema::PropertyRule> {
    let mut out: Vec<css_schema::PropertyRule> = Vec::new();
    for p in raw {
        if !p.name.starts_with("--") || p.name.len() < 3 || p.name.contains(char::is_whitespace) {
            ctx.err(
                p.file,
                p.name_at,
                p.name.len().max(1),
                "`@property` names a custom property: `@property --brand { … }`".into(),
                None,
            );
            continue;
        }
        // A role is the platform's property, declared at the root by the platform: a registration of
        // its name would put an initial value under that declaration, which never shows, or make it
        // not inherit, which the platform's roles do. Valid CSS this stylesheet can't use: dropped.
        if is_role(&p.name) {
            ctx.warn(
                p.file,
                p.name_at,
                p.name.len(),
                format!("`@property {}` is dropped: `{}` is the platform's role, which the platform declares", p.name, p.name),
                Some("declare it in a rule (`:root { … }`) to replace the role where the rule reaches".into()),
            );
            continue;
        }
        let get = |n: &str| {
            p.decls
                .iter()
                .rev()
                .find(|d| d.name.eq_ignore_ascii_case(n))
        };
        let mut ok = true;
        for d in &p.decls {
            if !matches!(d.name.as_ref(), "syntax" | "inherits" | "initial-value") {
                ctx.err(
                    p.file,
                    d.name_at,
                    d.name.len(),
                    format!("`{}` is not a descriptor of `@property`", d.name),
                    Some("`@property` takes `syntax`, `inherits` and `initial-value`".into()),
                );
                ok = false;
            }
        }
        let syntax = match get("syntax") {
            None => {
                ctx.err(
                    p.file,
                    p.at,
                    "@property".len(),
                    format!("`@property {}` needs `syntax`", p.name),
                    Some("`syntax: '<color>';`, or `'*'` for any value".into()),
                );
                None
            }
            Some(d) => {
                let text = d.value.trim();
                let unquoted = text
                    .strip_prefix('\'')
                    .and_then(|t| t.strip_suffix('\''))
                    .or_else(|| text.strip_prefix('"').and_then(|t| t.strip_suffix('"')));
                match unquoted.and_then(crate::grammar::syntax) {
                    Some(s) => Some(s),
                    None => {
                        ctx.err(
                            p.file,
                            d.value_at,
                            d.value.len().max(1),
                            format!("`{}` is not a syntax nucss takes", short(text)),
                            Some(
                                "a quoted list of `<color>`, `<length>`, `<length-percentage>`, `<number>`, `<integer>`, `<percentage>`, `<angle>`, `<time>`, `<custom-ident>`, `<transform-list>`, each with `+` or `#`, separated by `|`; or `'*'`"
                                    .into(),
                            ),
                        );
                        None
                    }
                }
            }
        };
        let inherits = match get("inherits").map(|d| (d, d.value.trim().to_ascii_lowercase())) {
            Some((_, v)) if v == "true" => Some(true),
            Some((_, v)) if v == "false" => Some(false),
            Some((d, _)) => {
                ctx.err(
                    p.file,
                    d.value_at,
                    d.value.len().max(1),
                    "`inherits` is `true` or `false`".into(),
                    None,
                );
                None
            }
            None => {
                ctx.err(
                    p.file,
                    p.at,
                    "@property".len(),
                    format!("`@property {}` needs `inherits`", p.name),
                    Some("`inherits: true;` as an unregistered property, or `false`".into()),
                );
                None
            }
        };
        let (Some(syntax), Some(inherits)) = (syntax, inherits) else {
            continue;
        };
        let initial = match get("initial-value") {
            None if syntax.is_empty() => None,
            None => {
                ctx.err(
                    p.file,
                    p.at,
                    "@property".len(),
                    format!("`@property {}` needs `initial-value`", p.name),
                    Some("only the syntax `'*'` goes without one".into()),
                );
                continue;
            }
            Some(d) => match value::tokens(&d.value) {
                Err(e) => {
                    ctx.problem(p.file, d.value_at, e);
                    continue;
                }
                Ok(ts) => {
                    let wire = crate::grammar::to_wire(&ts);
                    if !independent(&ts) {
                        ctx.err(
                            p.file,
                            d.value_at,
                            d.value.len().max(1),
                            "an `initial-value` depends on nothing: no `var()`, `env()` or relative units"
                                .into(),
                            Some("write it in `px`, or as a literal color".into()),
                        );
                        continue;
                    }
                    if !crate::grammar::fits(&syntax, &wire) {
                        ctx.err(
                            p.file,
                            d.value_at,
                            d.value.len().max(1),
                            format!(
                                "`{}` doesn't fit the syntax of `{}`",
                                short(d.value.trim()),
                                p.name
                            ),
                            None,
                        );
                        continue;
                    }
                    Some(wire)
                }
            },
        };
        if !ok {
            continue;
        }
        out.retain(|q| q.name != p.name);
        out.push(css_schema::PropertyRule {
            name: p.name.to_owned(),
            syntax,
            inherits,
            initial,
        });
    }
    out
}

/// Whether a value is computationally independent (an `@property` initial value): no `var()`,
/// no `env()`, no unit relative to a font, the viewport or a container.
fn independent(ts: &[value::T]) -> bool {
    ts.iter().all(|t| match &t.tok {
        value::Tok::Func(f, args) => {
            f != "var" && f != "env" && args.iter().all(|a| independent(a))
        }
        value::Tok::Dim(_, u) => !matches!(
            u.as_str(),
            "em" | "rem"
                | "ex"
                | "ch"
                | "lh"
                | "rlh"
                | "vw"
                | "vh"
                | "vmin"
                | "vmax"
                | "svw"
                | "svh"
                | "lvw"
                | "lvh"
                | "dvw"
                | "dvh"
                | "cqw"
                | "cqh"
                | "cqi"
                | "cqb"
                | "cqmin"
                | "cqmax"
        ),
        _ => true,
    })
}

fn line_col_offset(text: &str, line: u32, column: u32) -> usize {
    let mut off = 0;
    for (i, l) in text.split_inclusive('\n').enumerate() {
        if i == line as usize {
            return off + utf16_col_to_byte(l, column);
        }
        off += l.len();
    }
    text.len()
}

/// One definition of a custom property.
#[derive(Clone, Debug)]
struct Def {
    cond: Vec<MediaQuery>,
    value: String,
}

/// A declaration's value after `var()` and `light-dark()`: the extra conditions it holds under.
#[derive(Clone, Debug, PartialEq)]
struct Variant {
    cond: Vec<MediaQuery>,
    text: String,
}

/// The matching `)` of the `(` at `open`.
fn close_of(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in text[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

/// The first top-level comma of `s`.
fn top_comma(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => return Some(i),
            _ => {}
        }
    }
    None
}

pub(crate) fn is_role(name: &str) -> bool {
    value::color_role(name).is_some() || value::text_style_role(name).is_some()
}

/// The result of [`expand`]: either the text needed no substitution (no allocation), or the
/// expanded variants.
enum Expanded {
    Unchanged,
    Variants(Vec<Variant>),
}

/// A CSS-wide keyword (`initial`, `inherit`, `unset`, `revert`, `revert-layer`) without
/// allocating a lowercased copy in the common case.
fn css_wide(s: &str) -> Option<css_schema::CssWide> {
    let s = s.trim();
    if s.len() > 16 {
        return None;
    }
    if s.bytes().any(|b| b.is_ascii_uppercase()) {
        css_schema::CssWide::from_name(&s.to_ascii_lowercase())
    } else {
        css_schema::CssWide::from_name(s)
    }
}

fn expand_variants(
    text: &str,
    defs: &HashMap<String, Vec<Def>>,
    depth: usize,
) -> Result<Vec<Variant>, String> {
    match expand(text, defs, depth)? {
        Expanded::Unchanged => Ok(vec![Variant {
            cond: Vec::new(),
            text: text.to_owned(),
        }]),
        Expanded::Variants(v) => Ok(v),
    }
}

/// Expands every `var()` of an author property and every `light-dark()` of `text`.
fn expand(
    text: &str,
    defs: &HashMap<String, Vec<Def>>,
    depth: usize,
) -> Result<Expanded, String> {
    if depth > 8 {
        return Err("custom properties refer to each other in a cycle".into());
    }
    let mut from = 0;
    while let Some(rel) = text[from..].find(['v', 'l']) {
        let i = from + rel;
        let tail = &text[i..];
        let boundary = i == 0 || !text[..i].ends_with(|c: char| c.is_alphanumeric() || c == '-');
        if boundary && tail.starts_with("var(") {
            let open = i + 3;
            let close = close_of(text, open).ok_or("`var(` is not closed")?;
            let inner = &text[open + 1..close];
            let (name, fallback) = match top_comma(inner) {
                Some(c) => (inner[..c].trim(), Some(inner[c + 1..].trim())),
                None => (inner.trim(), None),
            };
            if is_role(name) {
                from = close + 1;
                continue;
            }
            let splice = |value: &str| format!("{}{}{}", &text[..i], value, &text[close + 1..]);
            let mut out = Vec::new();
            let list = defs.get(name);
            let unconditional = list.is_some_and(|l| l.iter().any(|d| d.cond.is_empty()));
            if !unconditional {
                match fallback {
                    Some(fb) => out.extend(expand_variants(&splice(fb), defs, depth + 1)?),
                    None if list.is_none() => {
                        let known: Vec<&str> = defs.keys().map(String::as_str).collect();
                        let roles: Vec<String> = role_names().collect();
                        let hint = did_you_mean(
                            name,
                            known.into_iter().chain(roles.iter().map(String::as_str)),
                        )
                        .unwrap_or_else(|| "declare it in a `:root` rule".into());
                        return Err(format!("`{name}` is not declared; {hint}"));
                    }
                    None => {}
                }
            }
            for d in list.into_iter().flatten() {
                for mut v in expand_variants(&splice(&d.value), defs, depth + 1)? {
                    let mut cond = d.cond.clone();
                    cond.append(&mut v.cond);
                    v.cond = cond;
                    out.push(v);
                }
            }
            if out.len() > MAX_VARIANTS {
                return Err(format!(
                    "this value expands into more than {MAX_VARIANTS} rules"
                ));
            }
            return Ok(Expanded::Variants(out));
        }
        if boundary && tail.starts_with("light-dark(") {
            let open = i + "light-dark".len();
            let close = close_of(text, open).ok_or("`light-dark(` is not closed")?;
            let inner = &text[open + 1..close];
            let c = top_comma(inner).ok_or("`light-dark()` takes two colors")?;
            let mut out = Vec::new();
            for (scheme, part) in [
                (ColorScheme::Light, &inner[..c]),
                (ColorScheme::Dark, &inner[c + 1..]),
            ] {
                let spliced = format!("{}{}{}", &text[..i], part.trim(), &text[close + 1..]);
                for mut v in expand_variants(&spliced, defs, depth + 1)? {
                    v.cond.insert(
                        0,
                        MediaQuery::Feature(Ext::Known(MediaFeature::ColorScheme(scheme))),
                    );
                    out.push(v);
                }
            }
            return Ok(Expanded::Variants(out));
        }
        from = i + 1;
    }
    Ok(Expanded::Unchanged)
}

/// A condition of several parts as one.
fn and(parts: Vec<MediaQuery>) -> Option<MediaQuery> {
    let mut flat = Vec::new();
    for p in parts {
        match p {
            MediaQuery::All(inner) => flat.extend(inner),
            other => flat.push(other),
        }
    }
    match flat.len() {
        0 => None,
        1 => flat.pop(),
        _ => Some(MediaQuery::All(flat)),
    }
}

/// A declaration's variants: `(extra conditions, longhands)` each.
pub(crate) type Variants = Vec<(Vec<MediaQuery>, Vec<Style>)>;

/// The parsed declarations of one source rule, in order, each with its extra conditions.
pub(crate) struct Decls {
    /// Per declaration that parsed: its index in the rule, and `(extra conditions, longhands)`
    /// per variant; a declaration without variants has one entry.
    pub(crate) items: Vec<(usize, Variants)>,
}

impl Decls {
    /// The declarations with only the longhands `keep` takes.
    fn only(&self, keep: impl Fn(StyleProp) -> bool) -> Decls {
        Decls {
            items: self
                .items
                .iter()
                .filter_map(|(i, variants)| {
                    let variants: Variants = variants
                        .iter()
                        .filter_map(|(cond, styles)| {
                            let kept: Vec<Style> = styles
                                .iter()
                                .filter(|st| keep(st.prop()))
                                .cloned()
                                .collect();
                            (!kept.is_empty()).then_some((cond.clone(), kept))
                        })
                        .collect();
                    (!variants.is_empty()).then_some((*i, variants))
                })
                .collect(),
        }
    }

    fn styles(&self) -> impl Iterator<Item = &Style> {
        self.items
            .iter()
            .flat_map(|(_, v)| v.iter().flat_map(|(_, st)| st.iter()))
    }
}

pub(crate) struct Ctx<'a> {
    pub names: &'a [&'a str],
    pub(crate) texts: &'a [&'a str],
    lines: Vec<Option<LineIndex>>,
    errors: Vec<CssError>,
    warnings: Vec<CssWarning>,
    /// The image files the values name, in the order they are first named.
    images: Vec<ImageDecl>,
    /// `(path, normalized scale bits)` already present in `images`.
    image_seen: HashSet<(String, u32)>,
    pub(crate) profile: TargetProfile,
}

#[inline]
fn f32_bits(v: f32) -> u32 {
    if v == 0.0 { 0 } else { v.to_bits() }
}

/// One image file a `url()` or `image-set()` of the stylesheet names: resolved against
/// the stylesheet's directory like a font, with the resolution it is drawn at. Its index is its
/// index in `StyleSheet::images` and in the app's image table.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageDecl {
    /// What the stylesheet calls it: the file's name resolved against the stylesheet's, or
    /// `data:` and a hash of the URL for a `data:` URL (its index in `StyleSheet::images`).
    pub path: String,
    /// A `data:` URL as written; `None` for a file.
    pub data: Option<String>,
    pub scale: f32,
    /// The stylesheet that names it first and where, for a mistake about the file.
    pub file: String,
    pub offset: usize,
    pub len: usize,
}

impl ImageDecl {
    /// A mistake about the image file, at its `url()` in `text`, the stylesheet's source.
    pub fn error(&self, text: &str, message: String, help: Option<String>) -> CssError {
        CssError::at(&self.file, text, self.offset, self.len, message).help(help)
    }
}

/// The files of the `url()`s and `image-set()`s in a value, with where each is (from `base`).
fn image_files(ts: &[value::T], base: usize, out: &mut Vec<(String, f32, usize, usize)>) {
    use value::Tok;
    let url = |t: &value::T| match &t.tok {
        Tok::Func(f, args) if f == "url" => match args.first().map(Vec::as_slice) {
            Some(
                [
                    value::T {
                        tok: Tok::Str(s), ..
                    },
                ],
            ) => Some(s.trim().to_owned()),
            _ => None,
        },
        Tok::Str(s) => Some(s.trim().to_owned()),
        _ => None,
    };
    for t in ts {
        match &t.tok {
            Tok::Func(f, _) if f == "url" => {
                if let Some(p) = url(t) {
                    out.push((p, 1.0, base + t.at, t.len));
                }
            }
            Tok::Func(f, args) if f == "image-set" || f == "-webkit-image-set" => {
                for a in args {
                    let file = a.iter().find_map(url);
                    let res = a.iter().find_map(|x| match &x.tok {
                        Tok::Dim(v, u) => Some(match u.as_str() {
                            "dpi" => v / 96.0,
                            "dpcm" => v * 2.54 / 96.0,
                            _ => *v,
                        }),
                        _ => None,
                    });
                    if let Some(p) = file {
                        out.push((p, res.unwrap_or(1.0), base + t.at, t.len));
                    }
                }
            }
            Tok::Func(_, args) => {
                for a in args {
                    image_files(a, base, out);
                }
            }
            _ => {}
        }
    }
}

impl Ctx<'_> {
    /// Notes the image files a value of `file` names, resolved against the stylesheet.
    fn note_images(&mut self, file: usize, base: usize, ts: &[value::T]) {
        if self.profile.is_rn() {
            return;
        }
        let mut found = Vec::new();
        image_files(ts, base, &mut found);
        for (written, scale, at, len) in found {
            if let Some(key) = crate::images::data_key(&written) {
                if self.image_seen.insert((key.clone(), f32_bits(scale))) {
                    self.images.push(ImageDecl {
                        path: key,
                        data: Some(written.clone()),
                        scale,
                        file: self.names[file].to_owned(),
                        offset: at,
                        len,
                    });
                }
                continue;
            }
            if written.starts_with("data:") || written.contains("://") {
                // Valid CSS a native app has no use for: no image is fetched from the network here.
                let what = if written.starts_with("data:") { "a `data:` URL of this type" } else { "a remote image" };
                self.warn(
                    file,
                    at,
                    len,
                    format!("{what} isn't loaded: the layer draws nothing"),
                    Some("ship the file with the app: `url(\"./image.svg\")` beside the CSS (SVG, PNG, JPEG, WebP)".into()),
                );
                continue;
            }
            let lower = written.to_ascii_lowercase();
            if ![".svg", ".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| lower.ends_with(e)) {
                self.warn(
                    file,
                    at,
                    len,
                    format!("`{written}` isn't shipped with the app: NitroUI's bundler takes SVG, PNG, JPEG and WebP files"),
                    None,
                );
            }
            let Some(path) = crate::fonts::resolve(self.names[file], &written) else {
                self.err(
                    file,
                    at,
                    len,
                    format!("`{written}` is outside the crate"),
                    Some("`url()` is relative to the `.css` file, as in a browser".into()),
                );
                continue;
            };
            if self.image_seen.insert((path.clone(), f32_bits(scale))) {
                self.images.push(ImageDecl {
                    path,
                    data: None,
                    scale,
                    file: self.names[file].to_owned(),
                    offset: at,
                    len,
                });
            }
        }
    }

    /// The files of a declaration's images, resolved as they were noted.
    fn resolve_images(&self, file: usize, styles: &mut [Style]) {
        for s in styles {
            if let Style::BackgroundImage(layers) | Style::MaskImage(layers) = s {
                for l in layers {
                    for p in l.files_mut() {
                        if let Some(key) = crate::images::data_key(p) {
                            *p = key;
                        } else if let Some(r) = crate::fonts::resolve(self.names[file], p) {
                            *p = r;
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn line_col(&mut self, file: usize, offset: usize) -> (usize, usize) {
        let text = self.texts[file];
        let idx = self.lines[file].get_or_insert_with(|| LineIndex::new(text));
        idx.line_col(text, offset)
    }

    pub(crate) fn err(
        &mut self,
        file: usize,
        at: usize,
        len: usize,
        message: String,
        help: Option<String>,
    ) {
        let text = self.texts[file];
        let idx = self.lines[file].get_or_insert_with(|| LineIndex::new(text));
        self.errors
            .push(CssError::at_indexed(self.names[file], text, idx, at, len, message).help(help));
    }

    /// A warning at `at..at + len` of `file`; duplicates are removed after sorting at the end
    /// (first occurrence wins).
    pub(crate) fn warn(
        &mut self,
        file: usize,
        at: usize,
        len: usize,
        message: String,
        help: Option<String>,
    ) {
        let text = self.texts[file];
        let idx = self.lines[file].get_or_insert_with(|| LineIndex::new(text));
        self.warnings
            .push(CssWarning::at_indexed(self.names[file], text, idx, at, len, message).help(help));
    }

    /// A problem of a value that starts at `base` of `file`.
    pub(crate) fn problem(&mut self, file: usize, base: usize, p: Problem) {
        self.err(file, base + p.offset, p.len, p.message, p.help);
    }

    #[cfg(test)]
    pub(crate) fn for_test<'b>(
        names: &'b [&'b str],
        texts: &'b [&'b str],
        profile: TargetProfile,
    ) -> Ctx<'b> {
        Ctx {
            names,
            texts,
            lines: (0..names.len()).map(|_| None).collect(),
            errors: Vec::new(),
            warnings: Vec::new(),
            images: Vec::new(),
            image_seen: HashSet::new(),
            profile,
        }
    }

    #[cfg(test)]
    pub(crate) fn warnings_len(&self) -> usize {
        self.warnings.len()
    }
}

/// A declaration that is read and has no effect: one variant, under no condition, with no
/// longhands.
fn dropped() -> Variants {
    vec![(Vec::new(), Vec::new())]
}

/// Builds `Style::Pending` entries for every longhand of `prop`, normalizing `name` once and
/// moving `from` / `value` into the last (or only) longhand to avoid redundant clones.
fn pending_styles(
    prop: props::Prop,
    name: &str,
    value: Vec<css_schema::Component>,
) -> Vec<Style> {
    // Match lookup's ASCII case folding. Only the property name is
    // insensitive to case, not the custom property references in its value.
    let from = name.to_ascii_lowercase();
    let longhands = props::longhands_of(prop);
    let slice = longhands.as_slice();
    match slice {
        [] => Vec::new(),
        [only] => vec![Style::Pending {
            prop: *only,
            from,
            value,
        }],
        [rest @ .., last] => {
            let mut out = Vec::with_capacity(slice.len());
            for &p in rest {
                out.push(Style::Pending {
                    prop: p,
                    from: from.clone(),
                    value: value.clone(),
                });
            }
            out.push(Style::Pending {
                prop: *last,
                from,
                value,
            });
            out
        }
    }
}

/// Parses a declaration's value into its variants' longhands.
fn parse_decl(
    ctx: &mut Ctx<'_>,
    file: usize,
    d: &RawDecl<'_>,
    defs: &HashMap<String, Vec<Def>>,
    declared: Option<&std::collections::HashSet<String>>,
) -> Option<Variants> {
    // `-webkit-box-orient: vertical` is part of the legacy line clamp; `line-clamp` alone does
    // what the three declarations do, so it is accepted and has no effect.
    if d.name.eq_ignore_ascii_case("-webkit-box-orient") {
        return Some(vec![(Vec::new(), Vec::new())]);
    }
    // `content` is generated content's (and a replaced element's): valid CSS that nucss
    // doesn't render. Accepted with a warning (`rule_warnings`), as `::before` is.
    // SHORTCUT: generated content is not rendered.
    if d.name.eq_ignore_ascii_case("content") {
        return Some(vec![(Vec::new(), Vec::new())]);
    }
    let prop = match props::lookup(&d.name) {
        Ok(p) => p,
        Err(p) => {
            // A property of CSS that nucss has none of is dropped with a warning, as a
            // browser without it drops it; a name CSS doesn't have is a mistake
            // (`crate::standing`).
            let unknown = p.message.starts_with("unknown property");
            if standing::vendor(&d.name) {
                let message = format!(
                    "`{}` has no effect: it is a browser's own property",
                    d.name
                );
                ctx.warn(file, d.name_at, d.name.len(), message, None);
                return Some(dropped());
            }
            if let Some(css) = standing::property(&d.name) {
                match value::tokens(&d.value).map_err(|p| (p.offset, p.len, p.message)).and_then(|ts| standing::value_is_css(&d.name, &css, &ts)) {
                    Ok(()) => {
                        let message = if unknown {
                            format!("`{}` has no effect: nucss doesn't support the property", d.name)
                        } else {
                            // A property this compiler names and leaves out says why.
                            format!("{}; the declaration has no effect", p.message)
                        };
                        ctx.warn(file, d.name_at, d.name.len(), message, None);
                        return Some(dropped());
                    }
                    Err((at, len, message)) => {
                        ctx.err(file, d.value_at + at, len, message, None);
                        return None;
                    }
                }
            }
            ctx.err(file, d.name_at + p.offset, d.name.len(), p.message, p.help);
            return None;
        }
    };
    // A CSS-wide keyword: on every longhand of the property, for the core's cascade.
    if let Some(kw) = css_wide(d.value) {
        let styles = props::longhands_of(prop)
            .as_slice()
            .iter()
            .map(|&p| Style::Wide(p, kw))
            .collect();
        return Some(vec![(Vec::new(), styles)]);
    }
    // Tokenize the declaration's value once and reuse it across `var()`, `light-dark()`,
    // parsing, and error diagnostics whenever expansion leaves the value text unchanged.
    let orig_tokens = value::tokens(&d.value);
    // A value that reads an author's custom property is the core's to build: its
    // longhands wait for the value, as typed components.
    if let Ok(ts) = &orig_tokens
        && reads_author_var(ts, declared)
    {
        ctx.note_images(file, d.value_at, ts);
        let mut bare = Vec::new();
        bare_vars(ts, &mut bare);
        let mut ok = true;
        for (name, at, len) in bare {
            let Some(declared) = declared else { continue };
            if !declared.contains(&name) {
                let known: Vec<&str> = declared.iter().map(String::as_str).collect();
                let roles: Vec<String> = role_names().collect();
                let hint = did_you_mean(
                    &name,
                    known.into_iter().chain(roles.iter().map(String::as_str)),
                )
                .unwrap_or_else(|| {
                    "declare it in a rule (`:root { --x: … }`), or give `var()` a fallback".into()
                });
                // A reference to a custom property nothing declares is CSS: the declaration is
                // invalid when it is computed, which leaves the property unset. Reported, since
                // it is most often a misspelt name.
                ctx.warn(
                    file,
                    d.value_at + at,
                    len,
                    format!(
                        "`{name}` is declared nowhere and has no fallback: `{}` is unset here, as in a browser",
                        d.name
                    ),
                    Some(hint),
                );
                ok = false;
            }
        }
        if !ok {
            let styles = props::longhands_of(prop)
                .as_slice()
                .iter()
                .map(|&p| Style::Wide(p, css_schema::CssWide::Unset))
                .collect();
            return Some(vec![(Vec::new(), styles)]);
        }
        let value = crate::grammar::to_wire(ts);
        let styles = pending_styles(prop, &d.name, value);
        return Some(vec![(Vec::new(), styles)]);
    }
    let expanded = match expand(&d.value, defs, 0) {
        Ok(v) => v,
        Err(m) => {
            ctx.err(file, d.value_at, d.value.len(), m, None);
            return None;
        }
    };
    let mut out = Vec::new();
    let mut parse_one = |cond: Vec<MediaQuery>,
                         text: &str,
                         exact: bool,
                         tokens: &Result<Vec<value::T>, Problem>|
     -> Result<(), Option<Variants>> {
        let parsed = match tokens {
            Ok(ts) => props::declaration(prop, ts).map(|styles| (ts.as_slice(), styles)),
            Err(p) => Err(p.clone()),
        };
        match parsed {
            Ok((ts, mut styles)) => {
                ctx.note_images(file, if exact { d.value_at } else { 0 }, ts);
                ctx.resolve_images(file, &mut styles);
                out.push((cond, styles));
                Ok(())
            }
            Err(p) => {
                let (at, len) = if exact {
                    (d.value_at + p.offset, p.len)
                } else {
                    (d.value_at, d.value.len())
                };
                // What this compiler's grammar refused is something CSS allows there (a keyword
                // of the property, a unit, a function): CSS nucss doesn't support, not a
                // mistake. The declaration is dropped, as a browser without the value drops it,
                // and a declaration of the property that comes before it stays.
                let ts = tokens.as_deref().ok();
                // A function CSS has and this compiler has no grammar for where it stands (a
                // math function outside `calc()`'s own, `if()`, `attr()`, `anchor()` …): the
                // same, and the warning names it rather than what the grammar expected instead.
                let lacking = (!p.unsupported())
                    .then(|| ts.and_then(|ts| standing::lacking_function(ts, p.offset)))
                    .flatten();
                if let Some(function) = lacking {
                    // A math function is read in the channels of a color: not "here".
                    let here = if standing::math_function(&function) {
                        " here"
                    } else {
                        ""
                    };
                    let message = format!(
                        "`{}: {}` has no effect: nucss doesn't support `{function}()`{here} yet",
                        d.name,
                        text.trim(),
                    );
                    ctx.warn(file, at, len, message, None);
                    return Err(Some(dropped()));
                }
                let css = p.unsupported()
                    || ts.is_some_and(|ts| standing::refused_token_is_css(&d.name, ts, p.offset));
                if css {
                    let message = format!(
                        "`{}: {}` has no effect: nucss doesn't support this value ({})",
                        d.name,
                        text.trim(),
                        p.message
                    );
                    ctx.warn(file, at, len, message, p.help);
                    return Err(Some(dropped()));
                }
                // A function CSS doesn't have: said so, with the nearest one it has.
                if let Some((function, help)) =
                    ts.and_then(|ts| standing::unknown_function(ts, p.offset))
                {
                    ctx.err(
                        file,
                        at,
                        len,
                        format!("`{function}()` is not a function of CSS"),
                        help,
                    );
                    return Err(None);
                }
                let msg = if exact {
                    p.message
                } else {
                    format!(
                        "{} (in `{}`, after its custom properties)",
                        p.message, text
                    )
                };
                ctx.err(file, at, len, msg, p.help);
                Err(None)
            }
        }
    };
    match expanded {
        Expanded::Unchanged => {
            if let Err(early) = parse_one(Vec::new(), &d.value, true, &orig_tokens) {
                return early;
            }
        }
        Expanded::Variants(variants) => {
            for v in variants {
                let exact = v.text == d.value;
                let res = if exact {
                    parse_one(v.cond, &v.text, true, &orig_tokens)
                } else {
                    let v_tokens = value::tokens(&v.text);
                    parse_one(v.cond, &v.text, false, &v_tokens)
                };
                if let Err(early) = res {
                    return early;
                }
            }
        }
    }
    // `light-dark()` follows the used scheme of the element: the core picks its branch,
    // or sends both as a color per appearance. Both were checked above.
    if let Ok(ts) = &orig_tokens
        && reads_light_dark(ts)
    {
        let value = crate::grammar::to_wire(ts);
        let styles = pending_styles(prop, &d.name, value);
        return Some(vec![(Vec::new(), styles)]);
    }
    Some(out)
}

/// Whether a value holds `light-dark()`.
fn reads_light_dark(ts: &[value::T]) -> bool {
    ts.iter().any(|t| match &t.tok {
        value::Tok::Func(name, args) => {
            name == "light-dark" || args.iter().any(|a| reads_light_dark(a))
        }
        _ => false,
    })
}

/// Hash index beside `StyleSheet::media` preserving insertion order and `PartialEq` semantics.
struct MediaIndex {
    buckets: HashMap<u64, Vec<usize>>,
}

impl MediaIndex {
    fn new() -> Self {
        Self {
            buckets: HashMap::new(),
        }
    }

    fn index_of(&mut self, media: &mut Vec<MediaQuery>, q: MediaQuery) -> u16 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        hash_media_query(&q, &mut h);
        let bucket = self.buckets.entry(h.finish()).or_default();
        for &idx in bucket.iter() {
            if media[idx] == q {
                return u16::try_from(idx).unwrap_or(u16::MAX);
            }
        }
        let idx = media.len();
        media.push(q);
        bucket.push(idx);
        u16::try_from(idx).unwrap_or(u16::MAX)
    }
}

fn hash_media_query(q: &MediaQuery, h: &mut impl Hasher) {
    match q {
        MediaQuery::All(qs) => {
            0u8.hash(h);
            qs.len().hash(h);
            for inner in qs {
                hash_media_query(inner, h);
            }
        }
        MediaQuery::Any(qs) => {
            1u8.hash(h);
            qs.len().hash(h);
            for inner in qs {
                hash_media_query(inner, h);
            }
        }
        MediaQuery::Not(inner) => {
            2u8.hash(h);
            hash_media_query(inner, h);
        }
        MediaQuery::Feature(ext) => {
            3u8.hash(h);
            if let Some(f) = ext.known() {
                match f {
                    MediaFeature::ColorScheme(v) => (0u8, v).hash(h),
                    MediaFeature::Contrast(v) => (1u8, v).hash(h),
                    MediaFeature::ReducedMotion(v) => (2u8, *v).hash(h),
                    MediaFeature::MinWidth(l) => (3u8, f32_bits(l.value), l.unit).hash(h),
                    MediaFeature::MaxWidth(l) => (4u8, f32_bits(l.value), l.unit).hash(h),
                    MediaFeature::Platform(v) => (5u8, v).hash(h),
                    MediaFeature::MinHeight(l) => (6u8, f32_bits(l.value), l.unit).hash(h),
                    MediaFeature::MaxHeight(l) => (7u8, f32_bits(l.value), l.unit).hash(h),
                    MediaFeature::MinAspectRatio(v) => (8u8, f32_bits(*v)).hash(h),
                    MediaFeature::MaxAspectRatio(v) => (9u8, f32_bits(*v)).hash(h),
                    MediaFeature::Orientation(v) => (10u8, v).hash(h),
                    MediaFeature::Hover(v) => (11u8, v).hash(h),
                    MediaFeature::AnyHover(v) => (12u8, v).hash(h),
                    MediaFeature::Pointer(v) => (13u8, v).hash(h),
                    MediaFeature::AnyPointer(v) => (14u8, v).hash(h),
                    MediaFeature::ReducedTransparency(v) => (15u8, *v).hash(h),
                    MediaFeature::MinResolution(v) => (16u8, f32_bits(*v)).hash(h),
                    MediaFeature::MaxResolution(v) => (17u8, f32_bits(*v)).hash(h),
                }
            }
        }
        MediaQuery::Supports(decls) => {
            4u8.hash(h);
            decls.len().hash(h);
            for d in decls {
                if let Some(st) = d.known() {
                    st.prop().hash(h);
                }
            }
        }
        MediaQuery::Style { name, value } => {
            5u8.hash(h);
            name.hash(h);
            value.as_ref().map(Vec::len).hash(h);
        }
    }
}

/// Compiles `.css` files, `(name, text)` in cascade order. Every mistake of every
/// file is reported at once. An `@import` is an error: no file can be read; [`compile_with`]
/// takes a loader.
pub fn compile(sources: &[(&str, &str)]) -> Result<Compiled, Vec<CssError>> {
    compile_for(sources, TargetProfile::Nitro)
}

/// [`compile`] for a specific [`TargetProfile`].
pub fn compile_for(
    sources: &[(&str, &str)],
    profile: TargetProfile,
) -> Result<Compiled, Vec<CssError>> {
    compile_with_for(
        sources,
        &mut |_, name| Err(format!("this compile reads no files (`{name}`)")),
        profile,
    )
}

/// [`compile`] with a loader of the files `@import` names: `load(root, name)` gives the
/// text of `name` — a path resolved against the importing file's — where `root` is the index
/// of the listed file it is imported for. An imported file's rules come before its importer's.
pub fn compile_with(
    roots: &[(&str, &str)],
    load: crate::imports::Loader<'_>,
) -> Result<Compiled, Vec<CssError>> {
    compile_with_for(roots, load, TargetProfile::Nitro)
}

/// [`compile_with`] for a specific [`TargetProfile`].
pub fn compile_with_for(
    roots: &[(&str, &str)],
    load: crate::imports::Loader<'_>,
    profile: TargetProfile,
) -> Result<Compiled, Vec<CssError>> {
    let root = roots.first().map_or("", |(n, _)| *n);
    compile_locating_for(
        roots,
        &mut |sheet, url| crate::imports::resolve_from(root, sheet, url),
        load,
        profile,
    )
}

/// The files of a stylesheet in cascade order, as [`compile_locating`] reads them, without
/// compiling: what a build tool watches. A file that can't be found or read is left out (the
/// compile reports it).
pub fn stylesheet_files(
    roots: &[(&str, &str)],
    locate: crate::imports::Locator<'_>,
    load: crate::imports::Loader<'_>,
) -> Vec<String> {
    let (sources, _, _) = crate::imports::expand(roots, locate, load, TargetProfile::Nitro);
    sources.into_iter().map(|s| s.name.into_owned()).collect()
}

/// The image files and `data:` URLs a stylesheet's declarations name, as [`compile_locating`]
/// notes them (the keys of its image table), without compiling: what a build ships with the app.
/// A value it would refuse may still be listed (the compile reports it).
pub fn stylesheet_images(
    roots: &[(&str, &str)],
    locate: crate::imports::Locator<'_>,
    load: crate::imports::Loader<'_>,
) -> Vec<ImageDecl> {
    let (sources, mut errors, _) = crate::imports::expand(roots, locate, load, TargetProfile::Nitro);
    let names: Vec<&str> = sources.iter().map(|s| s.name.as_ref()).collect();
    let texts: Vec<&str> = sources.iter().map(|s| s.text.as_ref()).collect();
    let mut lines: Vec<Option<LineIndex>> = (0..sources.len()).map(|_| None).collect();
    let mut warnings = Vec::new();
    let mut raw = Vec::new();
    for (i, src) in sources.iter().enumerate() {
        let (rules, ..) = read(
            i,
            &src.name,
            &src.text,
            (src.media.clone(), &src.layers),
            (&mut errors, &mut warnings, &mut lines[i]),
            TargetProfile::Nitro,
            None,
        );
        raw.extend(rules);
    }
    let mut ctx = Ctx {
        names: &names,
        texts: &texts,
        lines,
        errors,
        warnings,
        images: Vec::new(),
        image_seen: HashSet::new(),
        profile: TargetProfile::Nitro,
    };
    for r in &raw {
        for d in &r.decls {
            if let Ok(ts) = value::tokens(&d.value) {
                ctx.note_images(r.file, d.value_at, &ts);
            }
        }
    }
    ctx.images
}

/// The `@font-face` rules of a stylesheet, as [`compile_locating`] gives them (`Compiled::fonts`),
/// without compiling: the font files a build ships with the app and the faces it registers. A rule
/// the compile would refuse is left out (the compile reports it).
pub fn stylesheet_fonts(
    roots: &[(&str, &str)],
    locate: crate::imports::Locator<'_>,
    load: crate::imports::Loader<'_>,
) -> Vec<FontFaceDecl> {
    let (sources, mut errors, _) = crate::imports::expand(roots, locate, load, TargetProfile::Nitro);
    let names: Vec<&str> = sources.iter().map(|s| s.name.as_ref()).collect();
    let texts: Vec<&str> = sources.iter().map(|s| s.text.as_ref()).collect();
    let mut lines: Vec<Option<LineIndex>> = (0..sources.len()).map(|_| None).collect();
    let mut warnings = Vec::new();
    let mut raw_faces = Vec::new();
    for (i, src) in sources.iter().enumerate() {
        let (_, faces, ..) = read(
            i,
            &src.name,
            &src.text,
            (src.media.clone(), &src.layers),
            (&mut errors, &mut warnings, &mut lines[i]),
            TargetProfile::Nitro,
            None,
        );
        raw_faces.extend(faces);
    }
    let mut ctx = Ctx {
        names: &names,
        texts: &texts,
        lines,
        errors,
        warnings,
        images: Vec::new(),
        image_seen: HashSet::new(),
        profile: TargetProfile::Nitro,
    };
    crate::fonts::faces(&raw_faces, &mut ctx)
}

/// [`compile_with`] for a build tool that finds the files itself: `locate(importer, url)` gives
/// the name `load` is then asked for (`None`: nowhere), so an `@import` may name a file of a
/// package as well as a path beside the importing file.
pub fn compile_locating(
    roots: &[(&str, &str)],
    locate: crate::imports::Locator<'_>,
    load: crate::imports::Loader<'_>,
) -> Result<Compiled, Vec<CssError>> {
    compile_locating_for(roots, locate, load, TargetProfile::Nitro)
}

/// [`compile_locating`] for a specific [`TargetProfile`].
pub fn compile_locating_for(
    roots: &[(&str, &str)],
    locate: crate::imports::Locator<'_>,
    load: crate::imports::Loader<'_>,
    profile: TargetProfile,
) -> Result<Compiled, Vec<CssError>> {
    compile_locating_on(roots, locate, load, profile, None)
}

/// Compile for a specific Fabric host when Metro knows the build platform.
/// With no host, keep every rule that either native platform can use.
pub fn compile_locating_on(
    roots: &[(&str, &str)],
    locate: crate::imports::Locator<'_>,
    load: crate::imports::Loader<'_>,
    profile: TargetProfile,
    platform: Option<Platform>,
) -> Result<Compiled, Vec<CssError>> {
    let (sources, mut errors, mut read_warnings) =
        crate::imports::expand(roots, locate, load, profile);
    let names: Vec<&str> = sources.iter().map(|s| s.name.as_ref()).collect();
    let texts: Vec<&str> = sources.iter().map(|s| s.text.as_ref()).collect();
    let mut lines: Vec<Option<LineIndex>> = (0..sources.len()).map(|_| None).collect();
    let mut raw = Vec::new();
    let mut raw_faces = Vec::new();
    let mut raw_kf: Vec<RawKeyframes<'_>> = Vec::new();
    let mut raw_props = Vec::new();
    let mut layer_names: Vec<String> = Vec::new();
    let mut layer_seen: HashSet<String> = HashSet::new();
    for (i, src) in sources.iter().enumerate() {
        let (rules, faces, props, layers, keyframes) = read(
            i,
            &src.name,
            &src.text,
            (src.media.clone(), &src.layers),
            (&mut errors, &mut read_warnings, &mut lines[i]),
            profile,
            platform,
        );
        raw.extend(rules);
        raw_kf.extend(keyframes);
        raw_faces.extend(faces);
        raw_props.extend(props);
        for l in layers {
            if layer_seen.insert(l.clone()) {
                layer_names.push(l);
            }
        }
    }
    let mut ctx = Ctx {
        names: &names,
        texts: &texts,
        lines,
        errors,
        warnings: read_warnings,
        images: Vec::new(),
        image_seen: HashSet::new(),
        profile,
    };

    let registered = properties(&mut ctx, &raw_props);
    let ranks = layer_ranks(&layer_names);
    // Validate inactive CSS with the same grammar and registered properties.
    // Only errors cross this boundary. Its variables and animation names must
    // not satisfy references in the native sheet.
    if profile.is_rn() {
        let inactive: Vec<_> = raw.extract_if(.., |r| media::unreachable_on_fabric(&r.media, platform)).collect();
        let animations: Vec<_> = raw_kf.extract_if(.., |k| media::unreachable_on_fabric(&k.media, platform)).collect();
        let faces: Vec<_> = raw_faces.extract_if(.., |f| f.unreachable).collect();
        if !inactive.is_empty() || !animations.is_empty() || !faces.is_empty() {
            let before = ctx.warnings.len();
            lower_rules(&mut ctx, &inactive, &animations, &faces, &registered, &ranks, true);
            ctx.warnings.truncate(before);
        }
    }
    let (mut sheet, fonts) = lower_rules(&mut ctx, &raw, &raw_kf, &raw_faces, &registered, &ranks, false);
    // Their sizes are read with the files, by the caller: until then, 0.
    sheet.images = ctx
        .images
        .iter()
        .map(|i| css_schema::ImageInfo {
            path: i.path.clone(),
            scale: i.scale,
            width: 0.0,
            height: 0.0,
            ratio: 0.0,
        })
        .collect();
    let images = std::mem::take(&mut ctx.images);
    let file_index = || {
        let mut m: HashMap<&str, usize> = HashMap::with_capacity(names.len());
        for (i, &n) in names.iter().enumerate() {
            m.entry(n).or_insert(i);
        }
        m
    };
    if !ctx.errors.is_empty() {
        let mut errors = ctx.errors;
        let idx = file_index();
        errors.sort_by_key(|e| (idx.get(e.file.as_str()).copied().unwrap_or(0), e.offset));
        return Err(errors);
    }
    let custom = custom_names(&sheet);
    let mut warnings = ctx.warnings;
    let idx = file_index();
    warnings.sort_by_key(|w| (idx.get(w.file.as_str()).copied().unwrap_or(0), w.offset));
    let warnings = dedupe_warnings(warnings);
    Ok(Compiled {
        sheet,
        fonts,
        images,
        files: names.iter().map(|n| (*n).to_owned()).collect(),
        custom,
        warnings,
    })
}

fn lower_rules(
    ctx: &mut Ctx<'_>,
    raw: &[RawRule<'_>],
    raw_kf: &[RawKeyframes<'_>],
    raw_faces: &[RawFace<'_>],
    registered: &[css_schema::PropertyRule],
    ranks: &HashMap<String, u16>,
    validate_only: bool,
) -> (StyleSheet, Vec<FontFaceDecl>) {
    let profile = ctx.profile;
    // Selectors of every rule.
    let mut sels: Vec<Vec<Sel>> = Vec::with_capacity(raw.len());
    for r in raw {
        match select::selectors_for(&r.prelude, profile) {
            Ok(s) => sels.push(s),
            Err(p) => {
                // A nested selector's mistake is at what was written.
                let (at, len) = match r.prelude_len {
                    Some(len) => (r.prelude_at, len),
                    None => (r.prelude_at + p.offset, p.len),
                };
                ctx.err(r.file, at, len, p.message, p.help);
                sels.push(Vec::new());
            }
        }
    }

    // What selects nothing here: warnings, at what was written.
    if !validate_only {
        for (r, s) in raw.iter().zip(&sels) {
            selector_warnings(ctx, r, s);
        }
    }

    // Custom properties: declared in any rule, resolved by the core at run time.
    let defs: HashMap<String, Vec<Def>> = HashMap::new();
    let mut declared: std::collections::HashSet<String> = std::collections::HashSet::new();
    declared.extend(registered.iter().map(|p| p.name.clone()));
    // Each rule's custom properties: its normal declarations, then its `!important` ones (CSS
    // Cascade 5 §6.4), each name once in each.
    let mut customs: Vec<[Vec<css_schema::CustomDecl>; 2]> = Vec::with_capacity(raw.len());
    for (r, _s) in raw.iter().zip(&sels) {
        let mut own: [Vec<css_schema::CustomDecl>; 2] = [Vec::new(), Vec::new()];
        // A role's name is declared as any custom property: the author's value replaces the role
        // where the rule reaches (`role_here`).
        for d in r.decls.iter().filter(|d| d.name.starts_with("--")) {
            let value = match value::tokens(&d.value) {
                Ok(ts) => {
                    ctx.note_images(r.file, d.value_at, &ts);
                    crate::grammar::to_wire(&ts)
                }
                Err(p) => {
                    ctx.problem(r.file, d.value_at, p);
                    continue;
                }
            };
            // A registered property's value is checked where it is known (Р-М3).
            // A CSS-wide keyword is a value of every custom property, whatever its syntax
            // (`--tw-gradient-from: inherit`): css-vars gives it its meaning.
            let wide = css_wide(&d.value).is_some();
            if let Some(reg) = registered.iter().find(|p| p.name == d.name.as_ref())
                && !wide
                && !css_schema::Component::reads_var(&value)
                && !crate::grammar::fits(&reg.syntax, &value)
            {
                ctx.err(
                    r.file,
                    d.value_at,
                    d.value.len().max(1),
                    format!(
                        "`{}` doesn't fit the syntax of `{}` (its `@property`)",
                        short(d.value.trim()),
                        d.name
                    ),
                    None,
                );
                continue;
            }
            declared.insert(d.name.to_string());
            let own = &mut own[usize::from(d.important)];
            own.retain(|c| c.name != d.name.as_ref());
            own.push(css_schema::CustomDecl {
                name: d.name.to_string(),
                value,
            });
        }
        // A cycle inside one rule is certain (Р-М3): every element the rule matches has it. What
        // the rule gives a name is its important declaration, else its normal one.
        let [normal, important] = &own;
        let given: Vec<css_schema::CustomDecl> = normal
            .iter()
            .filter(|c| important.iter().all(|i| i.name != c.name))
            .chain(important)
            .cloned()
            .collect();
        if let Some(name) = rule_cycle(&given) {
            let d = r.decls.iter().rev().find(|d| d.name.as_ref() == name);
            ctx.err(
                r.file,
                d.map_or(r.prelude_at, |d| d.name_at),
                name.len(),
                format!(
                    "`{name}` and the custom properties it reads refer to each other in a cycle"
                ),
                Some("a cycle makes each of them invalid: give one a value of its own".into()),
            );
        }
        customs.push(own);
    }

    // Declarations of every rule.
    let mut parsed: Vec<Decls> = Vec::with_capacity(raw.len());
    for r in raw {
        let mut items = Vec::new();
        for (i, d) in r.decls.iter().enumerate() {
            if d.name.starts_with("--") {
                continue;
            }
            if let Some(v) = parse_decl(ctx, r.file, d, &defs, Some(&declared)) {
                items.push((i, v));
            }
        }
        parsed.push(Decls { items });
    }

    // Check the host after syntax validation, before the cascade.
    if profile == TargetProfile::RnLite {
        for ((r, s), p) in raw.iter().zip(&sels).zip(&mut parsed) {
            crate::profile::filter_rn_lite_rule(ctx, r, s, p);
        }
    } else {
        for ((r, s), p) in raw.iter().zip(&sels).zip(&mut parsed) {
            if profile == TargetProfile::RnFull {
                p.items.retain_mut(|(i, variants)| {
                    crate::profile::filter_rn_decl(ctx, r.file, &r.decls[*i], &r.decls, variants)
                });
            }
            rule_warnings(ctx, r, s, p);
        }
    }

    // Rule checks that don't depend on a component: state rules and `@starting-style`.
    for ((r, s), p) in raw.iter().zip(&sels).zip(&parsed) {
        let host = s
            .iter()
            .any(|s| s.selector.subject.states & State::HOST != 0);
        let styles: Vec<StyleProp> = p.styles().map(Style::prop).collect();
        // Any property may change in a state rule (`.button:active { padding: 6px }`): the
        // engine restyles and lays out on a state change.
        let _ = host;
        let at_rule = if r.exit {
            "@-nuc-exit-style"
        } else {
            "@starting-style"
        };
        // `@starting-style` takes any property, as in CSS: an element enters from its visual
        // and its layout styles. What is neither (a `transition-*`, an `animation-*`) starts
        // nothing from there; an exit style is not played at all here.
        let enters_from = |p: &&StyleProp| {
            p.is_visual() || (r.starting && p.kind() == css_schema::StyleKind::Layout)
        };
        if (r.starting || r.exit)
            && let Some(bad) = styles.iter().find(|p| !enters_from(p))
        {
            ctx.warn(
                r.file,
                r.prelude_at,
                r.prelude.len(),
                format!(
                    "`{}` in `{at_rule}` has no effect: an element enters from the layout and \
                     visual styles of `{at_rule}` (sizes, margins, opacity, transforms, colors…)",
                    bad.name().unwrap_or("?")
                ),
                None,
            );
        }
        // `@starting-style` takes any selector, as in CSS.
        if r.exit && s.iter().any(|s| s.selector.subject.states != 0) {
            ctx.err(
                r.file,
                r.prelude_at,
                r.prelude.len(),
                format!("`{at_rule}` rules take no states"),
                None,
            );
        }
    }

    let mut sheet = StyleSheet {
        properties: registered.to_vec(),
        ..StyleSheet::default()
    };
    let mut media_index = MediaIndex::new();
    let mut first = 0;
    for (k, ((r, s), p)) in raw.iter().zip(sels).zip(&parsed).enumerate() {
        if profile == TargetProfile::RnLite && (!r.containers.is_empty() || r.exit) {
            continue;
        }
        for sel in s {
            // Fabric has no DOM. Keep selector diagnostics and syntax checks
            // but omit impossible branches, including ::file-selector-button.
            let omit = validate_only || (profile.is_rn() && select::never_matches(&sel.selector));
            // A part: a text field's, with its text styles; the element itself takes
            // none of them.
            if let Some(part) = select::part_of(&sel.selector) {
                use css_schema::StylePart as P;
                if profile == TargetProfile::RnLite && part != P::Placeholder {
                    continue;
                }
                let name = part.name().unwrap_or("?");
                let (owners, write) = match part {
                    P::Selection => ("a `Text`", "`Text::selection`, or a class of a text"),
                    P::Placeholder => (
                        "a `TextInput`",
                        "`TextInput::placeholder`, or a class on a `TextInput`",
                    ),
                    _ => (
                        "a `Toggle` or a `Slider`",
                        "`Slider::slider-thumb`, or a class of a toggle or a slider",
                    ),
                };
                if sel.selector.subject.component.is_some_and(|c| !part.of(c)) {
                    ctx.err(
                        r.file,
                        r.span(&sel).0,
                        sel.len,
                        format!("`::{name}` is a part of {owners}"),
                        Some(format!("write {write}")),
                    );
                }
                if omit {
                    continue;
                }
                let takes = |st: StyleProp| {
                    if profile.is_rn() && part == P::Placeholder {
                        st == StyleProp::Color
                    } else {
                        part.takes(st)
                    }
                };
                if let Some(st) = p.styles().map(Style::prop).find(|st| !takes(*st)) {
                    let (what, help) = if profile.is_rn() && part == P::Placeholder
                    {
                        (
                            "`::placeholder` on React Native only takes `color`",
                            "use `color` on `::placeholder` or set `placeholderTextColor` on TextInput",
                        )
                    } else {
                        match part {
                            P::Selection => {
                                ("`::selection` takes", "`color` and `background-color`")
                            }
                            P::Placeholder => (
                                "`::placeholder` takes the styles of its text",
                                "`color`, `opacity`, `font-*`, `letter-spacing`, `text-decoration-*`, `text-transform`",
                            ),
                            P::SliderThumb => (
                                "`::slider-thumb` takes the styles of a box and its size",
                                "`width`, `height`, `background-*`, `border-*`, `border-radius`, `box-shadow`, `opacity`, `transform`",
                            ),
                            P::SliderTrack => (
                                "`::slider-track` takes the styles of a box and its height",
                                "`height`, `background-*`, `border-*`, `border-radius`, `box-shadow`, `opacity`",
                            ),
                            _ => (
                                "`::slider-fill` takes the styles of a box",
                                "`background-*`, `border-*`, `border-radius`, `box-shadow`, `opacity`",
                            ),
                        }
                    };
                    // CSS allows more on a part than a native one takes: what it doesn't take is
                    // left out of the rule, with a warning.
                    ctx.warn(
                        r.file,
                        r.span(&sel).0,
                        sel.len,
                        format!("{what}: `{}` has no effect on it", st.name().unwrap_or("?")),
                        Some(help.into()),
                    );
                }
                let taken = p.only(takes);
                emit(
                    &mut sheet,
                    &mut media_index,
                    sel.selector,
                    r,
                    &taken,
                    &customs[k],
                );
                let rank = r.layer.as_ref().and_then(|l| ranks.get(l)).copied();
                for rule in &mut sheet.rules[first..] {
                    rule.layer = rank;
                }
                first = sheet.rules.len();
                continue;
            }
            if omit {
                continue;
            }
            emit(&mut sheet, &mut media_index, sel.selector, r, p, &customs[k]);
            // The rules just emitted are in the source rule's layer.
            let rank = r.layer.as_ref().and_then(|l| ranks.get(l)).copied();
            for rule in &mut sheet.rules[first..] {
                rule.layer = rank;
            }
            first = sheet.rules.len();
        }
    }

    if sheet.rules.len() > StyleSheet::MAX_RULES {
        ctx.err(
            0,
            0,
            1,
            format!("more than {} rules", StyleSheet::MAX_RULES),
            None,
        );
    }
    let fonts = crate::fonts::faces(raw_faces, ctx);
    // `@keyframes` and the names `animation-name` gives.
    sheet.keyframes = keyframes(
        ctx,
        raw_kf,
        &defs,
        &declared,
        ranks,
        &mut sheet.media,
        &mut media_index,
        profile,
    );
    if ctx.images.len() > StyleSheet::MAX_IMAGES {
        ctx.err(
            0,
            0,
            1,
            format!("more than {} image files", StyleSheet::MAX_IMAGES),
            None,
        );
    }
    if validate_only {
        return (sheet, fonts);
    }
    let defined: Vec<&str> = raw_kf.iter().map(|k| k.name).collect();
    for (r, p) in raw.iter().zip(&parsed) {
        for (i, variants) in &p.items {
            for st in variants.iter().flat_map(|(_, st)| st.iter()) {
                let Style::AnimationName(names) = st else {
                    continue;
                };
                for n in names.iter().flatten() {
                    if !defined.contains(&n.as_str()) {
                        let d = &r.decls[*i];
                        // Valid CSS (the name may be defined elsewhere in a browser): here every
                        // stylesheet is compiled together, so it animates nothing.
                        ctx.warn(
                            r.file,
                            d.value_at,
                            d.value.len().max(1),
                            format!("no `@keyframes` is named `{n}`: the animation does nothing"),
                            did_you_mean(n, defined.iter().copied()).or_else(|| {
                                Some(format!("define it: `@keyframes {n} {{ to {{ … }} }}`"))
                            }),
                        );
                    }
                }
            }
        }
    }
    (sheet, fonts)
}

/// Removes duplicate warnings from a list stably sorted by `(file, offset)`, keeping the first
/// occurrence of each warning.
fn dedupe_warnings(warnings: Vec<CssWarning>) -> Vec<CssWarning> {
    let mut out: Vec<CssWarning> = Vec::with_capacity(warnings.len());
    let mut group_start = 0usize;
    for w in warnings {
        let same_place = out
            .get(group_start)
            .is_some_and(|first| first.file == w.file && first.offset == w.offset);
        if !same_place {
            group_start = out.len();
        } else if out[group_start..].contains(&w) {
            continue;
        }
        out.push(w);
    }
    out
}

/// The warnings of a rule's selectors: each part that selects nothing here, and what that
/// does to the rule. A selector made by nesting reports what its own written text
/// holds; what came from its parent was reported with the parent.
fn selector_warnings(ctx: &mut Ctx<'_>, r: &RawRule<'_>, sels: &[Sel]) {
    let dead = !sels.is_empty() && sels.iter().all(|s| select::never_matches(&s.selector));
    for sel in sels {
        let never = select::never_matches(&sel.selector);
        for note in &sel.notes {
            // `*, ::before, ::after { … }`, `:root, :host { … }`: a web stylesheet's way of
            // reaching what a browser also has; the rule does what it says to what exists here.
            if note.web_only && never && !dead {
                continue;
            }
            let note = &note.problem;
            let at = match r.prelude_len {
                None => r.prelude_at + note.offset,
                Some(len) => {
                    let text = ctx.texts[r.file];
                    let written = text.get(r.prelude_at..r.prelude_at + len).unwrap_or("");
                    let token = r
                        .prelude
                        .get(note.offset..note.offset + note.len)
                        .unwrap_or("");
                    match written.find(token) {
                        Some(i) if !token.is_empty() => r.prelude_at + i,
                        _ => continue,
                    }
                }
            };
            let then = if dead {
                ", so this rule has no effect"
            } else if never {
                "; the rule applies through its other selectors"
            } else {
                ""
            };
            ctx.warn(
                r.file,
                at,
                note.len,
                format!("{}{then}", note.message),
                note.help.clone(),
            );
        }
    }
}

/// The warnings of a rule that can apply: a block nucss doesn't apply, a part it
/// doesn't draw, declarations it doesn't apply ([`crate::noeffect`]).
fn rule_warnings(ctx: &mut Ctx<'_>, r: &RawRule<'_>, sels: &[Sel], p: &Decls) {
    let live: Vec<&Sel> = sels
        .iter()
        .filter(|s| !select::never_matches(&s.selector))
        .collect();
    let Some(first) = live.first() else {
        return;
    };
    let (at, len) = r.span(first);
    let block = if r.exit {
        Some((
            "`@-nuc-exit-style`",
            "nucss has no exit of a removed element (hide it with a `display` transition)",
        ))
    } else {
        None
    };
    if let Some((what, why)) = block {
        ctx.warn(
            r.file,
            at,
            len,
            format!("this rule in {what} has no effect: {why}"),
            None,
        );
        return;
    }
    // SHORTCUT: the engine applies one part, a text field's `::placeholder` (style 194); it skips
    // the rules of the others (`::selection`, the slider parts: `nucss-engine/src/css.rs`,
    // `style_one`).
    for s in &live {
        if let Some(part) = select::part_of(&s.selector)
            && part != css_schema::StylePart::Placeholder
        {
            let (at, len) = r.span(s);
            ctx.warn(
                r.file,
                at,
                len,
                format!(
                    "`::{}` isn't drawn yet: this selector has no effect",
                    part.name().unwrap_or("?")
                ),
                None,
            );
        }
    }
    if live.iter().all(|s| {
        select::part_of(&s.selector).is_some_and(|p| p != css_schema::StylePart::Placeholder)
    }) {
        return;
    }
    for d in &r.decls {
        if d.name.eq_ignore_ascii_case("content") {
            ctx.warn(
                r.file,
                d.name_at,
                d.name.len(),
                "`content` has no effect: nucss doesn't render generated content".into(),
                Some("add an element before or after it: a `<Text>` or a `<View>`".into()),
            );
        }
        if d.name.eq_ignore_ascii_case("-webkit-box-orient")
            && !d.value.trim().eq_ignore_ascii_case("vertical")
        {
            ctx.warn(
                r.file,
                d.value_at,
                d.value.len().max(1),
                format!(
                    "`-webkit-box-orient: {}` has no effect: `display: -webkit-box` is a block \
                     here, and this property is read only as part of a line clamp (`vertical`)",
                    d.value.trim()
                ),
                None,
            );
        }
    }
    for (i, variants) in &p.items {
        let d = &r.decls[*i];
        let styles: Vec<&Style> = variants.iter().flat_map(|(_, st)| st.iter()).collect();
        let mut props: Vec<StyleProp> = styles.iter().map(|st| st.prop()).collect();
        props.dedup();
        // These NitroUI limitations don't apply to Fabric's Paragraph,
        // View and tintable controls. RN-specific limits were checked above.
        let fabric_prop = ctx.profile.is_rn() && matches!(props.as_slice(), [
            StyleProp::TextShadow | StyleProp::UserSelect
            | StyleProp::BackfaceVisibility | StyleProp::AccentColor
        ]);
        if !fabric_prop
            && let Some(why) = crate::noeffect::declaration(&props)
        {
            ctx.warn(
                r.file,
                d.name_at,
                d.name.len(),
                format!("`{}` has no effect: {why}", d.name),
                None,
            );
            continue;
        }
        for st in styles {
            if let Some(why) = crate::noeffect::value(st) {
                ctx.warn(r.file, d.value_at, d.value.len().max(1), why, None);
            }
        }
    }
}

/// A custom property of one rule whose value reads itself through the rule's others.
fn rule_cycle(own: &[css_schema::CustomDecl]) -> Option<String> {
    fn reaches(
        own: &[css_schema::CustomDecl],
        from: &str,
        target: &str,
        seen: &mut Vec<String>,
    ) -> bool {
        let Some(d) = own.iter().find(|c| c.name == from) else {
            return false;
        };
        let mut names = Vec::new();
        css_schema::Component::var_names(&d.value, &mut names);
        names.into_iter().any(|n| {
            n == target
                || (!seen.contains(&n) && {
                    seen.push(n.clone());
                    reaches(own, &n, target, seen)
                })
        })
    }
    own.iter()
        .find(|c| reaches(own, &c.name, &c.name, &mut Vec::new()))
        .map(|c| c.name.clone())
}

/// The custom properties a stylesheet declares or reads, sorted, each once.
fn custom_names(sheet: &StyleSheet) -> Vec<String> {
    let mut out: Vec<String> = sheet.properties.iter().map(|p| p.name.clone()).collect();
    for r in &sheet.rules {
        for c in &r.custom {
            out.push(c.name.clone());
            css_schema::Component::var_names(&c.value, &mut out);
        }
        for d in &r.decls {
            if let Some(Style::Pending { value, .. }) = d.known() {
                css_schema::Component::var_names(value, &mut out);
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The wire rules of one source rule and selector: runs of declarations without variants
/// under the rule's condition, and a rule per variant, in declaration order.
/// Emits a source rule for one selector: its normal declarations, then, as a rule of its own,
/// its `!important` ones.
fn emit(
    sheet: &mut StyleSheet,
    media_index: &mut MediaIndex,
    selector: Selector,
    r: &RawRule<'_>,
    p: &Decls,
    custom: &[Vec<css_schema::CustomDecl>; 2],
) {
    // Its `@container` queries, one condition of the sheet's table.
    let container = (!r.containers.is_empty()).then(|| {
        let c = css_schema::ContainerCondition {
            queries: r.containers.clone(),
        };
        match sheet.containers.iter().position(|x| *x == c) {
            Some(i) => u16::try_from(i).unwrap_or(u16::MAX),
            None => {
                sheet.containers.push(c);
                u16::try_from(sheet.containers.len() - 1).unwrap_or(u16::MAX)
            }
        }
    });
    let has_important =
        !custom[1].is_empty() || p.items.iter().any(|(i, _)| r.decls[*i].important);
    let has_normal =
        !custom[0].is_empty() || p.items.iter().any(|(i, _)| !r.decls[*i].important);
    match (has_normal, has_important) {
        (true, true) => {
            emit_pass(
                sheet,
                media_index,
                selector.clone(),
                container,
                r,
                p,
                &custom[0],
                false,
            );
            emit_pass(
                sheet,
                media_index,
                selector,
                container,
                r,
                p,
                &custom[1],
                true,
            );
        }
        (true, false) => emit_pass(
            sheet,
            media_index,
            selector,
            container,
            r,
            p,
            &custom[0],
            false,
        ),
        (false, true) => emit_pass(
            sheet,
            media_index,
            selector,
            container,
            r,
            p,
            &custom[1],
            true,
        ),
        (false, false) => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_pass(
    sheet: &mut StyleSheet,
    media_index: &mut MediaIndex,
    selector: Selector,
    container: Option<u16>,
    r: &RawRule<'_>,
    p: &Decls,
    custom: &[css_schema::CustomDecl],
    important: bool,
) {
    let has_decls = p.items.iter().any(|(i, _)| r.decls[*i].important == important);
    // The rule's custom properties, at its place in the cascade.
    if !custom.is_empty() {
        let media = and(r.media.clone()).map(|q| media_index.index_of(&mut sheet.media, q));
        if !has_decls {
            sheet.rules.push(StyleRule {
                selector,
                media,
                container,
                layer: None,
                starting: r.starting,
                exit: r.exit,
                important,
                decls: Vec::new(),
                custom: custom.to_vec(),
            });
            return;
        }
        sheet.rules.push(StyleRule {
            selector: selector.clone(),
            media,
            container,
            layer: None,
            starting: r.starting,
            exit: r.exit,
            important,
            decls: Vec::new(),
            custom: custom.to_vec(),
        });
    }
    if !has_decls {
        return;
    }
    let mut chunk: Vec<Style> = Vec::new();
    let mut flush = |sheet: &mut StyleSheet,
                     sel: Selector,
                     chunk: &mut Vec<Style>,
                     extra: Vec<MediaQuery>| {
        if chunk.is_empty() && extra.is_empty() {
            return;
        }
        let mut parts = r.media.clone();
        parts.extend(extra);
        let media = and(parts).map(|q| media_index.index_of(&mut sheet.media, q));
        sheet.rules.push(StyleRule {
            selector: sel,
            media,
            container,
            layer: None,
            starting: r.starting,
            exit: r.exit,
            important,
            decls: std::mem::take(chunk).into_iter().map(Ext::Known).collect(),
            custom: Vec::new(),
        });
    };
    for (_, item) in p
        .items
        .iter()
        .filter(|(i, _)| r.decls[*i].important == important)
    {
        match item.as_slice() {
            [(cond, styles)] if cond.is_empty() => chunk.extend(styles.iter().cloned()),
            variants => {
                if !chunk.is_empty() {
                    flush(sheet, selector.clone(), &mut chunk, Vec::new());
                }
                for (cond, styles) in variants {
                    let mut c = styles.clone();
                    if c.is_empty() {
                        continue;
                    }
                    flush(sheet, selector.clone(), &mut c, cond.clone());
                }
            }
        }
    }
    if !chunk.is_empty() {
        flush(sheet, selector, &mut chunk, Vec::new());
    }
}

/// Reads `style="…"` of an element of `component`: its longhands, in order.
/// Errors carry offsets in `text`; the file is empty.
pub fn parse_inline(text: &str, component: ComponentId) -> Result<Vec<Style>, Vec<CssError>> {
    parse_inline_all(text, component).map(|(styles, _)| styles)
}

/// [`parse_inline`] with the custom properties of `style="…"`: its longhands — those
/// that read a custom property wait for its value — and its declarations of custom properties,
/// each name once.
pub fn parse_inline_all(
    text: &str,
    component: ComponentId,
) -> Result<(Vec<Style>, Vec<css_schema::CustomDecl>), Vec<CssError>> {
    let mut errors = Vec::new();
    let mut body = Body {
        decls: Vec::new(),
        nested: Vec::new(),
    };
    let mut input = Parser::new(text);
    let mut bad = Vec::new();
    for item in RuleBodyParser::new(&mut input, &mut body) {
        if let Err((e, slice, loc)) = item
            && !matches!(e.kind, cssparser::ParseErrorKind::Custom(Reported))
        {
            bad.push((slice, loc));
        }
    }
    for at in &body.nested {
        errors.push(CssError::at(
            "",
            text,
            *at,
            1,
            "`style` takes declarations only".into(),
        ));
    }
    for (slice, loc) in bad {
        let t = slice.trim();
        if !t.is_empty() {
            let at = line_col_offset(text, loc.line, loc.column);
            errors.push(
                CssError::at(
                    "",
                    text,
                    at,
                    t.len(),
                    format!("`{}` is not a declaration", short(t)),
                )
                .help(Some("write `property: value;`".into())),
            );
        }
    }
    let names = [""];
    let texts = [text];
    let mut ctx = Ctx {
        names: &names,
        texts: &texts,
        lines: vec![None],
        errors,
        warnings: Vec::new(),
        images: Vec::new(),
        image_seen: HashSet::new(),
        profile: TargetProfile::Nitro,
    };
    let defs = HashMap::new();
    let mut out = Vec::new();
    let mut custom: Vec<css_schema::CustomDecl> = Vec::new();
    for d in &body.decls {
        if d.name.starts_with("--") {
            match value::tokens(d.value) {
                Ok(ts) => {
                    custom.retain(|c| c.name != d.name.as_ref());
                    custom.push(css_schema::CustomDecl {
                        name: d.name.to_string(),
                        value: crate::grammar::to_wire(&ts),
                    });
                }
                Err(p) => ctx.problem(0, d.value_at, p),
            }
            continue;
        }
        if d.important {
            ctx.err(
                0,
                d.value_at,
                d.value.len(),
                "`!important` in an inline style is not supported".into(),
                Some("an inline style already beats every normal rule".into()),
            );
            continue;
        }
        // The stylesheet's definitions and declared names aren't known here (no `defs`, no
        // `declared`).
        if let Some(v) = parse_decl(&mut ctx, 0, d, &defs, None) {
            match v.as_slice() {
                [(c, styles)] if c.is_empty() => {
                    // A later declaration of a longhand wins, as in a CSS declaration block:
                    // `font: …; font-variant-numeric: tabular-nums`.
                    for st in styles {
                        out.retain(|o: &Style| o.prop() != st.prop());
                        out.push(st.clone());
                    }
                }
                _ => ctx.err(
                    0,
                    d.value_at,
                    d.value.len(),
                    "`light-dark()` and conditions need a stylesheet rule".into(),
                    Some("write a class with `@media (prefers-color-scheme: dark)`".into()),
                ),
            }
        }
    }
    // A span is inline: nucss has no inline-block (SCOPE).
    if component == css_schema::catalog::component::SPAN
        && let Some(Style::Display(d)) = out
            .iter()
            .find(|s| matches!(s, Style::Display(d) if *d != css_schema::Display::None))
    {
        let name = d.name().unwrap_or("?");
        let at = text.find(name).unwrap_or(0);
        ctx.errors.push(
            CssError::at(
                "",
                text,
                at,
                name.len(),
                format!("a `<Span>` is inline: `display` takes only `none` on it, not `{name}`"),
            )
            .help(Some(
                "nucss has no inline-block: a box in a line of text isn't supported yet".into(),
            )),
        );
    }
    if ctx.errors.is_empty() {
        Ok((out, custom))
    } else {
        Err(ctx.errors)
    }
}

/// An `@supports` condition (CSS Conditional 3): `(prop: value)` is the core's question
/// — do I know these declarations — so it carries them, compiled; one this build can't
/// compile is false. `selector(…)` is answered here. `not`, `and`, `or` and parentheses as
/// in `@media`.
pub(crate) fn supports_for(text: &str, profile: TargetProfile) -> Result<MediaQuery, Problem> {
    let ts = value::tokens(text)?;
    if ts.is_empty() {
        return Err(
            Problem::new(0, 1, "`@supports` needs a condition").help("`@supports (display: grid)`")
        );
    }
    supports_condition(text, &ts, profile)
}

fn supports_condition(
    text: &str,
    ts: &[value::T],
    profile: TargetProfile,
) -> Result<MediaQuery, Problem> {
    let first = &ts[0];
    if first.ident().is_some_and(|w| w.eq_ignore_ascii_case("not")) {
        let [_, c] = ts else {
            return Err(first.problem("`not` takes one condition in parentheses"));
        };
        return Ok(MediaQuery::Not(Box::new(supports_in_parens(
            text, c, profile,
        )?)));
    }
    let mut parts = vec![supports_in_parens(text, first, profile)?];
    let mut op: Option<String> = None;
    let mut i = 1;
    while i < ts.len() {
        let word = ts[i]
            .ident()
            .map(str::to_ascii_lowercase)
            .filter(|w| w == "and" || w == "or")
            .ok_or_else(|| ts[i].problem("expected `and` or `or`"))?;
        if op.as_ref().is_some_and(|o| *o != word) {
            return Err(ts[i].problem("`and` and `or` can't mix without parentheses"));
        }
        op = Some(word);
        parts.push(supports_in_parens(
            text,
            ts.get(i + 1)
                .ok_or_else(|| ts[i].problem("a condition is missing"))?,
            profile,
        )?);
        i += 2;
    }
    Ok(if op.as_deref() == Some("or") {
        MediaQuery::Any(parts)
    } else if parts.len() == 1 {
        parts.remove(0)
    } else {
        MediaQuery::All(parts)
    })
}

fn supports_in_parens(
    text: &str,
    t: &value::T,
    profile: TargetProfile,
) -> Result<MediaQuery, Problem> {
    let value::Tok::Func(name, args) = &t.tok else {
        return Err(t.problem("expected a condition in parentheses: `(display: grid)`"));
    };
    // The text inside the parentheses, as written.
    let inner = text
        .get(t.at + name.len() + 1..(t.at + t.len).saturating_sub(1))
        .unwrap_or("");
    match name.as_str() {
        "selector" => Ok(if select::selectors_for(inner, profile).is_ok() {
            MediaQuery::All(Vec::new())
        } else {
            MediaQuery::Any(Vec::new())
        }),
        "" => {
            let flat: Vec<value::T> = args.iter().flatten().cloned().collect();
            // A nested condition: `((a) or (b))`, `(not (a))`.
            if flat.first().is_some_and(
                |f| matches!(&f.tok, value::Tok::Func(n, _) if n.is_empty() || n == "selector"),
            ) || flat
                .first()
                .and_then(value::T::ident)
                .is_some_and(|w| w.eq_ignore_ascii_case("not"))
            {
                return supports_condition(text, &flat, profile);
            }
            let Some(colon) = inner.find(':') else {
                return Err(t.problem("expected a declaration: `(display: grid)`"));
            };
            let (prop, value) = (inner[..colon].trim(), inner[colon + 1..].trim());
            // What this build can't compile is not supported: false, no error (as in CSS).
            let Ok(p) = props::lookup(prop) else {
                return Ok(MediaQuery::Any(Vec::new()));
            };
            let Ok(vts) = value::tokens(value) else {
                return Ok(MediaQuery::Any(Vec::new()));
            };
            if reads_author_var(&vts, None) {
                if profile.is_rn()
                    && !crate::profile::supports_prop(profile, props::longhands_of(p).as_slice())
                {
                    return Ok(MediaQuery::Any(Vec::new()));
                }
                // Any value goes with `var()`: the property is what is asked.
                return Ok(MediaQuery::All(Vec::new()));
            }
            Ok(match props::declaration(p, &vts) {
                Ok(styles) => {
                    if profile.is_rn()
                        && !crate::profile::supports_styles(profile, prop, &styles)
                    {
                        MediaQuery::Any(Vec::new())
                    } else {
                        MediaQuery::Supports(styles.into_iter().map(Ext::Known).collect())
                    }
                }
                Err(_) => MediaQuery::Any(Vec::new()),
            })
        }
        other => Err(t.problem(format!("`{other}()` is not a condition of `@supports`"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_skips_allocation_when_unchanged() {
        let defs = HashMap::new();
        assert!(matches!(expand("red", &defs, 0), Ok(Expanded::Unchanged)));
        assert!(matches!(
            expand("var(--label)", &defs, 0),
            Ok(Expanded::Unchanged)
        ));
        assert!(matches!(
            expand("light-dark(white, black)", &defs, 0),
            Ok(Expanded::Variants(v)) if v.len() == 2
        ));
    }

    #[test]
    fn css_wide_matches_case_insensitively() {
        assert_eq!(css_wide("initial"), Some(css_schema::CssWide::Initial));
        assert_eq!(css_wide("  INHERIT "), Some(css_schema::CssWide::Inherit));
        assert_eq!(
            css_wide("Revert-Layer"),
            Some(css_schema::CssWide::RevertLayer)
        );
        assert_eq!(css_wide("not-a-css-wide-keyword-at-all"), None);
    }

    #[test]
    fn layer_ranks_preserves_nested_post_order() {
        let names: Vec<String> = ["a", "a.b", "a.c", "d", "a.b.x"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let ranks = layer_ranks(&names);
        assert_eq!(ranks.get("a.b.x"), Some(&0));
        assert_eq!(ranks.get("a.b"), Some(&1));
        assert_eq!(ranks.get("a.c"), Some(&2));
        assert_eq!(ranks.get("a"), Some(&3));
        assert_eq!(ranks.get("d"), Some(&4));
    }

    #[test]
    fn media_and_image_tables_preserve_first_seen_order() {
        let css = r#"
@media (prefers-color-scheme: dark) { .a { background-image: url("b.png"), url("a.png"); } }
@media (min-width: 600px) { .b { background-image: url("a.png"), url("c.png"); } }
@media (prefers-color-scheme: dark) { .c { color: red; } }
"#;
        let c = compile(&[("app.css", css)]).unwrap();
        assert_eq!(c.sheet.media.len(), 2);
        assert_eq!(
            c.sheet.media[0],
            MediaQuery::Feature(Ext::Known(MediaFeature::ColorScheme(ColorScheme::Dark)))
        );
        assert_eq!(
            c.sheet.media[1],
            MediaQuery::Feature(Ext::Known(MediaFeature::MinWidth(
                css_schema::Length::px(600.0)
            )))
        );
        let paths: Vec<&str> = c.sheet.images.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(paths, ["b.png", "a.png", "c.png"]);
    }
}
