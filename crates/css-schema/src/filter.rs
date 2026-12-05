//! `filter` and `backdrop-filter` as declared (CSS Filter Effects 1 and 2): the functions in order, lengths as written, amounts as CSS's numbers.

use serde::{Deserialize, Serialize};

use crate::{Color, Length};

/// One filter function. Amounts are CSS's numbers (`50%` is 0.5), not negative; angles in
/// degrees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FilterFn {
    /// The standard deviation; not negative.
    Blur(Length),
    Brightness(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Contrast(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    /// `drop-shadow(<color>? <x> <y> <blur>?)`: no spread, as CSS. `None` is `currentcolor`.
    DropShadow {
        x: Length,
        y: Length,
        blur: Length,
        color: Option<Color>,
    },
    Grayscale(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    HueRotate(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Invert(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Opacity(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Saturate(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    Sepia(#[serde(serialize_with = "crate::value::finite_f32")] f32),
    /// `-nuc-material(<name>[, <tint>])` of `backdrop-filter`: a material of the
    /// platform behind the view.
    Material(crate::Material, Option<Color>),
}

impl FilterFn {
    /// Whether a peer of this version can use it: known keywords, finite amounts.
    pub fn is_known(&self) -> bool {
        let amount = |v: f32| v.is_finite() && v >= 0.0;
        match self {
            FilterFn::Blur(l) => l.value.is_finite() && l.value >= 0.0 && l.unit.is_known(),
            FilterFn::DropShadow { x, y, blur, color } => {
                [x, y, blur]
                    .iter()
                    .all(|l| l.value.is_finite() && l.unit.is_known())
                    && blur.value >= 0.0
                    && color.as_ref().is_none_or(Color::is_known)
            }
            FilterFn::HueRotate(a) => a.is_finite(),
            FilterFn::Brightness(v)
            | FilterFn::Contrast(v)
            | FilterFn::Grayscale(v)
            | FilterFn::Invert(v)
            | FilterFn::Opacity(v)
            | FilterFn::Saturate(v)
            | FilterFn::Sepia(v) => amount(*v),
            FilterFn::Material(m, tint) => {
                m.is_known() && tint.as_ref().is_none_or(Color::is_known)
            }
        }
    }
}
