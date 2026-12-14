//! Check the type of a size-adjust calculation without evaluating it. A font
//! face is not loaded by Fabric, and constant folding covers only some CSS math.
//! CSS Values 4 §10.9 tracks exponents so that e.g. a length divided by a
//! length yields a number, which can in turn multiply a percentage.

use crate::value::{T, Tok};

pub(super) fn valid(text: &str, ts: &[T]) -> bool {
    let [t] = ts else { return false };
    match &t.tok {
        // Use the original token before the shared value grammar rounds a
        // tiny negative percentage to zero. Range checking a calculation
        // instead happens at computed-value time.
        Tok::Pct(_) => cssparser::Parser::new(text)
            .expect_percentage()
            .is_ok_and(|p| p >= 0.),
        Tok::Func(f, _) if !f.is_empty() => term(text, t) == Some(PERCENT),
        _ => false,
    }
}

// Percentage, length, angle, time, frequency, resolution, flex.
type Type = [i32; 7];
const NUMBER: Type = [0; 7];
const PERCENT: Type = [1, 0, 0, 0, 0, 0, 0];
const ANGLE: Type = [0, 0, 1, 0, 0, 0, 0];

fn term(text: &str, t: &T) -> Option<Type> {
    match &t.tok {
        Tok::Pct(_) => Some(PERCENT),
        Tok::Number(_) => Some(NUMBER),
        Tok::Ident(n)
            if matches!(
                n.to_ascii_lowercase().as_str(),
                "e" | "pi" | "infinity" | "-infinity" | "nan"
            ) =>
        {
            Some(NUMBER)
        }
        Tok::Dim(_, u) => {
            let mut ty = NUMBER;
            let i = match u.as_str() {
                "deg" | "grad" | "rad" | "turn" => return Some(ANGLE),
                "ms" | "s" => 3,
                "hz" | "khz" => 4,
                "dpi" | "dpcm" | "dppx" | "x" => 5,
                "fr" => 6,
                unit if crate::css_names::UNITS.contains(&unit) => 1,
                _ => return None,
            };
            ty[i] = 1;
            Some(ty)
        }
        Tok::Func(name, args) => function(text, name, args),
        _ => None,
    }
}

fn spaced(text: &str, left: &T, right: &T) -> bool {
    let Some(gap) = text.get(left.at + left.len..right.at) else {
        return false;
    };
    matches!(
        cssparser::Parser::new(gap).next_including_whitespace(),
        Ok(cssparser::Token::WhiteSpace(_))
    )
}

fn sum(text: &str, terms: &[T]) -> Option<Type> {
    let (first, rest) = terms.split_first()?;
    let mut product = term(text, first)?;
    let mut sum = None;
    let mut prev = first;
    for pair in rest.chunks(2) {
        let [op, next] = pair else { return None };
        let rhs = term(text, next)?;
        match op.tok {
            Tok::Delim('*') | Tok::Slash => {
                for (lhs, r) in product.iter_mut().zip(rhs) {
                    *lhs += if op.tok == Tok::Slash { -r } else { r };
                }
            }
            Tok::Delim('+' | '-') => {
                // A signed operand is not a binary operator. Even when the
                // tokenizer split the sign, it needs whitespace on both sides.
                if !spaced(text, prev, op)
                    || !spaced(text, op, next)
                    || sum.is_some_and(|ty| ty != product)
                {
                    return None;
                }
                sum = Some(product);
                product = rhs;
            }
            _ => return None,
        }
        prev = next;
    }
    sum.is_none_or(|ty| ty == product).then_some(product)
}

fn function(text: &str, name: &str, args: &[Vec<T>]) -> Option<Type> {
    let keyword = |arg: &[T], names: &[&str]| {
        matches!(arg, [t] if t.ident()
        .is_some_and(|s| names.iter().any(|k| s.eq_ignore_ascii_case(k))))
    };
    let args = match args {
        [strategy, rest @ ..]
            if name == "round" && keyword(strategy, &["nearest", "up", "down", "to-zero"]) =>
        {
            rest
        }
        _ => args,
    };
    let mut common = None;
    for (i, arg) in args.iter().enumerate() {
        if name == "clamp" && i != 1 && keyword(arg, &["none"]) {
            continue;
        }
        // CSS Values 5 §5 permits no-clamp before the first calculation.
        // It affects the result's range but leaves its type unchanged.
        let mut arg = arg.as_slice();
        if name == "progress" && i == 0
            && let Some((first, rest)) = arg.split_first()
            && first.ident().is_some_and(|s| s.eq_ignore_ascii_case("no-clamp"))
        {
            arg = rest;
        }
        let ty = sum(text, arg)?;
        if common.is_some_and(|prior| prior != ty) {
            return None;
        }
        common = Some(ty);
    }
    let ty = common?;
    match (name, args.len()) {
        ("calc" | "" | "abs", 1)
        | ("min" | "max" | "hypot", _)
        | ("clamp", 3)
        | ("mod" | "rem" | "round", 2) => Some(ty),
        ("progress", 3) | ("sign", 1) => Some(NUMBER),
        ("sin" | "cos" | "tan", 1) if ty == NUMBER || ty == ANGLE => Some(NUMBER),
        ("atan2", 2) => Some(ANGLE),
        ("asin" | "acos" | "atan", 1) if ty == NUMBER => Some(ANGLE),
        ("sqrt" | "exp" | "round", 1) | ("log", 1 | 2) | ("pow", 2) if ty == NUMBER => Some(NUMBER),
        _ => None,
    }
}
