//! `Ext<T>`: a skippable envelope (compatibility tier 2).
//!
//! postcard encodes an enum variant as a bare index followed by its fields, with no length, so a
//! decoder that meets an unknown variant can neither decode nor skip it. At positions where
//! skipping an unknown value is safe (style declarations, handler steps, response commands), the
//! value is wrapped in `Ext<T>`:
//!
//! - binary form: a byte string holding the postcard encoding of `T` (one length prefix);
//! - human-readable form (JSON): `T` itself, with no envelope.
//!
//! Decoding yields [`Ext::Known`] when the bytes decode as `T` and [`Ext::Unknown`] otherwise.
//! Fields appended at the end of a known variant by a newer peer are ignored, because postcard
//! ignores trailing bytes inside the envelope. Unknown values are re-encoded byte for byte.

use std::fmt;
use std::marker::PhantomData;

use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::Error as _};

use crate::depth;

/// A value that a decoder may not understand and then skips.
#[derive(Clone, Debug, PartialEq)]
pub enum Ext<T> {
    /// A value this version understands.
    Known(T),
    /// The encoded bytes of a value this version doesn't understand.
    Unknown(Vec<u8>),
}

impl<T> Ext<T> {
    /// The known value, if any.
    pub fn known(&self) -> Option<&T> {
        match self {
            Ext::Known(v) => Some(v),
            Ext::Unknown(_) => None,
        }
    }

    /// The known value, if any, to change.
    pub fn known_mut(&mut self) -> Option<&mut T> {
        match self {
            Ext::Known(v) => Some(v),
            Ext::Unknown(_) => None,
        }
    }
}

impl<T> From<T> for Ext<T> {
    fn from(v: T) -> Self {
        Ext::Known(v)
    }
}

impl<T: Serialize> Serialize for Ext<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Ext::Known(v) if s.is_human_readable() => v.serialize(s),
            Ext::Known(v) => {
                let bytes = postcard::to_allocvec(v).map_err(S::Error::custom)?;
                s.serialize_bytes(&bytes)
            }
            Ext::Unknown(_) if s.is_human_readable() => Err(S::Error::custom(
                "an unknown Ext value has no human-readable form",
            )),
            Ext::Unknown(bytes) => s.serialize_bytes(bytes),
        }
    }
}

impl<'de, T: for<'a> Deserialize<'a>> Deserialize<'de> for Ext<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if d.is_human_readable() {
            return T::deserialize(d).map(Ext::Known);
        }
        // Decode from the input slice without copying it: nested envelopes (a step inside a step)
        // would otherwise each hold a copy of everything inside them.
        d.deserialize_bytes(EnvelopeVisitor(PhantomData))
    }
}

struct EnvelopeVisitor<T>(PhantomData<T>);

fn open<T: for<'a> Deserialize<'a>, E: serde::de::Error>(
    bytes: &[u8],
    keep: impl FnOnce() -> Vec<u8>,
) -> Result<Ext<T>, E> {
    match postcard::from_bytes::<T>(bytes) {
        Ok(v) => Ok(Ext::Known(v)),
        // Hitting the depth limit is an attack, not an unknown value: fail the whole input.
        Err(_) if depth::overflowed() => Err(E::custom(depth::TOO_DEEP)),
        Err(_) => Ok(Ext::Unknown(keep())),
    }
}

impl<'de, T: for<'a> Deserialize<'a>> Visitor<'de> for EnvelopeVisitor<T> {
    type Value = Ext<T>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a byte string holding an encoded value")
    }

    fn visit_bytes<E: serde::de::Error>(self, v: &[u8]) -> Result<Ext<T>, E> {
        open(v, || v.to_vec())
    }

    fn visit_byte_buf<E: serde::de::Error>(self, v: Vec<u8>) -> Result<Ext<T>, E> {
        let decoded = open(&v, Vec::new)?;
        Ok(match decoded {
            Ext::Unknown(_) => Ext::Unknown(v),
            known => known,
        })
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Ext<T>, A::Error> {
        let mut bytes = Vec::new();
        while let Some(b) = seq.next_element::<u8>()? {
            bytes.push(b);
        }
        self.visit_byte_buf(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    enum Old {
        A(u32),
        B { x: u8 },
    }

    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    enum New {
        A(u32),
        B { x: u8, y: u8 },
        C(String),
    }

    fn reencode<From: Serialize, To: for<'a> Deserialize<'a>>(
        items: Vec<Ext<From>>,
    ) -> Vec<Ext<To>> {
        let bytes = postcard::to_allocvec(&items).unwrap();
        postcard::from_bytes(&bytes).unwrap()
    }

    #[test]
    fn unknown_variant_is_skipped_and_neighbours_survive() {
        let items: Vec<Ext<New>> = vec![
            New::A(1).into(),
            New::C("future".into()).into(),
            New::A(2).into(),
        ];
        let old: Vec<Ext<Old>> = reencode(items);
        assert_eq!(old[0], Ext::Known(Old::A(1)));
        assert!(matches!(old[1], Ext::Unknown(_)));
        assert_eq!(old[2], Ext::Known(Old::A(2)));
    }

    #[test]
    fn appended_fields_are_ignored() {
        let old: Vec<Ext<Old>> = reencode(vec![Ext::Known(New::B { x: 7, y: 9 })]);
        assert_eq!(old, vec![Ext::Known(Old::B { x: 7 })]);
    }

    #[test]
    fn unknown_bytes_are_reencoded_verbatim() {
        let items: Vec<Ext<New>> = vec![New::C("future".into()).into()];
        let original = postcard::to_allocvec(&items).unwrap();
        let old: Vec<Ext<Old>> = postcard::from_bytes(&original).unwrap();
        assert_eq!(postcard::to_allocvec(&old).unwrap(), original);
    }

    /// Nested envelopes decode from the input slice: no copy per level.
    #[test]
    fn nested_envelopes_dont_copy() {
        #[derive(Serialize, Deserialize, Debug, PartialEq)]
        enum Tree {
            Leaf(String),
            Node(Vec<Ext<Tree>>),
        }
        let mut t = Tree::Leaf("x".repeat(1000));
        for _ in 0..50 {
            t = Tree::Node(vec![Ext::Known(t)]);
        }
        let bytes = postcard::to_allocvec(&Ext::Known(t)).unwrap();
        let back: Ext<Tree> = postcard::from_bytes(&bytes).unwrap();
        assert!(matches!(back, Ext::Known(Tree::Node(_))));
        assert_eq!(postcard::to_allocvec(&back).unwrap(), bytes);
    }

    #[test]
    fn json_form_is_transparent() {
        let v: Ext<Old> = Old::A(3).into();
        let json = serde_json::to_string(&v).unwrap();
        assert_eq!(json, r#"{"A":3}"#);
        assert_eq!(serde_json::from_str::<Ext<Old>>(&json).unwrap(), v);
        assert!(serde_json::to_string(&Ext::<Old>::Unknown(vec![1])).is_err());
    }
}
