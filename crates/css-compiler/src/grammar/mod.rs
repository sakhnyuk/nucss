//! The value grammar of nucss's CSS: a declaration's value as a tree of
//! typed components, and every property's grammar over it.
//!
//! One implementation for the build and the client. The build reads text into components with
//! `cssparser` (the `compiler` feature: [`value::tokens`]); the core builds a declaration whose
//! custom properties it has substituted from the same components, which travel typed, never as
//! text. Nothing here parses text or panics on a hostile tree.

pub(crate) mod animation;
pub(crate) mod background;
pub(crate) mod behaviour;
pub(crate) mod effects;
pub(crate) mod font;
pub(crate) mod grid;
pub(crate) mod props;
pub(crate) mod shape;
pub(crate) mod text;
pub(crate) mod tokenize;
pub(crate) mod transform;
pub(crate) mod value;

pub use tokenize::parse_components;
pub use value::{T as Component, Tok as Token};

/// The wire form of components: what travels for a custom property and for a
/// declaration that reads one. Positions are left behind.
pub(crate) fn to_wire(ts: &[Component]) -> Vec<css_schema::Component> {
    use css_schema::Component as W;
    ts.iter()
        .map(|t| match &t.tok {
            Token::Ident(s) => W::Ident(s.clone()),
            Token::Number(v) => W::Number(*v),
            Token::Dim(v, u) => W::Dimension(*v, u.clone()),
            Token::Pct(v) => W::Percent(*v),
            Token::Hash(s) => W::Hash(s.clone()),
            Token::Str(s) => W::Str(s.clone()),
            Token::Func(name, args) => {
                W::Function(name.clone(), args.iter().map(|a| to_wire(a)).collect())
            }
            Token::Comma => W::Comma,
            Token::Colon => W::Colon,
            Token::Slash => W::Slash,
            Token::Delim(c) => W::Delim(*c),
            Token::Other(s) => W::Delim(s.chars().next().unwrap_or('?')),
        })
        .collect()
}

/// Components from their wire form, for the grammar; a component's position is 0.
pub fn from_wire(ws: &[css_schema::Component]) -> Vec<Component> {
    use css_schema::Component as W;
    ws.iter()
        .map(|w| Component {
            tok: match w {
                W::Ident(s) => Token::Ident(s.clone()),
                W::Number(v) => Token::Number(*v),
                W::Dimension(v, u) => Token::Dim(*v, u.to_ascii_lowercase()),
                W::Percent(v) => Token::Pct(*v),
                W::Hash(s) => Token::Hash(s.clone()),
                W::Str(s) => Token::Str(s.clone()),
                W::Function(name, args) => Token::Func(
                    name.to_ascii_lowercase(),
                    args.iter().map(|a| from_wire(a)).collect(),
                ),
                W::Comma => Token::Comma,
                W::Colon => Token::Colon,
                W::Slash => Token::Slash,
                W::Delim(c) => Token::Delim(*c),
            },
            at: 0,
            len: 1,
        })
        .collect()
}

/// Checks whether a `background` shorthand layer longhand is at its CSS initial single-layer value.
pub fn is_default_bg_layer_style(style: &css_schema::Style) -> bool {
    use css_schema::background::{BgAttachment, BgBox, BgRepeat, BgSize, Image, PositionAxis};
    use css_schema::{Style, StyleProp};
    match style {
        Style::BackgroundImage(v) => v.len() == 1 && matches!(v[0], Image::None),
        Style::BackgroundPositionX(v) => v.len() == 1 && v[0] == PositionAxis::START,
        Style::BackgroundPositionY(v) => v.len() == 1 && v[0] == PositionAxis::START,
        Style::BackgroundSize(v) => v.len() == 1 && v[0] == BgSize::AUTO,
        Style::BackgroundRepeat(v) => {
            v.len() == 1 && v[0] == (BgRepeat::Repeat, BgRepeat::Repeat)
        }
        Style::BackgroundAttachment(v) => v.len() == 1 && v[0] == BgAttachment::Scroll,
        Style::BackgroundOrigin(v) => v.len() == 1 && v[0] == BgBox::PaddingBox,
        Style::BackgroundClip(v) => v.len() == 1 && v[0] == BgBox::BorderBox,
        Style::Pending { prop, .. } | Style::Wide(prop, _) => *prop != StyleProp::BackgroundColor,
        _ => false,
    }
}

