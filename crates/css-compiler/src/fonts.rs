//! `@font-face`: the font files of an app, by the family name CSS uses.

mod size_adjust;

use crate::compile::{Ctx, RawDecl};
use crate::error::{CssError, Problem, did_you_mean};
use crate::value::{self, T, Tok};

/// One entry of a face's `src` that can be tried when the app runs.
#[derive(Clone, Debug, PartialEq)]
pub enum FontSource {
    /// A TrueType or OpenType file: `url()` resolved against the stylesheet's own directory, so it
    /// is relative to whatever the stylesheet's name is relative to.
    File(String),
    /// `local()`: a font the platform has, by its full or PostScript name.
    Local(String),
}

/// The `font-style` a face is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FaceStyle {
    Normal,
    Italic,
    /// `oblique <angle> <angle>?`, degrees, lowest first (`oblique` alone is 14deg).
    Oblique(f32, f32),
}

/// One `@font-face` rule: its sources and the family, weights and style it is used for.
#[derive(Clone, Debug, PartialEq)]
pub struct FontFaceDecl {
    /// The name `font-family` uses.
    pub family: String,
    /// The `src` list in its order, without the entries nothing here loads (another format, a
    /// remote URL): the first one the platform loads is the face (CSS Fonts 4 §4.3).
    pub sources: Vec<FontSource>,
    /// The weights the face covers, 1–1000: one weight twice, or the range of a variable font.
    pub weight: (u16, u16),
    pub style: FaceStyle,
    /// The widths it covers, percentages; its feature and variation settings.
    pub stretch: (f32, f32),
    pub features: Vec<([u8; 4], f32)>,
    pub variations: Vec<([u8; 4], f32)>,
    /// The stylesheet that declares it and where its first file's `url()` is (its `src` value when
    /// it names no file), for a mistake about the file; the place as a line and a column, 1-based.
    pub file: String,
    pub offset: usize,
    pub len: usize,
    pub line: usize,
    pub column: usize,
}

impl FontFaceDecl {
    /// The first font file of the sources.
    pub fn path(&self) -> Option<&str> {
        self.sources.iter().find_map(|s| match s {
            FontSource::File(p) => Some(p.as_str()),
            FontSource::Local(_) => None,
        })
    }

    /// A mistake about the font file (it is missing, it isn't a font), at its `url()` in
    /// `text`, the stylesheet's source.
    pub fn error(&self, text: &str, message: String, help: Option<String>) -> CssError {
        CssError::at(&self.file, text, self.offset, self.len, message).help(help)
    }
}

/// An `@font-face` block as read.
#[derive(Clone, Debug)]
pub(crate) struct RawFace<'t> {
    pub unreachable: bool,
    pub conditional: bool,
    pub file: usize,
    /// Where `@font-face` starts.
    pub at: usize,
    pub decls: Vec<RawDecl<'t>>,
}

const DESCRIPTORS: [&str; 9] = [
    "font-family",
    "src",
    "font-weight",
    "font-style",
    "font-display",
    "font-stretch",
    "font-width",
    "font-feature-settings",
    "font-variation-settings",
];

/// Descriptors CSS has that change nothing here: the face is used with its own metrics, for every
/// character it has glyphs for, as its default instance.
const UNAPPLIED: [&str; 11] = [
    "unicode-range",
    "size-adjust",
    "ascent-override",
    "descent-override",
    "line-gap-override",
    "font-named-instance",
    "font-language-override",
    "subscript-position-override",
    "subscript-size-override",
    "superscript-position-override",
    "superscript-size-override",
];

/// A family name of `@font-face`: a string, or identifiers.
fn family(ts: &[T]) -> Result<String, Problem> {
    match ts {
        [
            T {
                tok: Tok::Str(s), ..
            },
        ] if !s.trim().is_empty() => Ok(s.trim().to_owned()),
        [first, ..] if ts.iter().all(|t| t.ident().is_some()) => {
            let name = ts.iter().filter_map(T::ident).collect::<Vec<_>>().join(" ");
            if generic(&name).is_some() {
                return Err(first
                    .problem(format!("`{name}` is a generic family"))
                    .help("give the font a name of its own: `font-family: \"Inter\"`"));
            }
            Ok(name)
        }
        [first, ..] => Err(first
            .problem("`font-family` of `@font-face` takes one name")
            .help("write `font-family: \"Inter\";`")),
        [] => Err(Problem::new(0, 1, "`font-family` needs a name")),
    }
}

