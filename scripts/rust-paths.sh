# Source this file from a script that builds a binary we ship (the engine archives, the compiler's WebAssembly
# module), after `cd` to the repository root and after RUSTUP_HOME / CARGO_HOME are the build's, then call
#
#   nuc_remap_paths [+<toolchain>]
#
# It adds --remap-path-prefix flags (CARGO_ENCODED_RUSTFLAGS) so the binary names no folder of the machine that built
# it: the checkout becomes `.`, cargo's home `/cargo`, the toolchain `/rustc/…`. Rust puts source paths into panic
# messages and debug information; without this an npm package would carry the builder's home folder. Machine code is
# the same; the flags apply to the target's crates only (not to build scripts and procedural macros). The scripts
# always build this way, so the binary that is tested is the binary that ships.
nuc_remap_paths() {
  local sysroot commit cargo_home separator flags flag
  sysroot="$(rustc "$@" --print sysroot)"
  commit="$(rustc "$@" -vV | sed -n 's/^commit-hash: //p')"
  cargo_home="${CARGO_HOME:-$HOME/.cargo}"
  separator=$'\x1f'
  flags=""
  # RUSTFLAGS the caller set stay (cargo reads the encoded variable instead of it).
  for flag in ${RUSTFLAGS:-}; do flags+="$flag$separator"; done
  flags+="--remap-path-prefix=$PWD=.$separator"
  flags+="--remap-path-prefix=$cargo_home=/cargo$separator"
  # The later flag wins where two match: the toolchain's copy of the standard library's sources gets the name the
  # prebuilt standard library uses for them.
  flags+="--remap-path-prefix=$sysroot=/rustc/toolchain$separator"
  flags+="--remap-path-prefix=$sysroot/lib/rustlib/src/rust=/rustc/$commit"
  export CARGO_ENCODED_RUSTFLAGS="$flags"
}
