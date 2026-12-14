//! Values: a token tree of one declaration's value (read with `cssparser`), and the typed
//! values of the subset — lengths, colors, `calc()`, `transform`, times, easings.

#[cfg(feature = "compiler")]
use cssparser::{Parser, Token};
use css_schema::{
    Calc, ChannelFn, ChannelOp, Color, ColorExpr, ColorModel, ColorRole, ColorSpace, Dimension,
    Easing, EnvVar, FontSize, FontWeight, HueMethod, Length, LengthPercentage, LengthUnit,
    LinearPoint, Num, StepPosition, TextStyle,
};

use crate::grammar::Problem;
use crate::suggest::did_you_mean;

/// One component of a value, with its byte range in the value's text.
#[derive(Clone, Debug, PartialEq)]
pub struct T {
    pub tok: Tok,
    pub at: usize,
    pub len: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Number(f32),
    /// A number with a unit, the unit in lowercase.
    Dim(f32, String),
    /// The CSS number: `50%` is 50.
    Pct(f32),
    Hash(String),
    Str(String),
    /// A function and its arguments, split at top-level commas.
    Func(String, Vec<Vec<T>>),
    Comma,
    Colon,
    Slash,
    Delim(char),
    /// Anything else (`[`, `{`, `;`, …).
    Other(String),
}

impl T {
    pub(crate) fn problem(&self, message: impl Into<String>) -> Problem {
        Problem::new(self.at, self.len, message)
    }

    pub(crate) fn ident(&self) -> Option<&str> {
        match &self.tok {
            Tok::Ident(s) => Some(s),
            _ => None,
        }
    }
}

/// Maximum nesting depth of value blocks/functions, matching the decoder's limit.
#[cfg(feature = "compiler")]
const MAX_DEPTH: usize = css_schema::depth::MAX_DEPTH as usize;

#[cfg(feature = "compiler")]
enum CollectErr {
    Syntax(usize),
    TooDeep(usize),
}

/// The token tree of `text` (white space and comments dropped).
#[cfg(feature = "compiler")]
pub(crate) fn tokens(text: &str) -> Result<Vec<T>, Problem> {
    let mut p = Parser::new(text);
    p.set_nested_block_limit((MAX_DEPTH + 1) as u8);
    let mut out = Vec::new();
    collect(&mut p, &mut out, 0).map_err(|e| match e {
        CollectErr::Syntax(at) => Problem::new(at, 1, "this value can't be read"),
        CollectErr::TooDeep(at) => Problem::new(
            at,
            1,
            format!("value nesting exceeds the limit of {MAX_DEPTH}"),
        ),
    })?;
    finite(&out)?;
    Ok(out)
}

/// A number the wire's `f32` can't hold (`1e39px`) is a number of no property.
pub(crate) fn finite(ts: &[T]) -> Result<(), Problem> {
    for t in ts {
        match &t.tok {
            Tok::Number(v) | Tok::Pct(v) | Tok::Dim(v, _) if !v.is_finite() => {
                return Err(t.problem("this number is too large"));
            }
            Tok::Func(_, args) => args.iter().try_for_each(|a| finite(a))?,
            _ => {}
        }
    }
    Ok(())
}

#[cfg(feature = "compiler")]
/// Collects components until the end of `p`; inside a function, commas split arguments by
/// the caller.
fn collect(p: &mut Parser<'_>, out: &mut Vec<T>, depth: usize) -> Result<(), CollectErr> {
    loop {
        p.skip_whitespace();
        let start = p.position().byte_index();
        let tok = match p.next() {
            Ok(t) => t.clone(),
            Err(_) => return Ok(()),
        };
        let tok = match tok {
            Token::Ident(s) => Tok::Ident(s.to_string()),
            Token::Number { value, .. } => Tok::Number(value),
            // `15%` is 15, not 15.000001: the share of 0.15 in `f32`, rounded.
            Token::Percentage { unit_value, .. } => {
                Tok::Pct(((f64::from(unit_value) * 1e6).round() / 1e4) as f32)
            }
            Token::Dimension { value, unit, .. } => Tok::Dim(value, unit.to_ascii_lowercase()),
            Token::Hash(s) | Token::IDHash(s) => Tok::Hash(s.to_string()),
            Token::QuotedString(s) => Tok::Str(s.to_string()),
            // `url(fonts/x.ttf)` without quotes is one token: the same as `url("fonts/x.ttf")`.
            Token::UnquotedUrl(s) => Tok::Func(
                "url".into(),
                vec![vec![T {
                    tok: Tok::Str(s.to_string()),
                    at: start,
                    len: 1,
                }]],
            ),
            Token::Comma => Tok::Comma,
            Token::Colon => Tok::Colon,
            Token::Delim('/') => Tok::Slash,
            Token::Delim(c) => Tok::Delim(c),
            Token::Function(_) | Token::ParenthesisBlock => {
                if depth >= MAX_DEPTH {
                    return Err(CollectErr::TooDeep(start));
                }
                let name = match &tok {
                    Token::Function(n) => n.to_ascii_lowercase(),
                    _ => String::new(),
                };
                let args = p
                    .parse_nested_block(|p| {
                        let mut all = Vec::new();
                        collect(p, &mut all, depth + 1).map_err(|e| cssparser::ParseError {
                            kind: cssparser::ParseErrorKind::Custom(e),
                        })?;
                        Ok::<_, cssparser::ParseError<CollectErr>>(all)
                    })
                    .map_err(|e| match e.kind {
                        cssparser::ParseErrorKind::Custom(err) => err,
                        cssparser::ParseErrorKind::Basic(
                            cssparser::BasicParseErrorKind::TooManyNestedBlocks,
                        ) => CollectErr::TooDeep(start),
                        _ => CollectErr::Syntax(start),
                    })?;
                let mut split: Vec<Vec<T>> = vec![Vec::new()];
                for t in args {
                    if t.tok == Tok::Comma {
                        split.push(Vec::new());
                    } else if let Some(last) = split.last_mut() {
                        last.push(t);
                    }
                }
                if split.len() == 1 && split[0].is_empty() {
                    split.clear();
                }
                Tok::Func(name, split)
            }
            // A bracketed block (grid line names) is the function `[` of its items.
            Token::SquareBracketBlock => {
                if depth >= MAX_DEPTH {
                    return Err(CollectErr::TooDeep(start));
                }
                let items = p
                    .parse_nested_block(|p| {
                        let mut all = Vec::new();
                        collect(p, &mut all, depth + 1).map_err(|e| cssparser::ParseError {
                            kind: cssparser::ParseErrorKind::Custom(e),
                        })?;
                        Ok::<_, cssparser::ParseError<CollectErr>>(all)
                    })
                    .map_err(|e| match e.kind {
                        cssparser::ParseErrorKind::Custom(err) => err,
                        cssparser::ParseErrorKind::Basic(
                            cssparser::BasicParseErrorKind::TooManyNestedBlocks,
                        ) => CollectErr::TooDeep(start),
                        _ => CollectErr::Syntax(start),
                    })?;
                Tok::Func("[".into(), vec![items])
            }
            // A curly block (e.g. in a custom property) is the function `{` of its items.
            Token::CurlyBracketBlock => {
                if depth >= MAX_DEPTH {
                    return Err(CollectErr::TooDeep(start));
                }
                let items = p
                    .parse_nested_block(|p| {
                        let mut all = Vec::new();
                        collect(p, &mut all, depth + 1).map_err(|e| cssparser::ParseError {
                            kind: cssparser::ParseErrorKind::Custom(e),
                        })?;
                        Ok::<_, cssparser::ParseError<CollectErr>>(all)
                    })
                    .map_err(|e| match e.kind {
                        cssparser::ParseErrorKind::Custom(err) => err,
                        cssparser::ParseErrorKind::Basic(
                            cssparser::BasicParseErrorKind::TooManyNestedBlocks,
                        ) => CollectErr::TooDeep(start),
                        _ => CollectErr::Syntax(start),
                    })?;
                Tok::Func("{".into(), vec![items])
            }
            Token::Semicolon => Tok::Delim(';'),
            Token::BadString(_) | Token::BadUrl(_) => return Err(CollectErr::Syntax(start)),
            other => Tok::Other(format!("{other:?}")),
        };
        let end = p.position().byte_index();
        out.push(T {
            tok,
            at: start,
            len: end.saturating_sub(start).max(1),
        });
    }
}

/// A system color of CSS Color 4 §6.2 (`name` in lowercase) as the role it stands for here, so it
/// follows the scheme, the contrast setting and the platform's palette as the role does, and
/// reaches the host unresolved (an element with `color-scheme: dark` resolves `canvastext` dark).
/// `Highlight` is the accent, translucent (UIKit's text selection); `MarkText` is black, every
/// browser's. A deprecated system color (Appendix A) is the one the spec maps it to.
pub(crate) fn system_color(name: &str) -> Option<Color> {
    let role = |r| Some(Color::Role(r));
    let name = match name {
        "activeborder" | "inactiveborder" | "threeddarkshadow" | "threedhighlight"
        | "threedlightshadow" | "threedshadow" | "windowframe" => "buttonborder",
        "activecaption" | "appworkspace" | "background" | "inactivecaption" | "infobackground"
        | "menu" | "scrollbar" | "window" => "canvas",
        "buttonhighlight" | "buttonshadow" | "threedface" => "buttonface",
        "captiontext" | "infotext" | "menutext" | "windowtext" => "canvastext",
        "inactivecaptiontext" => "graytext",
        other => other,
    };
    match name {
        "canvas" => role(ColorRole::Background),
        "canvastext" | "fieldtext" | "highlighttext" => role(ColorRole::Label),
        "linktext" | "visitedtext" | "activetext" => role(ColorRole::Link),
        "accentcolor" | "buttontext" | "selecteditem" => role(ColorRole::Accent),
        "accentcolortext" | "selecteditemtext" => role(ColorRole::OnAccent),
        "buttonface" => role(ColorRole::Fill),
        "buttonborder" => role(ColorRole::SystemGray),
        "field" => role(ColorRole::SecondaryFill),
        "graytext" => role(ColorRole::TertiaryLabel),
        "mark" => role(ColorRole::SystemYellow),
        "marktext" => Some(Color::rgb(0, 0, 0)),
        // `rgb(from var(--accent) r g b / 25%)`.
        "highlight" => {
            let t = |tok| T { tok, at: 0, len: 1 };
            let ident = |s: &str| t(Tok::Ident(s.into()));
            let accent = t(Tok::Func(
                "var".into(),
                vec![vec![ident("--accent")]],
            ));
            let from = t(Tok::Func(
                "rgb".into(),
                vec![vec![
                    ident("from"),
                    accent,
                    ident("r"),
                    ident("g"),
                    ident("b"),
                    t(Tok::Slash),
                    t(Tok::Pct(25.0)),
                ]],
            ));
            lit(&from).ok().map(Lit::color)
        }
        _ => None,
    }
}