/// Whether the final layer of a valid `background` explicitly sets a color.
/// The shorthand otherwise supplies transparent as an implicit reset.
pub fn has_background_color(components: &[Component]) -> bool {
    components.iter().rev().take_while(|c| c.tok != Token::Comma)
        .any(|c| value::color(c).is_ok())
}

/// The shorthands the grammar takes by name, besides every longhand of [`css_schema::StyleProp`].
pub fn shorthands() -> &'static [&'static str] {
    props::SHORTHANDS
}

/// The longhands of the declaration `name: <components>` (a longhand or a shorthand, by its
/// CSS name), as the build compiles them: what the core uses for a declaration whose `var()`s
/// it has substituted. A value that doesn't fit is a [`Problem`]: invalid at
/// computed-value time, for the core.
pub fn declaration(
    name: &str,
    components: &[Component],
) -> Result<Vec<css_schema::Style>, Problem> {
    value::finite(components)?;
    props::declaration(props::lookup(name)?, components)
}

/// A mistake inside one value or selector, at an offset of that piece of text; the caller adds
/// where the piece starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub offset: usize,
    pub len: usize,
    pub message: String,
    pub help: Option<String>,
}

impl Problem {
    pub fn new(offset: usize, len: usize, message: impl Into<String>) -> Self {
        Problem {
            offset,
            len,
            message: message.into(),
            help: None,
        }
    }

    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn maybe_help(mut self, help: Option<String>) -> Self {
        self.help = help;
        self
    }

    /// Whether the grammar said this is CSS it knows and leaves out, in its own wording for
    /// that: "… isn't supported yet" (`calc()` in a scroll padding, an SVG filter, `shape()`).
    /// Such a declaration is dropped with a warning; any other problem is a mistake.
    pub fn unsupported(&self) -> bool {
        ["isn't supported yet", "aren't supported yet"]
            .iter()
            .any(|said| self.message.contains(said))
    }
}

/// Whether a value fits an `@property` syntax: one of its alternatives,
/// `*` (empty) taking any. For the build, where a value is known, and for the core, where a
/// registered property's value that doesn't fit is invalid at computed-value time.
pub fn fits(syntax: &[css_schema::SyntaxTerm], value: &[css_schema::Component]) -> bool {
    if syntax.is_empty() {
        return true;
    }
    let ts = from_wire(value);
    if value::finite(&ts).is_err() {
        return false;
    }
    syntax.iter().any(|term| fits_term(*term, &ts))
}

