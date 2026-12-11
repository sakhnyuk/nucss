# NitroUI

What nucss uses from [NitroUI](https://github.com/margelo/nitro-ui), which NitroUI commit it is built against, how to
move to a newer one, and what NitroUI lacks today with the workaround for each gap. Read it before changing code that
calls NitroUI and before moving the pin.

Each entry names one file to open first. In nucss, paths that start with `src/` or `ios/` are under `packages/core`,
and a bare `.kt` file is under `packages/core/android/src/main/java/com/margelo/nitro/css/`.

## Contact points

nucss touches NitroUI in four places:

| Place | In NitroUI | In nucss |
|---|---|---|
| Layout provider contract | `packages/nitro-ui-layout/include/NitroLayout/Layout.h`, about 45 C functions | `crates/nucss-engine/src/ffi.rs` implements them; `packages/layout` is the provider an app names in `layoutEngine` |
| `registerView` with nucss's own props | `packages/nitro-ui-renderer/src/ViewRegistry.ts` | `src/components.ts` |
| A view's native view and layout node | `specs/View.nitro.ts`: `layoutNodePtr` is the node's address; the native view is `View.view` (iOS) or `ViewState` (Android) | `ios/PaintBridge.swift`, `PaintBridge.kt` |
| Bundler plugin hook | `packages/bundler/src/plugins.ts`: `app.json` `bundler.plugins`; the factory receives `{ root, platform, mode }` | `packages/core/bundler/index.ts` ([CSS loading](../CSS-LOADING.md)) |

Two of these have no compile-time check:

- **The engine does not include `Layout.h`.** It declares the contract's functions itself, so a changed header does not
  fail the build. `scripts/nitro-canary.sh` compares the header with the pin's, and `conformance/build-providers.sh`
  checks with `nm` that every declared function is exported.
- **The bundler hook promises only the factory's context.** The plugin also relies on the dev server's Rolldown
  options, its HMR client, its build error screen and Rolldown's experimental dev engine (1.3.4 at the pin). The
  plugin's tests run full builds through NitroUI's `bundle()` and hot updates through its HMR client.

## What else nucss relies on

- **Hybrid classes**: `Label`, `ScrollView`, `ScrollViewContent` and `ImageView` from `nitro-ui-renderer/hybrids`.
- **The public view protocol**, on which nucss builds [view classes of its own](#own-view-classes).
- **The asset pipeline**, which packages the [images and fonts](#images-and-fonts) a `.css` file names.
- **NitroUI's views at run time.** nucss adds gesture recognizers for `:active` and `:hover`, associated objects and a
  probe view in the window; on Android it wraps the `Window.Callback` and the background drawable.
- **Generated code.** `packages/core/nitrogen/` matches the `nitro-core` / `nitrogen` version in NitroUI's catalog.
  When that version changes, generate it again: `bun run specs` in `packages/core`.
- **The app template.** `bench/` and `showcase/` are made from `create-nitro-ui`'s template. For work in this
  repository, NitroUI's packages and React reach them as links into the pinned checkout (`scripts/bench-setup.sh`,
  `scripts/showcase-setup.sh`): nucss's packages are links too, and a linked package resolves `react` and
  `nitro-ui-renderer` from its own folder, so one copy of each needs one place. An app made by the README's
  commands takes NitroUI from npm; `scripts/clean-install.sh` builds that app.

### What breaks without a build error

| If NitroUI | Then | Test that shows it |
|---|---|---|
| changes `Layout.h` | the engine exports the wrong functions | the canary's `contract` row |
| stops looking a setter up by name (`propSetters?.[key]` in `updatePropsOnView`) | every `data-*` / `aria-*` attribute is dropped | `packages/core/test/attributes.test.ts` |
| stops calling `afterUpdate` after an update in which a setter ran | a `Text` with nested texts keeps its old font or color after a prop change | `packages/core/test/attributes.test.ts` |
| moves a behavior from the view protocol's extensions into its container class | nucss's `View` loses that behavior | `bench/harness/base.harness.tsx`, the gallery screenshots |
| reads touches on Android another way than `observeTouch` / `onTouchEvent` | hit modes let a view's own gestures through | `bench/harness/base.harness.tsx` |
| calls a `View` method on a child other than `appendChild` / `insertBefore` / `removeChild` | the placeholder view of a nested text takes the call | none |
| adds a prop to `View`, `Text`, `ScrollView` or `Image` | nucss's component accepts it by type (the types are derived) and nothing applies it | `packages/core/test/props.ts` (a type check), `props.test.ts` |
| changes a rule in its label | a `Text` with nested texts and one without drift apart | `bench/harness/text-runs.harness.tsx` |
| makes the label's height differ between "exactly W wide" and "at most W wide" | texts get the wrong height | `bench/harness/measure.harness.tsx` |
| changes how the asset plugin handles an import from a virtual module, or stops keeping an SVG as vectors | CSS images are missing, or an icon blurs when scaled up | `bench/harness/paint.harness.tsx` |
| moves or renames the font asset on a platform | a face falls back to the next family | `bench/harness/fonts.harness.tsx`, Release and Debug |

Why the setter lookup matters: the setters object's prototype answers for the attribute names it does not list
(`withAttributes` in `src/attributes.ts`). Why an added prop matters: `packages/core/test/props.ts` lists NitroUI's
props by name with what nucss does with each, and [Components](../COMPONENTS.md) says the same to an app's author;
a new prop gets a setter or a "left out" row with its reason, never neither. Why the label's height matters: the layout answers "content size at most W
wide" from the measurement at exactly W wide ([Taffy performance](TAFFY-PERF.md)).

### Own view classes

nucss has three native view classes. Each is a Nitro spec that `extends` NitroUI's `View` spec, the way NitroUI's
glass views do.

| Class | Spec | Native side |
|---|---|---|
| `View` | `src/CssView.nitro.ts` | `ios/View/HybridCssView.swift`, `HybridCssView.kt` |
| `Text` with nested texts | `src/CssRichText.nitro.ts` | `ios/Text/HybridCssRichText.swift`, `HybridCssRichText.kt` |
| A nested text | `src/CssTextRun.nitro.ts` | `ios/Text/HybridCssTextRun.swift`, `HybridCssTextRun.kt` |

- `View` exists because of [gaps 44–47](#the-view-class). It takes frames, children, gestures and animations from
  NitroUI's protocol extensions (iOS) and `ViewState` (Android), where its view group subclasses `NitroViewGroup` and
  overrides the touch dispatch. It repeats one rule of NitroUI's internal container: the corner radius is clamped to
  half the shorter side at every layout.
- The text classes exist because of gap 36 ([Text](../TEXT.md)). They manage their children themselves, because
  nested texts are not subviews. A nested text has a placeholder view that is never in a window: NitroUI's view
  protocol asks for one.

### Images and fonts

The bundler plugin imports the image and font files a `.css` file names, so NitroUI's `nativeAssets` plugin packages
them as it packages an app's own assets ([Fonts and images](../FONTS-AND-IMAGES.md)).

| | Images | Fonts (`@font-face`) |
|---|---|---|
| The import's value | an `ImageLoader` | the asset's name, which nucss treats as opaque |
| Where the asset is | iOS: the asset catalog. Android: drawables | iOS: a data set of the asset catalog. Android: `res/font/<name>` |
| How nucss reads it | `ios/HybridCssImages.swift` and `HybridCssImages.kt` call `loadImage()` behind the `CssImageLoader` adapter passed into `ios/Paint/Images.swift` and `com/nucss/paint/CssImages.kt` | by the asset's name (`ios/Paint/Fonts.swift`, `com/nucss/paint/CssFonts.kt` via `CssPaintHost`) |
| Under the dev server | bitmaps arrive; an SVG needs an app build (gap 42) | the plugin's own module carries the bytes |

Where a font asset is stored has no contract. Under its dev server and in `nitro-ui test`, NitroUI packages no font
and keeps the bytes in a registry another package cannot read on iOS (gap 38). The plugin cannot tell which kind of
build it is in, so its own module carries the bytes in every development build.

### Copied code

NitroUI is MIT, Copyright (c) Margelo. Each copy names its source at the top of its file, and the package's
`THIRD-PARTY-NOTICES.md` lists them with NitroUI's licence.

| Copy | From NitroUI |
|---|---|
| the prop setters in `src/components.ts`, `src/ScrollView.ts`, `src/Image.ts` | the setters of `Text`, `ScrollView` and `Image` (gap 34), and the value comparison of an image's `filter` |
| `Package.swift` | the layout of the manifest of `nitro-ui-glass` |
| `ios/Text/CssLabel.swift` | `LabelView.swift`, without the line of its `core-text` renderer |
| `ios/Text/HybridCssRichText.swift` | the prop rules of the `label` renderer, the measure function, `lineCount` and `setFrame` of `HybridLabel.swift` |
| `text/CssTextView.kt` | `ParagraphTextView`, `textMeasure` and `TextLineHeightSpan.kt` |
| `HybridCssRichText.kt` | the props of `HybridLabel.kt` |

The copies match NitroUI's label files at `0d462c76e77f` (gap 36). NitroUI's `core-text` renderer, which draws one
line with Core Text, is not copied: a `Text` with nested texts is always a `UILabel`. **At every pin move, compare
those NitroUI files with the copies**: a rule NitroUI changes in its label must change here too.

## The pin

`scripts/nitro-pin` holds the one NitroUI commit nucss is built and tested against, as a full sha. The scripts and CI
read it.

- Current pin: `0d462c76e77f`, the tag `v0.5.0`.
- `third_party/nitro-ui` (git-ignored) is NitroUI at the pin, unchanged. `scripts/nitro-checkout.sh` creates it or
  moves it to another ref, and is safe to run again.

## Versions we declare

| Package | Depends on | Range | Why |
|---|---|---|---|
| `@nucss/core` | `nitro-ui-renderer` (peer) | `~0.5.0` | `registerView`, the hybrid views |
| `@nucss/core` | `nitro-core` (peer) | the exact nightly in NitroUI's catalog | the generated bindings match one `nitrogen`; NitroUI's CLI refuses a module that resolves another `nitro-core` |
| `@nucss/core` | `nitro-ui-bundler` (optional peer) | `~0.5.0` | `bundler.plugins` |
| `@nucss/core` | `@nucss/layout` | the same version, exact | the engine binary and the code that calls it are one build |
| `@nucss/layout` | `nitro-ui-layout` (peer) | `~0.5.0` | the provider contract |
| `@nucss/tailwind` | `@nucss/core` (peer) | the same version, exact | NitroUI finds native modules among the app's own dependencies |
| `@nucss/tailwind` | `tailwindcss` (optional peer) | `^4.0.0` | `@tailwindcss/node` (`^4.3.5`) provides matching Tailwind CSS; tested with `4.3.5` ([Tailwind](../TAILWIND.md)) |

The range says what nucss is built against; the pin says what it is tested against. While the pin is a `main` commit
between two releases, the ranges are those of the earlier release: NitroUI's packages keep its version number.

This command writes the three NitroUI ranges as `~` ranges and the exact `nitro-core`, and the same NitroUI version
into `showcase/package.json` and `scripts/clean-install/nitro-pack.sh`:

```sh
bun scripts/release/set-version.ts --nitro <version> --nitro-core <the nitro-core that release pins>
```

`bun scripts/release/set-version.ts --check` (CI's licences job) fails when these places disagree, or when the
pinned checkout is another NitroUI version than the ranges name. A release tag also needs the pin to be the commit
of NitroUI's tag `v<version>` (`scripts/ci/release-tag.sh`): nucss is released against a NitroUI release, and an
app gets that release from npm.

## Updating the pin

CI builds against the pin only. A build against a newer NitroUI commit is the canary, run by hand.

1. Read what changed: `git -C third_party/nitro-ui fetch --tags origin`, then `git log <pin>..<ref>` and

   ```sh
   git diff --stat <pin> <ref> -- packages/nitro-ui-layout packages/nitro-ui-renderer/src \
     packages/nitro-ui-cli/src packages/bundler/src packages/create-nitro-ui/template
   ```

   Compare the changes with the sections above, and the label files with their [copies](#copied-code).
2. Run `scripts/nitro-canary.sh [--android] <ref>`. It builds the committed `HEAD` against the ref in a throwaway
   directory and runs the harnesses. Every row should pass.
3. Move the checkout: `scripts/nitro-checkout.sh <ref>`.
4. If the app template changed, make an app from the new one and carry its changes into `bench/` and `showcase/`:

   ```sh
   bun third_party/nitro-ui/packages/create-nitro-ui/src/cli.ts <dir>/NucBench --no-install
   ```

5. Write the full sha into `scripts/nitro-pin`. Update the ranges if NitroUI's minor version or `nitro-core` changed,
   and generate `nitrogen/` again if `nitro-core` changed.
6. Type checks: `third_party/nitro-ui/node_modules/.bin/tsc -p packages/core --noEmit`, then the same with `-p bench`
   and `-p showcase` after their setup scripts.
7. Harnesses:
   - `cargo test --workspace`
   - `conformance/build-providers.sh`, then `cd conformance && bun compare.ts`: the Yoga and Starlight counts must
     not change
   - `cargo build -p nuc-css -p nuc-paint-dump`, then `cd conformance/css && bun compare.ts`
   - `gradle test` in `packages/core/android/jvm-tests`
   - `scripts/build-compiler-wasm.sh`, then `cd packages/core && bun test`: the package's own tests, which run
     NitroUI's host config, and the bundler plugin's
   - `cd packages/tailwind && bun test test/`
8. iOS: `scripts/build-engine.sh`, then `scripts/bench-test.sh ios <simulator>`. Take the gallery with
   `scripts/capture-gallery.sh` before and after the move on the same simulator and compare with
   `scripts/diff-shots.py`. NitroUI's own tab bar and navigation bar may change; a difference inside a page is a
   defect. Then check by hand: `:active` on the States page, scrolling, and a `.css` edit reaching the running app.
9. Android ([Android](ANDROID.md)): `scripts/build-engine-android.sh`, `scripts/bench-test.sh android <serial>`,
   `scripts/capture-gallery-android.sh` before and after.
10. Speed: `scripts/bench-device.sh --simulator` (Release) and the native Mac benchmark, against a baseline taken on
    the old pin on a quiet machine. With nucss's code unchanged, a difference is NitroUI's.
11. On this page, update the current pin and every row the new commit changes.

## Gaps

What NitroUI does not provide, or makes nucss work around, at the pin. nucss has reported none of them to NitroUI;
where NitroUI already tracks a gap, the last column names its issue or pull request, and a dash means nucss has no
proposal. The numbers are identifiers that code comments and other pages cite, so they do not follow the tables' order.

### Layout

| # | Gap | Platform | Workaround in nucss | What would remove it |
|---|---|---|---|---|
| 1 | Layout runs on a 1-point grid: every node is `NLCreate(1)` and nothing calls `NLSetScale` | iOS | none: frames are whole points (a third of 320 is 107 or 106, not 106.67); what is painted in a box is resolved for its frame | NitroUI passing the screen scale, as on Android (draft pull request #1182) |
| 2 | The measure callback cannot ask for a min-content size | both | a text's min-content width goes through nucss's own `nuc_node_set_min_content` | a min-content mode in the callback |
| 3 | `requestLayout` is internal | both | the engine lays its roots out again itself when the stylesheet or the environment changes | a public `requestLayout` |
| 4 | NitroUI's own components cannot say which `layout` fields are set | both | for them a value equal to NitroUI's default counts as unset; nucss's components send a mask (`src/layoutMask.ts`) | — |
| 5 | The frame owner is NitroUI's C++ `LayoutNode`, not the view | Android | an index from node to view (`NodeViews.kt`) | — |
| 6 | `NLDestroy` is called from any thread, and the contract names none ([details](#gap-6-nldestroy-off-the-ui-thread)) | both | the destroy is queued and done on the UI thread | — |
| 32 | A layout request below a view whose box did not change is never answered ([details](#gap-32-android-layout-requests-that-are-never-answered)) | Android | fixed for nucss's `View` only: without it both tests of `bench/harness/layout-requests.harness.tsx` fail | a change in `ViewState.setFrame` |
| 49 | A view whose box changed asks for Android's layout pass unless its parent's class is exactly `NitroViewGroup` ([details](#gap-49-a-layout-pass-for-every-moved-view-under-nucsss-view)) | Android | none: views under nucss's `View` keep that pass | `ViewState.setFrame` asking the parent whether it places its children from NitroUI's frames (a property of `NitroViewGroup` that a subclass overrides) instead of comparing its class |
| 33 | A scroll view's border is not part of its content geometry ([details](#gap-33-a-scroll-view-with-a-border)) | both | the painter tells the scroll view its border | NitroUI doing so from its own `borderWidth` |

### Components and props

| # | Gap | Platform | Workaround in nucss | What would remove it |
|---|---|---|---|---|
| 34 | The prop setters of `Text`, `ScrollView` and `Image` are not exported | both | copied ([Copied code](#copied-code)); a prop NitroUI adds fails `packages/core/test/props.ts` | exporting them, or a way to add setters to a NitroUI host |
| 8 | Only NitroUI's own `Text` gets text children (`shouldSetTextContent`) | both | nucss's `Text` passes them as a `text` prop | — |
| 9 | `TextInput`'s host component and its setters are internal, and it has no focus events | both | the class is attached in a layout effect, its built-in `height: 44` dropped, focus watched natively (`src/TextInput.ts`) | an exported host with focus events (draft pull request #924 adds `onFocus` / `onBlur`) |
| 10 | The image loader never reports the picture's natural size | both | none: an image has no intrinsic size; `object-fit: scale-down` is drawn as `contain` | the loader reporting the size |
| 11 | The appearance is known only once the first window exists | both | following it starts lazily (`src/engine.ts`) | — |
| 35 | `View` and `TextInput` have no `disabled`, `editable` / `readOnly` or accessibility props | both | nucss detaches gestures and blocks touches or edits itself (`src/attributes.ts`), and bridges `role`, `aria-*`, `disabled`, `readOnly`, and `inert` directly to UIKit and Android `ViewCompat` / `AccessibilityDelegateCompat` (`src/accessibility.ts`) | those props (accessibility: issue #838 and its pull requests; input props: draft #924) |
| 36 | The label takes no children and no runs | both | label classes of nucss's own for a `Text` with nested texts | issue #1029; draft pull requests #1034 (`runs`), #634 (`RichText`) |
| 38 | Another package cannot turn a font asset into a font: `AssetFonts` is internal, and a font the dev server registered cannot be read back | both | nucss reads the packaged asset itself. On iOS a `Text` with nested texts shows a `font` the dev server sent only after an app build | a public `Fonts.descriptor(of:)` / `Fonts.typeface(of:)` |
| 39 | A gesture recognizer gives no touch location | both | nucss watches touches itself to find the pressed nested text (`ios/TextHit.swift`, `TextHit.kt`) | the location in the event (pull request #1108) |
| 40 | Recognizers choose no winner among nested views; on iOS the innermost wins | Android | none: a press on a nested text also fires a tap recognizer of a view around the `Text` | issue #813 (a root-level arbiter) |

### Painting

| # | Gap | Platform | Workaround in nucss |
|---|---|---|---|
| 12 | The label rebuilds its text in `afterUpdate` and drops text styles applied before | both | text styles are applied again from the engine's `text_changed` hook |
| 13 | NitroUI sets the corner radius and the label's `textAlignment` again at every layout | both | CSS sets them through NitroUI's props (`syncCorners`, `syncTextAlign`) |
| 14 | The image reloads its picture only in `afterUpdate` | both | nucss sets `resizeMode` and calls `afterUpdate` |
| 15 | The container drops its gradient layer when `backgroundColor` is set | iOS | the color is written only when it changes |
| 16 | A label with a nil `backgroundColor` draws black on iOS 27 | iOS | nucss always sets one |
| 17 | NitroUI owns its views' subview order, so nucss cannot add a view inside one | iOS; Android for `clip-path` | none: `backdrop-filter` and `preserve-3d` are not drawn, nor `clip-path` on Android; see below for `overflow` |
| 18 | `style.boxShadow` lives in a separate shadow host view; NitroUI's transform props (`view.transform3D`) and CSS `transform` (`layer.transform`) both write the view's transform | iOS | none: the two are not reconciled |
| 19 | The label has no string of its own: its `text` is its view's text, which `text-transform` changed, and its "same text" check compares with that | Android | none: a ref's `text` reads the transformed string |
| 20 | UIKit animates implicitly inside `view.animate` | iOS | nucss turns implicit animations off in that block |
| 21 | `clipsToBounds` does not clip a plain view's own drawing | Android | `View.clipBounds` (`clipOwnDrawing` in `PaintBridge.kt`) |
| 22 | Children are clipped to one circular radius, both axes at once; `clipToOutline` cuts outer shadows and the outline | Android | nucss's `View` clips its children itself, to the padding box with any radii; NitroUI's containers keep the limit |
| 23 | The container's `onSetAlpha` is out of reach | Android | none: outer shadows are cut when alpha is below 1 |
| 41 | `TextInput` has no placeholder style props | both | `::placeholder` is set on the platform views directly; an iOS multiline field gets the color but not the font |
| 42 | The dev server sends bitmaps but not SVGs | both | none: a new SVG shows in a Debug app after the app is built again |

Gap 17 and `overflow`: without an inner clip view, a view with a border clips its children at the outer edge and
draws the border above them, so a translucent border shows a clipped child under it. CSS clips to the padding box.

What would remove two of them: for gap 41, a `placeholderStyle` prop (color, font, decoration) on `TextInput`
(pull request #1058 adds `placeholderColor`); for gap 42, the dev server sending SVG data as it sends bitmaps
(issue #985 asks for SVG from bytes at run time).

### Build and tools

| # | Gap | Platform | Workaround in nucss | What would remove it |
|---|---|---|---|---|
| 24 | The Release bundler compiles a fixed list of packages to native code (`packages/bundler/src/staticFramework.ts`) | both | none: nucss's JavaScript runs as Hermes bytecode, about 3 % of a mount | a way to name packages |
| 25 | A package reaches the app's build only through `node_modules`, `app.json` and the CLI's file conventions | both | nucss follows them (`packages/core/Package.swift`, `android/nitro-ui.cmake`). The same two files stop a build whose layout provider is not nucss's, by what the CLI linked: the Swift package depends on the CLI's wrapper `layout-provider` (`ios/LayoutEngine.swift` tests for nucss's module in it), and the CMake file tests for nucss's provider target | — |
| 43 | `nitro-ui test` cannot launch the app on Android 9: it uses a `resolve-activity` option API 28 lacks, though the minimum SDK is 26 | Android | an `adb` wrapper that drops `--query-flags 0` | a lookup that works on API 26–28 |

### Bundler plugins

All are worked around in `packages/core/bundler/index.ts`; [CSS loading](../CSS-LOADING.md) explains each. They hold
for the pin's bundler with Rolldown 1.3.4.

| # | Gap | Workaround in nucss |
|---|---|---|
| 26 | The dev server exits on an HMR patch without a source map, and Rolldown leaves `\0` modules out of source maps | the sheet module's id has no `\0` |
| 27 | An error thrown from a `\0` module's `load` during a hot update stops file watching until a reload | a CSS mistake is thrown from the `.css` file's own module; the sheet module returns its last good code |
| 28 | A plugin cannot ask for one of its modules to be loaded again: Rolldown's `hotUpdate` hook is off | the sheet module watches a stamp file, which the plugin rewrites until the module's `load` has run |
| 29 | During a hot update `this.getModuleInfo` of a module being parsed again has no imports | the plugin keeps its own copy of the graph from `moduleParsed` |
| 30 | Nothing tells a plugin that the build has HMR: `mode` is `development` for a Debug bundle too | the plugin reads `experimental.devMode` from the Rolldown options NitroUI passes |
| 31 | A plugin's warning reaches only the terminal; a build error also reaches the app's error screen | none |
| 48 | Rolldown's dev engine does not report a file written while it is busy with a round: no `watchChange`, no round | the plugin compares what it read with the files at every use, and once more when a round has ended (every 250 ms while the stylesheet has mistakes); when a file changed and no round starts, it compiles them and rewrites the stamp if the stylesheet is another. Rolldown's side: a change that arrives during a round starting the next one |

### The view class

nucss's `View` is a native class of its own, not NitroUI's container view, because of the four gaps below. With all
four closed it could be NitroUI's again.

| # | Gap | Platform | What nucss's class does | What would remove it |
|---|---|---|---|---|
| 44 | No hit mode in which a box takes no press while its children do: `isUserInteractionEnabled = false` turns off the whole subtree | both | hit modes (`CssHitTarget`) for `pointer-events: none`, `visibility: hidden` and `display: contents` with pressable children | a `pointerEvents` prop with React Native's four values, honored by NitroUI's hit testing (issue #1226 asks for `box-none`) |
| 45 | The container draws its `style` prop on layers of its own and sets them again at layout (gaps 13, 15, 18), against CSS on the same view | iOS | one drawer: the painter also draws the `style` prop | a hook with which a package draws the box, or public container layers |
| 46 | The `style` prop's gradient and shadows exist on the container only, and their setters are not exported | both | the class implements them | exported setters; a public shadow and gradient API |
| 47 | No callback when a view is laid out at a new size | both | a size hook, for the inline radius clamp and the gradient's line | that callback on the view protocol (issue #1048 asks for `onLayout`) |

### Gap 6: `NLDestroy` off the UI thread

NitroUI destroys a layout node when its owner is released: in `LayoutNode`'s `deinit` on iOS, in the C++ destructor
of an fbjni hybrid on Android. With Hermes that is rarely the UI thread: mostly the garbage collector's thread on iOS
(49 of 50 destroys in one test run on a simulator), and fbjni's `HybridData DestructorThread` on Android.

The engine's state belongs to the UI thread. Applied from another thread, a destroy leaves dangling pointers in the
engine's roots and indexes, and the next stylesheet change after a JS reload crashes. So the engine queues such a
destroy, and the UI thread frees the node at its next call, before any callback (`drain_destroys` in
`crates/nucss-engine/src/ffi.rs`).

How it is tested: `crates/nucss-engine/tests/threads.rs` destroys nodes from other threads, on the build machine and on
Android devices (`scripts/engine-tests-android.sh`).

### Gap 32: Android layout requests that are never answered

`ViewState.setFrame` applies a frame outside Android's layout pass: it measures the view with its children's
measuring turned off and lays it out. A child whose box comes out the same skips its own `onLayout`, yet
`View.layout` clears its layout request. A request further down is then left under an ancestor without one, and no
layout pass reaches it again. NitroUI holds a new Activity's window while such a view exists
(`HybridWindow.shouldKeepSplashScreen`), so after a color scheme switch the window stays black.

Two things make such requests:

- **A view under nucss's `View` asks whenever `setFrame` changes its box** (gap 49). Two layout solves before
  Android's first layout pass, the second moving a container but not its children (a layout effect that sets state,
  or a safe area inset arriving), then leave every label below the container asking. Under NitroUI's own container
  no view asks there.
- **A view asks for itself**: a label whose text changed. When the same commit moves a container above it and no box
  between the two changes, the label keeps its request. This one is NitroUI's own (Android 16 emulator, Debug,
  `@nucss/layout`): render `<Tabs top={0} title="one" />`, then `<Tabs top={24} title="two" />`.

```tsx
function Tabs({ top, title }: { top: number; title: string }) {
  return (
    <View layout={{ flexDirection: 'column', paddingTop: top }}>
      <View layout={{ flexDirection: 'row', flexWrap: 'wrap', rowGap: 6, columnGap: 6, padding: 8 }}>
        {[title, 'fixed'].map((t, i) => (
          <View key={i} layout={{ padding: 6 }}>
            <Text layout={{ width: 80, height: 20 }}>{t}</Text>
          </View>
        ))}
      </View>
    </View>
  )
}
```

The workaround is in `view/CssViewGroup.kt` `onLayout` and covers nucss's `View` only: a child that has a request
and keeps its box is measured first, as Android's own pass would measure it, so that it lays its children out. A
child of a NitroUI class, such as a scroll view's content, can still be left with a request.
`bench/harness/layout-requests.harness.tsx` tests both cases with nucss's `View` and states what NitroUI's own
views leave. Either change in NitroUI would remove it:

- In `setFrame`, lay the view out only when its own measurement made a layout necessary, and leave the children to
  the pass that its `requestLayout()` schedules.
- Where NitroUI lays children out itself, measure a child that has a layout request first, as Android's own pass
  does.

### Gap 49: a layout pass for every moved view under nucss's `View`

`ViewState.setFrame` measures and lays a view out itself. It then asks for Android's layout pass only where one is
needed: when the view had a request before, or when its box changed and its parent is a native host, which may size
itself from its children. It tells a host by `parent.javaClass != NitroViewGroup::class.java`. nucss's view group
subclasses `NitroViewGroup` ([Own view classes](#own-view-classes)), lays its children out from the same frames, and
counts as a host: every view under a nucss `View` whose box changed asks for a pass that changes nothing.

Measured on the Android 16 emulator (arm64, a Release APK, NitroUI `2d2f0b0d660b`) with the bench's 1000 cards
mounted, changed three ways and unmounted, seven times over; medians of five traces
(`scripts/android-profile.sh`):

| Android's work in the frames after the steps | nucss's `View` (`classes/1000`) | NitroUI's `View` (`props/1000`) |
|---|---:|---:|
| `measure` | 25.5 ms | 1.0 ms |
| `layout` | 11.0 ms | 1.6 ms |

That is about 5 ms each time the 1000 cards go through the five steps, beside 174 ms for their mount alone.

There is no workaround: a request that `setFrame` makes cannot be told from one a view makes for itself (a label
whose text changed), which the pass must answer. What would remove it: `setFrame` asking the parent whether it lays
its children out from NitroUI's frames (a property `NitroViewGroup` answers, which a host overrides), instead of
comparing its class.

### Gap 33: a scroll view with a border

With NitroUI's own `ScrollView` and its `layout.borderWidth`, the scroll range is short: by the far border on iOS,
where the content size ends at the content's end, and by both borders on Android. On Android the content is also
placed at the scroll view's corner: it covers the top and left border and draws over the border while it scrolls.
The last test of `bench/harness/scroll-style.harness.tsx` shows both.

For nucss's `ScrollView` the painter tells the scroll view its border: padding with `clipToPadding` on Android
(`ScrollBox.kt`), a content inset of the far border's width at the far edges on iOS (`ios/Paint/ScrollBox.swift`).

## Scroll views

Scrolling belongs to NitroUI. nucss has no scroll class of its own: `ScrollView` is NitroUI's hybrid
(`src/ScrollView.ts`), and what NitroUI sets by props stays props. The painter sets only what the CSS border needs:
the content inset and indicator insets on iOS, the padding and `clipToPadding` on Android. On iOS it also observes
`contentOffset` by key-value observing, to keep its own layers at the visible box; it does not take the delegate.

On Android NitroUI's scroll view is an `android.widget.ScrollView` that holds one `HorizontalScrollView`, which
holds the content: the vertical offset is the outer view's, the horizontal one the inner view's. The border's padding
goes on the outer view, and `HitTarget.kt` walks both with each one's own offset.

- **`onScroll`** is a prop of NitroUI's `ScrollView` component, which calls the hybrid's `setOnScroll` from a layout
  effect. nucss's `ScrollView` has a setter that calls it (`src/ScrollView.ts`). On iOS `setOnScroll` takes the
  `UIScrollView`'s delegate, which nucss does not use: `bench/harness/scroll-events.harness.tsx` reads the painted
  box while a handler listens.
- **Scrolling from code** is missing in NitroUI's scroll view (issue #992).
- **Paging and snapping** are missing in NitroUI (issue #741). `scroll-snap-*` declarations are warnings.
