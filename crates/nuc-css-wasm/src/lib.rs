//! `nuc-css` as a WebAssembly module: the compiler an app author's build runs, with no Rust toolchain on their
//! machine. The bundler plugin (`packages/nitro-ui/bundler`) loads it; `scripts/build-compiler-wasm.sh` builds
//! it for `wasm32-unknown-unknown`.
//!
//! The module's boundary ([`abi`], wasm32 only) is four exports and two imports over byte buffers; what the
//! buffers hold is [`wire`], plain code the host's tests run. The compile itself is `css_compiler`'s, the bytes
//! are `postcard`'s: the same two calls `nuc-css` makes, so the module's stylesheet is the CLI's byte for byte.

#[cfg(target_arch = "wasm32")]
mod abi;
pub mod wire;
