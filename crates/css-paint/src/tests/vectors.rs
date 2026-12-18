//! `tests/vectors/style-values.txt`: style records as this crate writes them (`style:u16` and the value, the record
//! of [`encode`]), which the Swift and Kotlin painters' readers must read whole, and records their readers must
//! stop at.
//!
//! The painters' tests read the file (`packages/nitro-ui/ios/Paint/Tests/WireValuesTests.swift`,
//! `packages/nitro-ui/android/jvm-tests/.../WireValuesTests.kt`), so the engine's writer and the hosts' readers
//! can't drift apart unnoticed. The file is committed; this test fails when it differs from what the code produces.
//! `STYLE_VECTORS_WRITE=1` rewrites it.
//!
//! One record a line, fields separated by a space:
//!
//! ```text
//! value  <hex of the record> <style> <the value, Rust's Debug text>
//! reject <hex of the record> <why>
//! ```
//!
//! `value` records are, in order: one value of every tag ([`every_value`]); what [`compute_in_box`] gives for a
//! corpus of CSS (below), each distinct record once; values at the edges of what a reader takes. Each reads back with
//! [`decode`] as itself. `reject` records hold a tag, or a code inside a value, that this version doesn't know, or
//! a value past a reader's limits: [`decode`] stops at each with [`DecodeError::Unknown`], and a host's reader must
//! stop there too (its "unknown tag"): the value has no length, so nothing after it can be read.
//!
//! Every record here reads with [`read_style_value_prefix`] and writes back with [`write_style_value`] to the same
//! bytes; the `reject` records are the values a reader must skip, each with a style code it can arrive under.

use std::fmt::Write as _;
use std::path::PathBuf;

use super::*;

/// The CSS of the corpus: each line is one box (200 × 100 pt, laid out) with a text inside (an image when the part
/// starts with `image:`); `|` separates the box's declarations from the inner node's.
const CORPUS: &[&str] = &[
    "background-color: #0a84ff; opacity: 0.85 | color: rgb(255 255 255 / 0.6)",
    "background-color: var(--background); color: var(--label) | color: var(--secondary-label)",
    "background-color: color(display-p3 0 0.48 1) | color: color(display-p3 1 0.2 0.1 / 0.5)",
    "background-color: color-mix(in oklab, var(--accent) 15%, white) | color: color-mix(in srgb, red, blue)",
    "background-color: rgb(from var(--accent) r g b / calc(alpha * 0.5)) | color: oklch(from var(--label) calc(l + 0.1) c h)",
    "background-color: color-mix(in oklch longer hue, var(--accent), var(--separator)) | color: lab(50 120 -80)",
    "border: 1px solid var(--separator); border-radius: 12px | font-size: 17px; font-weight: 600",
    "border-width: 1px 2px 3px 4px; border-style: solid dashed dotted double; border-color: red green blue black \
     | font: 15px/1.4 ui-rounded",
    "border-radius: 10px / 5px; outline: 2px dashed var(--accent); outline-offset: 2px | text-align: center",
    "border-radius: 50%; border-top-left-radius: 20px 10px | line-clamp: 2; letter-spacing: 0.05em",
    "box-shadow: 0 1px 2px rgb(0 0 0 / 0.2), 0 4px 12px -2px var(--separator), inset 0 0 0 1px red \
     | text-shadow: 0 1px 1px currentcolor",
    "box-shadow: 2px 2px red | font-family: \"Avenir Next\", system-ui, serif",
    "background-image: linear-gradient(to bottom, var(--accent), transparent) | font-style: italic",
    "background-image: repeating-linear-gradient(45deg, red 0 10px, blue 10px 20px); background-size: 50px 50px \
     | text-decoration-line: underline",
    "background-image: radial-gradient(circle at 25% 25%, white, var(--accent) 80%) | text-transform: uppercase; font-size: var(--font-headline)",
    "background-image: conic-gradient(from 90deg in oklch, red, yellow, red) | white-space: nowrap",
    "background: linear-gradient(in display-p3, red, blue) padding-box, red; border: 4px solid transparent \
     | font-weight: bolder",
    "transform: translate(10px, 20%) rotate(45deg) scale(1.5) | font-variant-numeric: tabular-nums",
    "transform: perspective(800px) rotateY(180deg) translateZ(-20px); transform-origin: top left \
     | font-feature-settings: \"liga\" 0, \"tnum\"",
    "transform: matrix(1, 0.5, -0.5, 1, 10, 20) skew(10deg, 5deg); rotate: 1 1 0 30deg; scale: 2; translate: 5px \
     | font-variation-settings: \"wght\" 650",
    "transform: matrix3d(1,0,0,0, 0,1,0,0, 0,0,1,0, 10,20,30,1); perspective: 500px; perspective-origin: 25% 75% \
     | text-indent: 10%",
    "clip-path: circle(40% at 50% 50%) | color: hsl(210 100% 50%)",
    "clip-path: polygon(evenodd, 0 0, 100% 0, 50% 100%) | color: hwb(120 10% 20%)",
    "clip-path: inset(10px 20px round 8px) | color: currentcolor",
    "clip-path: path(\"M 0 0 L 100 0 C 10 20 30 40 50 60 Z\") | color: oklch(0.7 0.1 150)",
    "filter: blur(2px) brightness(1.2) contrast(0.5) grayscale(1) hue-rotate(90deg) invert(0.5) opacity(0.25) \
     saturate(2) sepia(0.75) | color: color(rec2020 0 1 0)",
    "filter: drop-shadow(0 2px 6px rgb(0 0 0 / 0.3)); backdrop-filter: blur(20px) saturate(1.8) \
     | color: color(a98-rgb 1 0 0)",
    "background-color: color(xyz-d50 0.2 0.3 0.4) | image: object-fit: cover; object-position: 4px 50%",
    "mask-image: linear-gradient(black, transparent) | color: color(prophoto-rgb 0.5 0.5 0.5)",
];

