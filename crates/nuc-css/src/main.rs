//! `nuc-css`: compiles `.css` files, in cascade order, to the binary stylesheet nucss's
//! engine loads (postcard of `css_schema::StyleSheet`).
//!
//! ```text
//! nuc-css app.css [more.css …] -o app.css.bin      the binary stylesheet
//! nuc-css app.css [more.css …] --ts app.css.gen.ts  a TS module exporting it, for registerStyles
//! nuc-css app.css --check                          only report mistakes
//! ```
//!
//! `@import "other.css"` takes a file in before its importer's rules: a path against the importing file's, or,
//! when there is no such file, a file of a package (`@import "@nucss/nitro-ui/base.css"`: the nearest
//! `node_modules/@nucss/nitro-ui/base.css` going up from the importing file). The bundler plugin
//! (`packages/nitro-ui/bundler`) resolves a package through its `exports` instead.
//!
//! Every mistake of every file is reported at once, rustc-style; the exit code is 1 if any.
//! What compiles but selects or does nothing in nucss (`::before`, a property the engine
//! doesn't apply yet) is a warning on stderr, `file:line:column: warning: …`; it doesn't fail
//! the build.

use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

/// `a/./b/../c` → `a/c`, without asking the file system (a name must stay what the author wrote from).
fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Where the file an `@import` in `importer` names is: a leading `/` resolves from `root_dir`
/// (the first stylesheet's directory), otherwise beside the importer, else in a `node_modules`
/// above it. Any `?query` or `#fragment` is stripped.
fn locate(root_dir: &Path, importer: &str, url: &str) -> Option<String> {
    let url = url.split(['?', '#']).next().unwrap_or(url);
    if url.starts_with('/') {
        let mut parts = Vec::new();
        for p in url.split('/') {
            match p {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                p => parts.push(p),
            }
        }
        let mut resolved = root_dir.to_path_buf();
        for p in parts {
            resolved.push(p);
        }
        return Some(tidy(&resolved).to_string_lossy().into_owned());
    }
    let dir = Path::new(importer).parent().unwrap_or(Path::new(""));
    let beside = tidy(&dir.join(url));
    let package = !url.starts_with('.');
    if package && !beside.is_file() {
        let start = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
        for up in start.ancestors() {
            let found = up.join("node_modules").join(url);
            if found.is_file() {
                return Some(found.to_string_lossy().into_owned());
            }
        }
    }
    Some(beside.to_string_lossy().into_owned())
}

fn main() -> ExitCode {
    let mut inputs = Vec::new();
    let mut bin = None;
    let mut ts = None;
    let mut check = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-o" => bin = args.next(),
            "--ts" => ts = args.next(),
            "--check" => check = true,
            "-h" | "--help" => {
                eprintln!("usage: nuc-css <file.css>... (-o <out.bin> | --ts <out.ts> | --check)");
                return ExitCode::SUCCESS;
            }
            _ => inputs.push(a),
        }
    }
    if inputs.is_empty() || (bin.is_none() && ts.is_none() && !check) {
        eprintln!("usage: nuc-css <file.css>... (-o <out.bin> | --ts <out.ts> | --check)");
        return ExitCode::from(2);
    }
    let mut texts = Vec::new();
    for path in &inputs {
        match std::fs::read_to_string(path) {
            Ok(t) => texts.push(t),
            Err(e) => {
                eprintln!("error: can't read {path}: {e}");
                return ExitCode::from(2);
            }
        }
    }
    let sources: Vec<(&str, &str)> = inputs
        .iter()
        .map(String::as_str)
        .zip(texts.iter().map(String::as_str))
        .collect();
    // The text of every imported file, to print a message's source line.
    let mut imported: Vec<(String, String)> = Vec::new();
    let mut load = |_root: usize, name: &str| {
        let text = std::fs::read_to_string(name).map_err(|e| e.to_string())?;
        imported.push((name.to_owned(), text.clone()));
        Ok(text)
    };
    let root_dir = Path::new(&inputs[0])
        .parent()
        .unwrap_or(Path::new(""))
        .to_path_buf();
    let mut locate_from_root = |importer: &str, url: &str| locate(&root_dir, importer, url);
    let compiled = css_compiler::compile_locating(&sources, &mut locate_from_root, &mut load);
    let text_of = |file: &str| {
        sources
            .iter()
            .map(|(n, t)| (*n, *t))
            .chain(imported.iter().map(|(n, t)| (n.as_str(), t.as_str())))
            .find(|(n, _)| *n == file)
            .map_or("", |(_, t)| t)
    };
    let mut compiled = match compiled {
        Ok(c) => c,
        Err(errors) => {
            for e in &errors {
                eprintln!("{}", e.render(text_of(&e.file)));
            }
            eprintln!("{} mistake(s)", errors.len());
            return ExitCode::from(1);
        }
    };
    // What compiles and selects or does nothing here: reported, the build goes on.
    for w in &compiled.warnings {
        eprintln!("{}", w.render(text_of(&w.file)));
    }
    // The sizes of the images, from their files (`url()` names them against the stylesheet).
    css_compiler::size_images(&mut compiled.sheet, &compiled.images, &mut |name| std::fs::read(name).ok());
    let bytes = match postcard::to_allocvec(&compiled.sheet) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: can't encode the stylesheet: {e}");
            return ExitCode::from(2);
        }
    };
    let rules = compiled.sheet.rules.len();
    if let Some(path) = bin
        && let Err(e) = std::fs::write(&path, &bytes)
    {
        eprintln!("error: can't write {path}: {e}");
        return ExitCode::from(2);
    }
    if let Some(path) = ts {
        let list = bytes
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let module = format!(
            "// Generated by nuc-css from {}. Do not edit.\n\
             export default new Uint8Array([{list}])\n",
            inputs.join(", ")
        );
        if let Err(e) = std::fs::write(&path, module) {
            eprintln!("error: can't write {path}: {e}");
            return ExitCode::from(2);
        }
    }
    let warnings = match compiled.warnings.len() {
        0 => String::new(),
        n => format!(", {n} warning(s)"),
    };
    eprintln!("{rules} rules, {} bytes{warnings}", bytes.len());
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locate_resolves_absolute_from_root_and_strips_query_fragment() {
        let root = Path::new("src");
        assert_eq!(
            locate(root, "src/sub/b.css", "/x.css?v=2#frag").as_deref(),
            Some("src/x.css")
        );
        assert_eq!(
            locate(root, "src/sub/b.css", "./a.css?v=1").as_deref(),
            Some("src/sub/a.css")
        );
        assert_eq!(
            locate(root, "src/sub/b.css", "///x.css").as_deref(),
            Some("src/x.css")
        );
        assert_eq!(locate(root, "src/sub/b.css", "/../up.css"), None);
    }
}
