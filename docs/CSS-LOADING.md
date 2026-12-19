# How CSS reaches the app

An app imports `.css` files. The bundler plugin compiles them into one stylesheet, and in development an edit of a
`.css` file changes the running app. This page says what an author sees (the order of files, hot reload, warnings
and errors, limits) and then how the plugin works.

## Setup

List the plugin in `app.json` and import the files from JavaScript:

```json
{ "bundler": { "plugins": ["@nucss/nitro-ui/bundler"] } }
```

```tsx
import './app.css'
```

The full setup is in the [package's README](../packages/nitro-ui/README.md).

## One stylesheet

The app has one stylesheet: every `.css` file reachable from the app's entry, compiled together. So the cascade,
`@layer` order and `@property` registrations see all files at once.

- **Order.** The files come in the order their modules run: depth-first over static imports, a module after what it
  imports, each file once at its first place. Files reached only through `import()` come last. Vite's build
  concatenates CSS in the same order.
- **`@import`** is expanded at compile time: the imported file's rules come before the importer's, with the rule's
  `layer()`, `supports()` and media conditions. The URL is a path from the importing file, or a package specifier
  resolved through the package's `exports`. A file that can't be found is an error at the `@import`.
- **Images and fonts** that the CSS names ship with the app: [images and fonts](FONTS-AND-IMAGES.md).

The stylesheet is registered when the first `.css` import runs, before the app's first render.

## Hot reload

An edit of a `.css` file replaces the engine's stylesheet, and every node is styled again. No component renders and
no view is recreated, so React state, scroll offsets, focus and typed text stay. A changed value with a `transition`
plays it, as when a stylesheet is edited in a browser.

One edit recompiles the whole stylesheet. If the compiled bytes are the same, nothing is sent to the app.

`NUCSS_DEBUG=1` in the environment of the build or the dev server prints one line per compile: the number of files,
rules and bytes, and the time spent reading and compiling.

## Warnings and errors

| | A warning | An error |
|---|---|---|
| What | Valid CSS that nucss does not apply | Text that is not CSS |
| Examples | `float`, `scrollbar-color`, `-webkit-…`, `1lh`, `:visited`, `#id`, `@page`, `(forced-colors)`, a `var()` of an undeclared property | `colr`, `:hoover`, `@medai`, `float: lft`, `12ppx`, unreadable syntax |
| Result | The declaration or rule is dropped, as a browser without the feature drops it. The app builds | The build fails, with a suggestion where there is one |

After a warning the rest of the rule applies, and an earlier declaration of the same property stays. `:not()` around
a selector that matches nothing matches everything, and a media query with an unanswered feature is false. The rule
is the same for hand-written CSS and for CSS that a tool such as Tailwind wrote.

Whether a name is CSS is read from MDN's data: property names with their keywords, pseudo-classes, pseudo-elements,
units, functions, at-rules and media features. [CSS support](CSS-SUPPORT.md) lists every name.

Where they show:

| | Development | A one-shot build (`nitro-ui bundle`, Xcode, Gradle) |
|---|---|---|
| An error | The app shows its build error screen with an excerpt of the CSS file. The terminal prints every error. The app keeps the last stylesheet that compiled, and the fix removes the screen without a reload | The build fails with every error listed. `nitro-ui bundle` exits non-zero |
| A warning | In the dev server's terminal, once per distinct warning | In the build's log, every time |

A warning never stops a build and never reaches the app's screen.

## Without the plugin

The `nuc-css` CLI compiles `.css` files to a module, and the app calls `registerStyles` with it once, before the
first render:

```sh
nuc-css node_modules/@nucss/nitro-ui/base.css src/app.css --ts src/styles.gen.ts
```

The CLI ships no images and no fonts, and it resolves a package's `@import` by looking for `node_modules/<url>`
without reading `exports`. With the plugin an app never calls `registerStyles`.

## For packages that generate CSS

`cssPlugin(context, { preprocess })`, exported from `@nucss/nitro-ui/bundler`, is the same plugin with one hook:

```ts
import { cssPlugin } from '@nucss/nitro-ui/bundler'

export default (context) => cssPlugin(context, {
  // Called for every .css file the app imports; again in development when the file or a dependency changes.
  preprocess: async ({ file, css, root, platform, mode }) => ({
    css: await generate(css, file),      // the CSS to compile in the file's place
    dependencies: filesItWasMadeFrom,    // absolute paths; a change runs preprocess again and replaces the stylesheet
  }),
})
```

- The app lists that package in `bundler.plugins` instead of `@nucss/nitro-ui/bundler`.
- `preprocess` sees the files the app imports from JavaScript, not the files those `@import`.
- An error thrown from `preprocess` is a build error at the file.
- A warning or an error in generated CSS names the rule it is in and is placed at the file's start, because a line of
  the generated text is no line of the author's file.

[`@nucss/tailwind`](NITRO-TAILWIND.md) is such a package.

## Limits

| What | Result |
|---|---|
| Another Rolldown plugin's `transform` of a `.css` file | Not seen: the plugin reads the files itself. Use `preprocess` |
| Loading CSS on demand | Not supported. A `.css` file reached only through `import()` is part of the one stylesheet |
| CSS modules | Not supported: a `.css` module exports nothing |
| Remote URLs, GIF, `.woff2` | Not shipped |
| Two connected platforms | Two builds in the dev server: each prints a warning once |
| A save that puts a mistake into the CSS while the dev engine is busy with a round | Not reported by the dev engine, and the plugin can't report it: a mistake is thrown from the file's module, which only the dev engine loads. The app keeps its stylesheet; the next edit reports the mistake |
| A new source file that no module imports, under Tailwind | Scanned at the next round, not when it is created |
| An update of `@nucss/nitro-ui` | Restart the dev server. Until then it compiles with the old compiler and reports CSS that only the new one accepts as an error |

## How the plugin works

```
app.css ─┐ import          ┌──────────────────────────────┐
b.css   ─┼────────────────▶│ sheet module (virtual, one)  │── registerEncodedStyles ──▶ engine
c.css   ─┘ each: 2 lines   │ the compiled stylesheet      │
                           └──────────────────────────────┘
```

| Piece | Where | What it does |
|---|---|---|
| Bundler plugin | `packages/nitro-ui/bundler/index.ts` | A Rolldown plugin: loads `.css` modules, generates the sheet module, compiles |
| Compiler | `crates/css-compiler`, built as `bundler/nuc_css.wasm` | `.css` text to the binary stylesheet. The same code as the `nuc-css` CLI |
| Runtime | `packages/nitro-ui/src/sheet.ts` | Decodes the stylesheet and calls `registerStyles` |

NitroUI calls the plugin's factory once per build, and once per platform in the dev server. The plugin runs in Bun
and is never part of the app.

- **A `.css` module** holds no CSS. It imports the sheet module and every image and font file its stylesheet names,
  which NitroUI's bundler then packages as any imported asset. Under the dev server it accepts its own hot updates. It is marked `no-treeshake`, so a `.css` import inside a
  package with `"sideEffects": false` survives.
- **The sheet module**, `virtual:nucss/sheet`, is one per build. It calls `registerEncodedStyles` with the
  stylesheet: the bytes as an array literal in a built app, base64 text under the dev server
  ([why two forms](#speed)).
- **A full build** generates the sheet module with an empty stylesheet behind a marker. When the module graph is
  complete, `renderChunk` compiles and writes the stylesheet in.
- **A hot update** never passes through `renderChunk`, so the sheet module's `load` compiles. The plugin keeps its
  own copy of the module graph from `moduleParsed`.

On an edit, the dev engine loads again every module that watches the changed file: the edited `.css` module and the
sheet module, which watches every file the last compile read. Both ask for the same compile, which runs once. The
patch holds the sheet module alone, and in the app nothing that imports it runs again.

Three edits take a second round, which the plugin starts by rewriting a stamp file that the sheet module watches
(`node_modules/.cache/nucss/<platform>-<mode>.stamp`):

- the first edit after the dev server starts, because the sheet module is loaded before the list of files exists;
- a JavaScript edit that adds or removes a `.css` import, because no watched file changed;
- the fix of an error in a newly imported file, for the same reason.

In development an error is thrown from the `.css` file's own module, with the file, line and column of the first
error. The sheet module never throws and returns the last stylesheet that compiled.

The plugin does not take the dev engine's word alone for which files changed: the dev engine does not report a file
written while it is busy with a round.

- **At every use**, what was read is compared with the files: each `.css` file, what it `@import`s and its font
  files, by state (modification time, size and inode). A round started for any reason compiles them as they are.
  One round reads a file once.
- **When a round has ended** (the dev engine has asked the plugin for nothing for 100 ms) the same files are
  compared once more, and with them a preprocessor's dependencies: the sources Tailwind scans and the CSS files it
  imports. This is one `stat` per file and no read: 0.2 ms for the gallery's 24 files, 0.8 ms for the showcase's
  261. If a file changed, the dev engine gets another 100 ms to report it. If it stays silent, the plugin compiles
  the files itself and, when they give another stylesheet than the dev engine has, rewrites the stamp, which starts
  a round.
- **While the stylesheet has mistakes** the comparison is made again every 250 ms, so a fix reaches the app whenever
  it is saved.
- **A file read within 20 ms of its write** is looked at once more when that time has passed: a second write that
  soon can leave the same state. The file's own text is compared; an imported file or a preprocessor's dependency
  is read again.

With no round and no mistake the plugin has no timer and looks at nothing. A production build never gets here.

The plugin relies on behavior of Rolldown's experimental dev engine at NitroUI's pinned version.
`packages/nitro-ui/bundler/test` runs against NitroUI's own Rolldown, so a NitroUI update that changes the behavior fails
there first. The Rolldown behaviors the plugin works around are listed in
[what nucss uses from NitroUI](internals/NITRO-UI.md).

## The compiler as WebAssembly

- **Target** `wasm32-unknown-unknown`, without `wasm-bindgen`. The module has four exports and three imports over
  byte buffers; `crates/nuc-css-wasm/src/wire.rs` defines the requests and responses. A panic reaches JavaScript as
  a trap: the loader reports it and makes a new instance.
- **The same bytes as native.** The module calls the two functions the CLI calls. Tests compare its output with a
  golden report of the engine's tests and with the native CLI on the same files.
- **Build.** `scripts/build-compiler-wasm.sh` writes identical copies to `packages/nitro-ui/bundler/nuc_css.wasm`
  and `packages/rn-shared/metro/nuc_css.wasm`. The nucss 0.3.2 release build with Rust 1.100.0 produced
  1,565,948 bytes per copy (505,673 bytes with `gzip -9n`). Each integration ships its compiler in npm.
  The module runs on the build host and stays out of the app.

## Speed

### Compiler on Linux

Measured with nucss 0.3.2 on an AMD EPYC Linux VM (4 vCPUs, x86_64), Rust 1.100.0 and Bun 1.3.14.
This benchmark compiles CSS directly, without Metro or NitroUI. The gallery contains 16 source files.
The CLI and WebAssembly module receive the same relative paths and produce identical bytes.

```sh
scripts/build-compiler-wasm.sh
cargo build --release -p nuc-css
(cd packages/nitro-ui/bundler && bun bench/compile.ts)
```

Times are milliseconds, median (min–max). First calls use seven fresh processes. Later calls and CLI
runs each use 21 samples after two warmups. The CLI column includes process startup and file I/O.

| Sheet | Rules | Output bytes | Module, first call | Module, later calls | Native CLI |
|---|---|---|---|---|---|
| small | 21 | 1,085 | 12.48 (11.07–15.17) | 0.30 (0.20–1.14) | 1.04 (0.72–1.38) |
| gallery | 618 | 41,699 | 31.48 (25.50–35.24) | 4.65 (3.65–10.55) | 5.56 (3.42–9.14) |
| gallery × 10 | 6,180 | 415,587 | 137.50 (111.54–175.96) | 25.85 (20.80–35.81) | 38.11 (29.69–49.03) |

### Compiler and hot reload on Apple silicon

Measured on an Apple M4 Pro with NitroUI `15814d51d052`, Rolldown 1.3.4 and Bun 1.4.4. The gallery stylesheet is the
bench app's: 15 files, 611 rules, 50 920 bytes. Times are milliseconds, median (min–max).

The following figures use that 15-file gallery and the Apple host throughout.

| Sheet | Rules | Bytes | Module, first call of a process | Module, later calls | Native CLI as a process |
|---|---|---|---|---|---|
| small | 21 | 1 085 | 5.98 (5.50–6.51) | 0.11 (0.08–1.02) | 1.84 (1.70–4.79) |
| gallery | 611 | 50 920 | 18.82 (18.54–19.74) | 3.42 (3.17–5.32) | 6.34 (6.19–6.58) |
| gallery × 10 | 6 110 | 500 921 | 63.66 (62.87–63.85) | 29.08 (28.13–30.42) | 41.34 (40.16–44.03) |

The first call pays for compiling and instantiating the module. Called once a second, as edits come, a gallery
compile takes 13.9 (5.3–20.8): at that rate Bun has not optimized the module's code.

From a saved file to the patch (Rolldown's dev engine with NitroUI's options, 15 edits):

| Sheet | Files | Save → patch ready | Patch, bytes |
|---|---|---|---|
| small | 2 | 30.08 (27.04–34.57) | 2 288 |
| gallery | 15 | 45.53 (42.59–54.24) | 68 736 |
| gallery × 10 | 150 | 90.18 (69.19–105.32) | 668 736 |

About 27 ms of that is the watcher's delay and Rolldown building the patch.

From a saved file to the stylesheet applied in the app (Debug build, iPhone 18 Pro Max simulator, iOS 27.0, 15
edits). "Applied" is the return of `registerStyles`: the views have their new frames and styles, and the screen
shows them at the next frame.

| Form of the stylesheet in the patch | Save → applied | Decode in the app | Style and layout in the app |
|---|---|---|---|
| base64 text (what the plugin sends) | 67.9 (52.9–79.4) | 10.2 (4.7–12.0) | 2.5 (1.4–2.9) |
| an array literal | 93.2 (71.0–102.3) | 0.5 (0.3–1.1) | 2.2 (1.7–2.6) |

The stylesheet has two forms because each is faster in its place. Under the dev server the smaller base64 patch
wins, as the table shows. At the start of a Release build Hermes makes the array literal in 0.34–0.36 ms and decodes
the base64 text in 4.56–4.75 ms (simulator, 7 launches), so a built app carries the literal.