/// The 148 named colors of CSS and `transparent`.
pub(crate) fn named_color(name: &str) -> Option<Color> {
    let (r, g, b) = match name {
        "transparent" => {
            return Some(Color::Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 0,
            });
        }
        "aliceblue" => (240, 248, 255),
        "antiquewhite" => (250, 235, 215),
        "aqua" | "cyan" => (0, 255, 255),
        "aquamarine" => (127, 255, 212),
        "azure" => (240, 255, 255),
        "beige" => (245, 245, 220),
        "bisque" => (255, 228, 196),
        "black" => (0, 0, 0),
        "blanchedalmond" => (255, 235, 205),
        "blue" => (0, 0, 255),
        "blueviolet" => (138, 43, 226),
        "brown" => (165, 42, 42),
        "burlywood" => (222, 184, 135),
        "cadetblue" => (95, 158, 160),
        "chartreuse" => (127, 255, 0),
        "chocolate" => (210, 105, 30),
        "coral" => (255, 127, 80),
        "cornflowerblue" => (100, 149, 237),
        "cornsilk" => (255, 248, 220),
        "crimson" => (220, 20, 60),
        "darkblue" => (0, 0, 139),
        "darkcyan" => (0, 139, 139),
        "darkgoldenrod" => (184, 134, 11),
        "darkgray" | "darkgrey" => (169, 169, 169),
        "darkgreen" => (0, 100, 0),
        "darkkhaki" => (189, 183, 107),
        "darkmagenta" => (139, 0, 139),
        "darkolivegreen" => (85, 107, 47),
        "darkorange" => (255, 140, 0),
        "darkorchid" => (153, 50, 204),
        "darkred" => (139, 0, 0),
        "darksalmon" => (233, 150, 122),
        "darkseagreen" => (143, 188, 143),
        "darkslateblue" => (72, 61, 139),
        "darkslategray" | "darkslategrey" => (47, 79, 79),
        "darkturquoise" => (0, 206, 209),
        "darkviolet" => (148, 0, 211),
        "deeppink" => (255, 20, 147),
        "deepskyblue" => (0, 191, 255),
        "dimgray" | "dimgrey" => (105, 105, 105),
        "dodgerblue" => (30, 144, 255),
        "firebrick" => (178, 34, 34),
        "floralwhite" => (255, 250, 240),
        "forestgreen" => (34, 139, 34),
        "fuchsia" | "magenta" => (255, 0, 255),
        "gainsboro" => (220, 220, 220),
        "ghostwhite" => (248, 248, 255),
        "gold" => (255, 215, 0),
        "goldenrod" => (218, 165, 32),
        "gray" | "grey" => (128, 128, 128),
        "green" => (0, 128, 0),
        "greenyellow" => (173, 255, 47),
        "honeydew" => (240, 255, 240),
        "hotpink" => (255, 105, 180),
        "indianred" => (205, 92, 92),
        "indigo" => (75, 0, 130),
        "ivory" => (255, 255, 240),
        "khaki" => (240, 230, 140),
        "lavender" => (230, 230, 250),
        "lavenderblush" => (255, 240, 245),
        "lawngreen" => (124, 252, 0),
        "lemonchiffon" => (255, 250, 205),
        "lightblue" => (173, 216, 230),
        "lightcoral" => (240, 128, 128),
        "lightcyan" => (224, 255, 255),
        "lightgoldenrodyellow" => (250, 250, 210),
        "lightgray" | "lightgrey" => (211, 211, 211),
        "lightgreen" => (144, 238, 144),
        "lightpink" => (255, 182, 193),
        "lightsalmon" => (255, 160, 122),
        "lightseagreen" => (32, 178, 170),
        "lightskyblue" => (135, 206, 250),
        "lightslategray" | "lightslategrey" => (119, 136, 153),
        "lightsteelblue" => (176, 196, 222),
        "lightyellow" => (255, 255, 224),
        "lime" => (0, 255, 0),
        "limegreen" => (50, 205, 50),
        "linen" => (250, 240, 230),
        "maroon" => (128, 0, 0),
        "mediumaquamarine" => (102, 205, 170),
        "mediumblue" => (0, 0, 205),
        "mediumorchid" => (186, 85, 211),
        "mediumpurple" => (147, 112, 219),
        "mediumseagreen" => (60, 179, 113),
        "mediumslateblue" => (123, 104, 238),
        "mediumspringgreen" => (0, 250, 154),
        "mediumturquoise" => (72, 209, 204),
        "mediumvioletred" => (199, 21, 133),
        "midnightblue" => (25, 25, 112),
        "mintcream" => (245, 255, 250),
        "mistyrose" => (255, 228, 225),
        "moccasin" => (255, 228, 181),
        "navajowhite" => (255, 222, 173),
        "navy" => (0, 0, 128),
        "oldlace" => (253, 245, 230),
        "olive" => (128, 128, 0),
        "olivedrab" => (107, 142, 35),
        "orange" => (255, 165, 0),
        "orangered" => (255, 69, 0),
        "orchid" => (218, 112, 214),
        "palegoldenrod" => (238, 232, 170),
        "palegreen" => (152, 251, 152),
        "paleturquoise" => (175, 238, 238),
        "palevioletred" => (219, 112, 147),
        "papayawhip" => (255, 239, 213),
        "peachpuff" => (255, 218, 185),
        "peru" => (205, 133, 63),
        "pink" => (255, 192, 203),
        "plum" => (221, 160, 221),
        "powderblue" => (176, 224, 230),
        "purple" => (128, 0, 128),
        "rebeccapurple" => (102, 51, 153),
        "red" => (255, 0, 0),
        "rosybrown" => (188, 143, 143),
        "royalblue" => (65, 105, 225),
        "saddlebrown" => (139, 69, 19),
        "salmon" => (250, 128, 114),
        "sandybrown" => (244, 164, 96),
        "seagreen" => (46, 139, 87),
        "seashell" => (255, 245, 238),
        "sienna" => (160, 82, 45),
        "silver" => (192, 192, 192),
        "skyblue" => (135, 206, 235),
        "slateblue" => (106, 90, 205),
        "slategray" | "slategrey" => (112, 128, 144),
        "snow" => (255, 250, 250),
        "springgreen" => (0, 255, 127),
        "steelblue" => (70, 130, 180),
        "tan" => (210, 180, 140),
        "teal" => (0, 128, 128),
        "thistle" => (216, 191, 216),
        "tomato" => (255, 99, 71),
        "turquoise" => (64, 224, 208),
        "violet" => (238, 130, 238),
        "wheat" => (245, 222, 179),
        "white" => (255, 255, 255),
        "whitesmoke" => (245, 245, 245),
        "yellow" => (255, 255, 0),
        "yellowgreen" => (154, 205, 50),
        _ => return None,
    };
    Some(Color::rgb(r, g, b))
}

fn hex(s: &str) -> Option<Color> {
    let d = |c: u8| (c as char).to_digit(16).map(|v| v as u8);
    let b = s.as_bytes();
    let pair = |i: usize| Some(d(b[i])? * 16 + d(b[i + 1])?);
    let one = |i: usize| Some(d(b[i])? * 17);
    let (r, g, bl, a) = match b.len() {
        3 => (one(0)?, one(1)?, one(2)?, 255),
        4 => (one(0)?, one(1)?, one(2)?, one(3)?),
        6 => (pair(0)?, pair(2)?, pair(4)?, 255),
        8 => (pair(0)?, pair(2)?, pair(4)?, pair(6)?),
        _ => return None,
    };
    Some(Color::Rgba { r, g, b: bl, a })
}

/// The text styles by name: `body` of `--font-body`.
pub(crate) fn text_style_role(name: &str) -> Option<TextStyle> {
    TextStyle::from_name(name.strip_prefix("--font-")?)
}

/// A color role by variable: `--label`.
pub(crate) fn color_role(name: &str) -> Option<ColorRole> {
    ColorRole::from_name(name.strip_prefix("--")?)
}

/// The names of every platform role variable.
pub(crate) fn role_names() -> impl Iterator<Item = String> {
    ColorRole::ALL
        .iter()
        .filter_map(|r| r.name())
        .map(|n| format!("--{n}"))
        .chain(
            TextStyle::ALL
                .iter()
                .filter_map(|t| t.name())
                .map(|n| format!("--font-{n}")),
        )
}

