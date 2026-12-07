//! Authoring errors with their place.

use std::fmt;

pub(crate) use crate::grammar::Problem;
pub(crate) use crate::suggest::did_you_mean;

/// A mistake in CSS: where it is, what is wrong, how to fix it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssError {
    /// The file as the caller names it (`src/app.css`); empty for `style="…"`.
    pub file: String,
    /// The byte offset of the mistake in its text, and its length in bytes (at least 1).
    pub offset: usize,
    pub len: usize,
    /// 1-based line and column (in characters) of `offset`.
    pub line: usize,
    pub column: usize,
    pub message: String,
    pub help: Option<String>,
}

/// Precomputed byte offsets of the start of each 0-based line in a source file.
pub(crate) struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    pub(crate) fn new(text: &str) -> Self {
        let mut starts = vec![0];
        for (i, &b) in text.as_bytes().iter().enumerate() {
            if b == b'\n' {
                starts.push(i + 1);
            }
        }
        Self { starts }
    }

    /// 1-based `(line, column)` (in Unicode scalar values) of byte `offset`.
    pub(crate) fn line_col(&self, text: &str, offset: usize) -> (usize, usize) {
        let offset = floor(text, offset);
        let idx = self
            .starts
            .partition_point(|&s| s <= offset)
            .saturating_sub(1);
        let line_start = self.starts[idx];
        let line_slice = &text[line_start..offset];
        let column = if line_slice.is_ascii() {
            line_slice.len() + 1
        } else {
            line_slice.chars().count() + 1
        };
        (idx + 1, column)
    }

    /// Byte offset of `cssparser`'s 0-based `line` and 1-based UTF-16 `column`.
    pub(crate) fn utf16_offset(&self, text: &str, line: u32, column: u32) -> usize {
        let idx = line as usize;
        let Some(&line_start) = self.starts.get(idx) else {
            return text.len();
        };
        let line_end = self.starts.get(idx + 1).copied().unwrap_or(text.len());
        line_start + utf16_col_to_byte(&text[line_start..line_end], column)
    }
}

/// Converts a 1-based UTF-16 column within a single line slice into a byte offset.
pub(crate) fn utf16_col_to_byte(line_str: &str, column: u32) -> usize {
    let target = (column as usize).saturating_sub(1);
    if line_str.is_ascii() {
        return target.min(line_str.len());
    }
    let mut utf16 = 0usize;
    for (byte_idx, c) in line_str.char_indices() {
        if utf16 >= target {
            return byte_idx;
        }
        utf16 += c.len_utf16();
    }
    line_str.len()
}

impl CssError {
    /// An error at `offset..offset + len` of `text`.
    pub(crate) fn at(file: &str, text: &str, offset: usize, len: usize, message: String) -> Self {
        let offset = offset.min(text.len());
        let before = &text[..floor(text, offset)];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        CssError {
            file: file.to_owned(),
            offset,
            len: len.max(1),
            line,
            column,
            message,
            help: None,
        }
    }

    /// An error at `offset..offset + len` of `text`, using precomputed line starts.
    pub(crate) fn at_indexed(
        file: &str,
        text: &str,
        lines: &LineIndex,
        offset: usize,
        len: usize,
        message: String,
    ) -> Self {
        let offset = offset.min(text.len());
        let (line, column) = lines.line_col(text, offset);
        CssError {
            file: file.to_owned(),
            offset,
            len: len.max(1),
            line,
            column,
            message,
            help: None,
        }
    }

    /// Sets the help, unless one is set already.
    pub(crate) fn help(mut self, help: Option<String>) -> Self {
        if self.help.is_none() {
            self.help = help;
        }
        self
    }

    /// The error as rustc prints one: the message, the place, the source line with a caret
    /// under the mistake, the help.
    pub fn render(&self, text: &str) -> String {
        let pad = " ".repeat(self.line.to_string().len());
        let mut out = format!("{}\n{pad}--> {}\n", self.message, self.place());
        out.push_str(&self.snippet(text));
        out
    }

    /// `file:line:column`, or `line:column` without a file.
    fn place(&self) -> String {
        if self.file.is_empty() {
            format!("{}:{}", self.line, self.column)
        } else {
            format!("{}:{}:{}", self.file, self.line, self.column)
        }
    }