fn fits_term(term: css_schema::SyntaxTerm, ts: &[Component]) -> bool {
    use css_schema::{SyntaxMultiplier, SyntaxType};
    if term.ty == SyntaxType::TransformList {
        return term.multiplier == SyntaxMultiplier::One && transform::transform(ts).is_ok();
    }
    let one = |t: &Component| match term.ty {
        SyntaxType::Color => value::color(t).is_ok(),
        // A length, or an expression of lengths alone (CSS Values 4 §10: a `calc()` takes the
        // type of what it holds).
        SyntaxType::Length => {
            value::length(t).is_ok()
                || matches!(value::length_percentage(t), Ok(Err(c)) if !c.has_percent())
        }
        SyntaxType::LengthPercentage => value::length_percentage(t).is_ok(),
        SyntaxType::Number => matches!(t.tok, Token::Number(_)) || is_number_calc(t),
        SyntaxType::Integer => matches!(t.tok, Token::Number(n) if n.fract() == 0.0),
        SyntaxType::Percentage => matches!(t.tok, Token::Pct(_)),
        SyntaxType::Angle => {
            matches!(&t.tok, Token::Dim(_, u) if matches!(u.as_str(), "deg" | "rad" | "grad" | "turn"))
                || matches!(t.tok, Token::Number(n) if n == 0.0)
        }
        SyntaxType::Time => value::time(t).is_ok(),
        SyntaxType::CustomIdent => matches!(&t.tok, Token::Ident(s)
            if !matches!(s.to_ascii_lowercase().as_str(),
                "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "default")),
        // A type a newer build knows: nothing fits it here.
        _ => false,
    };
    match term.multiplier {
        SyntaxMultiplier::One => ts.len() == 1 && one(&ts[0]),
        SyntaxMultiplier::Spaces => !ts.is_empty() && ts.iter().all(one),
        SyntaxMultiplier::Commas => {
            let groups: Vec<&[Component]> = ts.split(|t| t.tok == Token::Comma).collect();
            !ts.is_empty() && groups.iter().all(|g| g.len() == 1 && one(&g[0]))
        }
        _ => false,
    }
}

/// The computed value of a registered custom property (CSS Properties and Values API 1 §2.4),
/// for comparing two values (`style()` queries): the first syntax term the value fits,
/// its lengths in pt by `len`, angles in degrees, times in ms, colors as their RGBA, numbers
/// and percentages as numbers; `None` when it fits none (then values compare as written).
pub fn computed(
    syntax: &[css_schema::SyntaxTerm],
    value: &[css_schema::Component],
    len: &dyn Fn(css_schema::Length) -> f32,
) -> Option<Vec<css_schema::Component>> {
    use css_schema::Component as W;
    use css_schema::{SyntaxMultiplier, SyntaxType};
    let ts = from_wire(value);
    let term = syntax.iter().find(|t| fits_term(**t, &ts))?;
    let one = |t: &Component| -> Option<W> {
        Some(match term.ty {
            SyntaxType::Length | SyntaxType::LengthPercentage => {
                match value::length_percentage(t).ok()? {
                    Ok(css_schema::LengthPercentage::Length(l)) => {
                        W::Dimension(len(l), "px".into())
                    }
                    Ok(css_schema::LengthPercentage::Percent(p)) => W::Percent(p),
                    // An expression of lengths alone folds to one (an `env()` takes its fallback
                    // here); one with a percentage stays as written.
                    Err(c) if !c.has_percent() => {
                        W::Dimension(c.eval(&|l| len(l), &|_| None), "px".into())
                    }
                    Err(_) => return to_wire(std::slice::from_ref(t)).pop(),
                }
            }
            SyntaxType::Angle => W::Dimension(value::angle_deg(t).ok()?, "deg".into()),
            SyntaxType::Time => W::Dimension(value::time(t).ok()?, "ms".into()),
            SyntaxType::Number | SyntaxType::Integer => match t.tok {
                Token::Number(n) => W::Number(n),
                _ => return None,
            },
            SyntaxType::Percentage => match t.tok {
                Token::Pct(p) => W::Percent(p),
                _ => return None,
            },
            SyntaxType::Color => match value::color(t).ok()? {
                css_schema::Color::Rgba { r, g, b, a } => {
                    W::Hash(format!("{r:02x}{g:02x}{b:02x}{a:02x}"))
                }
                // A role, `currentcolor`, an expression: as written.
                _ => return to_wire(std::slice::from_ref(t)).pop(),
            },
            // An identifier is itself; a transform list compares as written.
            _ => return to_wire(std::slice::from_ref(t)).pop(),
        })
    };
    let out: Option<Vec<W>> = match term.multiplier {
        SyntaxMultiplier::Commas => {
            let mut out = Vec::new();
            for (i, g) in ts.split(|t| t.tok == Token::Comma).enumerate() {
                if i > 0 {
                    out.push(W::Comma);
                }
                out.push(one(g.first()?)?);
            }
            Some(out)
        }
        _ => ts.iter().map(one).collect(),
    };
    out
}

/// A `calc()` of numbers alone (`<number>` takes one).
fn is_number_calc(t: &Component) -> bool {
    match &t.tok {
        Token::Func(f, args) if value::is_calc(f) => args
            .iter()
            .flatten()
            .all(|a| matches!(a.tok, Token::Number(_) | Token::Delim(_)) || is_number_calc(a)),
        _ => false,
    }
}

/// An `@property` syntax string: `'<color>'`, `'<length> | <percentage>'`, `'<length>+'`,
/// `'*'` (empty); `None` for a syntax the compiler doesn't take.
#[cfg(feature = "compiler")]
pub(crate) fn syntax(text: &str) -> Option<Vec<css_schema::SyntaxTerm>> {
    use css_schema::{SyntaxMultiplier, SyntaxTerm, SyntaxType};
    let text = text.trim();
    if text == "*" {
        return Some(Vec::new());
    }
    text.split('|')
        .map(|alt| {
            let alt = alt.trim();
            let (body, multiplier) = match alt.strip_suffix('+') {
                Some(b) => (b, SyntaxMultiplier::Spaces),
                None => match alt.strip_suffix('#') {
                    Some(b) => (b, SyntaxMultiplier::Commas),
                    None => (alt, SyntaxMultiplier::One),
                },
            };
            let name = body.strip_prefix('<')?.strip_suffix('>')?;
            let ty = SyntaxType::from_name(name)?;
            if ty == SyntaxType::TransformList && multiplier != SyntaxMultiplier::One {
                return None;
            }
            Some(SyntaxTerm { ty, multiplier })
        })
        .collect()
}
