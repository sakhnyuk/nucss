//! The value grammar on component trees no build produced: what a core may
//! meet in an untrusted document. Every property's grammar answers with longhands or a problem;
//! none panics.

use css_compiler::grammar::{Component, Token, declaration, shorthands};
use css_schema::StyleProp;
use proptest::prelude::*;

const IDENTS: &[&str] = &[
    "auto",
    "none",
    "solid",
    "inset",
    "red",
    "transparent",
    "currentcolor",
    "bold",
    "italic",
    "ease",
    "all",
    "span",
    "row",
    "start",
    "center",
    "x",
    "in",
    "from",
    "srgb",
    "oklab",
];
const UNITS: &[&str] = &[
    "px", "rem", "em", "%", "fr", "deg", "rad", "turn", "s", "ms", "q",
];
const FUNCS: &[&str] = &[
    "var",
    "calc",
    "min",
    "max",
    "clamp",
    "env",
    "rgb",
    "rgba",
    "hsl",
    "color-mix",
    "light-dark",
    "translate",
    "scale",
    "rotate",
    "cubic-bezier",
    "repeat",
    "minmax",
    "url",
    "",
];

fn number() -> impl Strategy<Value = f32> {
    prop_oneof![
        -2000.0f32..2000.0,
        Just(0.0),
        Just(f32::NAN),
        Just(f32::INFINITY),
        Just(f32::MAX),
        Just(-1.0e30),
    ]
}

fn leaf() -> impl Strategy<Value = Token> {
    prop_oneof![
        prop::sample::select(IDENTS).prop_map(|s| Token::Ident(s.to_owned())),
        "[a-z-]{0,6}".prop_map(Token::Ident),
        number().prop_map(Token::Number),
        (number(), prop::sample::select(UNITS)).prop_map(|(v, u)| Token::Dim(v, u.to_owned())),
        number().prop_map(Token::Pct),
        "[0-9a-fA-F]{0,9}".prop_map(Token::Hash),
        ".{0,4}".prop_map(Token::Str),
        Just(Token::Comma),
        Just(Token::Colon),
        Just(Token::Slash),
        prop::sample::select(vec!['+', '-', '*', '!', '(']).prop_map(Token::Delim),
    ]
}

fn token() -> impl Strategy<Value = Token> {
    leaf().prop_recursive(4, 48, 4, |inner| {
        (
            prop::sample::select(FUNCS),
            prop::collection::vec(prop::collection::vec(inner.prop_map(component), 0..4), 0..4),
        )
            .prop_map(|(name, args)| Token::Func(name.to_owned(), args))
    })
}

fn component(tok: Token) -> Component {
    Component { tok, at: 0, len: 1 }
}

fn names() -> Vec<String> {
    StyleProp::ALL
        .iter()
        .filter_map(|p| p.name())
        .chain(shorthands().iter().copied())
        .map(str::to_owned)
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    #[test]
    fn no_tree_makes_a_grammar_panic(
        name in prop::sample::select(names()),
        tree in prop::collection::vec(token().prop_map(component), 0..6),
    ) {
        let _ = declaration(&name, &tree);
    }
}

#[test]
fn a_number_no_float_holds_is_a_problem() {
    let tree = [component(Token::Dim(f32::INFINITY, "px".into()))];
    assert!(declaration("width", &tree).is_err());
    let tree = [component(Token::Dim(12.0, "px".into()))];
    assert!(declaration("width", &tree).is_ok());
}
