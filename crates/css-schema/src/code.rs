//! `code_enum!`: fieldless enums that survive unknown values on the wire (compatibility tier 1).
//!
//! Binary form: the numeric code. Human-readable form (JSON): the kebab-case name, or the number
//! for an unknown code. Decoding an unknown code yields `Unknown(code)`; consumers treat it as
//! "not supported" (a style declaration is dropped, a role falls back to the default).

/// Defines a fieldless enum with explicit, stable numeric codes and an `Unknown(code)` variant.
macro_rules! code_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident : $repr:ty {
            $( $(#[$vmeta:meta])* $variant:ident = $code:literal => $text:literal ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[non_exhaustive]
        pub enum $name {
            $( $(#[$vmeta])* $variant, )+
            /// A code this version doesn't know (sent by a newer peer).
            Unknown($repr),
        }

        impl $name {
            /// All known values, in code order.
            pub const ALL: &'static [$name] = &[ $( $name::$variant ),+ ];

            /// The numeric wire code.
            #[inline]
            pub const fn code(self) -> $repr {
                match self {
                    $( $name::$variant => $code, )+
                    $name::Unknown(code) => code,
                }
            }

            /// The value for a wire code; unknown codes map to `Unknown`.
            #[inline]
            pub const fn from_code(code: $repr) -> Self {
                match code {
                    $( $code => $name::$variant, )+
                    other => $name::Unknown(other),
                }
            }

            /// The CSS / protocol name, `None` for `Unknown`.
            pub const fn name(self) -> Option<&'static str> {
                match self {
                    $( $name::$variant => Some($text), )+
                    $name::Unknown(_) => None,
                }
            }

            /// Parses a name; `None` if it isn't a known one.
            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $( $text => Some($name::$variant), )+
                    _ => None,
                }
            }

            /// Whether this is a value this version knows.
            pub const fn is_known(self) -> bool {
                !matches!(self, $name::Unknown(_))
            }
        }

        impl ::serde::Serialize for $name {
            fn serialize<S: ::serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                match (s.is_human_readable(), self.name()) {
                    (true, Some(name)) => s.serialize_str(name),
                    _ => <$repr as ::serde::Serialize>::serialize(&self.code(), s),
                }
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                if d.is_human_readable() {
                    struct V;
                    impl ::serde::de::Visitor<'_> for V {
                        type Value = $name;
                        fn expecting(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                            f.write_str(concat!("a ", stringify!($name), " name or code"))
                        }
                        fn visit_str<E: ::serde::de::Error>(self, v: &str) -> Result<$name, E> {
                            $name::from_name(v)
                                .ok_or_else(|| E::unknown_variant(v, &[ $( $text ),+ ]))
                        }
                        fn visit_u64<E: ::serde::de::Error>(self, v: u64) -> Result<$name, E> {
                            <$repr>::try_from(v)
                                .map($name::from_code)
                                .map_err(|_| E::invalid_value(::serde::de::Unexpected::Unsigned(v), &self))
                        }
                        fn visit_i64<E: ::serde::de::Error>(self, v: i64) -> Result<$name, E> {
                            <$repr>::try_from(v)
                                .map($name::from_code)
                                .map_err(|_| E::invalid_value(::serde::de::Unexpected::Signed(v), &self))
                        }
                    }
                    d.deserialize_any(V)
                } else {
                    <$repr as ::serde::Deserialize>::deserialize(d).map($name::from_code)
                }
            }
        }
    };
}
