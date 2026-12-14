//! `@import`: a file of the stylesheet takes another in, before its own
//! rules, as a browser does — at build time, by the file loader the caller gives
//! ([`crate::compile_with`]).

use std::borrow::Cow;

use cssparser::{
    AtRuleParser, CowRcStr, ParseError, Parser, ParserState, QualifiedRuleParser, StyleSheetParser,
};
use css_schema::MediaQuery;

use crate::error::{CssError, CssWarning};
use crate::media;
use crate::profile::TargetProfile;

/// One file of a stylesheet, in cascade order, with the condition its `@import` put on it.
#[derive(Clone, Debug)]
pub(crate) struct Source<'a> {
    pub name: Cow<'a, str>,
    pub text: Cow<'a, str>,
    /// The media list of the `@import`s that brought the file in, outermost first.
    pub media: Vec<MediaQuery>,
    /// The layers of those `@import`s, outermost first: a name, or `None` for `layer` alone —
    /// an anonymous layer (CSS Cascade 5 §6.4.2).
    pub layers: Vec<Option<String>>,
}

/// An `@import` of a file: where it is, what it names, its media list.
struct Import {
    at: usize,
    len: usize,
    url: String,
    media: Option<(String, usize)>,
    /// `layer` (`Some(None)`) or `layer(<name>)`.
    layer: Option<Option<String>>,
    /// `supports(<condition>)`: the condition as `@supports` takes it, where the written one
    /// starts, and whether parentheses were put around it.
    supports: Option<(String, usize, bool)>,
}

/// The end of the parenthesis that opens at `open` (a byte of `(`), nested ones skipped.
fn closing(s: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in s[open..].char_indices() {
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

/// Errors already recorded.
struct Skip;

struct Scan<'t> {
    name: &'t str,
    text: &'t str,
    imports: Vec<Import>,
    /// A rule other than `@import` (and `@charset`, `@layer a, b;`) was seen: later
    /// `@import`s are mistakes.
    ruled: bool,
    errors: Vec<CssError>,
}

impl Scan<'_> {
    fn error(&mut self, at: usize, len: usize, message: String, help: Option<&str>) {
        self.errors.push(
            CssError::at(self.name, self.text, at, len, message).help(help.map(str::to_owned)),
        );
    }
}

