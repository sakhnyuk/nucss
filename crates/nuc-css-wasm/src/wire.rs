//! The request and the response of one call, as bytes.
//!
//! Request: a `u8` [`Mode`], a `u32` count, then for each listed file `u32` length + name, `u32` length + text
//! (little-endian, UTF-8). The names are what `@import` is resolved against and what messages print.
//!
//! Response: `u32` length + a JSON header, then the stylesheet's bytes (none unless the compile succeeded):
//!
//! ```text
//! {"ok":true,"rules":611,"files":["…"],"warnings":[…],"errors":[…]}
//! ```
//!
//! A warning or an error is `{"file","line","column","offset","len","message","help","text"}`: the place as
//! `css_compiler::CssError` has it (1-based line and column), and `text`, the message as `nuc-css` prints it.

use css_compiler::{CssError, Loader, Locator, Platform, TargetProfile};

/// What a request asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The compiled stylesheet with its warnings and errors (`TargetProfile::Nitro`).
    Compile,
    /// Only the files the stylesheet is made of (the listed ones and what they `@import`), in cascade order.
    Files,
    /// The image files and `data:` URLs the stylesheet names and its `@font-face` rules, without compiling.
    Images,
    /// The compiled stylesheet for `@nucss/rn-lite` (`TargetProfile::RnLite`).
    CompileRnLite,
    /// The compiled stylesheet for `@nucss/rn` (`TargetProfile::RnFull`).
    CompileRnFull,
    /// Platform-specific builds. Modes 3 and 4 still produce shared native sheets.
    LiteIos,
    LiteAndroid,
    FullIos,
    FullAndroid,
}

/// A request read back: what is asked and the listed files, `(name, text)` in cascade order.
pub type Request = (Mode, Vec<(String, String)>);

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u32(&mut self) -> Result<u32, String> {
        let end = self.at + 4;
        let b = self
            .bytes
            .get(self.at..end)
            .ok_or("the request ends early")?;
        self.at = end;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn string(&mut self) -> Result<String, String> {
        let len = self.u32()? as usize;
        let end = self.at.checked_add(len).ok_or("the request ends early")?;
        let b = self
            .bytes
            .get(self.at..end)
            .ok_or("the request ends early")?;
        self.at = end;
        String::from_utf8(b.to_vec()).map_err(|_| "the request is not UTF-8".to_owned())
    }
}

/// Reads a request.
pub fn read_request(bytes: &[u8]) -> Result<Request, String> {
    let mode = match bytes.first() {
        Some(0) => Mode::Compile,
        Some(1) => Mode::Files,
        Some(2) => Mode::Images,
        Some(3) => Mode::CompileRnLite,
        Some(4) => Mode::CompileRnFull,
        Some(5) => Mode::LiteIos,
        Some(6) => Mode::LiteAndroid,
        Some(7) => Mode::FullIos,
        Some(8) => Mode::FullAndroid,
        Some(m) => return Err(format!("unknown request mode {m}")),
        None => return Err("the request is empty".to_owned()),
    };
    let mut r = Reader { bytes, at: 1 };
    let count = r.u32()? as usize;
    let mut files = Vec::new();
    for _ in 0..count {
        let name = r.string()?;
        let text = r.string()?;
        files.push((name, text));
    }
    if r.at != bytes.len() {
        return Err("the request has bytes after its last file".to_owned());
    }
    Ok((mode, files))
}

/// Writes a request (the tests' side of [`read_request`]; the plugin writes the same in JS).
pub fn write_request(mode: Mode, files: &[(&str, &str)]) -> Vec<u8> {
    let mut out = vec![match mode {
        Mode::Compile => 0u8,
        Mode::Files => 1,
        Mode::Images => 2,
        Mode::CompileRnLite => 3,
        Mode::CompileRnFull => 4,
        Mode::LiteIos => 5,
        Mode::LiteAndroid => 6,
        Mode::FullIos => 7,
        Mode::FullAndroid => 8,
    }];
    out.extend((files.len() as u32).to_le_bytes());
    for (name, text) in files {
        for s in [name, text] {
            out.extend((s.len() as u32).to_le_bytes());
            out.extend(s.as_bytes());
        }
    }
    out
}

fn json_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn json_strings(out: &mut String, items: &[String]) {
    out.push('[');
    for (i, s) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json_string(out, s);
    }
    out.push(']');
}

