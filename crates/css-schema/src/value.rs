//! Serialization helpers of the stylesheet's numbers.

/// `serialize_with` for `f32` fields of styles: a non-finite float has no text form (JSON), so
/// it is an error there; binary formats keep it.
pub(crate) fn finite_f32<S: serde::Serializer>(v: &f32, s: S) -> Result<S::Ok, S::Error> {
    if s.is_human_readable() && !v.is_finite() {
        return Err(serde::ser::Error::custom(
            "a non-finite float has no human-readable form",
        ));
    }
    s.serialize_f32(*v)
}