impl<'i> QualifiedRuleParser<'i> for Scan<'_> {
    type Prelude = ();
    type QualifiedRule = ();
    type Error = Skip;

    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> Result<(), ParseError<Skip>> {
        self.ruled = true;
        while input.next().is_ok() {}
        Ok(())
    }

    fn parse_block(
        &mut self,
        _: (),
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<Skip>> {
        while input.next().is_ok() {}
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for Scan<'_> {
    type Prelude = Option<Import>;
    type AtRule = ();
    type Error = Skip;

    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<Option<Import>, ParseError<Skip>> {
        let start = input.position().byte_index();
        let at = start.saturating_sub(name.len() + 1);
        let lower = name.to_ascii_lowercase();
        if lower != "import" {
            // `@layer a, b;` orders layers and may come before `@import`.
            let statement = lower == "layer" || lower == "charset";
            if !statement {
                self.ruled = true;
            }
            while input.next().is_ok() {}
            return Ok(None);
        }
        let url = input
            .expect_url_or_string()
            .map(|s| s.to_string())
            .map_err(|_| ParseError {
                kind: cssparser::ParseErrorKind::Custom(Skip),
            });
        let rest_at = input.position().byte_index();
        while input.next().is_ok() {}
        let rest = self.text[rest_at..input.position().byte_index()].trim();
        let end = input.position().byte_index();
        let Ok(url) = url else {
            self.error(
                at,
                end - at,
                "`@import` names a file: `@import \"other.css\";`".into(),
                None,
            );
            return Ok(None);
        };
        if self.ruled {
            self.error(
                at,
                end - at,
                "`@import` comes before the other rules of its file".into(),
                Some("CSS ignores a later `@import`: move it to the top"),
            );
            return Ok(None);
        }
        // `layer`, `layer(<name>)`, then `supports(<condition>)`, then the media list (CSS
        // Cascade 5 §6.4.2).
        let lead = self.text[rest_at..].len() - self.text[rest_at..].trim_start().len();
        let mut off = rest_at + lead;
        let mut rest = rest;
        let bad = |s: &mut Self, m: &str| {
            s.error(
                at,
                end - at,
                m.into(),
                Some("`@import \"base.css\" layer(base) supports(display: grid) (min-width: 600px);`"),
            );
        };
        let mut layer = None;
        let lowered = rest.to_ascii_lowercase();
        if lowered.starts_with("layer(") {
            let Some(close) = closing(rest, 5) else {
                bad(self, "`layer(` has no `)`");
                return Ok(None);
            };
            let name = rest[6..close].trim();
            let ok = !name.is_empty()
                && name.split('.').all(|p| {
                    !p.is_empty()
                        && p.chars()
                            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
                });
            if !ok {
                bad(
                    self,
                    "`layer()` names one layer: `layer(base)`, `layer(ui.forms)`",
                );
                return Ok(None);
            }
            layer = Some(Some(name.to_owned()));
            let next = rest[close + 1..].trim_start();
            off += rest.len() - next.len();
            rest = next;
        } else if lowered == "layer" || lowered.starts_with("layer ") {
            layer = Some(None);
            let next = rest[5..].trim_start();
            off += rest.len() - next.len();
            rest = next;
        }
        let mut supports = None;
        if rest.to_ascii_lowercase().starts_with("supports(") {
            let Some(close) = closing(rest, 8) else {
                bad(self, "`supports(` has no `)`");
                return Ok(None);
            };
            // The condition as `@supports` takes it: a declaration alone is in parentheses.
            let inner = rest[9..close].trim();
            let bare = !(inner.starts_with('(')
                || inner.starts_with("selector(")
                || inner.starts_with("not "));
            let cond = if bare {
                format!("({inner})")
            } else {
                inner.to_owned()
            };
            let lead = rest[9..].len() - rest[9..].trim_start().len();
            supports = Some((cond, off + 9 + lead, bare));
            let next = rest[close + 1..].trim_start();
            off += rest.len() - next.len();
            rest = next;
        }
        let media = (!rest.is_empty()).then(|| (rest.to_owned(), off));
        Ok(Some(Import {
            at,
            len: end - at,
            url,
            media,
            layer,
            supports,
        }))
    }

    fn rule_without_block(&mut self, prelude: Option<Import>, _: &ParserState) -> Result<(), ()> {
        if let Some(i) = prelude {
            self.imports.push(i);
        }
        Ok(())
    }

    fn parse_block(
        &mut self,
        _: Option<Import>,
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<Skip>> {
        while input.next().is_ok() {}
        Ok(())
    }
}

/// Whether `text` could contain an `@import` at-rule (ASCII case-insensitive, without allocating
/// a lowercased copy). Also returns `true` when a backslash appears within the first six bytes
/// after `@` in case the rule name uses CSS escapes (e.g. `@\69mport` or `@i\6dport`).
fn contains_at_import(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let Some(rel) = bytes[i..].iter().position(|&b| b == b'@') else {
            return false;
        };
        let pos = i + rel;
        let end = (pos + 7).min(bytes.len());
        if bytes[pos + 1..end].contains(&b'\\')
            || (pos + 7 <= bytes.len() && bytes[pos + 1..pos + 7].eq_ignore_ascii_case(b"import"))
        {
            return true;
        }
        i = pos + 1;
    }
    false
}

fn scan(name: &str, text: &str) -> (Vec<Import>, Vec<CssError>) {
    let mut s = Scan {
        name,
        text,
        imports: Vec::new(),
        ruled: false,
        errors: Vec::new(),
    };
    let mut input = Parser::new(text);
    for item in StyleSheetParser::new(&mut input, &mut s) {
        let _ = item;
    }
    (s.imports, s.errors)
}

/// Strips `?query` and `#fragment` from an `@import` URL.
fn strip_query_fragment(url: &str) -> &str {
    let end = url.find(['?', '#']).unwrap_or(url.len());
    &url[..end]
}

/// `dir/of/sheet.css` and `other.css` → `dir/of/other.css`, with `.` and `..` folded; `None`
/// past the crate's root. A leading `/` resolves from `root`'s directory (the project root), and
/// any `?query` or `#fragment` is stripped.
pub(crate) fn resolve_from(root: &str, sheet: &str, url: &str) -> Option<String> {
    let url = strip_query_fragment(url);
    let absolute = url.starts_with('/');
    let base = if absolute { root } else { sheet };
    let mut parts: Vec<&str> = base.split('/').collect();
    parts.pop();
    let min_len = if absolute { parts.len() } else { 0 };
    for p in url.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                if parts.len() <= min_len {
                    return None;
                }
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// A loader of the files `@import` names: `(root, name)` → the file's text, where `root` is
/// the index of the listed file that (perhaps through others) imports it.
pub type Loader<'a> = &'a mut dyn FnMut(usize, &str) -> Result<String, String>;

/// Where the file an `@import` names is: `(importer, url)` → the name the loader is asked for,
/// or `None` when there is no such place. [`resolve`] is the one of [`crate::compile_with`]: a
/// path against the importing file's. A build tool gives its own to also find a file in a
/// package (`@import "some-package/base.css"`), as web bundlers do.
pub type Locator<'a> = &'a mut dyn FnMut(&str, &str) -> Option<String>;

/// The files of a stylesheet in cascade order: each listed file preceded by what it imports,
/// recursively; and the mistakes of the imports (a file that can't be taken in is left out, so
/// the mistakes of the rest are reported too).
pub(crate) fn expand<'a>(
    roots: &[(&'a str, &'a str)],
    locate: Locator<'_>,
    load: Loader<'_>,
    profile: TargetProfile,
) -> (Vec<Source<'a>>, Vec<CssError>, Vec<CssWarning>) {
    let mut out = Vec::new();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for (root, (name, text)) in roots.iter().enumerate() {
        let mut stack = vec![(*name).to_owned()];
        take(
            root,
            Cow::Borrowed(*name),
            Cow::Borrowed(*text),
            (Vec::new(), Vec::new()),
            &mut stack,
            (&mut *locate, &mut *load),
            profile,
            &mut out,
            (&mut errors, &mut warnings),
        );
    }
    (out, errors, warnings)
}

#[allow(clippy::too_many_arguments)]
fn take<'a>(
    root: usize,
    name: Cow<'a, str>,
    text: Cow<'a, str>,
    (media, layers): (Vec<MediaQuery>, Vec<Option<String>>),
    stack: &mut Vec<String>,
    (locate, load): (Locator<'_>, Loader<'_>),
    profile: TargetProfile,
    out: &mut Vec<Source<'a>>,
    (errors, warnings): (&mut Vec<CssError>, &mut Vec<CssWarning>),
) {
    if contains_at_import(&text) {
        let (imports, mut problems) = scan(&name, &text);
        errors.append(&mut problems);
        for i in imports {
            let err = |m: String, help: Option<&str>| {
                CssError::at(&name, &text, i.at, i.len, m).help(help.map(str::to_owned))
            };
            let Some(path) = locate(&name, &i.url) else {
                errors.push(err(
                    format!("`{}` is outside the crate", i.url),
                    Some("`@import` is relative to the `.css` file, as in a browser"),
                ));
                continue;
            };
            if stack.contains(&path) {
                errors.push(err(
                    format!("`{path}` imports itself through `{}`", stack.join("` → `")),
                    None,
                ));
                continue;
            }
            const MAX_DEPTH: usize = css_schema::depth::MAX_DEPTH as usize;
            if stack.len() > MAX_DEPTH {
                errors.push(err(
                    format!("`@import` nesting exceeds the limit of {MAX_DEPTH}"),
                    None,
                ));
                continue;
            }
            let mut cond = media.clone();
            if let Some((s, at, bare)) = &i.supports {
                match crate::compile::supports_for(s, profile) {
                    Ok(q) => cond.push(q),
                    Err(p) => {
                        // Parentheses put around the condition move it by one.
                        let off = p.offset.saturating_sub(usize::from(*bare));
                        errors.push(
                            CssError::at(&name, &text, at + off, p.len.max(1), p.message)
                                .help(p.help),
                        );
                        continue;
                    }
                }
            }
            let mut inner_layers = layers.clone();
            if let Some(l) = &i.layer {
                inner_layers.push(l.clone());
            }
            if let Some((m, at)) = &i.media {
                let mut notes = Vec::new();
                match media::parse_noting(m, &mut notes, profile.is_rn()) {
                    Ok(q) => {
                        for note in notes {
                            warnings.push(
                                CssWarning::at(
                                    &name,
                                    &text,
                                    at + note.offset,
                                    note.len,
                                    note.message,
                                )
                                .help(note.help),
                            );
                        }
                        cond.push(q);
                    }
                    Err(p) => {
                        errors.push(
                            CssError::at(&name, &text, at + p.offset, p.len, p.message)
                                .help(p.help),
                        );
                        continue;
                    }
                }
            }
            match load(root, &path) {
                Ok(body) => {
                    stack.push(path.clone());
                    take(
                        root,
                        Cow::Owned(path),
                        Cow::Owned(body),
                        (cond, inner_layers),
                        stack,
                        (&mut *locate, &mut *load),
                        profile,
                        out,
                        (errors, warnings),
                    );
                    stack.pop();
                }
                Err(e) => errors.push(err(
                    format!("can't read `{path}`: {e}"),
                    Some("`@import` is relative to the `.css` file, as in a browser"),
                )),
            }
        }
    }
    out.push(Source {
        name,
        text,
        media,
        layers,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_at_import_detects_case_insensitively() {
        assert!(!contains_at_import(".a { color: red; } @media (width > 1px) {}"));
        assert!(contains_at_import("@import \"a.css\";"));
        assert!(contains_at_import("@IMPORT \"a.css\";"));
        assert!(contains_at_import(".a {} @ImPoRt \"b.css\";"));
        assert!(contains_at_import("@\\69mport \"c.css\";"));
        assert!(contains_at_import("@i\\6dport \"d.css\";"));
    }

    #[test]
    fn resolve_from_handles_absolute_and_query_fragment() {
        assert_eq!(
            resolve_from("src/app.css", "src/sub/b.css", "/x.css").as_deref(),
            Some("src/x.css")
        );
        assert_eq!(
            resolve_from("app.css", "sub/b.css", "/x.css?v=2#top").as_deref(),
            Some("x.css")
        );
        assert_eq!(
            resolve_from("src/app.css", "src/sub/b.css", "a.css?v=2").as_deref(),
            Some("src/sub/a.css")
        );
        assert_eq!(resolve_from("src/app.css", "src/sub/b.css", "/../up.css"), None);
    }
}
