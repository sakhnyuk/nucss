//! `color-vectors.json`: the color math a host evaluates for `Mix` and `From`,
//! computed by this crate's [`css_compiler::color`], so a host's own implementation proves itself against the same
//! numbers. Numbers have six decimals; a host compares within 1e-4.
//!
//! The Swift and Kotlin painters' tests read the file (`packages/nitro-ui/ios/Paint/Tests/ColorMathTests.swift`,
//! `packages/nitro-ui/android/jvm-tests/.../ColorMathTests.kt`), so the color math of the core and of the hosts
//! can't drift apart unnoticed. The file in `tests/vectors/` is committed; this test fails when it differs from what
//! the code produces. `COLOR_VECTORS_WRITE=1` rewrites it.

use std::path::PathBuf;

use css_compiler::color::{self as lib, Channels};
use css_schema::{ChannelFn, ChannelOp, ColorModel, ColorSpace, HueMethod, Num};

fn n(v: f64) -> String {
    let s = format!("{v:.6}");
    if s == "-0.000000" {
        "0.000000".to_owned()
    } else {
        s
    }
}

fn list(v: &[f64]) -> String {
    format!(
        "[{}]",
        v.iter().map(|x| n(*x)).collect::<Vec<_>>().join(", ")
    )
}

fn space(s: ColorSpace) -> &'static str {
    s.name().unwrap_or("?")
}

fn color(s: ColorSpace, c: Channels) -> String {
    let ch: Vec<String> =
        c.c.iter()
            .map(|v| v.map_or_else(|| "null".to_owned(), n))
            .collect();
    format!(
        "{{\"space\": \"{}\", \"c\": [{}], \"alpha\": {}}}",
        space(s),
        ch.join(", "),
        n(c.alpha())
    )
}

fn program(p: &[ChannelOp]) -> String {
    let items: Vec<String> = p
        .iter()
        .map(|op| match op {
            ChannelOp::Channel(i) => format!("\"c{i}\""),
            ChannelOp::Number(v) => n(f64::from(v.0)),
            ChannelOp::Apply(f) => format!("\"{}\"", f.name()),
        })
        .collect();
    format!("[{}]", items.join(", "))
}

const SPACES: [ColorSpace; 14] = [
    ColorSpace::Srgb,
    ColorSpace::SrgbLinear,
    ColorSpace::DisplayP3,
    ColorSpace::A98Rgb,
    ColorSpace::ProphotoRgb,
    ColorSpace::Rec2020,
    ColorSpace::XyzD65,
    ColorSpace::XyzD50,
    ColorSpace::Lab,
    ColorSpace::Lch,
    ColorSpace::Oklab,
    ColorSpace::Oklch,
    ColorSpace::Hsl,
    ColorSpace::Hwb,
];