/// One warning or error; `text` is the message as `nuc-css` prints it.
fn json_diagnostic(out: &mut String, e: &CssError, text: &str) {
    out.push_str("{\"file\":");
    json_string(out, &e.file);
    out.push_str(&format!(
        ",\"line\":{},\"column\":{},\"offset\":{},\"len\":{},\"message\":",
        e.line, e.column, e.offset, e.len
    ));
    json_string(out, &e.message);
    out.push_str(",\"help\":");
    match &e.help {
        Some(h) => json_string(out, h),
        None => out.push_str("null"),
    }
    out.push_str(",\"text\":");
    json_string(out, text);
    out.push('}');
}

fn response(header: &str, sheet: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + header.len() + sheet.len());
    out.extend((header.len() as u32).to_le_bytes());
    out.extend(header.as_bytes());
    out.extend(sheet);
    out
}

/// A response that only says what went wrong with the call itself (a malformed request).
pub fn failure(message: &str) -> Vec<u8> {
    let mut header = String::from(
        "{\"ok\":false,\"rules\":0,\"files\":[],\"warnings\":[],\"errors\":[],\"failure\":",
    );
    json_string(&mut header, message);
    header.push('}');
    response(&header, &[])
}

/// Answers a request: `locate` and `load` find and read the files `@import` names
/// (`css_compiler::compile_locating`).
/// The stylesheet's image table as JSON: `[{"key", "data", "scale"}]` in table order — `key` the
/// name the table has (the file resolved against the stylesheet's name; `data:<hash>.<ext>` for
/// a `data:` URL), `data` that URL or `null`.
fn json_images(out: &mut String, images: &[css_compiler::ImageDecl]) {
    out.push('[');
    for (i, img) in images.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"key\":");
        json_string(out, &img.path);
        out.push_str(",\"data\":");
        match &img.data {
            Some(d) => json_string(out, d),
            None => out.push_str("null"),
        }
        out.push_str(&format!(",\"scale\":{}}}", img.scale));
    }
    out.push(']');
}

/// A four-letter OpenType tag and its value, `["wght",650]`.
fn json_tags(out: &mut String, tags: &[([u8; 4], f32)]) {
    out.push('[');
    for (i, (tag, value)) in tags.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('[');
        json_string(out, &String::from_utf8_lossy(tag));
        out.push_str(&format!(",{value}]"));
    }
    out.push(']');
}

/// The stylesheet's `@font-face` rules as JSON, in source order: `[{"family", "weight": [lo, hi],
/// "style": "normal" | "italic" | "oblique", "oblique": [lo, hi], "stretch": [lo, hi], "features",
/// "variations", "src": [{"file"} | {"local"}], "file", "line", "column"}]` — `src` the sources to try
/// in order (a file resolved against the stylesheet's name), the place that of the first file's `url()`.
fn json_fonts(out: &mut String, fonts: &[css_compiler::FontFaceDecl]) {
    use css_compiler::{FaceStyle, FontSource};
    out.push('[');
    for (i, f) in fonts.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"family\":");
        json_string(out, &f.family);
        let (style, oblique) = match f.style {
            FaceStyle::Normal => ("normal", (0.0, 0.0)),
            FaceStyle::Italic => ("italic", (0.0, 0.0)),
            FaceStyle::Oblique(a, b) => ("oblique", (a, b)),
        };
        out.push_str(&format!(
            ",\"weight\":[{},{}],\"style\":\"{style}\",\"oblique\":[{},{}],\"stretch\":[{},{}],\"features\":",
            f.weight.0, f.weight.1, oblique.0, oblique.1, f.stretch.0, f.stretch.1
        ));
        json_tags(out, &f.features);
        out.push_str(",\"variations\":");
        json_tags(out, &f.variations);
        out.push_str(",\"src\":[");
        for (k, s) in f.sources.iter().enumerate() {
            if k > 0 {
                out.push(',');
            }
            match s {
                FontSource::File(path) => {
                    out.push_str("{\"file\":");
                    json_string(out, path);
                }
                FontSource::Local(name) => {
                    out.push_str("{\"local\":");
                    json_string(out, name);
                }
            }
            out.push('}');
        }
        out.push_str("],\"file\":");
        json_string(out, &f.file);
        out.push_str(&format!(",\"line\":{},\"column\":{}}}", f.line, f.column));
    }
    out.push(']');
}

