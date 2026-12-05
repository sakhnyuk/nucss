#!/usr/bin/env bash
# Builds NitroUI's two layout providers as macOS dynamic libraries for the host-side conformance harness,
# plus the small FFI shim (native/nlshim.c) the Bun runner needs for struct returns.
#
# Sources, include paths and defines follow each provider's Package.swift (the iOS build), in its Release
# configuration: Yoga = Sources/ + yoga/yoga/**.cpp, -I yoga, C++20; Starlight = Sources/*.cpp + the lynx/
# translation units listed in its package.json "files", -I Generated -I lynx, C++20 / gnu11, -DNDEBUG.
# Each dylib also contains nitro-ui-layout's Sources/NitroLayout/Handle.cpp (NLNodeFromHandle, NLNullNode),
# which the app links as the separate NitroLayout product.
#
# The providers' CMakeLists.txt (Android) are not used: they produce static libraries and Starlight's sets
# CXX_VISIBILITY_PRESET hidden, which would hide the NL* symbols in a dylib.
#
# Outputs (all under conformance/build/):
#   libprovider-yoga.dylib, libprovider-starlight.dylib, libprovider-css.dylib, libnlshim.dylib, objects/<provider>/*.o
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
NITRO="$ROOT/third_party/nitro-ui"
PKGS="$NITRO/packages"
OUT="$HERE/build"
JOBS="${JOBS:-$(sysctl -n hw.ncpu)}"
CXX="${CXX:-clang++}"
CC="${CC:-clang}"
OPT="${OPT:--O2}"
ARCH="$(uname -m)"
COMMON=(-arch "$ARCH" -mmacosx-version-min=13.0 "$OPT" -fPIC -I "$PKGS/nitro-ui-layout/include")

mkdir -p "$OUT"
echo "NitroUI commit: $(git -C "$NITRO" rev-parse HEAD)"