/// `var(--x)` with a role name: the role.
fn var_name(t: &T) -> Option<(&str, &T)> {
    match &t.tok {
        Tok::Func(f, args) if f == "var" => {
            let first = args.first()?.first()?;
            match &first.tok {
                Tok::Ident(n) => Some((n.as_str(), first)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A color as the grammar computes it: channels in a color space while every color in it is
/// known (full precision, so nested mixes don't round twice), or a color only the core or the
/// host knows — a role, `currentcolor`, an expression of them.
#[derive(Clone, Debug)]
enum Lit {
    Known(ColorSpace, crate::color::Channels),
    Other(Color),
}

impl Lit {
    fn of(c: Color) -> Lit {
        match c {
            Color::Rgba { r, g, b, a } => {
                Lit::Known(ColorSpace::Srgb, crate::color::srgb8(r, g, b, a))
            }
            Color::P3 { r, g, b, a } => {
                let f = |v: u16| f64::from(v) / 65535.0;
                Lit::Known(
                    ColorSpace::DisplayP3,
                    crate::color::p3([f(r), f(g), f(b), f(a)]),
                )
            }
            other => Lit::Other(other),
        }
    }

    /// The color on the wire: sRGB when it fits, else display-p3.
    fn color(self) -> Color {
        match self {
            Lit::Known(space, ch) => match crate::color::to_wire(space, ch) {
                crate::color::Wire::Rgba([r, g, b, a]) => Color::Rgba { r, g, b, a },
                crate::color::Wire::P3(c) => {
                    Color::p3(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32)
                }
            },
            Lit::Other(c) => c,
        }
    }
}

/// The color functions and what their channels are.
struct Func {
    model: ColorModel,
    space: ColorSpace,
    /// The channels' names in relative syntax, then `alpha`.
    names: [&'static str; 3],
    /// What 100% of each channel is.
    percent: [f64; 3],
    /// Which channel is a hue.
    hue: Option<usize>,
}

fn func(name: &str) -> Option<Func> {
    let f = |model, space, names, percent, hue| Func {
        model,
        space,
        names,
        percent,
        hue,
    };
    Some(match name {
        "rgb" | "rgba" => f(
            ColorModel::Rgb,
            ColorSpace::Srgb,
            ["r", "g", "b"],
            [255.0; 3],
            None,
        ),
        "hsl" | "hsla" => f(
            ColorModel::Hsl,
            ColorSpace::Hsl,
            ["h", "s", "l"],
            [1.0, 100.0, 100.0],
            Some(0),
        ),
        "hwb" => f(
            ColorModel::Hwb,
            ColorSpace::Hwb,
            ["h", "w", "b"],
            [1.0, 100.0, 100.0],
            Some(0),
        ),
        "lab" => f(
            ColorModel::Lab,
            ColorSpace::Lab,
            ["l", "a", "b"],
            [100.0, 125.0, 125.0],
            None,
        ),
        "lch" => f(
            ColorModel::Lch,
            ColorSpace::Lch,
            ["l", "c", "h"],
            [100.0, 150.0, 1.0],
            Some(2),
        ),
        "oklab" => f(
            ColorModel::Oklab,
            ColorSpace::Oklab,
            ["l", "a", "b"],
            [1.0, 0.4, 0.4],
            None,
        ),
        "oklch" => f(
            ColorModel::Oklch,
            ColorSpace::Oklch,
            ["l", "c", "h"],
            [1.0, 0.4, 1.0],
            Some(2),
        ),
        _ => return None,
    })
}

/// A color space of `color()`, `color-mix()` and a gradient's `in`.
pub(crate) fn color_space(name: &str) -> Option<ColorSpace> {
    Some(match name {
        "srgb" => ColorSpace::Srgb,
        "srgb-linear" => ColorSpace::SrgbLinear,
        "display-p3" => ColorSpace::DisplayP3,
        "a98-rgb" => ColorSpace::A98Rgb,
        "prophoto-rgb" => ColorSpace::ProphotoRgb,
        "rec2020" => ColorSpace::Rec2020,
        "xyz" | "xyz-d65" => ColorSpace::XyzD65,
        "xyz-d50" => ColorSpace::XyzD50,
        "lab" => ColorSpace::Lab,
        "lch" => ColorSpace::Lch,
        "oklab" => ColorSpace::Oklab,
        "oklch" => ColorSpace::Oklch,
        "hsl" => ColorSpace::Hsl,
        "hwb" => ColorSpace::Hwb,
        _ => return None,
    })
}

const SPACES: [&str; 14] = [
    "srgb",
    "srgb-linear",
    "display-p3",
    "a98-rgb",
    "prophoto-rgb",
    "rec2020",
    "xyz",
    "xyz-d50",
    "lab",
    "lch",
    "oklab",
    "oklch",
    "hsl",
    "hwb",
];

/// The function `color(<space> …)`'s channels.
fn color_fn(space: ColorSpace) -> Func {
    let xyz = matches!(space, ColorSpace::XyzD65 | ColorSpace::XyzD50);
    Func {
        model: ColorModel::Color(space),
        space,
        names: if xyz {
            ["x", "y", "z"]
        } else {
            ["r", "g", "b"]
        },
        percent: [1.0; 3],
        hue: None,
    }
}

/// An angle in degrees: a number, `deg`, `grad`, `rad`, `turn`.
/// A math function's value in a color's channel (CSS Values 4, CSS Color 4: `calc()`,
/// `min()`, `max()`, `clamp()` once its `var()`s are substituted, S8 followups #5).
#[derive(Clone, Copy, PartialEq)]
enum ChanNum {
    Number(f64),
    /// The CSS number of a percentage.
    Pct(f64),
    /// Degrees.
    Angle(f64),
}

impl ChanNum {
    fn of(t: &T) -> Option<ChanNum> {
        Some(match &t.tok {
            Tok::Number(n) => ChanNum::Number(f64::from(*n)),
            Tok::Pct(p) => ChanNum::Pct(f64::from(*p)),
            Tok::Dim(..) => ChanNum::Angle(degrees(t)?),
            Tok::Func(f, args) => return chan_math(f, args),
            _ => return None,
        })
    }

    fn value(self) -> f64 {
        match self {
            ChanNum::Number(v) | ChanNum::Pct(v) | ChanNum::Angle(v) => v,
        }
    }

    fn same(self, v: f64) -> ChanNum {
        match self {
            ChanNum::Number(_) => ChanNum::Number(v),
            ChanNum::Pct(_) => ChanNum::Pct(v),
            ChanNum::Angle(_) => ChanNum::Angle(v),
        }
    }

    fn kind(self) -> u8 {
        match self {
            ChanNum::Number(_) => 0,
            ChanNum::Pct(_) => 1,
            ChanNum::Angle(_) => 2,
        }
    }
}

/// `a + b * c …` of one argument: sums of products, the kinds as CSS types them — two
/// values of a kind add, a value times a number is its kind.
fn chan_sum(ts: &[T]) -> Option<ChanNum> {
    let mut i = 0;
    let product = |i: &mut usize| -> Option<ChanNum> {
        let mut acc = ChanNum::of(ts.get(*i)?)?;
        *i += 1;
        while let Some(op) = ts.get(*i).map(|t| &t.tok) {
            let mul = match op {
                Tok::Delim('*') => true,
                Tok::Slash => false,
                _ => break,
            };
            let rhs = ChanNum::of(ts.get(*i + 1)?)?;
            *i += 2;
            acc = match (acc, rhs, mul) {
                (a, ChanNum::Number(b), true) => a.same(a.value() * b),
                (ChanNum::Number(a), b, true) => b.same(a * b.value()),
                (a, ChanNum::Number(b), false) if b != 0.0 => a.same(a.value() / b),
                _ => return None,
            };
        }
        Some(acc)
    };
    let mut acc = product(&mut i)?;
    while let Some(op) = ts.get(i).map(|t| &t.tok) {
        let sign = match op {
            Tok::Delim('+') => 1.0,
            Tok::Delim('-') => -1.0,
            // `30 -5`: a signed number after a value is a sum without its sign spaced.
            Tok::Number(n) if *n < 0.0 => {
                let rhs = product(&mut i)?;
                if rhs.kind() != acc.kind() {
                    return None;
                }
                acc = acc.same(acc.value() + rhs.value());
                continue;
            }
            _ => return None,
        };
        i += 1;
        let rhs = product(&mut i)?;
        if rhs.kind() != acc.kind() {
            return None;
        }
        acc = acc.same(acc.value() + sign * rhs.value());
    }
    Some(acc)
}

/// Check expressions containing variables without evaluating the unknowns.
/// Closed channel expressions still use chan_sum. These stand-ins only go
/// into the diagnostic copy, never the emitted or runtime style.
#[cfg(feature = "compiler")]
pub(crate) mod deferred {
    use super::*;
    use css_schema::Component;

    #[derive(Clone, Copy)]
    enum Unit {
        Any,
        Number,
        Percent,
        Angle,
        Length,
    }

    use Unit::*;

    impl Unit {
        fn common(self, other: Self, text: bool) -> Option<Self> {
            match (self, other) {
                (Any, u) | (u, Any) => Some(u),
                (Number, Number) => Some(Number),
                (Angle, Angle) => Some(Angle),
                (Percent, Percent) => Some(Percent),
                (Length, Length) => Some(Length),
                (Length, Percent) | (Percent, Length) if text => Some(Length),
                _ => None,
            }
        }

        fn times(self, other: Self) -> Option<Self> {
            match (self, other) {
                (Number, u) | (u, Number) => Some(u),
                (Any, u) | (u, Any) => Some(u),
                _ => None,
            }
        }
    }

    fn operand(t: &T, text: bool) -> Option<Unit> {
        match &t.tok {
            Tok::Func(f, args) if f == "var" => {
                let [name] = args.first()?.as_slice() else { return None };
                let name = name.ident()?;
                (name.starts_with("--") && !crate::compile::is_role(name)).then_some(Any)
            }
            Tok::Func(f, args) => {
                match (f.as_str(), args.len()) {
                    ("calc" | "", 1) | ("min" | "max", 1..) | ("clamp", 3) => {}
                    _ => return None,
                }
                args.iter().try_fold(Any, |unit, arg| unit.common(expression(arg, text)?, text))
            }
            Tok::Number(_) => Some(Number),
            Tok::Pct(_) => Some(Percent),
            Tok::Dim(_, u) if text => unit(u, t).ok().map(|_| Length),
            Tok::Dim(..) => degrees(t).map(|_| Angle),
            Tok::Ident(id) if text => calc_constant(id).map(|_| Number),
            _ => None,
        }
    }

    fn expression(ts: &[T], text: bool) -> Option<Unit> {
        if !text && let Some(value) = chan_sum(ts) {
            return Some(match value {
                ChanNum::Number(_) => Number,
                ChanNum::Pct(_) => Percent,
                ChanNum::Angle(_) => Angle,
            });
        }
        let mut sum = Any;
        let mut product = operand(ts.first()?, text)?;
        for pair in ts[1..].chunks(2) {
            let [op, rhs] = pair else { return None };
            let next = operand(rhs, text)?;
            match op.tok {
                Tok::Delim('+' | '-') => {
                    sum = sum.common(product, text)?;
                    product = next;
                }
                Tok::Delim('*') => product = product.times(next)?,
                Tok::Slash => {
                    // Use the same precision as the concrete grammar: channel
                    // math folds in f64, length factors in f32.
                    let zero = if text {
                        number_of(rhs) == Some(0.)
                    } else {
                        ChanNum::of(rhs) == Some(ChanNum::Number(0.))
                    };
                    if !matches!(next, Number | Any) || zero {
                        return None;
                    }
                }
                _ => return None,
            }
        }
        sum.common(product, text)
    }

    pub(crate) fn channel(token: &Component) -> Option<Component> {
        let ts = super::super::from_wire(std::slice::from_ref(token));
        if !matches!(&ts[0].tok, Tok::Func(name, _) if !name.is_empty()) {
            return None;
        }
        Some(match operand(&ts[0], false)? {
            Any => Component::Ident("none".into()),
            Angle => Component::Dimension(0., "deg".into()),
            Percent => Component::Percent(0.),
            Number => Component::Number(0.),
            Length => return None,
        })
    }

    pub(crate) fn thickness(token: &Component) -> bool {
        let ts = super::super::from_wire(std::slice::from_ref(token));
        matches!(operand(&ts[0], true), Some(Any | Length | Percent))
    }
}

fn chan_math(name: &str, args: &[Vec<T>]) -> Option<ChanNum> {
    let vals: Option<Vec<ChanNum>> = args.iter().map(|a| chan_sum(a)).collect();
    let vals = vals?;
    let first = *vals.first()?;
    if vals.iter().any(|v| v.kind() != first.kind()) {
        return None;
    }
    let pick =
        |f: fn(f64, f64) -> f64| first.same(vals.iter().map(|v| v.value()).fold(first.value(), f));
    Some(match (name, vals.len()) {
        ("calc" | "", 1) => first,
        ("min", _) => pick(f64::min),
        ("max", _) => pick(f64::max),
        ("clamp", 3) => first.same(
            vals[1]
                .value()
                .clamp(first.value(), vals[2].value().max(first.value())),
        ),
        _ => return None,
    })
}

/// A length of one unit inside a math function, or a number.
#[derive(Clone, PartialEq)]
enum LenNum {
    Number(f64),
    Length(f64, String),
}

/// A term of a length expression that is a constant: a number, a length in a unit this
/// compiler reads, or such an expression in parentheses or a `calc()`.
fn len_term(t: &T) -> Option<LenNum> {
    match &t.tok {
        Tok::Number(n) => Some(LenNum::Number(f64::from(*n))),
        Tok::Ident(id) => calc_constant(id).map(|n| LenNum::Number(f64::from(n))),
        Tok::Dim(v, u) => unit(u, t).ok().map(|_| LenNum::Length(f64::from(*v), u.clone())),
        Tok::Func(f, args) if matches!(f.as_str(), "" | "calc") => match args.as_slice() {
            [arg] => len_sum(arg),
            _ => None,
        },
        _ => None,
    }
}

/// A sum of products of [`len_term`]s all of whose lengths have one unit: `2px * -1`,
/// `1rem + 0.5rem`, `(4px * 3) / 2`. `None` for anything a layout must resolve (two units, a
/// percentage) and for what is not a length expression (a length times a length).
fn len_sum(ts: &[T]) -> Option<LenNum> {
    let mut i = 0;
    let product = |i: &mut usize| -> Option<LenNum> {
        let mut acc = len_term(ts.get(*i)?)?;
        *i += 1;
        while let Some(op) = ts.get(*i).map(|t| &t.tok) {
            let multiply = match op {
                Tok::Delim('*') => true,
                Tok::Slash => false,
                _ => break,
            };
            let rhs = len_term(ts.get(*i + 1)?)?;
            *i += 2;
            acc = match (acc, rhs, multiply) {
                (LenNum::Number(a), LenNum::Number(b), true) => LenNum::Number(a * b),
                (LenNum::Length(a, u), LenNum::Number(b), true) | (LenNum::Number(b), LenNum::Length(a, u), true) => LenNum::Length(a * b, u),
                (LenNum::Number(a), LenNum::Number(b), false) if b != 0.0 => LenNum::Number(a / b),
                (LenNum::Length(a, u), LenNum::Number(b), false) if b != 0.0 => LenNum::Length(a / b, u),
                _ => return None,
            };
        }
        Some(acc)
    };
    let mut acc = product(&mut i)?;
    while let Some(op) = ts.get(i).map(|t| &t.tok) {
        let sign = match op {
            Tok::Delim('+') => 1.0,
            Tok::Delim('-') => -1.0,
            _ => return None,
        };
        i += 1;
        acc = match (acc, product(&mut i)?) {
            (LenNum::Number(a), LenNum::Number(b)) => LenNum::Number(a + sign * b),
            (LenNum::Length(a, u), LenNum::Length(b, v)) if u == v => LenNum::Length(a + sign * b, u),
            _ => return None,
        };
    }
    Some(acc)
}

/// A token with its math of constants folded: `calc(30 + 90)` is `120`, `calc(45deg * -1)` is
/// `-45deg`, `calc(2px * -1)` is `-2px`. How utility frameworks write a negative value
/// (Tailwind: `-z-10` is `z-index: calc(10 * -1)`), in places that take a plain number, angle
/// or length. A token that is no such expression is itself.
pub(crate) fn folded(t: &T) -> std::borrow::Cow<'_, T> {
    let Tok::Func(f, args) = &t.tok else {
        return std::borrow::Cow::Borrowed(t);
    };
    if !matches!(f.as_str(), "calc" | "min" | "max" | "clamp") {
        return std::borrow::Cow::Borrowed(t);
    }
    let length = || match (f.as_str(), args.as_slice()) {
        ("calc", [arg]) => match len_sum(arg) {
            Some(LenNum::Length(v, u)) => Some(Tok::Dim(v.clamp(f64::from(-CALC_MAX), f64::from(CALC_MAX)) as f32, u)),
            _ => None,
        },
        _ => None,
    };
    let tok = match chan_math(f, args) {
        Some(ChanNum::Number(v)) => Tok::Number(v as f32),
        Some(ChanNum::Pct(v)) => Tok::Pct(v as f32),
        Some(ChanNum::Angle(v)) => Tok::Dim(v as f32, "deg".to_owned()),
        None => match length() {
            Some(tok) => tok,
            None => return std::borrow::Cow::Borrowed(t),
        },
    };
    std::borrow::Cow::Owned(T {
        tok,
        at: t.at,
        len: t.len,
    })
}

fn degrees(t: &T) -> Option<f64> {
    let t = &*folded(t);
    Some(match &t.tok {
        Tok::Number(n) => f64::from(*n),
        Tok::Dim(n, u) => {
            let n = f64::from(*n);
            match u.as_str() {
                "deg" => n,
                "grad" => n * 0.9,
                "rad" => n.to_degrees(),
                "turn" => n * 360.0,
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// One channel of an absolute color: a number, a percentage of the channel, an angle for a
/// hue, or `none` (missing).
fn abs_channel(t: &T, f: &Func, i: usize) -> Result<Option<f64>, Problem> {
    let t = &*folded(t);
    if t.ident() == Some("none") {
        return Ok(None);
    }
    if f.hue == Some(i) {
        return degrees(t)
            .map(Some)
            .ok_or_else(|| t.problem("a hue is a number of degrees or an angle"));
    }
    match t.tok {
        Tok::Number(n) => Ok(Some(f64::from(n))),
        Tok::Pct(p) => Ok(Some(f64::from(p) / 100.0 * f.percent[i])),
        _ => Err(t.problem("expected a number, a percentage or `none`")),
    }
}

fn abs_alpha(t: &T) -> Result<Option<f64>, Problem> {
    let t = &*folded(t);
    if t.ident() == Some("none") {
        return Ok(None);
    }
    match t.tok {
        Tok::Number(n) => Ok(Some(f64::from(n).clamp(0.0, 1.0))),
        Tok::Pct(p) => Ok(Some((f64::from(p) / 100.0).clamp(0.0, 1.0))),
        _ => Err(t.problem("expected an alpha: a number, a percentage or `none`")),
    }
}

/// The channels and alpha of a function's arguments: `a b c / alpha` or the legacy `a, b, c,
/// alpha` (`rgb()` and `hsl()` only).
fn split_channels<'a>(
    t: &'a T,
    args: &'a [Vec<T>],
    legacy: bool,
) -> Result<(Vec<&'a T>, Option<&'a T>), Problem> {
    if args.len() > 1 {
        if !legacy {
            return Err(t.problem(
                "this color separates its channels with spaces: `oklch(70% 0.1 150 / 50%)`",
            ));
        }
        let all: Vec<&T> = args.iter().flatten().collect();
        return match all.as_slice() {
            [a, b, c] => Ok((vec![*a, *b, *c], None)),
            [a, b, c, d] => Ok((vec![*a, *b, *c], Some(*d))),
            _ => Err(t.problem("this color takes three channels and an alpha")),
        };
    }
    let ts = args.first().map(Vec::as_slice).unwrap_or(&[]);
    let (chans, alpha) = match ts.iter().position(|t| t.tok == Tok::Slash) {
        Some(i) => (&ts[..i], ts.get(i + 1)),
        None => (ts, None),
    };
    if chans.len() != 3
        || (alpha.is_none() && chans.len() != ts.len())
        || ts.len() > chans.len() + 2
    {
        return Err(t.problem("this color takes three channels, then `/` and an alpha"));
    }
    Ok((chans.iter().collect(), alpha))
}

/// An absolute color of a function.
fn absolute(t: &T, f: &Func, args: &[Vec<T>], legacy: bool) -> Result<Lit, Problem> {
    let (chans, alpha) = split_channels(t, args, legacy)?;
    let mut c = [None; 3];
    for (i, ch) in chans.iter().enumerate() {
        c[i] = abs_channel(ch, f, i)?;
    }
    let alpha = match alpha {
        Some(a) => abs_alpha(a)?,
        None => Some(1.0),
    };
    // CSS's clamping at parsed-value time.
    match f.model {
        ColorModel::Rgb => {
            for v in c.iter_mut().flatten() {
                *v = v.clamp(0.0, 255.0) / 255.0;
            }
        }
        ColorModel::Hsl | ColorModel::Hwb => {
            for v in c[1..].iter_mut().flatten() {
                *v = v.max(0.0);
            }
            if let Some(l) = c[2].as_mut().filter(|_| f.model == ColorModel::Hsl) {
                *l = l.clamp(0.0, 100.0);
            }
        }
        ColorModel::Lab | ColorModel::Lch => {
            if let Some(l) = c[0].as_mut() {
                *l = l.clamp(0.0, 100.0);
            }
            if let Some(ch) = c[1].as_mut().filter(|_| f.model == ColorModel::Lch) {
                *ch = ch.max(0.0);
            }
        }
        ColorModel::Oklab | ColorModel::Oklch => {
            if let Some(l) = c[0].as_mut() {
                *l = l.clamp(0.0, 1.0);
            }
            if let Some(ch) = c[1].as_mut().filter(|_| f.model == ColorModel::Oklch) {
                *ch = ch.max(0.0);
            }
        }
        _ => {}
    }
    Ok(Lit::Known(f.space, crate::color::Channels { c, alpha }))
}

/// A relative color (CSS Color 5 §4): `<fn>(from <color> c0 c1 c2 / alpha)`.
fn relative(t: &T, f: &Func, args: &[Vec<T>], space_word: bool) -> Result<Lit, Problem> {
    let help = "`oklch(from var(--brand) calc(l + 0.1) c h)`, `rgb(from currentcolor r g b / 50%)`";
    let [ts] = args else {
        return Err(t
            .problem("a relative color separates its channels with spaces")
            .help(help));
    };
    // `from <origin>`, then for `color()` the space, then the channels.
    let skip = if space_word { 3 } else { 2 };
    let Some(origin) = ts.get(1) else {
        return Err(t
            .problem("a relative color names its origin: `from <color>`")
            .help(help));
    };
    let rest = &ts[skip.min(ts.len())..];
    let (chans, alpha) = match rest.iter().position(|t| t.tok == Tok::Slash) {
        Some(i) => (&rest[..i], rest.get(i + 1)),
        None => (rest, None),
    };
    if chans.len() != 3 || rest.len() > chans.len() + 2 || (rest.len() == 4) {
        return Err(t
            .problem("a relative color takes three channels, then `/` and an alpha")
            .help(help));
    }
    let mut programs: [Vec<ChannelOp>; 4] = Default::default();
    for (i, ch) in chans.iter().enumerate() {
        programs[i] = channel_program(ch, f, Some(i))?;
    }
    programs[3] = match alpha {
        Some(a) => channel_program(a, f, None)?,
        None => vec![ChannelOp::Channel(3)],
    };
    match lit(origin)? {
        Lit::Known(space, ch) => {
            let (out_space, out) = crate::color::relative(f.model, (space, ch), &programs)
                .ok_or_else(|| t.problem("this relative color can't be computed"))?;
            Ok(Lit::Known(out_space, out))
        }
        Lit::Other(origin) => Ok(Lit::Other(Color::Expr(Box::new(ColorExpr::From {
            model: f.model,
            origin,
            channels: programs,
        })))),
    }
}

/// A channel of a relative color as a program: a number, a percentage of the channel, an
/// angle, a channel's keyword, `none`, or math of them (`calc()`, `min()`, …).
fn channel_program(t: &T, f: &Func, channel: Option<usize>) -> Result<Vec<ChannelOp>, Problem> {
    let mut out = Vec::new();
    term(t, f, channel, &mut out)?;
    if out.len() > ColorExpr::MAX_OPS {
        return Err(t.problem("this channel's math is too long"));
    }
    Ok(out)
}

fn num(v: f64) -> ChannelOp {
    ChannelOp::Number(Num(v as f32))
}

fn term(t: &T, f: &Func, channel: Option<usize>, out: &mut Vec<ChannelOp>) -> Result<(), Problem> {
    match &t.tok {
        Tok::Number(n) => out.push(num(f64::from(*n))),
        Tok::Pct(p) => {
            let of = channel.map_or(1.0, |i| f.percent[i]);
            out.push(num(f64::from(*p) / 100.0 * of));
        }
        Tok::Dim(..) => out.push(num(
            degrees(t).ok_or_else(|| t.problem("expected an angle"))?
        )),
        Tok::Ident(name) => {
            let name = name.to_ascii_lowercase();
            if name == "none" {
                out.push(num(0.0));
            } else if name == "alpha" {
                out.push(ChannelOp::Channel(3));
            } else if let Some(i) = f.names.iter().position(|n| *n == name) {
                out.push(ChannelOp::Channel(i as u8));
            } else {
                let mut known: Vec<&str> = f.names.to_vec();
                known.push("alpha");
                return Err(t
                    .problem(format!("`{name}` is not a channel of this color"))
                    .help(format!("its channels are {}", known.join(", "))));
            }
        }
        Tok::Func(name, args) if name.is_empty() || name == "calc" => {
            let [ts] = args.as_slice() else {
                return Err(t.problem("`calc()` takes one expression"));
            };
            let mut at = 0;
            sum_program(ts, &mut at, f, channel, out)?;
            if at != ts.len() {
                return Err(ts[at].problem("expected `+`, `-`, `*` or `/`"));
            }
        }
        Tok::Func(name, args) => {
            let op = match name.as_str() {
                "min" => ChannelFn::Min,
                "max" => ChannelFn::Max,
                "clamp" => ChannelFn::Clamp,
                "abs" => ChannelFn::Abs,
                "sign" => ChannelFn::Sign,
                "round" => ChannelFn::Round,
                "mod" => ChannelFn::Mod,
                "rem" => ChannelFn::Rem,
                "pow" => ChannelFn::Pow,
                "sqrt" => ChannelFn::Sqrt,
                "exp" => ChannelFn::Exp,
                "log" => ChannelFn::Log,
                "sin" => ChannelFn::Sin,
                "cos" => ChannelFn::Cos,
                "tan" => ChannelFn::Tan,
                "asin" => ChannelFn::Asin,
                "acos" => ChannelFn::Acos,
                "atan" => ChannelFn::Atan,
                "atan2" => ChannelFn::Atan2,
                "hypot" => ChannelFn::Hypot,
                _ => return Err(t.problem(format!("`{name}()` is not math of a channel"))),
            };
            // `min()` and `max()` take any number of arguments: a chain of the operation.
            let variadic = matches!(op, ChannelFn::Min | ChannelFn::Max | ChannelFn::Hypot);
            let arity = op.arity();
            let n = args.len();
            let fits = if variadic {
                n >= 1
            } else if op == ChannelFn::Round {
                n == 1 || n == 2
            } else {
                n == arity
            };
            if !fits {
                return Err(t.problem(format!("`{name}()` takes {arity} arguments")));
            }
            for (k, a) in args.iter().enumerate() {
                let mut at = 0;
                sum_program(a, &mut at, f, channel, out)?;
                if at != a.len() {
                    return Err(a[at].problem("expected `+`, `-`, `*` or `/`"));
                }
                if variadic && k > 0 {
                    out.push(ChannelOp::Apply(op));
                }
            }
            if op == ChannelFn::Round && n == 1 {
                out.push(num(1.0));
            }
            if !variadic {
                out.push(ChannelOp::Apply(op));
            }
        }
        _ => return Err(t.problem("expected a number, a percentage, an angle or a channel")),
    }
    Ok(())
}

fn sum_program(
    ts: &[T],
    at: &mut usize,
    f: &Func,
    ch: Option<usize>,
    out: &mut Vec<ChannelOp>,
) -> Result<(), Problem> {
    product_program(ts, at, f, ch, out)?;
    while let Some(Tok::Delim(op @ ('+' | '-'))) = ts.get(*at).map(|t| &t.tok) {
        let op = if *op == '+' {
            ChannelFn::Add
        } else {
            ChannelFn::Sub
        };
        *at += 1;
        product_program(ts, at, f, ch, out)?;
        out.push(ChannelOp::Apply(op));
    }
    Ok(())
}

fn product_program(
    ts: &[T],
    at: &mut usize,
    f: &Func,
    ch: Option<usize>,
    out: &mut Vec<ChannelOp>,
) -> Result<(), Problem> {
    let first = ts
        .get(*at)
        .ok_or_else(|| Problem::new(0, 1, "`calc()` ends too early"))?;
    *at += 1;
    term(first, f, ch, out)?;
    while let Some(Tok::Delim(op @ ('*' | '/'))) = ts.get(*at).map(|t| &t.tok) {
        let op = if *op == '*' {
            ChannelFn::Mul
        } else {
            ChannelFn::Div
        };
        *at += 1;
        let t = ts
            .get(*at)
            .ok_or_else(|| Problem::new(0, 1, "`calc()` ends too early"))?;
        *at += 1;
        term(t, f, ch, out)?;
        out.push(ChannelOp::Apply(op));
    }
    Ok(())
}

/// A color, at full precision while it is known.
fn lit(t: &T) -> Result<Lit, Problem> {
    match &t.tok {
        Tok::Func(name, args) => {
            let relative_args =
                args.first().and_then(|a| a.first()).and_then(T::ident) == Some("from");
            if let Some(f) = func(name) {
                if relative_args {
                    return relative(t, &f, args, false);
                }
                let legacy = matches!(f.model, ColorModel::Rgb | ColorModel::Hsl);
                return absolute(t, &f, args, legacy);
            }
            match name.as_str() {
                "color" => {
                    let ts = args.first().map(Vec::as_slice).unwrap_or(&[]);
                    let at = usize::from(relative_args) * 2;
                    let Some(word) = ts.get(at) else {
                        return Err(t.problem(
                            "`color()` names its color space: `color(display-p3 1 0 0)`",
                        ));
                    };
                    let name = word
                        .ident()
                        .map(str::to_ascii_lowercase)
                        .unwrap_or_default();
                    let space = color_space(&name)
                        .filter(|s| {
                            !matches!(
                                s,
                                ColorSpace::Lab
                                    | ColorSpace::Lch
                                    | ColorSpace::Oklab
                                    | ColorSpace::Oklch
                                    | ColorSpace::Hsl
                                    | ColorSpace::Hwb
                            )
                        })
                        .ok_or_else(|| {
                            word.problem(format!("`{name}` is not a color space of `color()`"))
                                .maybe_help(did_you_mean(&name, SPACES[..8].iter().copied()))
                        })?;
                    let f = color_fn(space);
                    if relative_args {
                        return relative(t, &f, args, true);
                    }
                    let mut rest = ts.to_vec();
                    rest.remove(0);
                    absolute(t, &f, &[rest], false)
                }
                "color-mix" => color_mix(t, args),
                _ => Ok(Lit::of(color(t)?)),
            }
        }
        _ => Ok(Lit::of(color(t)?)),
    }
}

pub(crate) fn is_color_function(name: &str) -> bool {
    func(name).is_some() || matches!(name, "color" | "color-mix")
}

/// A color: hex, a named color, a role, `currentcolor`, `transparent`, every color function of
/// CSS Color 4 and 5 (`rgb()`, `hsl()`, `hwb()`, `lab()`, `lch()`, `oklab()`, `oklch()`,
/// `color()`, relative colors, `color-mix()`). A color outside sRGB is display-p3; one of
/// a role or `currentcolor` is an expression the core or the host computes.
pub(crate) fn color(t: &T) -> Result<Color, Problem> {
    match &t.tok {
        Tok::Hash(h) => hex(h).ok_or_else(|| {
            t.problem(format!("`#{h}` is not a color"))
                .help("use #rgb, #rgba, #rrggbb or #rrggbbaa")
        }),
        Tok::Ident(name) => {
            let lower = name.to_ascii_lowercase();
            if lower == "currentcolor" {
                return Ok(Color::Current);
            }
            if let Some(c) = system_color(&lower) {
                return Ok(c);
            }
            named_color(&lower).ok_or_else(|| {
                let names = [
                    "black",
                    "white",
                    "red",
                    "green",
                    "blue",
                    "gray",
                    "orange",
                    "purple",
                    "yellow",
                    "pink",
                    "transparent",
                ];
                t.problem(format!("`{name}` is not a color"))
                    .maybe_help(did_you_mean(&lower, names))
            })
        }
        Tok::Func(f, _) if f == "var" => {
            let Some((name, at)) = var_name(t) else {
                return Err(t.problem("`var()` names a custom property: `var(--label)`"));
            };
            if let Some(role) = color_role(name) {
                return Ok(Color::Role(role));
            }
            Err(at
                .problem(format!("`{name}` is not a color role"))
                .maybe_help(did_you_mean(
                    name,
                    role_names().collect::<Vec<_>>().iter().map(String::as_str),
                )))
        }
        Tok::Func(f, _) if is_color_function(f) => {
            Ok(lit(t)?.color())
        }
        _ => Err(t.problem("expected a color")),
    }
}

/// `in <space> [<method> hue]?` (CSS Color 4 §12): a color interpolation method, of
/// `color-mix()` and of gradients. `ts` starts with `in`.
pub(crate) fn interpolation(ts: &[T], whole: &T) -> Result<(ColorSpace, HueMethod), Problem> {
    let name = ts
        .get(1)
        .and_then(T::ident)
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let sp = color_space(&name).ok_or_else(|| {
        ts.get(1)
            .unwrap_or(whole)
            .problem(format!("`{name}` is not a color space"))
            .maybe_help(did_you_mean(&name, SPACES.iter().copied()))
    })?;
    let hue = match ts.get(2..).unwrap_or(&[]) {
        [] => HueMethod::Shorter,
        [m, h] if h.ident() == Some("hue") => {
            if crate::color::hue_index(sp).is_none() {
                return Err(m.problem(format!("`{name}` has no hue to interpolate")));
            }
            match m.ident() {
                Some("shorter") => HueMethod::Shorter,
                Some("longer") => HueMethod::Longer,
                Some("increasing") => HueMethod::Increasing,
                Some("decreasing") => HueMethod::Decreasing,
                _ => {
                    return Err(m.problem(
                        "a hue method is `shorter`, `longer`, `increasing` or `decreasing`",
                    ));
                }
            }
        }
        _ => {
            return Err(ts[0].problem("`in <space>`, then for a polar space `<method> hue`"));
        }
    };
    Ok((sp, hue))
}

/// Whether a color is written in a legacy syntax — hex, a named color, `rgb()`, `hsl()`, `hwb()`,
/// a system color (a role), `currentcolor`: a gradient of only such colors interpolates in sRGB
/// (CSS Color 4 §12.1), as browsers do.
pub(crate) fn is_legacy(t: &T) -> bool {
    match &t.tok {
        Tok::Hash(_) | Tok::Ident(_) => true,
        Tok::Func(f, args) if matches!(f.as_str(), "rgb" | "rgba" | "hsl" | "hsla" | "hwb") => {
            args.first().and_then(|a| a.first()).and_then(T::ident) != Some("from")
        }
        Tok::Func(f, _) => f == "var",
        _ => false,
    }
}

/// An angle in degrees: `deg`, `rad`, `turn`, `grad`, or 0.
pub(crate) fn angle_deg(t: &T) -> Result<f32, Problem> {
    angle(t)
}

/// `color-mix(in <space> <hue> hue?, <color> <percentage>?, <color> <percentage>?)` (CSS Color 5
/// §2), `in` optional (Oklab). Known colors mix here; a role or `currentcolor` makes an
/// expression.
fn color_mix(t: &T, args: &[Vec<T>]) -> Result<Lit, Problem> {
    const HELP: &str = "`color-mix(in oklab, #0a84ff 15%, transparent)`";
    let (space, hue, colors) = match args {
        [space, first, second] if space.first().and_then(T::ident) == Some("in") => {
            let (sp, hue) = interpolation(space, t).map_err(|p| p.help(HELP))?;
            (sp, hue, [first, second])
        }
        [first, second] => (ColorSpace::Oklab, HueMethod::Shorter, [first, second]),
        _ => {
            return Err(t
                .problem("`color-mix()` takes a color space and two colors")
                .help(HELP));
        }
    };
    // A color and an optional percentage, in either order.
    let part = |ts: &[T]| -> Result<(Lit, Option<f32>), Problem> {
        let (mut c, mut share) = (None, None);
        for p in ts {
            if let Tok::Pct(v) = p.tok {
                if !(0.0..=100.0).contains(&v) {
                    return Err(p.problem("a share of `color-mix()` is from 0% to 100%"));
                }
                if share.replace(v).is_some() {
                    return Err(p.problem("a color of `color-mix()` takes one percentage"));
                }
                continue;
            }
            if c.replace(lit(p)?).is_some() {
                return Err(p.problem("one color here").help(HELP));
            }
        }
        c.map(|c| (c, share)).ok_or_else(|| {
            ts.first()
                .unwrap_or(t)
                .problem("a color is missing")
                .help(HELP)
        })
    };
    let ((a, pa), (b, pb)) = (part(colors[0])?, part(colors[1])?);
    let (share, fade) = ColorExpr::shares(pa, pb)
        .ok_or_else(|| t.problem("the shares of `color-mix()` add up to 0%"))?;
    Ok(match (a, b) {
        (Lit::Known(sa, ca), Lit::Known(sb, cb)) => Lit::Known(
            space,
            crate::color::mix(
                space,
                hue,
                (sa, ca),
                (sb, cb),
                f64::from(share),
                f64::from(fade),
            ),
        ),
        (a, b) => Lit::Other(Color::Expr(Box::new(ColorExpr::Mix {
            space,
            hue,
            a: a.color(),
            pa: pa.map(Num),
            b: b.color(),
            pb: pb.map(Num),
        }))),
    })
}

/// A length unit of the subset.
fn unit(u: &str, t: &T) -> Result<LengthUnit, Problem> {
    match u {
        "px" => Ok(LengthUnit::Px),
        "rem" => Ok(LengthUnit::Rem),
        "em" => Ok(LengthUnit::Em),
        // Of the surface; `vi`/`vb` are `vw`/`vh` in horizontal text, `lv*` are `v*`.
        "vw" | "vi" | "lvw" | "lvi" => Ok(LengthUnit::Vw),
        "vh" | "vb" | "lvh" | "lvb" => Ok(LengthUnit::Vh),
        "vmin" | "lvmin" => Ok(LengthUnit::Vmin),
        "vmax" | "lvmax" => Ok(LengthUnit::Vmax),
        "svw" | "svi" => Ok(LengthUnit::Svw),
        "svh" | "svb" => Ok(LengthUnit::Svh),
        "svmin" => Ok(LengthUnit::Svmin),
        "svmax" => Ok(LengthUnit::Svmax),
        "dvw" | "dvi" => Ok(LengthUnit::Dvw),
        "dvh" | "dvb" => Ok(LengthUnit::Dvh),
        "dvmin" => Ok(LengthUnit::Dvmin),
        "dvmax" => Ok(LengthUnit::Dvmax),
        // Of the nearest size container; `cqi`/`cqb` are `cqw`/`cqh`.
        "cqw" | "cqi" => Ok(LengthUnit::Cqw),
        "cqh" | "cqb" => Ok(LengthUnit::Cqh),
        "cqmin" => Ok(LengthUnit::Cqmin),
        "cqmax" => Ok(LengthUnit::Cqmax),
        "pt" => Err(t
            .problem("`pt` is not a unit of nucss")
            .help("`px` is a logical point")),
        _ => Err(t
            .problem(format!("`{u}` is not a length unit"))
            .maybe_help(did_you_mean(
                u,
                ["px", "rem", "em", "vw", "vh", "dvh", "svh"],
            ))),
    }
}

/// A plain length: `12px`, `1.5rem`, `0`, or an expression of constants that is one
/// (`calc(2px * -1)`).
pub(crate) fn length(t: &T) -> Result<Length, Problem> {
    let t = &*folded(t);
    match &t.tok {
        Tok::Dim(v, u) => Ok(Length {
            value: *v,
            unit: unit(u, t)?,
        }),
        Tok::Number(n) if *n == 0.0 => Ok(Length::px(0.0)),
        Tok::Number(_) => Err(t
            .problem("a length needs a unit")
            .help("write `px`, `rem` or `em`")),
        _ => Err(t.problem("expected a length")),
    }
}

/// What a length position may hold.
pub(crate) enum Len {
    Length(Length),
    Percent(f32),
    Auto,
    /// `none` of `max-width`, `max-height`.
    None,
    Calc(Calc),
}

const CALC_FNS: [&str; 5] = ["calc", "min", "max", "clamp", "env"];

/// Whether `name` is a function of a length expression.
pub(crate) fn is_calc(name: &str) -> bool {
    CALC_FNS.contains(&name)
}

/// A length, a percentage, `auto`, `none`, or a length expression.
pub(crate) fn len(t: &T) -> Result<Len, Problem> {
    match &t.tok {
        Tok::Pct(p) => Ok(Len::Percent(*p)),
        Tok::Ident(i) if i == "auto" => Ok(Len::Auto),
        Tok::Ident(i) if i == "none" => Ok(Len::None),
        Tok::Func(f, _) if CALC_FNS.contains(&f.as_str()) => Ok(Len::Calc(calc(t)?)),
        _ => Ok(Len::Length(length(t)?)),
    }
}

/// A `<length-percentage>`.
pub(crate) fn length_percentage(t: &T) -> Result<Result<LengthPercentage, Calc>, Problem> {
    match len(t)? {
        Len::Length(l) => Ok(Ok(LengthPercentage::Length(l))),
        Len::Percent(p) => Ok(Ok(LengthPercentage::Percent(p))),
        Len::Calc(c) => Ok(Err(c)),
        Len::Auto | Len::None => Err(t.problem("expected a length or a percentage")),
    }
}

/// A `<length-percentage> | auto`; `none` when `none_ok` (it is `auto` on the wire).
pub(crate) fn dimension(t: &T, none_ok: bool) -> Result<Result<Dimension, Calc>, Problem> {
    match len(t)? {
        Len::Length(l) => Ok(Ok(Dimension::Length(l))),
        Len::Percent(p) => Ok(Ok(Dimension::Percent(p))),
        Len::Auto => Ok(Ok(Dimension::Auto)),
        Len::None if none_ok => Ok(Ok(Dimension::Auto)),
        Len::None => Err(t.problem("`none` is not a value of this property")),
        Len::Calc(c) => Ok(Err(c)),
    }
}

/// A text length by an expression: `calc()`, `min()`, `max()`, `clamp()` of
/// lengths — of percentages too where `percent` says the property takes them. The core computes
/// it to points with the node's font size and its viewport, so it reads no `env()`. `None` when
/// `t` is no such function; an expression of numbers alone is left to the property's own
/// grammar (`folded`).
pub(crate) fn text_calc(t: &T, name: &str, percent: bool) -> Option<Result<Calc, Problem>> {
    let Tok::Func(f, _) = &t.tok else {
        return None;
    };
    if !is_calc(f) || matches!(folded(t).tok, Tok::Number(_) | Tok::Pct(_)) {
        return None;
    }
    Some(calc(t).and_then(|c| {
        if c.reads_env() {
            return Err(t
                .problem(format!(
                    "`{name}` reads no `env()`: a text length is of the font"
                ))
                .help("write it with `rem`, `em` or a viewport unit: `calc(1rem + 1vw)`"));
        }
        if !percent && c.has_percent() {
            return Err(t.problem(format!("`{name}` takes no percentage")));
        }
        Ok(c)
    }))
}

/// `env()`, `calc()`, `min()`, `max()`, `clamp()`.
pub(crate) fn calc(t: &T) -> Result<Calc, Problem> {
    match &t.tok {
        Tok::Func(f, args) => match f.as_str() {
            "env" => {
                let name = args
                    .first()
                    .and_then(|a| a.first())
                    .ok_or_else(|| t.problem("`env()` names a variable"))?;
                let n = name
                    .ident()
                    .ok_or_else(|| name.problem("expected a variable name"))?;
                let var = EnvVar::from_name(n).ok_or_else(|| {
                    name.problem(format!("`{n}` is not an environment variable"))
                        .maybe_help(did_you_mean(n, EnvVar::ALL.iter().filter_map(|v| v.name())))
                })?;
                match args.get(1) {
                    Some(fb) => Ok(Calc::env_or(var, sum(fb, t)?)),
                    None => Ok(Calc::env(var)),
                }
            }
            "calc" => {
                let [a] = args.as_slice() else {
                    return Err(t.problem("`calc()` takes one expression"));
                };
                sum(a, t)
            }
            "min" | "max" => {
                if args.is_empty() {
                    return Err(t.problem(format!("`{f}()` takes values")));
                }
                let terms = args
                    .iter()
                    .map(|a| sum(a, t))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(if f == "min" {
                    Calc::min(terms)
                } else {
                    Calc::max(terms)
                })
            }
            "clamp" => {
                let [lo, v, hi] = args.as_slice() else {
                    return Err(t.problem("`clamp()` takes a minimum, a value and a maximum"));
                };
                Ok(Calc::clamp(sum(lo, t)?, sum(v, t)?, sum(hi, t)?))
            }
            _ => Err(t.problem(format!("`{f}()` is not a length expression"))),
        },
        Tok::Pct(p) => Ok(Calc::Percent(*p)),
        _ => Ok(Calc::Length(length(t)?)),
    }
}

/// A sum of products: `a + b - c * 2`, over lengths, expressions and parenthesized sums.
fn sum(ts: &[T], whole: &T) -> Result<Calc, Problem> {
    if ts.is_empty() {
        return Err(whole.problem("an empty expression"));
    }
    let mut terms = Vec::new();
    let mut i = 0;
    let mut sign = 1.0f32;
    while i < ts.len() {
        let (term, next) = product(ts, i, whole)?;
        terms.push(if sign < 0.0 { term.scale(-1.0) } else { term });
        i = next;
        if i < ts.len() {
            sign = match ts[i].tok {
                Tok::Delim('+') => 1.0,
                Tok::Delim('-') => -1.0,
                _ => return Err(ts[i].problem("expected `+` or `-`")),
            };
            i += 1;
        }
    }
    Ok(if terms.len() == 1 {
        terms.remove(0)
    } else {
        Calc::sum(terms)
    })
}

fn product(ts: &[T], mut i: usize, whole: &T) -> Result<(Calc, usize), Problem> {
    let mut acc: Option<Calc> = None;
    let mut k = 1.0f32;
    loop {
        let t = ts
            .get(i)
            .ok_or_else(|| whole.problem("an expression ends early"))?;
        // A number, a constant, or an expression of numbers alone — `(3 + 4)`, `calc(2 * 3)`,
        // `min(2, 3)` — is a factor (CSS Values 4 §10.8: `<number>` terms type-check with any).
        if let Some(n) = number_of(t) {
            k *= n;
        } else {
            match &t.tok {
                Tok::Func(f, args) if f.is_empty() => {
                    // `(…)`: cssparser gives a parenthesized block as an anonymous function.
                    let inner: Vec<T> = args.iter().flatten().cloned().collect();
                    acc = Some(sum(&inner, whole)?);
                }
                _ => {
                    if acc.is_some() {
                        return Err(t.problem("two lengths can't be multiplied"));
                    }
                    acc = Some(calc(t)?);
                }
            }
        }
        i += 1;
        match ts.get(i).map(|t| &t.tok) {
            Some(Tok::Delim('*')) => i += 1,
            Some(Tok::Slash) => {
                let d = ts
                    .get(i + 1)
                    .ok_or_else(|| whole.problem("a division ends early"))?;
                match number_of(d) {
                    Some(n) if n != 0.0 => k /= n,
                    _ => return Err(d.problem("a length is divided only by a number other than 0")),
                }
                i += 2;
                if !matches!(ts.get(i).map(|t| &t.tok), Some(Tok::Delim('*'))) {
                    break;
                }
                i += 1;
            }
            _ => break,
        }
    }
    let c = acc.ok_or_else(|| whole.problem("an expression needs a length"))?;
    Ok((if k == 1.0 { c } else { c.scale(k) }, i))
}

/// The value of a number term of `calc()`: a number, a constant, or a parenthesized sum or math
/// function (`calc()`, `min()`, `max()`, `clamp()`) of numbers alone. `None` when the term has
/// a length or a percentage, or a number expression divides by 0.
fn number_of(t: &T) -> Option<f32> {
    match &t.tok {
        Tok::Number(n) => Some(*n),
        Tok::Ident(id) => calc_constant(id),
        Tok::Func(f, args) => {
            let vals = args
                .iter()
                .map(|a| number_sum(a))
                .collect::<Option<Vec<f32>>>()?;
            match (f.as_str(), vals.as_slice()) {
                ("" | "calc", [v]) => Some(*v),
                ("min", [_, ..]) => vals.iter().copied().reduce(f32::min),
                ("max", [_, ..]) => vals.iter().copied().reduce(f32::max),
                // CSS Values 4 §10.4: `max(lo, min(v, hi))`.
                ("clamp", [lo, v, hi]) => Some(lo.max(v.min(*hi))),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A sum of products of number terms ([`number_of`]); `None` when any term isn't one.
fn number_sum(ts: &[T]) -> Option<f32> {
    let mut i = 0;
    let mut total = 0.0f32;
    let mut sign = 1.0f32;
    loop {
        let mut v = number_of(ts.get(i)?)?;
        i += 1;
        loop {
            match ts.get(i).map(|t| &t.tok) {
                Some(Tok::Delim('*')) => v *= number_of(ts.get(i + 1)?)?,
                Some(Tok::Slash) => {
                    let d = number_of(ts.get(i + 1)?)?;
                    if d == 0.0 {
                        return None;
                    }
                    v /= d;
                }
                _ => break,
            }
            i += 2;
        }
        total += sign * v;
        match ts.get(i).map(|t| &t.tok) {
            None => return Some(total),
            Some(Tok::Delim('+')) => sign = 1.0,
            Some(Tok::Delim('-')) => sign = -1.0,
            _ => return None,
        }
        i += 1;
    }
}

/// The largest length a calculation gives (CSS Values 4 §10.9: an infinite result is clamped to
/// the largest the implementation represents): Chrome's largest layout unit, in px.
pub(crate) const CALC_MAX: f32 = 33_554_428.0;

/// A numeric constant of `calc()` (CSS Values 4 §10.7.1): `infinity` (`calc(infinity * 1px)`
/// is how Tailwind 4 writes a full radius), `-infinity`, `pi`, `e`, `NaN` (which a clamped
/// result makes 0).
fn calc_constant(id: &str) -> Option<f32> {
    match id.to_ascii_lowercase().as_str() {
        "infinity" => Some(CALC_MAX),
        "-infinity" => Some(-CALC_MAX),
        "pi" => Some(std::f32::consts::PI),
        "e" => Some(std::f32::consts::E),
        "nan" => Some(0.0),
        _ => None,
    }
}

/// A number, or an expression of numbers (`calc(1.5 * -1)`).
pub(crate) fn number(t: &T) -> Result<f32, Problem> {
    match folded(t).tok {
        Tok::Number(n) => Ok(n),
        _ => Err(t.problem("expected a number")),
    }
}

/// An integer, or an expression of numbers (`calc(10 * -1)`), whose result is rounded to the
/// nearest integer, a half upwards (CSS Values 4 §10.9). A written number with a fraction is
/// not one.
pub(crate) fn integer(t: &T) -> Option<i32> {
    let math = matches!(t.tok, Tok::Func(..));
    match folded(t).tok {
        Tok::Number(n) if n.abs() <= i32::MAX as f32 && (math || n.fract() == 0.0) => {
            Some((n + 0.5).floor() as i32)
        }
        _ => None,
    }
}

/// A token as [`folded`] gives it, a math function's number rounded as an integer is
/// ([`integer`]): for a position that takes an integer among other things (a grid line).
pub(crate) fn folded_integer(t: &T) -> T {
    match (&t.tok, integer(t)) {
        (Tok::Func(..), Some(n)) => T {
            tok: Tok::Number(n as f32),
            at: t.at,
            len: t.len,
        },
        _ => folded(t).into_owned(),
    }
}

/// A time in ms: `200ms`, `0.2s`, `0`.
pub(crate) fn time(t: &T) -> Result<f32, Problem> {
    match &t.tok {
        Tok::Dim(v, u) if u == "ms" => Ok(*v),
        Tok::Dim(v, u) if u == "s" => Ok(v * 1000.0),
        Tok::Number(n) if *n == 0.0 => Ok(0.0),
        _ => Err(t.problem("expected a time: `200ms` or `0.2s`")),
    }
}

/// An easing.
pub(crate) fn easing(t: &T) -> Result<Easing, Problem> {
    match &t.tok {
        Tok::Ident(i) => match i.as_str() {
            "ease" => Ok(Easing::Ease),
            "linear" => Ok(Easing::Linear),
            "ease-in" => Ok(Easing::EaseIn),
            "ease-out" => Ok(Easing::EaseOut),
            "ease-in-out" => Ok(Easing::EaseInOut),
            "step-start" => Ok(Easing::Steps(1, StepPosition::JumpStart)),
            "step-end" => Ok(Easing::Steps(1, StepPosition::JumpEnd)),
            _ => Err(t
                .problem(format!("`{i}` is not an easing"))
                .maybe_help(did_you_mean(
                    i,
                    [
                        "ease",
                        "linear",
                        "ease-in",
                        "ease-out",
                        "ease-in-out",
                        "step-start",
                        "step-end",
                    ],
                ))),
        },
        Tok::Func(f, args) if f == "cubic-bezier" => {
            let n: Vec<f32> = args
                .iter()
                .map(|a| match a.as_slice() {
                    [x] => number(x),
                    _ => Err(t.problem("`cubic-bezier()` takes four numbers")),
                })
                .collect::<Result<_, _>>()?;
            match n.as_slice() {
                [x1, y1, x2, y2] if (0.0..=1.0).contains(x1) && (0.0..=1.0).contains(x2) => {
                    Ok(Easing::CubicBezier(*x1, *y1, *x2, *y2))
                }
                [_, _, _, _] => Err(t.problem("the x of `cubic-bezier()` points are from 0 to 1")),
                _ => Err(t.problem("`cubic-bezier()` takes four numbers")),
            }
        }
        Tok::Func(f, args) if f == "steps" => steps(t, args),
        Tok::Func(f, args) if f == "linear" => linear(t, args),
        Tok::Func(f, args) if f == "-nuc-spring" => spring(t, args),
        _ => Err(t.problem("expected an easing")),
    }
}

/// Whether a component is written as an easing function — its mistakes are the easing's, not
/// a property's or a name's in a shorthand.
pub(crate) fn is_easing_function(t: &T) -> bool {
    matches!(&t.tok, Tok::Func(f, _) if matches!(f.as_str(), "cubic-bezier" | "steps" | "linear" | "-nuc-spring"))
}

/// `steps(<n>[, <position>])` (CSS Easing 1).
fn steps(t: &T, args: &[Vec<T>]) -> Result<Easing, Problem> {
    let usage = "`steps()` takes a number of steps and a position: `steps(4, jump-end)`";
    let (n, pos) = match args {
        [n] => (n, None),
        [n, p] => (n, Some(p)),
        _ => return Err(t.problem(usage)),
    };
    let n = match n.as_slice() {
        [x] => match x.tok {
            Tok::Number(v) if v.fract() == 0.0 && (1.0..=f32::from(u16::MAX)).contains(&v) => {
                v as u16
            }
            _ => return Err(x.problem("the number of `steps()` is a whole number from 1")),
        },
        _ => return Err(t.problem(usage)),
    };
    let pos = match pos.map(Vec::as_slice) {
        None => StepPosition::JumpEnd,
        Some([p]) => match p.ident() {
            Some("jump-start" | "start") => StepPosition::JumpStart,
            Some("jump-end" | "end") => StepPosition::JumpEnd,
            Some("jump-none") => StepPosition::JumpNone,
            Some("jump-both") => StepPosition::JumpBoth,
            _ => {
                return Err(p.problem(
                    "a position of `steps()` is `jump-start`, `jump-end`, `jump-none`, \
                     `jump-both`, `start` or `end`",
                ));
            }
        },
        Some(_) => return Err(t.problem(usage)),
    };
    if pos == StepPosition::JumpNone && n < 2 {
        return Err(t.problem("`steps()` with `jump-none` takes at least 2 steps"));
    }
    Ok(Easing::Steps(n, pos))
}

/// `linear(<output> [<input>%]{0,2}, …)` (CSS Easing 2): its points with every input
/// filled in, as CSS does — the first 0, the last 1, the missing ones spread evenly between
/// their neighbours, each at least the largest before it.
fn linear(t: &T, args: &[Vec<T>]) -> Result<Easing, Problem> {
    // (output, input if given) per point.
    let mut raw: Vec<(f32, Option<f32>)> = Vec::new();
    for a in args {
        let Some((out, inputs)) = a.split_first() else {
            return Err(t.problem("`linear()` takes points: `linear(0, 0.25 75%, 1)`"));
        };
        let out = match out.tok {
            Tok::Number(v) if v.is_finite() => v,
            _ => return Err(out.problem("a point of `linear()` starts with a number: its output")),
        };
        if inputs.len() > 2 {
            return Err(inputs[2].problem("a point of `linear()` has at most two inputs"));
        }
        if inputs.is_empty() {
            raw.push((out, None));
        }
        for i in inputs {
            match i.tok {
                Tok::Pct(p) if (0.0..=100.0).contains(&p) => raw.push((out, Some(p / 100.0))),
                Tok::Pct(_) => return Err(i.problem("an input of `linear()` is from 0% to 100%")),
                _ => return Err(i.problem("an input of `linear()` is a percentage")),
            }
        }
    }
    if raw.len() < 2 {
        return Err(t.problem("`linear()` takes at least two points: `linear(0, 1)`"));
    }
    if raw.len() > Easing::MAX_POINTS {
        return Err(t.problem(format!(
            "`linear()` takes at most {} points",
            Easing::MAX_POINTS
        )));
    }
    let last = raw.len() - 1;
    if raw[0].1.is_none() {
        raw[0].1 = Some(0.0);
    }
    if raw[last].1.is_none() {
        raw[last].1 = Some(1.0);
    }
    // Each input at least the largest before it.
    let mut max = 0.0f32;
    for p in &mut raw {
        if let Some(i) = &mut p.1 {
            *i = i.max(max);
            max = *i;
        }
    }
    // Runs of missing inputs spread evenly between the known ones around them.
    let mut i = 0;
    while i < raw.len() {
        if raw[i].1.is_some() {
            i += 1;
            continue;
        }
        let start = i - 1;
        let mut end = i;
        while raw[end].1.is_none() {
            end += 1;
        }
        let (a, b) = (raw[start].1.unwrap_or(0.0), raw[end].1.unwrap_or(1.0));
        let steps = (end - start) as f32;
        for (k, p) in raw.iter_mut().enumerate().take(end).skip(start + 1) {
            p.1 = Some(a + (b - a) * (k - start) as f32 / steps);
        }
        i = end;
    }
    let points: Vec<LinearPoint> = raw
        .into_iter()
        .map(|(output, input)| LinearPoint {
            input: input.unwrap_or(0.0),
            output,
        })
        .collect();
    Ok(Easing::Points(points.into()))
}

/// `-nuc-spring(<bounce>?)`: a bounce from −1 to 1, 0 without one.
fn spring(t: &T, args: &[Vec<T>]) -> Result<Easing, Problem> {
    match args {
        [] => Ok(Easing::Spring(0.0)),
        [a] if a.is_empty() => Ok(Easing::Spring(0.0)),
        [a] => match a.as_slice() {
            [x] => match x.tok {
                Tok::Number(b) if (-1.0..=1.0).contains(&b) => Ok(Easing::Spring(b)),
                Tok::Number(_) => Err(x.problem("the bounce of `-nuc-spring()` is from -1 to 1")),
                _ => Err(x.problem("`-nuc-spring()` takes a bounce: `-nuc-spring(0.3)`")),
            },
            _ => Err(t.problem("`-nuc-spring()` takes a bounce: `-nuc-spring(0.3)`")),
        },
        _ => Err(t
            .problem("`-nuc-spring()` takes one number, its bounce, now")
            .maybe_help(Some(
                "the duration is the transition's: `transition: translate 500ms -nuc-spring(0.25)`"
                    .into(),
            ))),
    }
}

/// An angle in degrees, or an expression of angles and numbers (`calc(45deg * -1)`).
fn angle(t: &T) -> Result<f32, Problem> {
    let t = &*folded(t);
    match &t.tok {
        Tok::Dim(v, u) => match u.as_str() {
            "deg" => Ok(*v),
            "rad" => Ok(v.to_degrees()),
            "turn" => Ok(v * 360.0),
            "grad" => Ok(v * 0.9),
            _ => Err(t.problem("expected an angle: `deg`, `rad` or `turn`")),
        },
        Tok::Number(n) if *n == 0.0 => Ok(0.0),
        _ => Err(t.problem("expected an angle: `deg`, `rad` or `turn`")),
    }
}

/// `font-size`: a length or a text style role.
pub(crate) fn font_size(t: &T) -> Result<FontSize, Problem> {
    if let Some((name, at)) = var_name(t) {
        return text_style_role(name).map(FontSize::Role).ok_or_else(|| {
            at.problem(format!("`{name}` is not a text style role"))
                .maybe_help(did_you_mean(
                    name,
                    role_names()
                        .filter(|n| n.starts_with("--font-"))
                        .collect::<Vec<_>>()
                        .iter()
                        .map(String::as_str),
                ))
        });
    }
    if let Tok::Dim(_, u) = &t.tok
        && u == "px"
    {
        // Allowed, though a `px` font size doesn't scale with the platform's text size.
    }
    // A percentage is of the parent's font size: `em`.
    if let Tok::Pct(p) = t.tok {
        return Ok(FontSize::Length(Length {
            value: p / 100.0,
            unit: LengthUnit::Em,
        }));
    }
    Ok(FontSize::Length(length(t)?))
}

/// `font-weight`: 1–1000, `normal`, `bold`, or a text style role.
pub(crate) fn font_weight(t: &T) -> Result<FontWeight, Problem> {
    if let Some((name, at)) = var_name(t) {
        return text_style_role(name)
            .map(FontWeight::Role)
            .ok_or_else(|| at.problem(format!("`{name}` is not a text style role")));
    }
    match &t.tok {
        Tok::Number(n) if (1.0..=1000.0).contains(n) => Ok(FontWeight::Number(*n)),
        Tok::Ident(i) if i == "normal" => Ok(FontWeight::Number(400.0)),
        Tok::Ident(i) if i == "bold" => Ok(FontWeight::Number(700.0)),
        Tok::Ident(i) if i == "bolder" => Ok(FontWeight::Bolder),
        Tok::Ident(i) if i == "lighter" => Ok(FontWeight::Lighter),
        _ => Err(
            t.problem("expected a font weight: 1 to 1000, `normal`, `bold`, `bolder` or `lighter`")
        ),
    }
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use super::*;

    fn one(text: &str) -> T {
        let mut ts = tokens(text).unwrap();
        assert_eq!(ts.len(), 1, "{text}: {ts:?}");
        ts.remove(0)
    }

    #[test]
    fn color_mix_is_computed_at_build_time() {
        let mix = |text: &str| color(&one(text));
        let rgba = |r, g, b, a| Ok(Color::Rgba { r, g, b, a });
        assert_eq!(mix("color-mix(in srgb, red, blue)"), rgba(128, 0, 128, 255));
        assert_eq!(
            mix("color-mix(in srgb, white 25%, black)"),
            rgba(64, 64, 64, 255)
        );
        assert_eq!(
            mix("color-mix(in srgb, black, 25% white)"),
            rgba(64, 64, 64, 255)
        );
        // A transparent color gives its share of alpha and no color: a tint.
        assert_eq!(
            mix("color-mix(in srgb, #0a84ff 15%, transparent)"),
            rgba(10, 132, 255, 38)
        );
        // Shares below 100% in sum: the same mix, that much more transparent.
        assert_eq!(
            mix("color-mix(in srgb, red 20%, blue 20%)"),
            rgba(128, 0, 128, 102)
        );
        // A share is at most 100%; two shares above 100% in sum are scaled.
        assert_eq!(
            mix("color-mix(in srgb, white 150%, black 50%)").map_err(|p| p.message),
            Err("a share of `color-mix()` is from 0% to 100%".to_owned())
        );
        assert_eq!(
            mix("color-mix(in srgb, white 75%, black 75%)"),
            rgba(128, 128, 128, 255)
        );
        // Linear light and Oklab mix differently from gamma-encoded sRGB.
        assert_eq!(
            mix("color-mix(in srgb-linear, red, blue)"),
            rgba(188, 0, 188, 255)
        );
        assert_eq!(
            mix("color-mix(in oklab, white, black)"),
            rgba(99, 99, 99, 255)
        );
        assert_eq!(
            mix("color-mix(in oklab, #ff0000, #ff0000)"),
            rgba(255, 0, 0, 255)
        );
        // Nested, and with the other color functions.
        assert_eq!(
            mix("color-mix(in srgb, color-mix(in srgb, white, black), rgb(0 0 0 / 0))"),
            rgba(128, 128, 128, 128)
        );
        // `in` is optional: Oklab (CSS Color 5); polar spaces mix hues by a method.
        assert_eq!(
            mix("color-mix(white, black)"),
            mix("color-mix(in oklab, white, black)")
        );
        assert_eq!(
            mix("color-mix(in hsl, hsl(10 100% 50%), hsl(350 100% 50%))"),
            mix("hsl(0 100% 50%)"),
            "the shorter way round"
        );
        assert_eq!(
            mix("color-mix(in hsl longer hue, hsl(10 100% 50%), hsl(350 100% 50%))"),
            mix("hsl(180 100% 50%)"),
            "the longer way round"
        );
        assert_eq!(
            mix("color-mix(in lch, red, red)"),
            rgba(255, 0, 0, 255),
            "every space of CSS Color 4"
        );
        for (bad, why) in [
            ("color-mix(in nope, red, blue)", "not a color space"),
            ("color-mix(in srgb longer hue, red, blue)", "no hue"),
            (
                "color-mix(in oklch sideways hue, red, blue)",
                "a hue method",
            ),
            (
                "color-mix(in srgb, red, blue, green)",
                "takes a color space and two colors",
            ),
            ("color-mix(in srgb, red 0%, blue 0%)", "add up to 0%"),
            ("color-mix(in srgb, red 10% 20%, blue)", "one percentage"),
            ("color-mix(in srgb, 50%, blue)", "a color is missing"),
        ] {
            let e = mix(bad).unwrap_err();
            assert!(e.message.contains(why), "{bad}: {}", e.message);
        }
        // A role or `currentcolor`: an expression the core resolves, and the host where a role is
        // in it.
        let Ok(Color::Expr(e)) = mix("color-mix(in srgb, var(--accent) 20%, transparent)") else {
            panic!("an expression")
        };
        assert!(matches!(
            *e,
            css_schema::ColorExpr::Mix {
                a: Color::Role(ColorRole::Accent),
                ..
            }
        ));
        assert!(matches!(
            mix("color-mix(in srgb, currentcolor, white)"),
            Ok(Color::Expr(_))
        ));
    }

    #[test]
    fn system_colors_are_roles() {
        let c = |text: &str| color(&one(text)).unwrap_or_else(|e| panic!("{text}: {}", e.message));
        let role = Color::Role;
        for (name, want) in [
            ("Canvas", role(ColorRole::Background)),
            ("CanvasText", role(ColorRole::Label)),
            ("LinkText", role(ColorRole::Link)),
            ("VisitedText", role(ColorRole::Link)),
            ("ActiveText", role(ColorRole::Link)),
            ("AccentColor", role(ColorRole::Accent)),
            ("AccentColorText", role(ColorRole::OnAccent)),
            ("ButtonFace", role(ColorRole::Fill)),
            ("ButtonText", role(ColorRole::Accent)),
            ("ButtonBorder", role(ColorRole::SystemGray)),
            ("Field", role(ColorRole::SecondaryFill)),
            ("FieldText", role(ColorRole::Label)),
            ("GrayText", role(ColorRole::TertiaryLabel)),
            ("HighlightText", role(ColorRole::Label)),
            ("SelectedItem", role(ColorRole::Accent)),
            ("SelectedItemText", role(ColorRole::OnAccent)),
            ("Mark", role(ColorRole::SystemYellow)),
            ("MarkText", Color::rgb(0, 0, 0)),
            // Any case, as every CSS keyword.
            ("canvastext", role(ColorRole::Label)),
            ("CANVAS", role(ColorRole::Background)),
        ] {
            assert_eq!(c(name), want, "{name}");
        }
        // `Highlight`: the accent at 25 %, an expression the host resolves.
        let Color::Expr(e) = c("Highlight") else {
            panic!("an expression")
        };
        let css_schema::ColorExpr::From { origin, channels, .. } = *e else {
            panic!("a relative color")
        };
        assert_eq!(origin, role(ColorRole::Accent));
        assert_eq!(
            Color::Expr(Box::new(css_schema::ColorExpr::From {
                origin: role(ColorRole::Accent),
                model: css_schema::ColorModel::Rgb,
                channels: channels.clone(),
            })),
            c("rgb(from var(--accent) r g b / 25%)"),
            "the same expression as written out"
        );
        // The deprecated ones (CSS Color 4, Appendix A) are their replacements.
        for (old, new) in [
            ("ActiveBorder", "ButtonBorder"),
            ("ActiveCaption", "Canvas"),
            ("AppWorkspace", "Canvas"),
            ("Background", "Canvas"),
            ("ButtonHighlight", "ButtonFace"),
            ("ButtonShadow", "ButtonFace"),
            ("CaptionText", "CanvasText"),
            ("InactiveBorder", "ButtonBorder"),
            ("InactiveCaption", "Canvas"),
            ("InactiveCaptionText", "GrayText"),
            ("InfoBackground", "Canvas"),
            ("InfoText", "CanvasText"),
            ("Menu", "Canvas"),
            ("MenuText", "CanvasText"),
            ("Scrollbar", "Canvas"),
            ("ThreeDDarkShadow", "ButtonBorder"),
            ("ThreeDFace", "ButtonFace"),
            ("ThreeDHighlight", "ButtonBorder"),
            ("ThreeDLightShadow", "ButtonBorder"),
            ("ThreeDShadow", "ButtonBorder"),
            ("Window", "Canvas"),
            ("WindowFrame", "ButtonBorder"),
            ("WindowText", "CanvasText"),
        ] {
            assert_eq!(c(old), c(new), "{old}");
        }
        // In the functions that take colors: an expression of the role, as `var(--background)`.
        for (sys, var) in [
            ("color-mix(in srgb, Canvas 40%, red)", "color-mix(in srgb, var(--background) 40%, red)"),
            ("rgb(from CanvasText r g b / 50%)", "rgb(from var(--label) r g b / 50%)"),
            ("oklch(from AccentColor l c h)", "oklch(from var(--accent) l c h)"),
        ] {
            assert_eq!(c(sys), c(var), "{sys}");
        }
        // A near miss is still not a color.
        assert!(color(&one("Canvass")).is_err());
        assert!(color(&one("ButtonFaces")).is_err());
    }

    #[test]
    fn every_color_function() {
        let c = |text: &str| color(&one(text)).unwrap_or_else(|e| panic!("{text}: {}", e.message));
        let rgb = |r, g, b| Color::rgb(r, g, b);
        // CSS Color 4's equivalents of sRGB red.
        for red in [
            "rgb(255 0 0)",
            "rgb(100% 0% 0%)",
            "hsl(0deg 100% 50%)",
            "hwb(0 0% 0%)",
            "lab(54.29 80.80 69.89)",
            "lch(54.29 106.84 40.85)",
            "oklab(62.8% 0.2249 0.1258)",
            "oklch(0.628 0.2577 29.23)",
            "color(srgb 1 0 0)",
            "color(xyz 0.4124 0.2126 0.0193)",
        ] {
            assert_eq!(c(red), rgb(255, 0, 0), "{red}");
        }
        // `none` is a missing channel: 0 here.
        assert_eq!(c("rgb(none 0 0)"), rgb(0, 0, 0));
        assert_eq!(c("oklch(1 0 none)"), rgb(255, 255, 255));
        // Outside sRGB: display-p3, mapped into its gamut.
        assert_eq!(c("color(display-p3 1 0 0)"), Color::p3(1.0, 0.0, 0.0, 1.0));
        assert!(matches!(c("oklch(70% 0.4 150)"), Color::P3 { .. }));
        // Relative colors in every function, of literals: computed.
        assert_eq!(
            c("rgb(from red r g b / 50%)"),
            Color::Rgba {
                r: 255,
                g: 0,
                b: 0,
                a: 128
            }
        );
        assert_eq!(c("hsl(from red calc(h + 120) s l)"), rgb(0, 255, 0));
        assert_eq!(c("oklch(from white l c h)"), rgb(255, 255, 255));
        assert_eq!(
            c("rgb(from red max(r, 10) min(g, b) clamp(0, 300, 255))"),
            rgb(255, 0, 255)
        );
        assert_eq!(c("color(from red srgb r g b)"), rgb(255, 0, 0));
        // Of a role: an expression with a program per channel.
        let Color::Expr(e) = c("rgb(from var(--label) r g b / calc(alpha * 0.5))") else {
            panic!("an expression")
        };
        let css_schema::ColorExpr::From { channels, .. } = *e else {
            panic!("from")
        };
        assert_eq!(
            channels[3],
            vec![
                css_schema::ChannelOp::Channel(3),
                css_schema::ChannelOp::Number(css_schema::Num(0.5)),
                css_schema::ChannelOp::Apply(css_schema::ChannelFn::Mul),
            ]
        );
        for (bad, why) in [
            ("oklch(70% 0.1)", "three channels"),
            ("rgb(from red r g q)", "`q` is not a channel"),
            ("color(nope 1 0 0)", "not a color space of `color()`"),
            ("lab(50, 10, 10)", "spaces"),
        ] {
            let e = color(&one(bad)).unwrap_err();
            assert!(e.message.contains(why), "{bad}: {}", e.message);
        }
    }

    #[test]
    fn colors() {
        assert_eq!(color(&one("#0a84ff")).unwrap(), Color::rgb(10, 132, 255));
        assert_eq!(
            color(&one("rgb(255 0 0 / 50%)")).unwrap(),
            Color::Rgba {
                r: 255,
                g: 0,
                b: 0,
                a: 128
            }
        );
        assert_eq!(
            color(&one("rgba(0, 0, 0, 0.2)")).unwrap(),
            Color::Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 51
            }
        );
        assert_eq!(
            color(&one("hsl(120, 100%, 50%)")).unwrap(),
            Color::rgb(0, 255, 0)
        );
        assert_eq!(color(&one("Tomato")).unwrap(), Color::rgb(255, 99, 71));
        assert_eq!(
            color(&one("var(--label)")).unwrap(),
            Color::Role(ColorRole::Label)
        );
        assert!(
            color(&one("var(--lable)"))
                .unwrap_err()
                .help
                .unwrap()
                .contains("--label")
        );
        assert!(color(&one("#12345")).is_err());
    }

    #[test]
    fn lengths_and_expressions() {
        assert!(matches!(len(&one("12px")).unwrap(), Len::Length(l) if l == Length::px(12.0)));
        assert!(matches!(len(&one("50%")).unwrap(), Len::Percent(p) if p == 50.0));
        let c = calc(&one("calc(env(safe-area-inset-top) + 8px)")).unwrap();
        assert_eq!(
            c,
            Calc::sum([
                Calc::env(EnvVar::SafeAreaInsetTop),
                Calc::Length(Length::px(8.0))
            ])
        );
        let c = calc(&one("max(env(safe-area-inset-bottom), 16px * 2)")).unwrap();
        assert_eq!(
            c,
            Calc::max([
                Calc::env(EnvVar::SafeAreaInsetBottom),
                Calc::Length(Length::px(16.0)).scale(2.0)
            ])
        );
        assert!(tokens("1e39px").is_err() && tokens("calc(1px * 1e39)").is_err());
        // Percentages mix with lengths.
        let c = calc(&one("calc(50% - 20px)")).unwrap();
        assert_eq!(
            c,
            Calc::sum([Calc::Percent(50.0), Calc::px(20.0).scale(-1.0)])
        );
        let c = calc(&one("clamp(40px, 10% * 2, 20rem)")).unwrap();
        assert_eq!(
            c,
            Calc::clamp(
                Calc::px(40.0),
                Calc::Percent(10.0).scale(2.0),
                Calc::Length(Length::rem(20.0))
            )
        );
        assert!(calc(&one("calc(50% * 10px)")).is_err());
        // Viewport units: `vi`/`vb` and `lv*` are `vw`/`vh`.
        assert_eq!(length(&one("10vw")).unwrap().unit, LengthUnit::Vw);
        assert_eq!(length(&one("10lvb")).unwrap().unit, LengthUnit::Vh);
        assert_eq!(length(&one("100dvh")).unwrap().unit, LengthUnit::Dvh);
        assert_eq!(length(&one("5svmin")).unwrap().unit, LengthUnit::Svmin);
        assert!(length(&one("10qq")).is_err());
    }

    #[test]
    fn easings() {
        assert_eq!(
            easing(&one("cubic-bezier(0.2, 0, 0, 1)")).unwrap(),
            Easing::CubicBezier(0.2, 0.0, 0.0, 1.0)
        );
        assert_eq!(time(&one("0.2s")).unwrap(), 200.0);
    }

    /// `steps()`, `linear()` and `-nuc-spring()`.
    #[test]
    fn motion_easings() {
        use StepPosition as P;
        let e = |s: &str| easing(&one(s));
        assert_eq!(e("steps(4)").unwrap(), Easing::Steps(4, P::JumpEnd));
        assert_eq!(
            e("steps(12, start)").unwrap(),
            Easing::Steps(12, P::JumpStart)
        );
        assert_eq!(
            e("steps(2, jump-none)").unwrap(),
            Easing::Steps(2, P::JumpNone)
        );
        assert_eq!(e("step-start").unwrap(), Easing::Steps(1, P::JumpStart));
        assert_eq!(e("step-end").unwrap(), Easing::Steps(1, P::JumpEnd));
        assert!(e("steps(1, jump-none)").is_err());
        assert!(e("steps(0)").is_err());
        assert!(e("steps(2.5)").is_err());
        assert!(e("steps(2, middle)").is_err());
        let pts = |v: &[(f32, f32)]| {
            Easing::Points(
                v.iter()
                    .map(|(i, o)| LinearPoint {
                        input: *i,
                        output: *o,
                    })
                    .collect::<Vec<_>>()
                    .into(),
            )
        };
        assert_eq!(e("linear(0, 1)").unwrap(), pts(&[(0.0, 0.0), (1.0, 1.0)]));
        assert_eq!(
            e("linear(0, 0.25 75%, 1)").unwrap(),
            pts(&[(0.0, 0.0), (0.75, 0.25), (1.0, 1.0)])
        );
        // Missing inputs spread evenly; an input below an earlier one is raised to it.
        assert_eq!(
            e("linear(0, 0.5, 0.8, 1)").unwrap(),
            pts(&[(0.0, 0.0), (1.0 / 3.0, 0.5), (2.0 / 3.0, 0.8), (1.0, 1.0)])
        );
        assert_eq!(
            e("linear(0, 0.9 60%, 0.5 40%, 1)").unwrap(),
            pts(&[(0.0, 0.0), (0.6, 0.9), (0.6, 0.5), (1.0, 1.0)])
        );
        // Two inputs: two points of one output.
        assert_eq!(
            e("linear(0, 0.5 25% 75%, 1)").unwrap(),
            pts(&[(0.0, 0.0), (0.25, 0.5), (0.75, 0.5), (1.0, 1.0)])
        );
        assert!(e("linear(1)").is_err());
        assert!(e("linear(0, 1 120%)").is_err());
        assert_eq!(e("-nuc-spring()").unwrap(), Easing::Spring(0.0));
        assert_eq!(e("-nuc-spring(0.3)").unwrap(), Easing::Spring(0.3));
        assert_eq!(e("-nuc-spring(-0.5)").unwrap(), Easing::Spring(-0.5));
        assert!(e("-nuc-spring(1.5)").is_err());
        let two = e("-nuc-spring(0.5, 10)").unwrap_err();
        assert!(two.message.contains("one number"), "{}", two.message);
    }
}

/// The basis of a `calc-size()` (CSS Values 5): a size keyword, or a length-percentage whose
/// expression stands for `size` in the second argument.
pub(crate) enum SizeBasisOf {
    Keyword(css_schema::SizeBasis),
    Length(Calc),
}

/// `calc-size(<basis>, <expression>?)` in the linear form the engine takes: the basis, and the
/// expression as `size × scale + plus`. A nested `calc-size()` as the basis is folded into the
/// outer expression. An expression that isn't linear in `size` (`size` inside `min()`, `max()`,
/// `clamp()`, or two `size`s multiplied) is CSS this compiler leaves out.
pub(crate) fn calc_size(t: &T) -> Result<(SizeBasisOf, f32, Calc), Problem> {
    let Tok::Func(_, args) = &t.tok else {
        return Err(t.problem("expected `calc-size()`"));
    };
    let (basis, expr) = match args.as_slice() {
        [b] => (b, None),
        [b, e] => (b, Some(e)),
        _ => return Err(t.problem("`calc-size()` takes a basis and an expression")),
    };
    let [b] = basis.as_slice() else {
        return Err(t.problem("the basis of `calc-size()` is one value"));
    };
    // The basis as `size_b × k + p` over its own keyword.
    let (base, k0, p0) = match &b.tok {
        Tok::Ident(i) => match i.to_ascii_lowercase().as_str() {
            "auto" => (SizeBasisOf::Keyword(css_schema::SizeBasis::Auto), 1.0, None),
            "min-content" => (SizeBasisOf::Keyword(css_schema::SizeBasis::MinContent), 1.0, None),
            "max-content" => (SizeBasisOf::Keyword(css_schema::SizeBasis::MaxContent), 1.0, None),
            "fit-content" => (SizeBasisOf::Keyword(css_schema::SizeBasis::FitContent), 1.0, None),
            "stretch" => (SizeBasisOf::Keyword(css_schema::SizeBasis::Stretch), 1.0, None),
            "any" => {
                return Err(b.problem("`calc-size(any, …)` isn't supported yet"));
            }
            other => return Err(b.problem(format!("`{other}` is not a basis of `calc-size()`"))),
        },
        Tok::Func(f, _) if f.eq_ignore_ascii_case("calc-size") => {
            let (inner, k, p) = calc_size(b)?;
            let zero = Calc::Length(css_schema::Length::px(0.0));
            (inner, k, (p != zero).then_some(p))
        }
        _ => (SizeBasisOf::Length(calc(b)?), 1.0, None),
    };
    let Some(expr) = expr else {
        return Ok(fold(base, k0, p0, 1.0, None));
    };
    let (k1, p1) = size_sum(expr, t)?;
    Ok(fold(base, k0, p0, k1, p1))
}

/// `outer(size) = k1 × size + p1` over `size = k0 × basis + p0`; a length basis is all `plus`.
fn fold(base: SizeBasisOf, k0: f32, p0: Option<Calc>, k1: f32, p1: Option<Calc>) -> (SizeBasisOf, f32, Calc) {
    let mut plus: Vec<Calc> = Vec::new();
    if let Some(p0) = p0 {
        plus.push(p0.scale(k1));
    }
    if let Some(p1) = p1 {
        plus.push(p1);
    }
    match base {
        SizeBasisOf::Keyword(k) => {
            let plus = match plus.len() {
                0 => Calc::Length(css_schema::Length::px(0.0)),
                1 => plus.remove(0),
                _ => Calc::sum(plus),
            };
            (SizeBasisOf::Keyword(k), k0 * k1, plus)
        }
        SizeBasisOf::Length(c) => {
            plus.insert(0, c.scale(k0 * k1));
            let all = if plus.len() == 1 { plus.remove(0) } else { Calc::sum(plus) };
            (SizeBasisOf::Length(all.clone()), 0.0, all)
        }
    }
}

/// A sum of products over `size`: `size × k + p`, `p` without `size` (`None` for 0).
fn size_sum(ts: &[T], whole: &T) -> Result<(f32, Option<Calc>), Problem> {
    if ts.is_empty() {
        return Err(whole.problem("an empty expression"));
    }
    let (mut k, mut plus) = (0.0f32, Vec::new());
    let mut i = 0;
    let mut sign = 1.0f32;
    while i < ts.len() {
        // One product: its `size` factor (at most one), its number factors, its length.
        let (mut has_size, mut number, mut rest): (bool, f32, Option<(f32, Option<Calc>)>) = (false, 1.0, None);
        loop {
            let t = ts.get(i).ok_or_else(|| whole.problem("an expression ends early"))?;
            if t.ident().is_some_and(|id| id.eq_ignore_ascii_case("size")) {
                if has_size || rest.is_some() {
                    return Err(t.problem("`size` times a length isn't supported yet"));
                }
                has_size = true;
            } else if let Some(n) = number_of(t) {
                number *= n;
            } else {
                if has_size || rest.is_some() {
                    return Err(t.problem("two lengths can't be multiplied"));
                }
                rest = Some(match &t.tok {
                    Tok::Func(f, args) if f.is_empty() || f.eq_ignore_ascii_case("calc") => {
                        let inner: Vec<T> = args.iter().flatten().cloned().collect();
                        size_sum(&inner, whole)?
                    }
                    _ => {
                        if mentions_size(t) {
                            return Err(t.problem("`size` inside a math function other than `calc()` isn't supported yet"));
                        }
                        (0.0, Some(calc(t)?))
                    }
                });
            }
            i += 1;
            match ts.get(i).map(|t| &t.tok) {
                Some(Tok::Delim('*')) => i += 1,
                Some(Tok::Slash) => {
                    let d = ts.get(i + 1).ok_or_else(|| whole.problem("a division ends early"))?;
                    match number_of(d) {
                        Some(n) if n != 0.0 => number /= n,
                        _ => return Err(d.problem("a length is divided only by a number other than 0")),
                    }
                    i += 2;
                    if !matches!(ts.get(i).map(|t| &t.tok), Some(Tok::Delim('*'))) {
                        break;
                    }
                    i += 1;
                }
                _ => break,
            }
        }
        let f = sign * number;
        match (has_size, rest) {
            (true, None) => k += f,
            (false, Some((rk, rp))) => {
                k += f * rk;
                if let Some(rp) = rp {
                    plus.push(if f == 1.0 { rp } else { rp.scale(f) });
                }
            }
            (false, None) => return Err(whole.problem("an expression needs a length or `size`")),
            (true, Some(_)) => unreachable!("rejected above"),
        }
        if i < ts.len() {
            sign = match ts[i].tok {
                Tok::Delim('+') => 1.0,
                Tok::Delim('-') => -1.0,
                _ => return Err(ts[i].problem("expected `+` or `-`")),
            };
            i += 1;
        }
    }
    let plus = match plus.len() {
        0 => None,
        1 => plus.pop(),
        _ => Some(Calc::sum(plus)),
    };
    Ok((k, plus))
}

/// Whether a token is or holds the word `size`.
fn mentions_size(t: &T) -> bool {
    match &t.tok {
        Tok::Ident(id) => id.eq_ignore_ascii_case("size"),
        Tok::Func(_, args) => args.iter().flatten().any(mentions_size),
        _ => false,
    }
}