/// `read_bytes(name)`: an image file's bytes, for its size; `None` when it can't be read.
pub fn answer(
    request: &[u8],
    locate: Locator<'_>,
    load: Loader<'_>,
    read_bytes: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
) -> Vec<u8> {
    let (mode, files) = match read_request(request) {
        Ok(r) => r,
        Err(e) => return failure(&e),
    };
    let roots: Vec<(&str, &str)> = files
        .iter()
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    if mode == Mode::Files {
        let names = css_compiler::stylesheet_files(&roots, locate, load);
        let mut header = String::from("{\"ok\":true,\"rules\":0,\"files\":");
        json_strings(&mut header, &names);
        header.push_str(",\"warnings\":[],\"errors\":[]}");
        return response(&header, &[]);
    }
    if mode == Mode::Images {
        let images = css_compiler::stylesheet_images(&roots, locate, load);
        let mut header = String::from("{\"ok\":true,\"rules\":0,\"files\":[],\"images\":");
        json_images(&mut header, &images);
        header.push_str(",\"fonts\":");
        json_fonts(&mut header, &css_compiler::stylesheet_fonts(&roots, locate, load));
        header.push_str(",\"warnings\":[],\"errors\":[]}");
        return response(&header, &[]);
    }
    // The text of every file read, to print a message's source line: the listed ones and the imported.
    let mut texts: Vec<(String, String)> = files.clone();
    let mut reading = |root: usize, name: &str| {
        let text = load(root, name)?;
        texts.push((name.to_owned(), text.clone()));
        Ok(text)
    };
    let (profile, platform) = match mode {
        Mode::CompileRnLite => (TargetProfile::RnLite, None),
        Mode::CompileRnFull => (TargetProfile::RnFull, None),
        Mode::LiteIos => (TargetProfile::RnLite, Some(Platform::Ios)),
        Mode::LiteAndroid => (TargetProfile::RnLite, Some(Platform::Android)),
        Mode::FullIos => (TargetProfile::RnFull, Some(Platform::Ios)),
        Mode::FullAndroid => (TargetProfile::RnFull, Some(Platform::Android)),
        _ => (TargetProfile::Nitro, None),
    };
    let compiled = css_compiler::compile_locating_on(&roots, locate, &mut reading, profile, platform);
    let text_of = |file: &str| {
        texts
            .iter()
            .find(|(n, _)| n == file)
            .map_or("", |(_, t)| t.as_str())
    };
    match compiled {
        Ok(mut c) => {
            css_compiler::size_images(&mut c.sheet, &c.images, read_bytes);
            let bytes = match postcard::to_allocvec(&c.sheet) {
                Ok(b) => b,
                Err(e) => return failure(&format!("can't encode the stylesheet: {e}")),
            };
            let mut header = format!("{{\"ok\":true,\"rules\":{},\"files\":", c.sheet.rules.len());
            json_strings(&mut header, &c.files);
            header.push_str(",\"images\":");
            json_images(&mut header, &c.images);
            if !c.fonts.is_empty() && profile != TargetProfile::Nitro {
                header.push_str(",\"fonts\":");
                json_fonts(&mut header, &c.fonts);
            }
            header.push_str(",\"warnings\":[");
            for (i, w) in c.warnings.iter().enumerate() {
                if i > 0 {
                    header.push(',');
                }
                json_diagnostic(&mut header, &w.0, &w.render(text_of(&w.0.file)));
            }
            header.push_str("],\"errors\":[]}");
            response(&header, &bytes)
        }
        Err(errors) => {
            let mut header = String::from("{\"ok\":false,\"rules\":0,\"files\":");
            let names: Vec<String> = texts.iter().map(|(n, _)| n.clone()).collect();
            json_strings(&mut header, &names);
            header.push_str(",\"warnings\":[],\"errors\":[");
            for (i, e) in errors.iter().enumerate() {
                if i > 0 {
                    header.push(',');
                }
                json_diagnostic(&mut header, e, &e.render(text_of(&e.file)));
            }
            header.push_str("]}");
            response(&header, &[])
        }
    }
}