# compile <objdir> <lang: c|cxx> <extra flags...> -- <sources...>
compile() {
  local objdir="$1" lang="$2"; shift 2
  local flags=()
  while [[ "$1" != "--" ]]; do flags+=("$1"); shift; done
  shift
  mkdir -p "$objdir"
  local compiler std
  if [[ "$lang" == c ]]; then compiler="$CC"; std="-std=gnu11"; else compiler="$CXX"; std="-std=c++20"; fi
  # One compiler per source, $JOBS at a time. xargs appends the source as the last argument (no `-I`: BSD xargs
  # refuses a replaced line over 255 bytes, which a checkout in a long folder exceeds). An object is named by its
  # source's path inside NitroUI's packages, so its name does not grow with the checkout's path.
  printf '%s\0' "$@" | xargs -0 -n 1 -P "$JOBS" sh -c '
    objdir="$1"; base="$2"; shift 2
    for src; do :; done
    obj="$objdir/$(echo "${src#"$base"/}" | sed "s#[/.]#_#g").o"
    if [ ! -f "$obj" ] || [ "$src" -nt "$obj" ]; then "$@" -c -o "$obj" || exit 255; fi
  ' _ "$objdir" "$PKGS" "$compiler" "$std" "${COMMON[@]}" "${flags[@]}"
}

# ---- Yoga -------------------------------------------------------------------------------------------
YOGA="$PKGS/nitro-ui-layout-yoga"
YOGA_OBJ="$OUT/objects/yoga"
yoga_sources=("$YOGA/Sources/Layout.cpp")
while IFS= read -r f; do yoga_sources+=("$f"); done < <(find "$YOGA/yoga/yoga" -name '*.cpp' | sort)
echo "yoga: ${#yoga_sources[@]} C++ sources (yoga commit $(git -C "$YOGA/yoga" rev-parse --short=12 HEAD 2>/dev/null || echo '?'))"
compile "$YOGA_OBJ" cxx -I "$YOGA/yoga" -I "$YOGA/include" -- "${yoga_sources[@]}" "$PKGS/nitro-ui-layout/Sources/NitroLayout/Handle.cpp"
"$CXX" -arch "$ARCH" -mmacosx-version-min=13.0 -dynamiclib -install_name @rpath/libprovider-yoga.dylib \
  -o "$OUT/libprovider-yoga.dylib" "$YOGA_OBJ"/*.o

# ---- Starlight --------------------------------------------------------------------------------------
SL="$PKGS/nitro-ui-layout-starlight"
SL_OBJ="$OUT/objects/starlight"
sl_cxx=("$SL/Sources/Node.cpp" "$SL/Sources/Style.cpp")
sl_c=()
while IFS= read -r f; do
  case "$f" in
    *.c) sl_c+=("$SL/$f") ;;
    *.cc|*.cpp) sl_cxx+=("$SL/$f") ;;
  esac
done < <(bun -e "for (const f of (await Bun.file('$SL/package.json').json()).files) if (/^lynx\/.*\.(c|cc|cpp)$/.test(f)) console.log(f)")
echo "starlight: ${#sl_cxx[@]} C++ + ${#sl_c[@]} C sources (lynx commit $(git -C "$SL/lynx" rev-parse --short=12 HEAD 2>/dev/null || echo '?'))"
SL_FLAGS=(-DNDEBUG -I "$SL/Generated" -I "$SL/lynx" -I "$SL/include")
compile "$SL_OBJ" cxx "${SL_FLAGS[@]}" -- "${sl_cxx[@]}" "$PKGS/nitro-ui-layout/Sources/NitroLayout/Handle.cpp"
compile "$SL_OBJ" c "${SL_FLAGS[@]}" -- "${sl_c[@]}"
"$CXX" -arch "$ARCH" -mmacosx-version-min=13.0 -dynamiclib -install_name @rpath/libprovider-starlight.dylib \
  -o "$OUT/libprovider-starlight.dylib" "$SL_OBJ"/*.o

# ---- nucss (Rust, on Taffy) -----------------------------------------------------------------
# The engine's static library for the host, force-loaded so every NL* symbol is exported, plus Handle.cpp,
# as the app links them (the XCFramework and the NitroLayout product).
CSS_OBJ="$OUT/objects/css"
# The archive alone, as scripts/build-engine.sh builds it for the app (so the release profile's `lto` applies).
(cd "$ROOT" && cargo rustc -q -p nucss-engine --lib --crate-type staticlib --release)
# The harnesses compile their stylesheets with target/debug/nuc-css (bench.ts, css/engine.ts).
(cd "$ROOT" && cargo build -q -p nuc-css)
compile "$CSS_OBJ" cxx -DNUCSS_HARNESS=1 -- "$PKGS/nitro-ui-layout/Sources/NitroLayout/Handle.cpp"
"$CXX" -arch "$ARCH" -mmacosx-version-min=13.0 -dynamiclib -install_name @rpath/libprovider-css.dylib \
  -o "$OUT/libprovider-css.dylib" "$CSS_OBJ"/*.o -Wl,-force_load,"$ROOT/target/release/libnucss_engine.a"

# ---- FFI shim ---------------------------------------------------------------------------------------
"$CC" -std=gnu11 "${COMMON[@]}" -dynamiclib -install_name @rpath/libnlshim.dylib \
  -o "$OUT/libnlshim.dylib" "$HERE/native/nlshim.c"

# ---- Check exported symbols -------------------------------------------------------------------------
required=$(grep -oE '^[A-Za-z_]+[A-Za-z_ ]*\*? ?(NL[A-Za-z]+)\(' "$PKGS/nitro-ui-layout/include/NitroLayout/Layout.h" | grep -oE 'NL[A-Za-z]+\($' | tr -d '(' | sort -u)
for lib in yoga starlight css; do
  exported=$(nm -gU "$OUT/libprovider-$lib.dylib" | awk '{print $3}' | sed 's/^_//' | grep -E '^NL' | sort -u)
  missing=$(comm -23 <(echo "$required") <(echo "$exported"))
  count=$(echo "$exported" | grep -c . || true)
  if [[ -n "$missing" ]]; then
    echo "libprovider-$lib.dylib is missing: $missing" >&2
    exit 1
  fi
  echo "libprovider-$lib.dylib: $count NL* symbols exported, all $(echo "$required" | wc -l | tr -d ' ') Layout.h functions present"
done
# The native speed benchmark (native/bench.c): the providers' layout alone, no JS.
"$CC" -arch "$ARCH" -mmacosx-version-min=13.0 -O2 -std=c11 -I "$PKGS/nitro-ui-layout/include" \
  "$HERE/native/bench.c" -o "$OUT/bench-native"
du -sh "$OUT" | sed 's/^/build dir size: /'

