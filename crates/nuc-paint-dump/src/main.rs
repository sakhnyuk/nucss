//! `nuc-paint-dump`: what the engine sends a native painter, as JSON, for the conformance checks
//! (conformance/css). Not part of an app.
//!
//! The engine hands a painter each node's changed visual styles as a buffer of records
//! (`css_paint::wire`). A check registers a painter that keeps the buffers, and this tool reads
//! them with the decoder the engine's own tests use (`css_paint::decode`), so no other reader
//! of the wire exists beside the Swift and Kotlin painters.
//!
//! stdin: frames `[id length: u32 LE][id: UTF-8][buffer length: u32 LE][buffer]`, in the order
//! the painter received them. stdout: one JSON object, `{ "<id>": { "<css property>": value } }`:
//! for each id its styles after every buffer was applied in order (a later record replaces an
//! earlier one of the same property; a `Null` record takes the property out, as it resets a
//! view to the platform's default).
//!
//! Values (`value` below): a number for a length in pt, an opacity or a weight; otherwise an
//! object with one key that says what it is. A value this tool has no form for is
//! `{ "opaque": "<Debug text>" }`: present, but not comparable.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::process::ExitCode;

use css_paint::value::{ColorValue, Family, Filter, HostColor, Transform3Fn, TransformFn};
use css_paint::StyleValue;
use css_schema::StyleProp;