/// Values at the edges of what a reader takes, as bytes (each also a `reject` neighbour below): a mix six deep,
/// five shadows, a family of a generic kind this version doesn't know (read as unknown, the family skipped by a
/// host).
fn edge_values() -> Vec<(StyleProp, StyleValue)> {
    let mut mix = HostColor::Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    for _ in 0..6 {
        mix = HostColor::Mix(Arc::new(ColorMix {
            space: ColorSpace::Srgb,
            hue: HueMethod::Shorter,
            share: 0.5,
            alpha: 1.0,
            a: mix,
            b: HostColor::Role(ColorRole::Accent),
        }));
    }
    let shadow = Shadow {
        x: 0.0,
        y: 1.0,
        blur: 2.0,
        spread: 0.0,
        inset: false,
        color: ColorValue::Color(HostColor::Role(ColorRole::Label)),
    };
    vec![
        (StyleProp::BackgroundColor, StyleValue::from_color(mix)),
        (
            StyleProp::BoxShadow,
            StyleValue::Shadows(Arc::from(vec![shadow; 5])),
        ),
        (
            StyleProp::FontFamily,
            StyleValue::Families(Arc::from([
                Family::Generic(FontGeneric::from_code(200)),
                Family::Named("A".into()),
            ])),
        ),
    ]
}

