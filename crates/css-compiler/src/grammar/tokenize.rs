//! Zero-dependency CSS value tokenizer (CSS Syntax Level 3 §4.3) into [`css_schema::Component`].
//!
//! Always compiled — including without the `compiler` feature (so `nucss-engine` can parse inline
//! custom property values from JS without linking `cssparser`). Panic-free on hostile input,
//! depth-guarded to [`css_schema::depth::MAX_DEPTH`], and rejects top-level `;` and `!` (matching
//! CSS `<declaration-value>` / Chrome's `CSSStyleDeclaration.setProperty` for custom properties,
//! while allowing them inside strings and balanced blocks), bad `url(...)` tokens, and non-finite
//! `f32` numbers.
//!
//! Unlike CSS Syntax Level 3's EOF auto-closing rule for stylesheets, unclosed blocks (`(`, `[`,
//! `{`), unclosed strings, and unclosed `url(...)` at EOF are intentionally rejected so truncated
//! JS values (e.g. `"rgb("`) fail loudly with a dev warning rather than silently closing.

use css_schema::Component;

use crate::grammar::Problem;

const MAX_DEPTH: usize = css_schema::depth::MAX_DEPTH as usize;

/// Tokenizes a CSS custom property value string into typed [`Component`]s (whitespace and comments
/// dropped). Whitespace-only input returns `Ok(Vec::new())` (the valid CSS space-toggle value).
pub fn parse_components(text: &str) -> Result<Vec<Component>, Problem> {
    if let Some(n) = fast_number(text) {
        return Ok(vec![Component::Number(n)]);
    }
    let mut lex = Lex::new(text);
    lex.parse_list(None, 0)
}

/// Fast path for bare finite numbers (e.g. `"0.72"`, `"-4"`, `"0"`): 1 small allocation, no loop
/// overhead, for 60/120 fps JS updates like `style={{ '--p': progress }}`.
fn fast_number(text: &str) -> Option<f32> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut i = usize::from(matches!(bytes[0], b'+' | b'-'));
    let digits_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == digits_start {
        return None;
    }
    if i < bytes.len() {
        if bytes[i] != b'.' {
            return None;
        }
        i += 1;
        let frac_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == frac_start || i != bytes.len() {
            return None;
        }
    }
    let v = text.parse::<f32>().ok()?;
    v.is_finite().then_some(v)
}

