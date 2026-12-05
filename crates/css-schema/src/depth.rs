//! Recursion guard for decoding.
//!
//! A value's components (`Component::Function`), selectors and calc trees are recursive, and
//! postcard has no depth limit: one byte per level is enough for hostile input to overflow the stack, which aborts the
//! process instead of returning an error. Every recursive field is decoded through [`guarded`],
//! which counts nesting per thread and fails past [`MAX_DEPTH`].
//!
//! Some formats drop the error message (postcard reports a bare "custom error"), so the guard also
//! sets a per-thread flag. A decoder calls [`reset`] before decoding and [`overflowed`] after it to
//! report "too deep" precisely.

use std::cell::Cell;

use serde::{Deserialize, Deserializer, de::Error as _};

/// Maximum nesting of guarded fields (nested functions, selectors, calc terms, …).
pub const MAX_DEPTH: u32 = 128;

/// The message of the error returned past [`MAX_DEPTH`].
pub const TOO_DEEP: &str = "nucss: nesting exceeds the depth limit";

thread_local! {
    static DEPTH: Cell<u32> = const { Cell::new(0) };
    static OVERFLOWED: Cell<bool> = const { Cell::new(false) };
}

/// Clears the overflow flag of the current thread. Call before decoding.
pub fn reset() {
    OVERFLOWED.with(|f| f.set(false));
}

/// Whether a guarded decode on this thread hit the limit since the last [`reset`].
pub fn overflowed() -> bool {
    OVERFLOWED.with(Cell::get)
}

struct Level;

impl Level {
    fn enter() -> Option<Level> {
        DEPTH.with(|d| {
            let next = d.get() + 1;
            if next > MAX_DEPTH {
                OVERFLOWED.with(|f| f.set(true));
                None
            } else {
                d.set(next);
                Some(Level)
            }
        })
    }
}

impl Drop for Level {
    fn drop(&mut self) {
        DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

/// `deserialize_with` helper for recursive fields.
pub fn guarded<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let Some(_level) = Level::enter() else {
        return Err(D::Error::custom(TOO_DEEP));
    };
    T::deserialize(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Component;

    /// postcard bytes of `depth` nested parenthesized blocks (`Component::Function` with the
    /// empty name and one argument of one component) around a `Comma`.
    fn nested_blocks(depth: usize) -> Vec<u8> {
        let function = 6; // variant index of `Component::Function`
        let comma = 7; // variant index of `Component::Comma`
        // name "" (length 0), one argument, of one component.
        let mut bytes = [function, 0, 1, 1].repeat(depth);
        bytes.push(comma);
        bytes
    }

    #[test]
    fn within_limit_decodes() {
        reset();
        let depth = usize::try_from(MAX_DEPTH).unwrap();
        let v: Component = postcard::from_bytes(&nested_blocks(depth)).unwrap();
        assert!(matches!(v, Component::Function(..)));
        assert!(!overflowed());
    }

    #[test]
    fn hostile_nesting_fails_without_overflowing_the_stack() {
        reset();
        let err = postcard::from_bytes::<Component>(&nested_blocks(100_000));
        assert!(err.is_err());
        assert!(overflowed());
        // The counter unwinds: a normal decode afterwards works.
        reset();
        assert!(postcard::from_bytes::<Component>(&nested_blocks(3)).is_ok());
        assert!(!overflowed());
    }

    #[test]
    fn json_is_guarded_too() {
        reset();
        let depth = usize::try_from(MAX_DEPTH).unwrap() + 1;
        let json = format!(
            "{}\"Comma\"{}",
            r#"{"Function":["",[["#.repeat(depth),
            "]]]}".repeat(depth)
        );
        let mut de = serde_json::Deserializer::from_str(&json);
        de.disable_recursion_limit();
        assert!(Component::deserialize(&mut de).is_err());
        assert!(overflowed());
    }
}