fn main() -> ExitCode {
    let mut input = Vec::new();
    if let Err(e) = std::io::stdin().read_to_end(&mut input) {
        eprintln!("nuc-paint-dump: can't read stdin: {e}");
        return ExitCode::FAILURE;
    }
    match dump(&input) {
        Ok(json) => {
            let mut out = std::io::stdout().lock();
            if out.write_all(json.as_bytes()).is_err() {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("nuc-paint-dump: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The frames of `input` as the JSON object described at the top.
fn dump(input: &[u8]) -> Result<String, String> {
    let mut nodes: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut at = 0;
    while at < input.len() {
        let id = take(input, &mut at)?;
        let id = std::str::from_utf8(id).map_err(|e| format!("an id is not UTF-8: {e}"))?;
        let buffer = take(input, &mut at)?;
        let records =
            css_paint::decode(buffer).map_err(|e| format!("node {id}: a buffer the decoder refuses: {e:?}"))?;
        let styles = nodes.entry(id.to_owned()).or_default();
        for (prop, value) in records {
            let name = prop.name().map_or_else(|| format!("style-{}", prop.code()), str::to_owned);
            if value == StyleValue::Null {
                styles.remove(&name);
            } else {
                styles.insert(name, json(prop, &value));
            }
        }
    }
    let mut out = String::from("{");
    for (i, (id, styles)) in nodes.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{}:{{", string(id));
        for (j, (name, value)) in styles.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            let _ = write!(out, "{}:{value}", string(name));
        }
        out.push('}');
    }
    out.push('}');
    Ok(out)
}

/// The next length-prefixed run of bytes.
fn take<'a>(input: &'a [u8], at: &mut usize) -> Result<&'a [u8], String> {
    let end = at.checked_add(4).filter(|end| *end <= input.len()).ok_or("a frame is cut short")?;
    let mut length = [0u8; 4];
    length.copy_from_slice(&input[*at..end]);
    let length = u32::from_le_bytes(length) as usize;
    let stop = end.checked_add(length).filter(|stop| *stop <= input.len()).ok_or("a frame is cut short")?;
    *at = stop;
    Ok(&input[end..stop])
}

fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A float as JSON: a number that is not finite has no JSON form and is written as a string.
fn number(n: f32) -> String {
    if n.is_finite() { format!("{n}") } else { string(&format!("{n}")) }
}

fn numbers(values: &[f32]) -> String {
    format!("[{}]", values.iter().map(|n| number(*n)).collect::<Vec<_>>().join(","))
}

fn opaque(value: &impl std::fmt::Debug) -> String {
    format!("{{\"opaque\":{}}}", string(&format!("{value:?}")))
}

fn color(c: &HostColor) -> String {
    match c {
        HostColor::Rgba { r, g, b, a } => format!(
            "{{\"srgb\":{}}}",
            numbers(&[f32::from(*r) / 255.0, f32::from(*g) / 255.0, f32::from(*b) / 255.0, f32::from(*a) / 255.0])
        ),
        HostColor::P3(v) => format!("{{\"p3\":{}}}", numbers(v)),
        other => opaque(other),
    }
}

fn color_value(c: &ColorValue) -> String {
    match c {
        ColorValue::Color(c) => color(c),
        set @ ColorValue::Set(_) => opaque(set),
    }
}

/// The CSS keyword of `code` for the properties whose value is a keyword code.
fn keyword(prop: StyleProp, code: u16) -> Option<&'static str> {
    use css_schema as s;
    let small = u8::try_from(code).ok();
    match prop {
        StyleProp::OverflowX | StyleProp::OverflowY => s::Overflow::from_code(small?).name(),
        StyleProp::TextAlign => s::TextAlign::from_code(code).name(),
        StyleProp::FontStyle => s::FontStyle::from_code(code).name(),
        StyleProp::TextDecorationStyle => s::TextDecorationStyle::from_code(code).name(),
        StyleProp::TextTransform => s::TextTransform::from_code(code).name(),
        StyleProp::BorderTopStyle
        | StyleProp::BorderRightStyle
        | StyleProp::BorderBottomStyle
        | StyleProp::BorderLeftStyle
        | StyleProp::OutlineStyle => s::LineStyle::from_code(code).name(),
        StyleProp::MixBlendMode => s::BlendMode::from_code(code).name(),
        StyleProp::ObjectFit => s::ObjectFit::from_code(code).name(),
        StyleProp::TextOverflow => s::TextOverflow::from_code(code).name(),
        StyleProp::Visibility => s::Visibility::from_code(code).name(),
        StyleProp::Direction => s::Direction::from_code(code).name(),
        _ => None,
    }
}

fn json(prop: StyleProp, value: &StyleValue) -> String {
    match value {
        StyleValue::Null => "null".to_owned(),
        StyleValue::Number(n) => number(*n),
        StyleValue::Int(i) => format!("{{\"int\":{i}}}"),
        StyleValue::Keyword(code) => match keyword(prop, *code) {
            Some(name) => format!("{{\"keyword\":{}}}", string(name)),
            None => format!("{{\"code\":{code}}}"),
        },
        StyleValue::Rgba { r, g, b, a } => color(&HostColor::Rgba { r: *r, g: *g, b: *b, a: *a }),
        StyleValue::P3(v) => color(&HostColor::P3(*v)),
        StyleValue::Em(n) => format!("{{\"em\":{}}}", number(*n)),
        StyleValue::Pair(a, b) => format!("{{\"pair\":{}}}", numbers(&[*a, *b])),
        StyleValue::Numbers(list) => format!("{{\"numbers\":{}}}", numbers(list)),
        StyleValue::Shadows(shadows) => {
            let list: Vec<String> = shadows
                .iter()
                .map(|s| {
                    format!(
                        "{{\"x\":{},\"y\":{},\"blur\":{},\"spread\":{},\"inset\":{},\"color\":{}}}",
                        number(s.x),
                        number(s.y),
                        number(s.blur),
                        number(s.spread),
                        s.inset,
                        color_value(&s.color)
                    )
                })
                .collect();
            format!("{{\"shadows\":[{}]}}", list.join(","))
        }
        StyleValue::Families(families) => {
            let list: Vec<String> = families
                .iter()
                .map(|f| match f {
                    Family::Named(name) => string(name),
                    Family::Generic(g) => format!("{{\"generic\":{}}}", string(&format!("{g:?}"))),
                })
                .collect();
            format!("{{\"families\":[{}]}}", list.join(","))
        }
        StyleValue::Transform(t) => {
            let list: Vec<String> = t
                .ops()
                .iter()
                .map(|f| match f {
                    TransformFn::Translate(x, y) => format!("[\"translate\",{},{},0]", number(*x), number(*y)),
                    TransformFn::Scale(x, y) => format!("[\"scale\",{},{},1]", number(*x), number(*y)),
                    TransformFn::Rotate(a) => format!("[\"rotate\",0,0,1,{}]", number(*a)),
                })
                .collect();
            format!("{{\"transform\":[{}]}}", list.join(","))
        }
        StyleValue::Transform3(fns) => {
            let list: Vec<String> = fns
                .iter()
                .map(|f| match f {
                    Transform3Fn::Translate(x, y, z) => {
                        format!("[\"translate\",{},{},{}]", number(*x), number(*y), number(*z))
                    }
                    Transform3Fn::Scale(x, y, z) => format!("[\"scale\",{},{},{}]", number(*x), number(*y), number(*z)),
                    Transform3Fn::Rotate(x, y, z, a) => {
                        format!("[\"rotate\",{},{},{},{}]", number(*x), number(*y), number(*z), number(*a))
                    }
                    Transform3Fn::Skew(a, b) => format!("[\"skew\",{},{}]", number(*a), number(*b)),
                    Transform3Fn::Perspective(d) => format!("[\"perspective\",{}]", number(*d)),
                    Transform3Fn::Matrix(m) => format!("[\"matrix\",{}]", numbers(m)),
                    Transform3Fn::Matrix3d(m) => format!("[\"matrix3d\",{}]", numbers(m)),
                })
                .collect();
            format!("{{\"transform\":[{}]}}", list.join(","))
        }
        StyleValue::Filters(filters) => {
            let one = |name: &str, amount: f32| format!("[{},{}]", string(name), number(amount));
            let list: Vec<String> = filters
                .iter()
                .map(|f| match f {
                    Filter::Blur(n) => one("blur", *n),
                    Filter::Brightness(n) => one("brightness", *n),
                    Filter::Contrast(n) => one("contrast", *n),
                    Filter::Grayscale(n) => one("grayscale", *n),
                    Filter::HueRotate(n) => one("hue-rotate", *n),
                    Filter::Invert(n) => one("invert", *n),
                    Filter::Opacity(n) => one("opacity", *n),
                    Filter::Saturate(n) => one("saturate", *n),
                    Filter::Sepia(n) => one("sepia", *n),
                    Filter::DropShadow { x, y, blur, color } => format!(
                        "[\"drop-shadow\",{},{},{},{}]",
                        number(*x),
                        number(*y),
                        number(*blur),
                        color_value(color)
                    ),
                    material @ Filter::Material { .. } => format!("[\"opaque\",{}]", string(&format!("{material:?}"))),
                })
                .collect();
            format!("{{\"filters\":[{}]}}", list.join(","))
        }
        other => opaque(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(id: &str, records: &[(StyleProp, StyleValue)]) -> Vec<u8> {
        let buffer = css_paint::encode(records);
        let mut out = Vec::new();
        out.extend_from_slice(&u32::try_from(id.len()).unwrap().to_le_bytes());
        out.extend_from_slice(id.as_bytes());
        out.extend_from_slice(&u32::try_from(buffer.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&buffer);
        out
    }

    #[test]
    fn later_records_replace_earlier_ones_and_null_takes_a_property_out() {
        let mut input = frame(
            "a",
            &[
                (StyleProp::Opacity, StyleValue::Number(0.5)),
                (StyleProp::BackgroundColor, StyleValue::Rgba { r: 255, g: 0, b: 51, a: 255 }),
            ],
        );
        input.extend(frame("b", &[(StyleProp::Color, StyleValue::P3([1.0, 0.5, 0.25, 1.0]))]));
        input.extend(frame(
            "a",
            &[(StyleProp::Opacity, StyleValue::Null), (StyleProp::BorderTopWidth, StyleValue::Number(2.0))],
        ));
        assert_eq!(
            dump(&input).unwrap(),
            r#"{"a":{"background-color":{"srgb":[1,0,0.2,1]},"border-top-width":2},"b":{"color":{"p3":[1,0.5,0.25,1]}}}"#
        );
    }

    #[test]
    fn keywords_have_their_css_names() {
        let input = frame(
            "n",
            &[
                (StyleProp::BorderTopStyle, StyleValue::Keyword(css_schema::LineStyle::Dashed.code())),
                (StyleProp::TextAlign, StyleValue::Keyword(css_schema::TextAlign::Center.code())),
            ],
        );
        assert_eq!(
            dump(&input).unwrap(),
            r#"{"n":{"border-top-style":{"keyword":"dashed"},"text-align":{"keyword":"center"}}}"#
        );
    }

    #[test]
    fn filters_are_a_list_of_functions() {
        let filters = [
            Filter::Blur(8.0),
            Filter::DropShadow {
                x: 0.0,
                y: 4.0,
                blur: 4.0,
                color: ColorValue::Color(HostColor::Rgba { r: 0, g: 0, b: 0, a: 255 }),
            },
        ];
        let input = frame("n", &[(StyleProp::Filter, StyleValue::Filters(filters.into()))]);
        assert_eq!(
            dump(&input).unwrap(),
            r#"{"n":{"filter":{"filters":[["blur",8],["drop-shadow",0,4,4,{"srgb":[0,0,0,1]}]]}}}"#
        );
    }

    #[test]
    fn a_cut_frame_is_an_error() {
        let mut input = frame("a", &[(StyleProp::Opacity, StyleValue::Number(1.0))]);
        input.pop();
        assert!(dump(&input).is_err());
    }
}