struct Lex<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Lex<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn byte_at(&self, at: usize) -> Option<u8> {
        self.bytes.get(at).copied()
    }

    fn next_char(&mut self) -> Option<char> {
        let ch = self.src[self.pos..].chars().next()?;
        self.pos += ch.len_utf8();
        Some(if ch == '\0' { '\u{FFFD}' } else { ch })
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(b) = self.peek() {
                if is_ws(b) {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.peek() == Some(b'/') && self.byte_at(self.pos + 1) == Some(b'*') {
                self.pos += 2;
                while self.pos < self.bytes.len() {
                    if self.bytes[self.pos] == b'*' && self.byte_at(self.pos + 1) == Some(b'/') {
                        self.pos += 2;
                        break;
                    }
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    fn parse_list(&mut self, stop: Option<u8>, depth: usize) -> Result<Vec<Component>, Problem> {
        let mut out = Vec::new();
        loop {
            self.skip_ws_and_comments();
            let Some(b) = self.peek() else {
                return match stop {
                    Some(_) => Err(Problem::new(self.pos, 1, "unclosed block")),
                    None => Ok(out),
                };
            };
            if Some(b) == stop {
                self.pos += 1;
                return Ok(out);
            }
            if matches!(b, b')' | b']' | b'}') {
                return Err(Problem::new(self.pos, 1, "unexpected closing delimiter"));
            }
            if depth == 0 && matches!(b, b';' | b'!') {
                return Err(Problem::new(
                    self.pos,
                    1,
                    "unexpected top-level token in custom property value",
                ));
            }
            out.push(self.parse_one(depth)?);
        }
    }

    fn parse_one(&mut self, depth: usize) -> Result<Component, Problem> {
        let start = self.pos;
        let b = self.bytes[self.pos];
        match b {
            b'"' | b'\'' => Ok(Component::Str(self.parse_string(b)?)),
            b'#' => {
                if self.starts_hash_name(self.pos + 1) {
                    self.pos += 1;
                    Ok(Component::Hash(self.parse_name()))
                } else {
                    self.pos += 1;
                    Ok(Component::Delim('#'))
                }
            }
            b'(' => {
                if depth >= MAX_DEPTH {
                    return Err(too_deep(start));
                }
                self.pos += 1;
                let items = self.parse_list(Some(b')'), depth + 1)?;
                Ok(Component::Function(String::new(), split_args(items)))
            }
            b'[' => {
                if depth >= MAX_DEPTH {
                    return Err(too_deep(start));
                }
                self.pos += 1;
                let items = self.parse_list(Some(b']'), depth + 1)?;
                Ok(Component::Function("[".into(), vec![items]))
            }
            b'{' => {
                if depth >= MAX_DEPTH {
                    return Err(too_deep(start));
                }
                self.pos += 1;
                let items = self.parse_list(Some(b'}'), depth + 1)?;
                Ok(Component::Function("{".into(), vec![items]))
            }
            b',' => {
                self.pos += 1;
                Ok(Component::Comma)
            }
            b':' => {
                self.pos += 1;
                Ok(Component::Colon)
            }
            b'/' => {
                self.pos += 1;
                Ok(Component::Slash)
            }
            b';' => {
                self.pos += 1;
                Ok(Component::Delim(';'))
            }
            _ if self.starts_number(self.pos) => self.parse_numeric(),
            _ if self.starts_ident(self.pos) => {
                let name = self.parse_name();
                if self.peek() == Some(b'(') {
                    self.pos += 1;
                    let lower = name.to_ascii_lowercase();
                    if lower == "url" {
                        let saved = self.pos;
                        while self.peek().is_some_and(is_ws) {
                            self.pos += 1;
                        }
                        if !matches!(self.peek(), Some(b'"' | b'\'')) {
                            let url = self.parse_unquoted_url(start)?;
                            return Ok(Component::Function(
                                "url".into(),
                                vec![vec![Component::Str(url)]],
                            ));
                        }
                        self.pos = saved;
                    }
                    if depth >= MAX_DEPTH {
                        return Err(too_deep(start));
                    }
                    let items = self.parse_list(Some(b')'), depth + 1)?;
                    Ok(Component::Function(lower, split_args(items)))
                } else {
                    Ok(Component::Ident(name))
                }
            }
            _ => {
                let ch = self.next_char().unwrap_or('?');
                Ok(Component::Delim(ch))
            }
        }
    }

    fn starts_number(&self, at: usize) -> bool {
        match self.byte_at(at) {
            Some(b'0'..=b'9') => true,
            Some(b'.') => self.byte_at(at + 1).is_some_and(|b| b.is_ascii_digit()),
            Some(b'+' | b'-') => match self.byte_at(at + 1) {
                Some(b'0'..=b'9') => true,
                Some(b'.') => self.byte_at(at + 2).is_some_and(|b| b.is_ascii_digit()),
                _ => false,
            },
            _ => false,
        }
    }

    fn starts_ident(&self, at: usize) -> bool {
        match self.byte_at(at) {
            Some(b'-') => match self.byte_at(at + 1) {
                Some(b'-') => true,
                Some(b) if is_ident_start(b) => true,
                Some(b'\\') => self.is_valid_escape(at + 1),
                _ => false,
            },
            Some(b) if is_ident_start(b) => true,
            Some(b'\\') => self.is_valid_escape(at),
            _ => false,
        }
    }

    fn starts_hash_name(&self, at: usize) -> bool {
        match self.byte_at(at) {
            Some(b) if is_ident_char(b) => true,
            Some(b'\\') => self.is_valid_escape(at),
            _ => false,
        }
    }

    fn is_valid_escape(&self, at: usize) -> bool {
        self.byte_at(at) == Some(b'\\')
            && self.byte_at(at + 1).is_some_and(|b| !is_newline(b))
    }

    fn parse_numeric(&mut self) -> Result<Component, Problem> {
        let start = self.pos;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.pos += 1;
        }
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') && self.byte_at(self.pos + 1).is_some_and(|b| b.is_ascii_digit())
        {
            self.pos += 1;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let mut exp = self.pos + 1;
            if matches!(self.byte_at(exp), Some(b'+' | b'-')) {
                exp += 1;
            }
            if self.byte_at(exp).is_some_and(|b| b.is_ascii_digit()) {
                self.pos = exp;
                while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
        }
        let num_str = &self.src[start..self.pos];
        let val = num_str
            .parse::<f32>()
            .map_err(|_| Problem::new(start, self.pos - start, "this number can't be read"))?;
        if !val.is_finite() {
            return Err(Problem::new(start, self.pos - start, "this number is too large"));
        }
        if self.peek() == Some(b'%') {
            self.pos += 1;
            Ok(Component::Percent(val))
        } else if self.starts_ident(self.pos) {
            let unit = self.parse_name().to_ascii_lowercase();
            Ok(Component::Dimension(val, unit))
        } else {
            Ok(Component::Number(val))
        }
    }

    fn parse_name(&mut self) -> String {
        let start = self.pos;
        // Fast path: plain ASCII ident without escapes or NUL.
        while let Some(b) = self.peek() {
            if is_ascii_ident_char(b) {
                self.pos += 1;
            } else if b >= 0x80 || b == b'\\' {
                return self.parse_name_slow(start);
            } else {
                break;
            }
        }
        self.src[start..self.pos].to_owned()
    }

    fn parse_name_slow(&mut self, start: usize) -> String {
        let mut out = String::from(&self.src[start..self.pos]);
        loop {
            match self.peek() {
                Some(b) if is_ident_char(b) => {
                    if let Some(ch) = self.next_char() {
                        out.push(ch);
                    }
                }
                Some(b'\\') if self.is_valid_escape(self.pos) => {
                    out.push(self.parse_escape());
                }
                _ => break,
            }
        }
        out
    }

    fn parse_escape(&mut self) -> char {
        debug_assert_eq!(self.peek(), Some(b'\\'));
        self.pos += 1;
        let hex_start = self.pos;
        let mut code: u32 = 0;
        let mut digits = 0;
        while digits < 6 {
            let Some(b) = self.peek() else { break };
            let digit = match b {
                b'0'..=b'9' => u32::from(b - b'0'),
                b'a'..=b'f' => u32::from(b - b'a' + 10),
                b'A'..=b'F' => u32::from(b - b'A' + 10),
                _ => break,
            };
            code = (code << 4) | digit;
            self.pos += 1;
            digits += 1;
        }
        if digits > 0 {
            // Optional single whitespace after hex escape (CRLF counts as one).
            match self.peek() {
                Some(b'\r') => {
                    self.pos += 1;
                    if self.peek() == Some(b'\n') {
                        self.pos += 1;
                    }
                }
                Some(b) if is_ws(b) => self.pos += 1,
                _ => {}
            }
            if code == 0 || code > 0x10_FFFF {
                '\u{FFFD}'
            } else {
                char::from_u32(code).unwrap_or('\u{FFFD}')
            }
        } else if self.pos == hex_start {
            self.next_char().unwrap_or('\u{FFFD}')
        } else {
            '\u{FFFD}'
        }
    }

    fn parse_string(&mut self, quote: u8) -> Result<String, Problem> {
        let start = self.pos;
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(b) = self.peek() else {
                return Err(Problem::new(start, self.pos - start, "unclosed string"));
            };
            if b == quote {
                self.pos += 1;
                return Ok(out);
            }
            if is_newline(b) {
                return Err(Problem::new(self.pos, 1, "newline in string"));
            }
            if b == b'\\' {
                match self.byte_at(self.pos + 1) {
                    None => return Err(Problem::new(start, self.pos - start, "unclosed string")),
                    Some(b'\r') => {
                        self.pos += 2;
                        if self.peek() == Some(b'\n') {
                            self.pos += 1;
                        }
                    }
                    Some(b'\n' | 0x0C) => {
                        self.pos += 2;
                    }
                    Some(_) => out.push(self.parse_escape()),
                }
            } else if let Some(ch) = self.next_char() {
                out.push(ch);
            }
        }
    }

    fn parse_unquoted_url(&mut self, start: usize) -> Result<String, Problem> {
        let mut out = String::new();
        loop {
            let Some(b) = self.peek() else {
                return Err(Problem::new(start, self.pos - start, "unclosed url()"));
            };
            if b == b')' {
                self.pos += 1;
                return Ok(out);
            }
            if is_ws(b) {
                while self.peek().is_some_and(is_ws) {
                    self.pos += 1;
                }
                return if self.peek() == Some(b')') {
                    self.pos += 1;
                    Ok(out)
                } else {
                    Err(Problem::new(start, self.pos - start, "invalid url()"))
                };
            }
            if matches!(b, b'"' | b'\'' | b'(' | 0x00..=0x08 | 0x0B | 0x0E..=0x1F | 0x7F) {
                return Err(Problem::new(self.pos, 1, "invalid character in url()"));
            }
            if b == b'\\' {
                if self.is_valid_escape(self.pos) {
                    out.push(self.parse_escape());
                } else {
                    return Err(Problem::new(self.pos, 1, "invalid escape in url()"));
                }
            } else if let Some(ch) = self.next_char() {
                out.push(ch);
            }
        }
    }
}

fn split_args(items: Vec<Component>) -> Vec<Vec<Component>> {
    let mut split: Vec<Vec<Component>> = vec![Vec::new()];
    for item in items {
        if item == Component::Comma {
            split.push(Vec::new());
        } else if let Some(last) = split.last_mut() {
            last.push(item);
        }
    }
    if split.len() == 1 && split[0].is_empty() {
        split.clear();
    }
    split
}

fn too_deep(at: usize) -> Problem {
    Problem::new(at, 1, format!("value nesting exceeds the limit of {MAX_DEPTH}"))
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0C)
}

fn is_newline(b: u8) -> bool {
    matches!(b, b'\n' | b'\r' | 0x0C)
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
}

fn is_ascii_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn is_ident_char(b: u8) -> bool {
    is_ascii_ident_char(b) || b >= 0x80
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_numbers_and_dimensions() {
        assert_eq!(parse_components("0").unwrap(), vec![Component::Number(0.0)]);
        assert_eq!(parse_components("0.72").unwrap(), vec![Component::Number(0.72)]);
        assert_eq!(parse_components("-4").unwrap(), vec![Component::Number(-4.0)]);
        assert_eq!(parse_components("+1.5").unwrap(), vec![Component::Number(1.5)]);
        assert_eq!(parse_components(".5").unwrap(), vec![Component::Number(0.5)]);
        assert_eq!(parse_components("1e2").unwrap(), vec![Component::Number(100.0)]);
        assert_eq!(parse_components("2.5E-1").unwrap(), vec![Component::Number(0.25)]);
        assert_eq!(
            parse_components("12px").unwrap(),
            vec![Component::Dimension(12.0, "px".into())]
        );
        assert_eq!(
            parse_components("1.5REM").unwrap(),
            vec![Component::Dimension(1.5, "rem".into())]
        );
        assert_eq!(
            parse_components("1em").unwrap(),
            vec![Component::Dimension(1.0, "em".into())]
        );
        assert_eq!(
            parse_components("-45deg").unwrap(),
            vec![Component::Dimension(-45.0, "deg".into())]
        );
        assert_eq!(
            parse_components("50%").unwrap(),
            vec![Component::Percent(50.0)]
        );
        // `0.` is Number(0) followed by Delim('.') in CSS Syntax 3.
        assert_eq!(
            parse_components("0.").unwrap(),
            vec![Component::Number(0.0), Component::Delim('.')]
        );
    }

    #[test]
    fn colors_strings_urls_and_functions() {
        assert_eq!(
            parse_components("#0a84ff").unwrap(),
            vec![Component::Hash("0a84ff".into())]
        );
        assert_eq!(
            parse_components(r#""hello \"world\" \41 ""#).unwrap(),
            vec![Component::Str("hello \"world\" A".into())]
        );
        assert_eq!(
            parse_components("url(fonts/a.ttf)").unwrap(),
            vec![Component::Function(
                "url".into(),
                vec![vec![Component::Str("fonts/a.ttf".into())]]
            )]
        );
        assert_eq!(
            parse_components(r#"url("fonts/a.ttf")"#).unwrap(),
            vec![Component::Function(
                "url".into(),
                vec![vec![Component::Str("fonts/a.ttf".into())]]
            )]
        );
        assert_eq!(
            parse_components("calc(var(--a, 10px) * 2 + -5px)").unwrap(),
            vec![Component::Function(
                "calc".into(),
                vec![vec![
                    Component::Function(
                        "var".into(),
                        vec![
                            vec![Component::Ident("--a".into())],
                            vec![Component::Dimension(10.0, "px".into())],
                        ],
                    ),
                    Component::Delim('*'),
                    Component::Number(2.0),
                    Component::Delim('+'),
                    Component::Dimension(-5.0, "px".into()),
                ]]
            )]
        );
        assert_eq!(
            parse_components("rgb(from var(--c) r g b / 25%)").unwrap(),
            vec![Component::Function(
                "rgb".into(),
                vec![vec![
                    Component::Ident("from".into()),
                    Component::Function("var".into(), vec![vec![Component::Ident("--c".into())]]),
                    Component::Ident("r".into()),
                    Component::Ident("g".into()),
                    Component::Ident("b".into()),
                    Component::Slash,
                    Component::Percent(25.0),
                ]]
            )]
        );
    }

    #[test]
    fn blocks_comments_and_space_toggle() {
        assert_eq!(parse_components(" ").unwrap(), vec![]);
        assert_eq!(parse_components("  /* comment */  ").unwrap(), vec![]);
        assert_eq!(
            parse_components("[line-a] (1, 2) { a: 1 }").unwrap(),
            vec![
                Component::Function("[".into(), vec![vec![Component::Ident("line-a".into())]]),
                Component::Function(
                    String::new(),
                    vec![vec![Component::Number(1.0)], vec![Component::Number(2.0)]],
                ),
                Component::Function(
                    "{".into(),
                    vec![vec![
                        Component::Ident("a".into()),
                        Component::Colon,
                        Component::Number(1.0),
                    ]],
                ),
            ]
        );
    }

    #[test]
    fn rejects_invalid_syntax_overflow_and_excessive_depth() {
        assert!(parse_components("rgb(").is_err());
        assert!(parse_components("rgb(1, 2]").is_err());
        assert!(parse_components("10px)").is_err());
        assert!(parse_components("[a").is_err());
        assert!(parse_components("{a").is_err());
        assert!(parse_components("\"unterminated").is_err());
        assert!(parse_components("\"line\nbreak\"").is_err());
        assert!(parse_components("url(a b)").is_err());
        assert!(parse_components("url(a\"b)").is_err());
        assert!(parse_components("url(unclosed").is_err());
        assert!(parse_components("1e39").is_err());
        assert!(parse_components("1e39px").is_err());
        // Top-level `;` and `!` are invalid in CSS `<declaration-value>` / `style.setProperty`.
        assert!(parse_components("a; b").is_err());
        assert!(parse_components(";").is_err());
        assert!(parse_components("red !important").is_err());
        assert!(parse_components("!important").is_err());
        assert!(parse_components("a ! b").is_err());
        // `;` and `!` inside strings or balanced blocks remain valid.
        assert!(parse_components(r#""a; !b""#).is_ok());
        assert!(parse_components("{ a: 1; }").is_ok());
        assert!(parse_components("(!)").is_ok());
        assert!(parse_components("[a; b!]").is_ok());

        let deep = format!("{}1{}", "(".repeat(MAX_DEPTH + 1), ")".repeat(MAX_DEPTH + 1));
        assert!(parse_components(&deep).is_err());
        let ok_depth = format!("{}1{}", "(".repeat(MAX_DEPTH), ")".repeat(MAX_DEPTH));
        assert!(parse_components(&ok_depth).is_ok());
    }

    #[cfg(feature = "compiler")]
    #[test]
    fn matches_cssparser_on_corpus_and_edge_cases() {
        use std::path::Path;

        fn reference(text: &str) -> Result<Vec<Component>, Problem> {
            let ts = crate::grammar::value::tokens(text)?;
            Ok(crate::grammar::to_wire(&ts))
        }

        let cases = [
            "0",
            "0.72",
            "-4",
            "+3.25",
            ".5",
            "1e2",
            "1.5e-2px",
            "1em",
            "2ex",
            "15%",
            "12.5%",
            "100%",
            "#fff",
            "#0a84ff",
            "#12345678",
            "red",
            "--my-var",
            r#""quoted \"string\"""#,
            r#"'single \2713 test'"#,
            "url(img/a.png)",
            r#"url("img/a b.png")"#,
            "calc(100% - 2 * var(--pad, 8px))",
            "color-mix(in oklch, var(--accent) 40%, transparent)",
            "light-dark(#fff, #111)",
            "rgb(from var(--accent) r g b / 25%)",
            "linear-gradient(135deg, #ff0 0%, #0ff 100%)",
            "conic-gradient(from -90deg, var(--c) calc(var(--p) * 1turn), transparent 0)",
            "translateX(calc(var(--x) * 1px)) rotate(calc(var(--p) * 360deg))",
            "0 4px 12px rgba(0, 0, 0, 0.25)",
            "[start] 1fr [end]",
            "/* lead */ 10px /* mid */ 20px /* end */",
            " ",
            "()",
            "foo()",
            "foo(a, , b)",
        ];
        for c in cases {
            let got = parse_components(c);
            let want = reference(c);
            assert_eq!(got, want, "mismatch on case: {c:?}");
        }

        // Differential check over real CSS files in the repository.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = vec![root.join("crates/nucss-engine/tests/wire/chrome-scenarios.css.txt")];
        fn collect_css(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else { return };
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    collect_css(&p, out);
                } else if p.extension().and_then(|e| e.to_str()) == Some("css") {
                    out.push(p);
                }
            }
        }
        collect_css(&root.join("showcase/src"), &mut files);
        collect_css(&root.join("bench/harness"), &mut files);

        let mut checked = 0usize;
        for file in files {
            let Ok(raw) = std::fs::read_to_string(&file) else { continue };
            // Strip CSS block comments before scanning declarations.
            let mut text = String::with_capacity(raw.len());
            let mut rest = raw.as_str();
            while let Some(i) = rest.find("/*") {
                text.push_str(&rest[..i]);
                rest = match rest[i + 2..].find("*/") {
                    Some(j) => &rest[i + 2 + j + 2..],
                    None => "",
                };
            }
            text.push_str(rest);

            for line in text.lines() {
                for decl in line.split(';') {
                    let decl = decl.trim();
                    // Extract single declaration values from `prop: value;` segments.
                    let Some((lhs, rhs)) = decl.split_once(':') else {
                        continue;
                    };
                    let lhs = lhs.trim();
                    if lhs.is_empty()
                        || !lhs
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                    {
                        continue;
                    }
                    let rhs = rhs.trim();
                    let rhs = rhs.strip_suffix("!important").map_or(rhs, str::trim);
                    if rhs.is_empty() || rhs.contains('{') || rhs.contains('}') || rhs.contains('!')
                    {
                        continue;
                    }
                    let parens = rhs.bytes().filter(|&b| b == b'(').count() as isize
                        - rhs.bytes().filter(|&b| b == b')').count() as isize;
                    if parens != 0 {
                        continue;
                    }
                    if let Ok(want) = reference(rhs) {
                        let got = parse_components(rhs).unwrap_or_else(|e| {
                            panic!(
                                "parse_components failed on {rhs:?} from {}: {e:?}",
                                file.display()
                            )
                        });
                        assert_eq!(
                            got,
                            want,
                            "differential mismatch on {rhs:?} from {}",
                            file.display()
                        );
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 200, "expected substantial corpus, only checked {checked}");
    }
}
