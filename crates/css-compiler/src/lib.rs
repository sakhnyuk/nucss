//! nucss's CSS compiler: stylesheet text to the compiled stylesheet the engine reads, with
//! every mistake reported at its place.
//!
//! Without features this crate is what the engine links: the value grammar `var()` substitution
//! re-parses declarations with and the colour math of `color-mix()`.
//!
//! With `compiler`, [`compile`] turns `.css` text into a [`css_schema::StyleSheet`], and
//! [`parse_inline`] reads `style="…"`; every mistake is a [`CssError`] with its position.

pub mod color;
#[cfg(feature = "compiler")]
mod compile;
#[cfg(feature = "compiler")]
mod css_names;
#[cfg(feature = "compiler")]
mod error;
#[cfg(feature = "compiler")]
mod fonts;
pub mod grammar;
#[cfg(feature = "compiler")]
mod images;
#[cfg(feature = "compiler")]
mod imports;
#[cfg(feature = "compiler")]
mod media;
#[cfg(feature = "compiler")]
mod noeffect;
#[cfg(feature = "compiler")]
mod profile;
#[cfg(feature = "compiler")]
mod select;
#[cfg(feature = "compiler")]
mod standing;
mod suggest;
#[cfg(all(test, feature = "compiler"))]
mod support;

#[cfg(feature = "compiler")]
pub use compile::{
    Compiled, ImageDecl, compile, compile_for, compile_locating, compile_locating_for, compile_locating_on,
    compile_with, compile_with_for, parse_inline, parse_inline_all, stylesheet_files,
    stylesheet_fonts, stylesheet_images,
};
#[cfg(feature = "compiler")]
pub use profile::TargetProfile;
#[cfg(feature = "compiler")]
pub use css_schema::Platform;
#[cfg(feature = "compiler")]
pub use error::{CssError, CssWarning};
#[cfg(feature = "compiler")]
pub use fonts::{FaceStyle, FontFaceDecl, FontSource};
#[cfg(feature = "compiler")]
pub(crate) use grammar::{props, value};
#[cfg(feature = "compiler")]
pub use images::{data_bytes, data_key, image_size, size_images, svg_size};
#[cfg(feature = "compiler")]
pub use imports::{Loader, Locator};
#[cfg(feature = "compiler")]
pub use select::ELEMENTS;