/// The file's text.
fn file() -> String {
    // No gray: the hue of an achromatic color is noise.
    let srgb = [[1.0, 0.0, 0.0], [0.2, 0.5, 0.7], [0.04, 0.8, 0.3]];
    let mut convert = Vec::new();
    for c in srgb {
        for to in SPACES {
            let out = lib::from_xyz(to, lib::to_xyz(ColorSpace::Srgb, c));
            convert.push(format!(
                "    {{\"from\": \"srgb\", \"in\": {}, \"to\": \"{}\", \"out\": {}}}",
                list(&c),
                space(to),
                list(&out)
            ));
        }
    }
    let wires = [
        (ColorSpace::Srgb, [1.0, 0.0, 0.0, 1.0]),
        (ColorSpace::Oklch, [0.7, 0.1, 150.0, 0.5]),
        (ColorSpace::Oklch, [0.7, 0.4, 150.0, 1.0]),
        (ColorSpace::DisplayP3, [1.0, 0.0, 0.0, 1.0]),
        (ColorSpace::Lab, [50.0, 120.0, -80.0, 1.0]),
        (ColorSpace::Rec2020, [0.0, 1.0, 0.0, 1.0]),
    ];
    let mut wire = Vec::new();
    for (s, c) in wires {
        let w = lib::to_wire(s, Channels::new(c[0], c[1], c[2], c[3]));
        let out = match w {
            lib::Wire::Rgba(v) => format!("\"rgba\": [{}, {}, {}, {}]", v[0], v[1], v[2], v[3]),
            lib::Wire::P3(v) => format!("\"p3\": {}", list(&v)),
        };
        wire.push(format!(
            "    {{\"space\": \"{}\", \"in\": {}, {out}}}",
            space(s),
            list(&c)
        ));
    }
    let red = (ColorSpace::Srgb, lib::srgb8(255, 0, 0, 255));
    let blue = (ColorSpace::Srgb, lib::srgb8(0, 122, 255, 255));
    let clear = (ColorSpace::Srgb, lib::srgb8(0, 0, 0, 0));
    let mixes = [
        (ColorSpace::Srgb, HueMethod::Shorter, red, clear, 0.5, 1.0),
        (ColorSpace::Oklab, HueMethod::Shorter, blue, red, 0.15, 1.0),
        (
            ColorSpace::SrgbLinear,
            HueMethod::Shorter,
            red,
            blue,
            0.5,
            0.4,
        ),
        (ColorSpace::Oklch, HueMethod::Shorter, red, blue, 0.5, 1.0),
        (ColorSpace::Oklch, HueMethod::Longer, red, blue, 0.5, 1.0),
        (ColorSpace::Hsl, HueMethod::Increasing, blue, red, 0.3, 1.0),
        (ColorSpace::Lch, HueMethod::Decreasing, red, blue, 0.7, 1.0),
        (
            ColorSpace::DisplayP3,
            HueMethod::Shorter,
            red,
            (ColorSpace::Srgb, lib::srgb8(128, 128, 128, 255)),
            0.5,
            1.0,
        ),
    ];
    let mut mix = Vec::new();
    for (s, hue, a, b, share, alpha) in mixes {
        let out = lib::mix(s, hue, a, b, share, alpha);
        mix.push(format!(
            "    {{\"space\": \"{}\", \"hue\": \"{}\", \"a\": {}, \"b\": {}, \"share\": {}, \"alpha\": {}, \"out\": {}}}",
            space(s),
            hue.name().unwrap_or("?"),
            color(a.0, a.1),
            color(b.0, b.1),
            n(share),
            n(alpha),
            color(s, out)
        ));
    }
    let num = |v: f32| ChannelOp::Number(Num(v));
    let ch = ChannelOp::Channel;
    let ap = ChannelOp::Apply;
    /// A relative color: its function, origin and programs.
    type Relative = (ColorModel, (ColorSpace, Channels), [Vec<ChannelOp>; 4]);
    let rels: Vec<Relative> = vec![
        (
            ColorModel::Rgb,
            red,
            [
                vec![ch(0)],
                vec![ch(1)],
                vec![ch(2)],
                vec![ch(3), num(0.5), ap(ChannelFn::Mul)],
            ],
        ),
        (
            ColorModel::Oklch,
            blue,
            [
                vec![ch(0), num(0.1), ap(ChannelFn::Add)],
                vec![ch(1)],
                vec![ch(2), num(180.0), ap(ChannelFn::Add)],
                vec![ch(3)],
            ],
        ),
        (
            ColorModel::Hsl,
            red,
            [
                vec![ch(0), num(120.0), ap(ChannelFn::Add)],
                vec![ch(1)],
                vec![num(20.0), ch(2), num(80.0), ap(ChannelFn::Clamp)],
                vec![ch(3)],
            ],
        ),
        (
            ColorModel::Color(ColorSpace::DisplayP3),
            red,
            [
                vec![ch(0)],
                vec![ch(1), num(0.2), ap(ChannelFn::Max)],
                vec![ch(2)],
                vec![num(1.0)],
            ],
        ),
    ];
    let mut relative = Vec::new();
    for (model, origin, programs) in rels {
        let Some((s, out)) = lib::relative(model, origin, &programs) else {
            continue;
        };
        relative.push(format!(
            "    {{\"model\": \"{}\", \"origin\": {}, \"programs\": [{}], \"out\": {}}}",
            model.name(),
            color(origin.0, origin.1),
            programs
                .iter()
                .map(|p| program(p))
                .collect::<Vec<_>>()
                .join(", "),
            color(s, out)
        ));
    }
    let body = format!(
        "{{\n  \"about\": \"Generated by `COLOR_VECTORS_WRITE=1 cargo test -p css-compiler --test color_vectors` from css_compiler::color. Do not edit. The painters' color math (Mix, From, P3) is tested against it.\",\n  \"convert\": [\n{}\n  ],\n  \"wire\": [\n{}\n  ],\n  \"mix\": [\n{}\n  ],\n  \"relative\": [\n{}\n  ]\n}}\n",
        convert.join(",\n"),
        wire.join(",\n"),
        mix.join(",\n"),
        relative.join(",\n")
    );
    body
}

#[test]
fn the_committed_color_vectors_are_what_the_code_produces() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/vectors/color-vectors.json");
    let text = file();
    if std::env::var_os("COLOR_VECTORS_WRITE").is_some() {
        std::fs::write(&path, &text).expect("the vector file");
        return;
    }
    assert!(
        std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()),
        "{} differs from the code. Run with COLOR_VECTORS_WRITE=1 and check the diff.",
        path.display()
    );
}