/// Records a reader must stop at, and why: each value with its record's style code.
const REJECT: &[(&str, &str)] = &[
    ("2600c801020304", "unknown tag 200"),
    (
        "c2001701c2001700",
        "records: a part's records nested in a record of a part",
    ),
    (
        "3b000701090000000000000000",
        "transform: an unknown function",
    ),
    (
        "26000802ffff04000000ff01ff060000",
        "color set: an entry's color is not a color (tag 6)",
    ),
    (
        "2600080101ff04000000ff",
        "color set: no entry for every appearance",
    ),
    (
        "4c000b01000000000000803f000000400000000001060000",
        "shadow: its color is not a color (tag 6)",
    ),
    (
        "45000c09000000000000000000000000000000000000",
        "font-family: an unknown family kind",
    ),
    ("45000c0200010200", "font-family: an unknown family kind"),
    (
        "26000802ffff04000000ff01ff0801ffff04000000ff",
        "color set: an entry is a color set",
    ),
    (
        "620010010000000000000000000000c8420000c842000000000000000001010000010200000000000048420000c8420000484200000200cdcc4c3f04ffffffff0000803f63000000ff",
        "layers: a stop's color has an unknown tag",
    ),
    (
        "5f000e00000000003f0000803f0e00000000003f0000803f0e00000000003f0000803f0e00000000003f0000803f0e00000000003f0000803f0e00000000003f0000803f0e00000000003f0000803f0e00000000003f0000803f04000000ff050600050600050600050600050600050600050600050600",
        "a color nested deeper than a reader goes (a mix eight deep)",
    ),
    ("630016012a00008040", "filters: an unknown filter"),
    ("3b001101090000803f", "transform: an unknown 3D function"),
    (
        "620010010500000000000000000000c8420000c842000000000000000001010000010200000000000048420000c8420000484200000200cdcc4c3f04ffffffff0000803f04000000ff",
        "layers: an unknown image kind",
    ),
    (
        "610013000600070000b44200004842020000b4421a2f90421a2f90420000b442000048420000b442029643df410000b442000020411a2f9042000020410000484202000020419643df419643df41000020410000484200002041021a2f9042000020410000b4429643df410000b4420000484203",
        "clip-path: an unknown path command",
    ),
    ("710015010900000000", "lengths: an unknown length kind"),
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

/// The records of [`CORPUS`], each distinct one once, in the order they come.
fn corpus() -> Vec<(StyleProp, StyleValue)> {
    let mut out: Vec<(StyleProp, StyleValue)> = Vec::new();
    let paint = Paint {
        geom: geom(200.0, 100.0),
        images: &[],
    };
    for line in CORPUS {
        let (outer, inner) = line.split_once('|').expect("box | text");
        let decls = css(outer);
        let lens = lens_of(&decls, &css_values::Lens::rf(RF));
        let (styles, inherited) = compute_in_box(
            NodeKind::Box,
            &decls,
            &Inherited::root(RF),
            &env(lens),
            &paint,
        );
        let (kind, inner) = match inner.trim_start().strip_prefix("image:") {
            Some(rest) => (NodeKind::Image, rest),
            None => (NodeKind::Text, inner),
        };
        let text = css(inner);
        let text_lens = lens_of(&text, &lens);
        let (text_styles, _) = compute_in_box(kind, &text, &inherited, &env(text_lens), &paint);
        assert!(
            !styles.is_empty() && !text_styles.is_empty(),
            "{line}: nothing computed"
        );
        for r in styles.into_iter().chain(text_styles) {
            if !out.contains(&r) {
                out.push(r);
            }
        }
    }
    out
}

fn file() -> String {
    // Each of `every_value` with a style that takes it.
    let styles = [
        StyleProp::Color,
        StyleProp::Opacity,
        StyleProp::LineClamp,
        StyleProp::TextAlign,
        StyleProp::BackgroundColor,
        StyleProp::BorderTopColor,
        StyleProp::FontSize,
        StyleProp::Transform,
        StyleProp::Color,
        StyleProp::LineHeight,
        StyleProp::BorderTopLeftRadius,
        StyleProp::BoxShadow,
        StyleProp::TextShadow,
        StyleProp::FontFamily,
        StyleProp::Color,
        StyleProp::BackgroundColor,
        StyleProp::Color,
        StyleProp::BackgroundImage,
        StyleProp::Transform,
        StyleProp::TransformOrigin,
        StyleProp::ClipPath,
        StyleProp::FontVariationSettings,
        StyleProp::ObjectPosition,
        StyleProp::Filter,
        StyleProp::Placeholder,
        StyleProp::Runs,
        StyleProp::Runs,
    ];
    let every = every_value();
    assert_eq!(every.len(), styles.len());
    let mut values: Vec<(StyleProp, StyleValue)> = styles.into_iter().zip(every).collect();
    values.extend(corpus());
    values.extend(edge_values());
    let mut out = String::new();
    for (p, v) in &values {
        let record = encode(&[(*p, v.clone())]);
        assert_eq!(decode(&record), Ok(vec![(*p, v.clone())]), "{p:?} {v:?}");
        writeln!(out, "value {} {p:?} {v:?}", hex(&record)).unwrap();
    }
    for (h, why) in REJECT {
        let record = unhex(h);
        assert_eq!(
            decode(&record),
            Err(DecodeError::Unknown { offset: 2 }),
            "{why}: {h}"
        );
        writeln!(out, "reject {h} {why}").unwrap();
    }
    out
}

#[test]
fn the_corpus_carries_every_tag_from_css() {
    // The CSS alone, not only the hand-made values: what the engine really sends covers the rich tags. Not from CSS:
    // `Null` (0) only resets in a diff, the 2D `Transform` (7) is an older form the engine no longer writes (it
    // writes `Transform3`), and a `ColorSet` (8) is never made (`css-vars` picks `light-dark()` for the current
    // appearance); `every_value` carries them.
    let mut tags: Vec<u8> = corpus()
        .iter()
        .map(|(p, v)| encode(&[(*p, v.clone())])[2])
        .collect();
    tags.sort_unstable();
    tags.dedup();
    assert_eq!(
        tags,
        [
            1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22
        ],
        "tags the CSS corpus gives"
    );
}

#[test]
fn corpus_styles_are_strictly_sorted_with_no_duplicates() {
    let paint = Paint {
        geom: geom(200.0, 100.0),
        images: &[],
    };
    let check = |line: &str, label: &str, styles: &[(StyleProp, StyleValue)]| {
        assert!(
            styles.windows(2).all(|w| w[0].0.code() < w[1].0.code()),
            "{line} ({label}): styles not strictly sorted or have duplicate codes: {:?}",
            styles.iter().map(|(p, _)| (*p, p.code())).collect::<Vec<_>>()
        );
        assert!(
            styles.iter().all(|(_, v)| *v != StyleValue::Null),
            "{line} ({label}): unexpected Null in computed styles"
        );
    };
    for line in CORPUS {
        let (outer, inner) = line.split_once('|').expect("box | text");
        let decls = css(outer);
        let lens = lens_of(&decls, &css_values::Lens::rf(RF));
        let (before, _) = compute(NodeKind::Box, &decls, &Inherited::root(RF), &env(lens));
        check(line, "box before layout", &before);
        let (styles, inherited) = compute_in_box(
            NodeKind::Box,
            &decls,
            &Inherited::root(RF),
            &env(lens),
            &paint,
        );
        check(line, "box in box", &styles);
        let (kind, inner) = match inner.trim_start().strip_prefix("image:") {
            Some(rest) => (NodeKind::Image, rest),
            None => (NodeKind::Text, inner),
        };
        let text = css(inner);
        let text_lens = lens_of(&text, &lens);
        let (text_before, _) = compute(kind, &text, &inherited, &env(text_lens));
        check(line, "inner before layout", &text_before);
        let (text_styles, _) = compute_in_box(kind, &text, &inherited, &env(text_lens), &paint);
        check(line, "inner in box", &text_styles);
    }
}

#[test]
fn the_committed_style_vectors_are_what_the_code_produces() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/vectors/style-values.txt");
    let text = file();
    if std::env::var_os("STYLE_VECTORS_WRITE").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).expect("the vectors directory");
        std::fs::write(&path, &text).expect("the vector file");
        return;
    }
    assert!(
        std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()),
        "{} differs from the code. Run with STYLE_VECTORS_WRITE=1 and check the diff.",
        path.display()
    );
}