/// A response taken apart: its JSON header and the stylesheet's bytes.
pub fn split_response(bytes: &[u8]) -> Option<(&str, &[u8])> {
    let len = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    let header = std::str::from_utf8(bytes.get(4..4 + len)?).ok()?;
    Some((header, &bytes[4 + len..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nowhere(_: &str, _: &str) -> Option<String> {
        None
    }

    fn unread(_: usize, name: &str) -> Result<String, String> {
        Err(format!("no file `{name}` here"))
    }

    #[test]
    fn a_request_reads_back() {
        let bytes = write_request(
            Mode::Compile,
            &[("a.css", ".a { color: red }"), ("b/ü.css", "")],
        );
        let (mode, files) = read_request(&bytes).unwrap();
        assert_eq!(mode, Mode::Compile);
        assert_eq!(
            files,
            vec![
                ("a.css".to_owned(), ".a { color: red }".to_owned()),
                ("b/ü.css".to_owned(), String::new())
            ]
        );
    }

    #[test]
    fn a_malformed_request_is_a_failure_not_a_panic() {
        for bytes in [
            &[][..],
            &[9][..],
            &[0, 1, 0, 0, 0][..],
            &[0, 0, 0, 0, 0, 7][..],
        ] {
            let out = answer(bytes, &mut nowhere, &mut unread, &mut |_| None);
            let (header, sheet) = split_response(&out).unwrap();
            assert!(header.contains("\"failure\":"), "{header}");
            assert!(sheet.is_empty());
        }
    }

    #[test]
    fn fabric_font_files_are_in_the_header_only() {
        let css = "@font-face { font-family: Brand; src: url(../Brand.ttf) }";
        for mode in [Mode::CompileRnLite, Mode::CompileRnFull] {
            let request = write_request(mode, &[("src/style.css", css)]);
            let out = answer(&request, &mut nowhere, &mut unread, &mut |_| None);
            let (header, bytes) = split_response(&out).unwrap();
            assert!(header.contains(r#""fonts":[{"family":"Brand""#), "{header}");
            assert!(header.contains(r#""src":[{"file":"Brand.ttf"}]"#));
            let plain = write_request(mode, &[("src/style.css", "")]);
            let control = answer(&plain, &mut nowhere, &mut unread, &mut |_| None);
            assert_eq!(bytes, split_response(&control).unwrap().1);
        }
    }

    #[test]
    fn the_stylesheet_is_the_compilers_bytes() {
        let files = [
            ("a.css", ".a { color: red }"),
            ("b.css", ".b { display: grid }"),
        ];
        let out = answer(
            &write_request(Mode::Compile, &files),
            &mut nowhere,
            &mut unread,
            &mut |_| None,
        );
        let (header, sheet) = split_response(&out).unwrap();
        let direct = css_compiler::compile(&files).unwrap();
        assert_eq!(sheet, postcard::to_allocvec(&direct.sheet).unwrap());
        assert_eq!(
            header,
            "{\"ok\":true,\"rules\":2,\"files\":[\"a.css\",\"b.css\"],\"images\":[],\"warnings\":[],\"errors\":[]}"
        );
    }

    #[test]
    fn an_error_carries_its_place_and_the_printed_message() {
        let files = [("src/a.css", ".a {\n  colr: red;\n}")];
        let out = answer(
            &write_request(Mode::Compile, &files),
            &mut nowhere,
            &mut unread,
            &mut |_| None,
        );
        let (header, sheet) = split_response(&out).unwrap();
        assert!(sheet.is_empty());
        let direct = css_compiler::compile(&files).unwrap_err();
        assert!(header.starts_with("{\"ok\":false,"), "{header}");
        assert!(
            header.contains("\"file\":\"src/a.css\",\"line\":2,\"column\":3,"),
            "{header}"
        );
        let mut printed = String::new();
        json_string(&mut printed, &direct[0].render(files[0].1));
        assert!(header.contains(&printed), "{header}");
    }

    #[test]
    fn an_import_is_found_and_read_through_the_host() {
        let files = [(
            "src/app.css",
            "@import \"pkg/base.css\";\n.a { color: red }",
        )];
        let mut locate = |importer: &str, url: &str| {
            assert_eq!((importer, url), ("src/app.css", "pkg/base.css"));
            Some("node_modules/pkg/base.css".to_owned())
        };
        let mut load = |_: usize, name: &str| {
            assert_eq!(name, "node_modules/pkg/base.css");
            Ok("* { box-sizing: border-box }".to_owned())
        };
        let out = answer(
            &write_request(Mode::Compile, &files),
            &mut locate,
            &mut load,
            &mut |_| None,
        );
        let (header, sheet) = split_response(&out).unwrap();
        assert!(
            header.contains("\"files\":[\"node_modules/pkg/base.css\",\"src/app.css\"]"),
            "{header}"
        );
        assert!(!sheet.is_empty());

        let out = answer(&write_request(Mode::Files, &files), &mut locate, &mut load, &mut |_| None);
        let (header, sheet) = split_response(&out).unwrap();
        assert_eq!(
            header,
            "{\"ok\":true,\"rules\":0,\"files\":[\"node_modules/pkg/base.css\",\"src/app.css\"],\"warnings\":[],\"errors\":[]}"
        );
        assert!(sheet.is_empty());
    }

    #[test]
    fn json_strings_escape_what_json_must() {
        let mut out = String::new();
        json_string(&mut out, "a\"b\\c\nd\te\u{1}ü");
        assert_eq!(out, "\"a\\\"b\\\\c\\nd\\te\\u0001ü\"");
    }

    /// The image table, listed without compiling and with the compile: keys as the table has them
    /// (no `data:` URL copied into it), sizes from the files' bytes.
    #[test]
    fn images_are_listed_and_sized() {
        let svg = "data:image/svg+xml,%3Csvg%20width='8'%20height='4'/%3E";
        let css = format!(
            ".a {{ mask: url(\"./icons/check.svg\") center / contain no-repeat; }} .b {{ background-image: url(\"{svg}\"); }}"
        );
        let files = [("src/app.css", css.as_str())];
        let out = answer(&write_request(Mode::Images, &files), &mut nowhere, &mut unread, &mut |_| None);
        let (header, _) = split_response(&out).unwrap();
        let key = css_compiler::data_key(svg).unwrap();
        assert!(header.contains("{\"key\":\"src/icons/check.svg\",\"data\":null,\"scale\":1}"), "{header}");
        assert!(header.contains(&format!("{{\"key\":\"{key}\",\"data\":")), "{header}");
        let mut read = |name: &str| {
            assert_eq!(name, "src/icons/check.svg");
            Some(br#"<svg width="24" height="24" viewBox="0 0 24 24"/>"#.to_vec())
        };
        let out = answer(&write_request(Mode::Compile, &files), &mut nowhere, &mut unread, &mut read);
        let (header, sheet) = split_response(&out).unwrap();
        assert!(header.contains("\"images\":[{\"key\":\"src/icons/check.svg\""), "{header}");
        let sheet: css_schema::StyleSheet = postcard::from_bytes(sheet).unwrap();
        let sizes: Vec<(String, f32, f32)> = sheet.images.iter().map(|i| (i.path.clone(), i.width, i.height)).collect();
        assert_eq!(sizes, [("src/icons/check.svg".to_owned(), 24.0, 24.0), (key, 8.0, 4.0)]);
        // The table holds keys, not the URL.
        assert!(!String::from_utf8_lossy(&postcard::to_allocvec(&sheet.images).unwrap()).contains("%3Csvg"));
    }

    /// The `@font-face` rules, listed with the images without compiling: the sources to try in order, the
    /// descriptors, and where a mistake about the file is reported.
    #[test]
    fn fonts_are_listed() {
        let css = "@font-face { font-family: \"Brand\"; src: local(\"Brand Bold\"), url(\"./fonts/b.ttf\"); font-weight: 100 900;\n  font-style: oblique 10deg; font-stretch: 75% 125%; font-feature-settings: \"ss01\"; font-variation-settings: \"opsz\" 14; }\n@font-face { font-family: Icons; src: url(i.otf); font-style: italic; }";
        let files = [("src/app.css", css)];
        let out = answer(&write_request(Mode::Images, &files), &mut nowhere, &mut unread, &mut |_| None);
        let (header, _) = split_response(&out).unwrap();
        assert!(
            header.contains(concat!(
                "\"fonts\":[{\"family\":\"Brand\",\"weight\":[100,900],\"style\":\"oblique\",\"oblique\":[10,10],\"stretch\":[75,125],",
                "\"features\":[[\"ss01\",1]],\"variations\":[[\"opsz\",14]],",
                "\"src\":[{\"local\":\"Brand Bold\"},{\"file\":\"src/fonts/b.ttf\"}],\"file\":\"src/app.css\",\"line\":1,\"column\":62},",
                "{\"family\":\"Icons\",\"weight\":[400,400],\"style\":\"italic\",\"oblique\":[0,0],\"stretch\":[100,100],",
                "\"features\":[],\"variations\":[],\"src\":[{\"file\":\"src/i.otf\"}],\"file\":\"src/app.css\",\"line\":3,\"column\":39}]",
            )),
            "{header}"
        );
    }

    #[test]
    fn deeply_nested_css_returns_error_not_stack_overflow() {
        let n = 10_000usize;
        let deep_calc = format!(".a {{ width: {}1px{}; }}", "calc(".repeat(n), ")".repeat(n));
        let out = answer(
            &write_request(Mode::Compile, &[("src/app.css", &deep_calc)]),
            &mut nowhere,
            &mut unread,
            &mut |_| None,
        );
        let (header, sheet) = split_response(&out).unwrap();
        assert!(header.starts_with("{\"ok\":false,"), "{header}");
        assert!(header.contains("limit of 128"), "{header}");
        assert!(sheet.is_empty());

        let deep_rules = format!("{}color: red;{}", ".a { ".repeat(n), " }".repeat(n));
        let out = answer(
            &write_request(Mode::Compile, &[("src/app.css", &deep_rules)]),
            &mut nowhere,
            &mut unread,
            &mut |_| None,
        );
        let (header, sheet) = split_response(&out).unwrap();
        assert!(header.starts_with("{\"ok\":false,"), "{header}");
        assert!(header.contains("limit of 128"), "{header}");
        assert!(sheet.is_empty());
    }

    #[test]
    fn rn_modes_warn_and_drop_assets_before_sizing() {
        let files = [("src/app.css", ".x { color:red; background-image:url(a.png); hyphens:auto }")];
        for mode in [Mode::CompileRnLite, Mode::CompileRnFull] {
            let out = answer(
                &write_request(mode, &files),
                &mut nowhere,
                &mut unread,
                &mut |path| panic!("unexpected RN asset read: {path}"),
            );
            let (header, bytes) = split_response(&out).unwrap();
            assert!(header.contains(r#""images":[]"#), "{header}");
            assert!(header.contains("background-image") && header.contains("hyphens"), "{header}");
            assert!(header.contains(r#""help":""#), "{header}");
            let sheet: css_schema::StyleSheet = postcard::from_bytes(bytes).unwrap();
            assert!(sheet.images.is_empty());
            assert_eq!(sheet.rules[0].decls.len(), 1);
            assert!(matches!(sheet.rules[0].decls[0].known(), Some(css_schema::Style::Color(_))));
        }
    }

    #[test]
    fn rn_full_keyframe_variable_does_not_request_image_bytes() {
        let files = [("src/app.css", r#"
            .box { --bg: url(missing.png); animation: tint 1s linear }
            @keyframes tint {
                from { background: red; background: var(--bg); opacity: .25 }
                to { background-color: blue }
            }
        "#)];
        let out = answer(
            &write_request(Mode::CompileRnFull, &files),
            &mut nowhere,
            &mut unread,
            &mut |path| panic!("unexpected keyframe image read: {path}"),
        );
        let (header, bytes) = split_response(&out).unwrap();
        assert!(header.contains(r#""images":[]"#), "{header}");
        let sheet: css_schema::StyleSheet = postcard::from_bytes(bytes).unwrap();
        assert!(sheet.images.is_empty());
        assert_eq!(sheet.keyframes.len(), 1);
    }

    #[test]
    fn rn_lite_mode_filters_unsupported_css_and_preserves_abi() {
        let files = [(
            "global.css",
            ".ok { display: flex; background: #ff0000; } .grid { display: grid; }",
        )];
        let out = answer(
            &write_request(Mode::CompileRnLite, &files),
            &mut nowhere,
            &mut unread,
            &mut |_| None,
        );
        let (header, sheet) = split_response(&out).unwrap();
        assert!(header.starts_with("{\"ok\":true,\"rules\":1,"), "{header}");
        assert!(header.contains("display: grid"), "{header}");
        assert!(header.contains("@nucss/rn"), "{header}");
        let decoded: css_schema::StyleSheet = postcard::from_bytes(sheet).unwrap();
        assert_eq!(decoded.rules.len(), 1);
        assert_eq!(decoded.rules[0].decls.len(), 2);

        // Mode::Compile (0) remains NitroUI default: both rules compiled, 0 warnings.
        let nitro = answer(
            &write_request(Mode::Compile, &files),
            &mut nowhere,
            &mut unread,
            &mut |_| None,
        );
        let (nitro_header, _) = split_response(&nitro).unwrap();
        assert!(
            nitro_header.starts_with("{\"ok\":true,\"rules\":2,"),
            "{nitro_header}"
        );
        assert!(nitro_header.contains("\"warnings\":[]"), "{nitro_header}");
    }
}