/// A generic family by its CSS name.
pub(crate) fn generic(name: &str) -> Option<css_schema::FontGeneric> {
    css_schema::FontGeneric::from_name(&name.to_ascii_lowercase())
}

/// One weight of a face: 1 to 1000, `normal` or `bold`.
fn weight(t: &T) -> Result<u16, Problem> {
    match &t.tok {
        Tok::Number(n) if (1.0..=1000.0).contains(n) && n.fract() == 0.0 => Ok(*n as u16),
        Tok::Ident(i) if i == "normal" => Ok(400),
        Tok::Ident(i) if i == "bold" => Ok(700),
        _ => Err(t.problem("a face's weight is a whole number from 1 to 1000, `normal` or `bold`")),
    }
}

/// `dir/of/sheet.css` and `fonts/x.ttf` → `dir/of/fonts/x.ttf`, with `.` and `..` folded.
pub(crate) fn resolve(sheet: &str, url: &str) -> Option<String> {
    let mut parts: Vec<&str> = sheet.split('/').collect();
    parts.pop();
    for p in url.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// The name of `local()`: a string, or identifiers.
fn local_name(args: &[Vec<T>]) -> Option<String> {
    match args {
        [one] => match one.as_slice() {
            [
                T {
                    tok: Tok::Str(s), ..
                },
            ] if !s.trim().is_empty() => Some(s.trim().to_owned()),
            ts if !ts.is_empty() && ts.iter().all(|t| t.ident().is_some()) => {
                Some(ts.iter().filter_map(T::ident).collect::<Vec<_>>().join(" "))
            }
            _ => None,
        },
        _ => None,
    }
}

/// The formats of `format()` a platform loads from a `.ttf` or `.otf` file.
fn loadable_format(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "truetype" | "opentype" | "truetype-variations" | "opentype-variations"
    )
}

/// The `format()` of a `src` entry's tail (what follows its `url()`): `Ok(None)` when it has none.
fn format_of(tail: &[T]) -> Result<Option<String>, Problem> {
    let mut format = None;
    for t in tail {
        match &t.tok {
            Tok::Func(name, args) if name == "format" => match args.as_slice() {
                [one] => match one.as_slice() {
                    [
                        T {
                            tok: Tok::Str(s), ..
                        },
                    ] => format = Some(s.clone()),
                    [f] if f.ident().is_some() => format = f.ident().map(str::to_owned),
                    _ => return Err(t.problem("`format()` takes one format: `format(\"truetype\")`")),
                },
                _ => return Err(t.problem("`format()` takes one format: `format(\"truetype\")`")),
            },
            // What the font uses (`tech(variations)`): read, not looked at.
            Tok::Func(name, _) if name == "tech" => {}
            _ => {
                return Err(t
                    .problem("after `url()` a source takes `format()` and `tech()`")
                    .help("write `src: url(\"fonts/Inter.ttf\") format(\"truetype\");`"));
            }
        }
    }
    Ok(format)
}

struct Sources {
    list: Vec<FontSource>,
    place: Option<(usize, usize)>,
    skipped: Option<Problem>,
}

