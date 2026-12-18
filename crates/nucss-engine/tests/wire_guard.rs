//! Guard of the compiled stylesheet's bytes and of every number the painters switch on.
//!
//! The Swift and Kotlin painters decode the engine's value buffer by number, and the engine loads the compiled
//! stylesheet as postcard bytes: a type removed from inside an enum of the sheet, or a renumbered code, changes them
//! silently. This test compiles the gallery's whole stylesheet (`packages/nitro-ui/base.css` and every
//! `bench/src/gallery/css/*.css`, in file name order, as the gallery screen imports them) and the CSS of every
//! scenario of the Chrome harness (`tests/wire/chrome-scenarios.css.txt`, a fixed corpus), and lists for each: the
//! length and FNV-1a hash of the postcard bytes, and every warning and error the compiler gives. It then lists the
//! codes and names of the code enums the sheet and the value buffer carry, the component ids and the style sets
//! painting reads.
//!
//! The report must equal `tests/wire/golden.txt`, taken when the guard was written. The golden file changes only together with
//! a deliberate change of the format, named where it is made. `WIRE_GUARD_WRITE=1` rewrites it; on a mismatch the
//! report is also written to `target/wire-guard/report.txt` and the gallery's bytes to `target/wire-guard/example.bin`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn line(e: &css_compiler::CssError) -> String {
    let help = e
        .help
        .as_deref()
        .map(|h| format!(" [help: {h}]"))
        .unwrap_or_default();
    format!(
        "{}:{}:{} ({}+{}): {}{}",
        e.file, e.line, e.column, e.offset, e.len, e.message, help
    )
}

/// Compiles one stylesheet and writes its entry; returns the bytes.
fn sheet(out: &mut String, name: &str, sources: &[(&str, &str)]) -> Option<Vec<u8>> {
    match css_compiler::compile(sources) {
        Ok(mut c) => {
            // The images' sizes, from their files (names from the repository's root), as a build reads them.
            let root = root();
            css_compiler::size_images(&mut c.sheet, &c.images, &mut |n| std::fs::read(root.join(n)).ok());
            let bytes = postcard::to_allocvec(&c.sheet).expect("the sheet encodes");
            writeln!(
                out,
                "sheet {name}: {} rules, {} bytes, fnv {:016x}",
                c.sheet.rules.len(),
                bytes.len(),
                fnv1a(&bytes)
            )
            .unwrap();
            for w in &c.warnings {
                writeln!(out, "  warning {}", line(&w.0)).unwrap();
            }
            Some(bytes)
        }
        Err(errors) => {
            writeln!(out, "sheet {name}: error").unwrap();
            for e in &errors {
                writeln!(out, "  error {}", line(e)).unwrap();
            }
            None
        }
    }
}

macro_rules! codes {
    ($out:expr, $($t:ident),+ $(,)?) => {
        $(
            {
                use css_schema::*;
                let mut s = String::new();
                for v in $t::ALL {
                    write!(s, " {}={}", v.code(), v.name().unwrap_or("?")).unwrap();
                }
                writeln!($out, "codes {}:{}", stringify!($t), s).unwrap();
            }
        )+
    };
}