    /// The source line with a caret under the place, and the help.
    fn snippet(&self, text: &str) -> String {
        let line_text = text.lines().nth(self.line - 1).unwrap_or("");
        let pad = " ".repeat(self.line.to_string().len());
        let width = text
            .get(self.offset..floor(text, self.offset + self.len))
            .map_or(1, |s| {
                s.split('\n').next().map_or(1, |l| l.chars().count().max(1))
            });
        let mut out = format!("{pad} |\n");
        out.push_str(&format!("{} | {line_text}\n", self.line));
        out.push_str(&format!(
            "{pad} | {}{}\n",
            " ".repeat(self.column - 1),
            "^".repeat(width)
        ));
        if let Some(h) = &self.help {
            out.push_str(&format!("{pad} = help: {h}\n"));
        }
        out
    }
}

/// Something the compiler accepts that selects or does nothing in nucss: a selector of
/// `::before`, a property no part of the engine reads. CSS keeps such a rule (it is valid), so
/// the stylesheet compiles; the warning tells the author it has no effect. Its place is as a
/// [`CssError`]'s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssWarning(pub CssError);

impl CssWarning {
    #[cfg(test)]
    pub(crate) fn at(file: &str, text: &str, offset: usize, len: usize, message: String) -> Self {
        CssWarning(CssError::at(file, text, offset, len, message))
    }

    pub(crate) fn at_indexed(
        file: &str,
        text: &str,
        lines: &LineIndex,
        offset: usize,
        len: usize,
        message: String,
    ) -> Self {
        CssWarning(CssError::at_indexed(file, text, lines, offset, len, message))
    }

    pub(crate) fn help(self, help: Option<String>) -> Self {
        CssWarning(self.0.help(help))
    }

    /// The warning as a compiler prints one: `file:line:column: warning: message`, the source
    /// line with a caret under the place, the help.
    pub fn render(&self, text: &str) -> String {
        format!(
            "{}: warning: {}\n{}",
            self.0.place(),
            self.0.message,
            self.0.snippet(text)
        )
    }
}

impl std::ops::Deref for CssWarning {
    type Target = CssError;

    fn deref(&self) -> &CssError {
        &self.0
    }
}

impl fmt::Display for CssWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: warning: {}", self.0.place(), self.0.message)?;
        if let Some(h) = &self.0.help {
            write!(f, " (help: {h})")?;
        }
        Ok(())
    }
}

/// The largest char boundary at or below `i`.
fn floor(text: &str, i: usize) -> usize {
    let mut i = i.min(text.len());
    while !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

impl fmt::Display for CssError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}:{}: {}",
            self.file, self.line, self.column, self.message
        )?;
        if let Some(h) = &self.help {
            write!(f, " (help: {h})")?;
        }
        Ok(())
    }
}

impl std::error::Error for CssError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_like_rustc() {
        let text = ".card {\n  colr: red;\n}\n";
        let e = CssError::at("src/app.css", text, 10, 4, "unknown property `colr`".into())
            .help(Some("did you mean `color`?".into()));
        assert_eq!((e.line, e.column), (2, 3));
        assert_eq!(
            e.render(text),
            "unknown property `colr`\n --> src/app.css:2:3\n  |\n2 |   colr: red;\n  |   ^^^^\n  = help: did you mean `color`?\n"
        );
    }

    #[test]
    fn renders_a_warning_like_a_compiler() {
        let text = ".a {}\n.x::before { color: red; }\n";
        let w = CssWarning::at("app.css", text, 8, 8, "`::before` selects nothing".into())
            .help(Some("add an element".into()));
        assert_eq!((w.line, w.column), (2, 3));
        assert_eq!(
            w.render(text),
            "app.css:2:3: warning: `::before` selects nothing\n  |\n2 | .x::before { color: red; }\n  |   ^^^^^^^^\n  = help: add an element\n"
        );
        assert_eq!(
            w.to_string(),
            "app.css:2:3: warning: `::before` selects nothing (help: add an element)"
        );
    }

    #[test]
    fn line_index_matches_direct_lookup_and_utf16_columns() {
        let text = "abc\n/* café 🎉 */ x;\n";
        let idx = LineIndex::new(text);
        for offset in 0..=text.len() {
            let direct = CssError::at("a.css", text, offset, 1, String::new());
            let indexed = CssError::at_indexed("a.css", text, &idx, offset, 1, String::new());
            assert_eq!((direct.line, direct.column), (indexed.line, indexed.column));
        }
        // Line 1: `/* café 🎉 */ x;`
        // `/* ` (3) + `caf` (3) + `é` (1 utf16) + ` ` (1) + `🎉` (2 utf16) + ` */ ` (4) = 14 utf16 units -> col 15
        assert_eq!(idx.utf16_offset(text, 1, 15), text.find("x;").unwrap());
    }
}