/// Retain the first unsupported source for one diagnostic, even if a later source works.
fn sources(ts: &[T], sheet: &str, fabric: bool) -> Result<Sources, Problem> {
    let mut refused: Option<Problem> = None;
    let mut out: Vec<FontSource> = Vec::new();
    let mut place = None;
    for part in ts.split(|t| t.tok == Tok::Comma) {
        let Some(first) = part.first() else { continue };
        let url = match &first.tok {
            Tok::Func(name, args) if name == "url" => match args.as_slice() {
                [one] => match one.as_slice() {
                    [
                        T {
                            tok: Tok::Str(s), ..
                        },
                    ] => s.clone(),
                    _ => return Err(first.problem("`url()` takes one path")),
                },
                _ => return Err(first.problem("`url()` takes one path")),
            },
            Tok::Func(name, args) if name == "local" => {
                let Some(name) = local_name(args) else {
                    return Err(first
                        .problem("`local()` takes a font's name")
                        .help("write `src: local(\"Helvetica Neue Bold\"), url(\"fonts/Brand.ttf\");`"));
                };
                if part.len() > 1 {
                    return Err(part[1].problem("`local()` takes nothing after it"));
                }
                if fabric {
                    refused.get_or_insert(first.problem("`local()` in a Fabric font source isn't supported yet")
                        .help("use the linked font's family directly or supply a local TTF or OTF file"));
                } else {
                    out.push(FontSource::Local(name));
                }
                continue;
            }
            _ => {
                return Err(first
                    .problem("`src` takes `url(\"…\")` and `local(\"…\")`")
                    .help("write `src: url(\"fonts/Inter.ttf\");`"));
            }
        };
        let format = format_of(&part[1..])?;
        // Every URL is CSS; a font here is a file of the app, next to the stylesheet.
        if url.contains("://") || url.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("data:")) || url.starts_with('/') {
            refused.get_or_insert(
                first
                    .problem("a font in a `data:` URL, from another site or at an absolute path isn't supported yet: a font is a file of the app")
                    .help("put the file next to the stylesheet and write a relative path: `url(\"fonts/Inter.ttf\")`"),
            );
            continue;
        }
        if let Some(f) = format.as_deref().filter(|f| !loadable_format(f)) {
            refused.get_or_insert(
                first
                    .problem(format!("`format(\"{f}\")` fonts aren't supported yet"))
                    .help("neither iOS nor Android loads them from an app's files: give the `.ttf` or `.otf` file"),
            );
            continue;
        }
        let ext = url
            .rsplit('.')
            .next()
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        match ext.as_str() {
            "ttf" | "otf" => {}
            "woff" | "woff2" => {
                refused.get_or_insert(
                    first
                        .problem(format!("`.{ext}` fonts aren't supported yet"))
                        .help("neither iOS nor Android loads them from an app's files: give the `.ttf` or `.otf` file"),
                );
                continue;
            }
            _ => {
                refused.get_or_insert(
                    first
                        .problem("a font file other than `.ttf` or `.otf` isn't supported yet")
                        .help("TrueType and OpenType are what every platform loads"),
                );
                continue;
            }
        }
        match resolve(sheet, &url) {
            Some(path) => {
                place.get_or_insert((first.at, first.len));
                out.push(FontSource::File(path));
            }
            None => {
                refused.get_or_insert(first.problem("a font outside the app (a path that leaves it) isn't supported yet"));
            }
        }
    }
    if out.is_empty() && refused.is_none() {
        return Err(Problem::new(0, 1, "`src` needs a `url()` or a `local()`"));
    }
    Ok(Sources {
        list: out,
        place,
        skipped: refused,
    })
}

/// Validate the original spelling: a unicode range combines several CSS tokens.
fn unicode_ranges(text: &str) -> Result<(), Problem> {
    let mut input = cssparser::Parser::new(text);
    loop {
        if cssparser::UnicodeRange::parse(&mut input).is_err() {
            break;
        }
        if input.is_exhausted() {
            return Ok(());
        }
        if input.expect_comma().is_err() {
            break;
        }
    }
    Err(Problem::new(0, text.len().max(1),
        "`unicode-range` needs a comma-separated list of ranges such as `U+0-7F, U+4??`"))
}

