# App size

What nucss adds to an app and to `node_modules`, where the bytes are, and which build settings keep them down. For
contributors who change the build or add a dependency.

In the [NitroUI 0.4.0 bench](#what-nucss-adds-to-an-app), nucss adds about 3.2 MB to the stripped arm64
iPhone binary over the default layout provider and 3.3 MB of native code and bytecode to the arm64 Android APK.
The [npm download sizes](#the-npm-tarballs) below measure a different cost. The bench does not measure the
change in a React Native app's binary size.

## How to measure

| Tool | What it gives |
|---|---|
| `scripts/app-size.sh <out> ios android wasm` | The bench app built in Release once per layout provider, sizes in `<out>/sizes.txt`. |
| `scripts/size-breakdown.py <link map>` | Every live symbol of the iOS binary by owner: Rust by crate, nucss's Swift and C++, NitroUI, Hermes. |
| `scripts/release/pack.sh` | The five npm packages packed, sizes in `dist/npm/sizes.json`. |

- `ios` is an unsigned device build (arm64) and a copy of its binary stripped as an archive strips it. **The
  stripped binary is the number users get**, before the App Store's encryption. A plain `xcodebuild build` does not
  strip: about 11 MB of its `__LINKEDIT` is the symbol table.
- `android` is the arm64-v8a Release APK. The engine is linked into NitroUI's `libNitroUIRuntime.so`.
- `wasm` is the CSS compiler, `nuc_css.wasm`. Authors download it; it is not in an app.
- For the nucss builds the report prints the sha256 of the engine it measured, so two builds that should differ can
  be told apart.

## What nucss adds to an app

Release builds, bytes, at NitroUI `2d2f0b0d660b` (`v0.4.0`). The app is the bench app, `bench/`, built once per
layout provider (its flavors `css`, `starlight`, `yoga`). The three builds are not the same app: the nucss build
shows the gallery and also has NitroUI's glass module, and on Android the bench's probe module; the other two show
a cards screen. So the table gives each build, and the lines below it say what in a difference is nucss's.
`scripts/app-size.sh` gives the numbers of the current tree.

| | nucss | Starlight (NitroUI's default) | Yoga | nucss over Starlight |
|---|---|---|---|---|
| iPhone arm64 binary, stripped | 15,709,528 | 12,390,464 | 12,308,640 | +3,319,064 |
| iPhone `.app` zipped, stripped binary | 5,919,258 | 4,314,384 | 4,277,310 | +1,604,874 |
| Android arm64-v8a APK | 32,139,832 | 28,354,562 | 28,256,254 | +3,785,270 |
| Android `libNitroUIRuntime.so` in the APK | 17,394,008 | 14,200,112 | 14,102,216 | +3,193,896 |

- **iPhone.** Of the 3,319,064 bytes, 110,151 are NitroUI's glass module, which only the nucss build has. Without
  it nucss adds 3,208,913: its Rust and its Swift and C++ less the provider it replaces (the next section).
- **Android.** The APK's difference is 3,193,896 bytes in the runtime library (the engine, the C++ bridges, and the
  probe's and the glass module's C++), 136,863 in the dex files (the Kotlin painter, with the probe's and the glass
  module's Kotlin), 366,049 in the JavaScript bundle (the gallery's code, and nucss's own, which runs as Hermes
  bytecode) and 88,462 in resources and the rest. The first two, 3,330,759 bytes, are code that comes with nucss.

The build-time compiler in this NitroUI bench measurement was 1,490,317 bytes (476,550 with gzip -9).

The App Store's download size is not measured: it needs a signed build. It is larger than the zipped app, because
the App Store's encryption makes `__TEXT` incompressible.

### Where the bytes are

The stripped iPhone binary of the nucss build by owner, from the link map:

| Owner | Bytes |
|---|---|
| NitroUI and its dependencies | 7,382,139 |
| Hermes | 3,753,594 |
| nucss's Rust | 2,022,550 |
| nucss's Swift and C++ (painter, bridges, Nitro's generated code) | 1,182,941 |
| The bench's probe module | 148,462 |
| NitroUI's glass module | 110,151 |

The provider that nucss replaces is 127,650 bytes in the Starlight build and 57,032 in the Yoga build.

nucss's Rust by crate. Generic code is counted where its type comes from, so the code of std's `Vec<Style>` is
"std":

| Crate | Bytes | What it is |
|---|---|---|
| std / core / alloc | 697,148 | Collections, formatting, float parsing, and the backtrace printer that the panic machinery links. |
| css_compiler | 413,307 | The value grammar of every property, which `var()` substitution needs, and color math. No stylesheet parser. |
| nucss_engine | 267,244 | The provider, cascade glue, motion layout. |
| taffy | 198,613 | Layout. |
| css_schema | 121,731 | Style codes, property tables, stylesheet deserialization. |
| css_paint | 110,110 | Computed visual values, paint records. |
| postcard + serde | 66,959 | The compiled stylesheet's reader. |
| css_match, css_motion, css_vars, css_values, smallvec | 146,822 | |

The gap to Starlight is code that runs, not dead weight: the engine and the value grammar. The pieces that are not
needed at run time are each small ([Known savings not taken](#known-savings-not-taken)).

## The npm tarballs

The table covers local 0.3.0 packages measured with Bun 1.4.4 and the NitroUI 0.6.1 pin. For the combined
`@nucss/nitro-ui` archive, use its entry in `sizes.json`. Packed is the size of
each compressed tarball. Unpacked is the sum of its file sizes, excluding dependencies and filesystem
overhead. Values are rounded to 0.01 MB (1 MB = 1,000,000 bytes). The native archives include iOS
device arm64, simulator arm64 and x86_64, and Android arm64-v8a and x86_64.

| Tarball | Packed | Unpacked | Contents |
|---|---:|---:|---|
| `@nucss/layout` | 9.54 MB | 31.15 MB | NitroUI layout engine and headers |
| `@nucss/core` | 0.97 MB | 3.50 MB | NitroUI bindings, painters and `bundler/nuc_css.wasm` |
| `@nucss/tailwind` | 0.02 MB | 0.07 MB | Stylesheets, bundler and Metro plugins |
| `@nucss/rn-shared` | 0.63 MB | 2.10 MB | Shared JS, types, Metro and `metro/nuc_css.wasm` |
| `@nucss/rn-lite` | 8.11 MB | 27.63 MB | Fabric runtime and Yoga integration |
| `@nucss/rn` | 10.16 MB | 33.40 MB | Fabric runtime, Taffy, native painting and motion |

Including the required Shared package, the download is about **10.80 MB for Full** or
**8.75 MB for Lite** before optional Tailwind and third-party dependencies. Totals use unrounded bytes.
The RN profiles share one build-time compiler in Shared. It adds no WebAssembly to the native app.

`scripts/release/tarballs.test.ts` checks file lists, architectures, debug information, test files and
build-machine paths. It limits each of NitroUI, Full and Lite to under 15 MB packed.

The engine archives ship without debug information (`NUC_ENGINE_DEBUG_INFO=1` keeps it). Most of an unstripped
archive is the DWARF of Rust's standard library: an iOS slice is 21.5 MB with it and 5.1 MB without, and the layout
tarball would be about 20 MB packed. Stripping changes no code an app gets: the linked iOS segments have the same
sizes both ways, and the linked Android libraries are byte for byte equal.

The cost is in crash reports: an engine frame has its function name but no Rust file and line. The archives with
debug information are in `dist/npm/debug/` and are attached to a GitHub release.

## Build settings that keep the size down

| Setting | iPhone stripped | APK | wasm | Speed |
|---|---|---|---|---|
| `codegen-units = 1` in `[profile.release]` | −246,320 | −360,448 | −178,456 | Layout 5–14 % faster on the native bench. |
| The engine archive built alone (`scripts/build-engine*.sh`) | −9,448 | −16,384 | | The same code. |
| `lto = "fat"` for Android only (profile `release-android`) | | −1,179,648 | | Within the noise on a phone and a tablet. |

- **The archive is built alone because Cargo drops `lto` otherwise.** The engine crate is a `staticlib`, an `rlib`
  and a `cdylib`. Built together, Cargo silently leaves out the profile's `lto`.
- **lto helps Android because of exported symbols.** Without it every Rust symbol of the engine (2,493) is
  exported from NitroUI's runtime library with its name. With lto 1 is left.
- One code generation unit makes a Release build of the engine for one iOS target take about 35 s, against 10 s.

## Settings that were measured and do not pay

| Setting | iPhone stripped | APK | Why not |
|---|---|---|---|
| `lto = "fat"` on iOS | −95,952 | (used on Android) | Layout 5–13 % slower on the native bench. |
| `lto = "thin"` | ±0 | −950,272 | No gain on iOS, and slower like fat. |
| `opt-level = "s"` for the whole profile | +111,360 | +1,556,480 | `__TEXT` shrinks by 295 KB, but more generic functions are not inlined, and each one is exported. |
| `-Osize` for the Swift painter | −96,360 | | Mounting 1000 cards with classes is 1–3 % slower (iPad Pro 11" M2 and simulator, interleaved A/B). |

## Known savings not taken

| What | Saving | What it needs |
|---|---|---|
| std's backtrace printer | about 156 KB | `-Z build-std` with `panic_immediate_abort`: nightly-only, and the toolchain is a pinned stable. |
| Diagnostics in the value grammar | 7–60 KB | The engine discards the grammar's error messages, but the grammar builds them. Making them lazy touches about 130 call sites. |
| serde-derived stylesheet deserialization | about 78 KB | A hand-written reader of the same wire format: a large change for a cold path. |