fn report() -> (String, Vec<u8>) {
    let root = root();
    let mut out = String::new();

    // The gallery's stylesheet: base.css, then bench/src/gallery/css in file name order.
    let mut files = vec!["packages/nitro-ui/base.css".to_string()];
    let mut css: Vec<String> = std::fs::read_dir(root.join("bench/src/gallery/css"))
        .expect("bench/src/gallery/css")
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".css"))
        .map(|n| format!("bench/src/gallery/css/{n}"))
        .collect();
    css.sort();
    files.extend(css);
    let texts: Vec<String> = files
        .iter()
        .map(|f| std::fs::read_to_string(root.join(f)).unwrap())
        .collect();
    let sources: Vec<(&str, &str)> = files
        .iter()
        .map(String::as_str)
        .zip(texts.iter().map(String::as_str))
        .collect();
    let example = sheet(&mut out, "example", &sources).expect("the gallery's stylesheet compiles");

    // The Chrome harness's scenarios, one sheet each, as conformance/css/engine.ts compiles them.
    let corpus = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wire/chrome-scenarios.css.txt"),
    )
    .unwrap();
    let mut count = 0;
    for section in corpus.split("\n=== ").skip(1) {
        let (name, text) = section.split_once('\n').unwrap_or((section, ""));
        let file = format!(
            "{}.css",
            name.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
        );
        sheet(&mut out, name, &[(&file, text)]);
        count += 1;
    }
    assert_eq!(count, 193, "the corpus has the 193 scenarios of 34abfe3");

    // The codes the sheet and the painters' value buffer carry.
    codes!(
        out,
        StyleProp,
        Display,
        Position,
        BoxSizing,
        FlexDirection,
        FlexWrap,
        AlignItems,
        AlignSelf,
        AlignContent,
        Overflow,
        GridAutoFlow,
        LengthUnit,
        TextAlign,
        ColorRole,
        TextStyle,
        FontStyle,
        TextDecorationStyle,
        OverflowWrap,
        WordBreak,
        Hyphens,
        TextTransform,
        CornerShape,
        FontGeneric,
        SnapAlign,
        TransformBox,
        ContainerType,
        SchemeAllow,
        CssWide,
        Appearance,
        EnvVar,
        Visibility,
        PointerEvents,
        UserSelect,
        OverscrollBehavior,
        LineStyle,
        BlendMode,
        BackfaceVisibility,
        TransformStyle,
        ObjectFit,
        TextWrapMode,
        WhiteSpaceCollapse,
        TextWrapStyle,
        TextOverflow,
        TextUnderlinePosition,
        FontVariantCaps,
        FontVariantPosition,
        FontOpticalSizing,
        FontKerning,
        VerticalAlign,
        Cursor,
        Material,
        Direction,
        ColorSpace,
        HueMethod,
        BgRepeat,
        BgBox,
        BgAttachment,
        MaskMode,
        MaskComposite,
        GeometryBox,
        AnimationDirection,
        FillMode,
        PlayState,
        Composition,
        TimelineAxis,
        Scroller,
        RangeName,
        SyntaxType,
        SyntaxMultiplier,
        Orientation,
        ColorScheme,
        ViewScheme,
        SchemeSetting,
        StylePart,
        Pointer,
        Hover,
        Contrast,
        Platform,
    );

    // The component ids a compiled sheet carries (type selectors, the engine's element kinds, parts),
    // and the style sets css-paint takes for each kind, by style code.
    use css_schema::catalog::{component as c, styles as st};
    for (name, id) in [
        ("SCREEN", c::SCREEN),
        ("BOX", c::BOX),
        ("ROW", c::ROW),
        ("COLUMN", c::COLUMN),
        ("SCROLL", c::SCROLL),
        ("LIST", c::LIST),
        ("TEXT", c::TEXT),
        ("IMAGE", c::IMAGE),
        ("ICON", c::ICON),
        ("BUTTON", c::BUTTON),
        ("TEXT_FIELD", c::TEXT_FIELD),
        ("TOGGLE", c::TOGGLE),
        ("PROGRESS", c::PROGRESS),
        ("DIVIDER", c::DIVIDER),
        ("SPACER", c::SPACER),
        ("TOOLBAR_ITEM", c::TOOLBAR_ITEM),
        ("SWIPE_ACTIONS", c::SWIPE_ACTIONS),
        ("SWIPE_ACTION", c::SWIPE_ACTION),
        ("HTML", c::HTML),
        ("SPAN", c::SPAN),
        ("SEGMENTED", c::SEGMENTED),
        ("SLIDER", c::SLIDER),
        ("STEPPER", c::STEPPER),
        ("PICKER", c::PICKER),
        ("DATE_PICKER", c::DATE_PICKER),
        ("OPTION", c::OPTION),
        ("PAN", c::PAN),
        ("PINCH", c::PINCH),
        ("ROTATE", c::ROTATE),
        ("TAP", c::TAP),
        ("LONG_PRESS", c::LONG_PRESS),
    ] {
        writeln!(out, "component {name} {}.{}", id.catalog, id.index).unwrap();
    }
    for (name, set) in [
        ("TEXT", st::TEXT),
        ("TEXT_FIELD", st::TEXT_FIELD),
        ("IMAGE", st::IMAGE),
        ("BOX", st::BOX),
        ("SCROLL", st::SCROLL),
        ("TEXT_FIELD_CUSTOM", st::TEXT_FIELD_CUSTOM),
    ] {
        let codes: Vec<String> = set.iter().map(|s| s.code().to_string()).collect();
        writeln!(out, "styles {name} {}", codes.join(",")).unwrap();
    }
    (out, example)
}

#[test]
fn compiled_sheets_and_codes_are_unchanged() {
    let (report, example) = report();
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wire/golden.txt");
    if std::env::var_os("WIRE_GUARD_WRITE").is_some() {
        std::fs::write(&golden, &report).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&golden).expect("tests/wire/golden.txt");
    if report != want {
        let dir = root().join("target/wire-guard");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("report.txt"), &report).unwrap();
        std::fs::write(dir.join("example.bin"), &example).unwrap();
        let first = report.lines().zip(want.lines()).position(|(a, b)| a != b);
        panic!(
            "the compiled sheets or the codes changed (report in target/wire-guard/report.txt); first different line: {:?}",
            first.map(|i| (report.lines().nth(i), want.lines().nth(i)))
        );
    }
}