/// The faces of the `@font-face` rules read, with their mistakes.
pub(crate) fn faces(raw: &[RawFace<'_>], ctx: &mut Ctx<'_>) -> Vec<FontFaceDecl> {
    let mut out: Vec<FontFaceDecl> = Vec::new();
    let fabric = ctx.profile.is_rn();
    for face in raw {
        let (mut name, mut src, mut weights, mut style) = (None, None, (400u16, 400u16), FaceStyle::Normal);
        let (mut stretch, mut features, mut variations) =
            ((100.0f32, 100.0f32), Vec::new(), Vec::new());
        let mut ok = true;
        for d in &face.decls {
            let lower = d.name.to_ascii_lowercase();
            let ts = match value::tokens(&d.value) {
                Ok(ts) => ts,
                Err(p) => {
                    ctx.problem(face.file, d.value_at, p);
                    ok = false;
                    continue;
                }
            };
            let result: Result<(), Problem> = match lower.as_str() {
                "font-family" => family(&ts).map(|n| name = Some(n)),
                "src" => sources(&ts, ctx.names[face.file], fabric).map(
                    |Sources {
                         list,
                         place,
                         skipped,
                     }| {
                        if let Some(p) = skipped {
                            let reason = if list.is_empty() {
                                "this `@font-face` has no effect"
                            } else {
                                "skipping a font source"
                            };
                            ctx.warn(
                                face.file,
                                d.value_at + p.offset,
                                p.len,
                                format!("{reason}: {}", p.message),
                                p.help,
                            );
                        }
                        let (at, len) = place.unwrap_or((0, d.value.len().max(1)));
                        src = Some((list, d.value_at + at, len));
                    },
                ),
                "font-weight" => match ts.as_slice() {
                    [w] => weight(w).map(|w| weights = (w, w)),
                    // A reversed range is the same range (CSS Fonts 4 §4.5).
                    [a, b] => weight(a).and_then(|a| {
                        let b = weight(b)?;
                        weights = (a.min(b), a.max(b));
                        Ok(())
                    }),
                    _ => Err(Problem::new(
                        0,
                        d.value.len().max(1),
                        "`font-weight` of a face is one weight, or the two ends of a variable font's range: `100 900`",
                    )),
                },
                "font-style" => match ts.as_slice() {
                    [t] if t.ident() == Some("normal") => {
                        style = FaceStyle::Normal;
                        Ok(())
                    }
                    [t] if t.ident() == Some("italic") => {
                        style = FaceStyle::Italic;
                        Ok(())
                    }
                    // `oblique [<angle> <angle>?]`, -90deg to 90deg; alone it is 14deg (CSS Fonts 4 §2.4).
                    [t, angles @ ..] if t.ident() == Some("oblique") && angles.len() <= 2 => {
                        oblique(angles).map(|a| {
                            style = match a.as_slice() {
                                [one] => FaceStyle::Oblique(*one, *one),
                                [a, b] => FaceStyle::Oblique(a.min(*b), a.max(*b)),
                                _ => FaceStyle::Oblique(14.0, 14.0),
                            };
                        })
                    }
                    _ => Err(Problem::new(
                        0,
                        d.value.len().max(1),
                        "`font-style` of a face is `normal`, `italic` or `oblique` with its angles",
                    )),
                },
                "font-display" if fabric => match ts.as_slice() {
                    [t] if t.ident().is_some_and(|id| ["auto", "block", "swap", "fallback", "optional"]
                        .iter().any(|key| id.eq_ignore_ascii_case(key))) => Ok(()),
                    _ => Err(Problem::new(0, d.value.len().max(1),
                        "`font-display` takes `auto`, `block`, `swap`, `fallback` or `optional`")),
                },
                "size-adjust" if fabric && !size_adjust::valid(d.value, &ts) => Err(Problem::new(
                    0,
                    d.value.len().max(1),
                    "`size-adjust` takes a non-negative percentage such as `105%`",
                )),
                // How a browser shows text while a font loads: an app's fonts are in the app.
                "font-display" => Ok(()),
                // CSS that changes nothing here: the face is kept and used as it is.
                name if UNAPPLIED.contains(&name) => {
                    if fabric
                        && name == "unicode-range"
                        && let Err(p) = unicode_ranges(&d.value)
                    {
                        ctx.problem(face.file, d.value_at, p);
                        ok = false;
                        continue;
                    }
                    let why = if name == "unicode-range" {
                        "the face covers every character it has glyphs for"
                    } else {
                        "the face is used as the file has it"
                    };
                    ctx.warn(
                        face.file,
                        d.name_at,
                        d.name.len(),
                        format!("`{}` has no effect: it isn't supported yet, {why}", d.name),
                        None,
                    );
                    Ok(())
                }
                // The widths the face covers: one, or a variable font's range.
                "font-stretch" | "font-width" => match ts.as_slice() {
                    [w] => crate::grammar::font::width(w).map(|w| stretch = (w, w)),
                    [a, b] => crate::grammar::font::width(a).and_then(|a| {
                        let b = crate::grammar::font::width(b)?;
                        stretch = (a.min(b), a.max(b));
                        Ok(())
                    }),
                    _ => Err(Problem::new(
                        0,
                        d.value.len().max(1),
                        "`font-stretch` of a face is one width, or a variable font's range: `75% 125%`",
                    )),
                },
                "font-feature-settings" => {
                    crate::grammar::font::settings(&ts, false).map(|s| features = s)
                }
                "font-variation-settings" => {
                    crate::grammar::font::settings(&ts, true).map(|s| variations = s)
                }
                _ => {
                    ctx.err(
                        face.file,
                        d.name_at,
                        d.name.len(),
                        format!("`{}` is not a descriptor of `@font-face` nucss takes", d.name),
                        did_you_mean(&lower, DESCRIPTORS.iter().chain(UNAPPLIED.iter()).copied()).or_else(|| {
                            Some("`@font-face` takes `font-family`, `src`, `font-weight`, `font-style`, `font-stretch`, `font-feature-settings` and `font-variation-settings`".into())
                        }),
                    );
                    ok = false;
                    continue;
                }
            };
            if let Err(p) = result {
                ctx.problem(face.file, d.value_at, p);
                ok = false;
            }
        }
        for (missing, what) in [(name.is_none(), "font-family"), (src.is_none(), "src")] {
            if missing && ok {
                ctx.err(
                    face.file,
                    face.at,
                    "@font-face".len(),
                    format!("`@font-face` needs `{what}`"),
                    Some(
                        "`@font-face { font-family: \"Inter\"; src: url(\"fonts/Inter.ttf\"); }`"
                            .into(),
                    ),
                );
                ok = false;
            }
        }
        let (Some(family), Some((sources, offset, len)), true) = (name, src, ok) else {
            continue;
        };
        if sources.is_empty() {
            continue;
        }
        if fabric && face.conditional {
            ctx.warn(
                face.file,
                face.at,
                "@font-face".len(),
                "a font face under a condition isn't supported yet".into(),
                Some("move the face out of the condition".into()),
            );
            continue;
        }
        if fabric
            && (!matches!(weights, (400, 400) | (700, 700))
                || matches!(style, FaceStyle::Oblique(..))
                || stretch != (100., 100.)
                || !features.is_empty()
                || !variations.is_empty())
        {
            ctx.warn(face.file, face.at, "@font-face".len(),
                "this `@font-face` has no effect: Fabric takes static regular and bold faces (400 and 700), normal or italic".into(),
                Some("use a static TTF or OTF without width, feature or variation overrides".into()));
            continue;
        }
        // The same face twice is the later one, as a later rule wins in CSS.
        out.retain(|f| {
            let same_family = if fabric {
                f.family.eq_ignore_ascii_case(&family)
            } else {
                f.family == family
            };
            !(same_family && f.weight == weights && f.style == style && f.stretch == stretch)
        });
        let (line, column) = ctx.line_col(face.file, offset);
        out.push(FontFaceDecl {
            family,
            sources,
            weight: weights,
            style,
            stretch,
            features,
            variations,
            file: ctx.names[face.file].to_owned(),
            offset,
            len,
            line,
            column,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_resolve_against_the_stylesheet() {
        assert_eq!(
            resolve("src/app.css", "fonts/Inter.ttf").as_deref(),
            Some("src/fonts/Inter.ttf")
        );
        assert_eq!(
            resolve("src/styles/app.css", "../fonts/./Inter.ttf").as_deref(),
            Some("src/fonts/Inter.ttf")
        );
        assert_eq!(
            resolve("app.css", "Inter.ttf").as_deref(),
            Some("Inter.ttf")
        );
        assert_eq!(resolve("app.css", "../Inter.ttf"), None);
    }
}

/// The angles of `oblique <angle> <angle>?` in a face, degrees, each between -90deg and 90deg.
fn oblique(angles: &[T]) -> Result<Vec<f32>, Problem> {
    let mut out = Vec::new();
    for a in angles {
        let deg = crate::grammar::value::angle_deg(a)
            .map_err(|_| a.problem("an oblique face's slant is an angle: `oblique 10deg`"))?;
        if !(-90.0..=90.0).contains(&deg) {
            return Err(a.problem("an oblique slant is between -90deg and 90deg"));
        }
        out.push(deg);
    }
    Ok(out)
}
