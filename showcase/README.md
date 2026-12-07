# The showcase app

`showcase/` shows what nucss can do: a page for every CSS feature, with live examples and the code that draws them,
and a small component kit in the manner of shadcn/ui, written with Tailwind (`@nucss/tailwind`). It is written as an
app author would write it. Benchmarks and test screens are in the bench app, `bench/`
([benchmarks](../docs/internals/BENCH.md)).

## Run

From the repository root:

```sh
scripts/nitro-checkout.sh                  # NitroUI at the pinned commit, once
scripts/build-engine.sh                    # the engine for iOS (scripts/build-engine-android.sh for Android)
scripts/build-compiler-wasm.sh             # the CSS compiler the bundler plugin runs
scripts/showcase-setup.sh                  # showcase/'s packages, then `nitro-ui prepare`
cd showcase
bun run start                              # the dev server (NITRO_DEV_SERVER_URL=http://localhost:<port> for another port)
bun run ios --device <simulator UDID>      # or: bun run android --device <adb serial>
```

The setup links NitroUI's packages (`third_party/nitro-ui`), NitroUI's copy of React and nucss's packages
(`packages/`) into `showcase/node_modules`, so an edit in `packages/` reaches the app. The bundle id and application
id are `com.sakhnyuk.nucss.showcase`.

**A Release build for a simulator.** `nitro-ui ios --release` also builds x86_64, and the engine's simulator slice is
arm64 unless `scripts/build-engine.sh` runs with `NUC_IOS_SIM_X86_64=1`. Build arm64 only:

```sh
xcodebuild -project showcase/ios/NitroUI.xcodeproj -scheme NitroUI -configuration Release \
  -destination id=<UDID> -derivedDataPath showcase/.nitro/build \
  ARCHS=arm64 ONLY_ACTIVE_ARCH=YES CODE_SIGNING_ALLOWED=NO build
```

**As an app author installs it.** `showcase/package.json` lists what an app installs, at the released versions:

```sh
cd showcase
bun install --no-save                      # nucss and NitroUI from npm; no link into the checkout
bun run nitro-ui prepare
```

The same with nucss from this checkout's tarballs, through a registry on localhost, and NitroUI from npm:

```sh
scripts/release/pack.sh --publishable --out dist/npm         # nucss's three packages, every binary built from scratch
scripts/showcase-setup.sh --packages dist/npm                # bun install from the tarballs
```

## What is in it

| Tab | Content | Code |
|---|---|---|
| Docs | One page per feature: Block and position; Stacking and presses; Flexbox; Grid; Box model and sizing; Scrolling; Typography; Nested text; Fonts; Colors; Theming; Borders, shadows, gradients; Transforms; Transitions and animations; Selectors and states; Media and container queries; Platform variants; Cascade and layers; Values in JS | `src/docs/` |
| Components | Button, Badge, Card, Avatar, Separator, Icon, Input, Textarea, Label, Alert, Progress, Skeleton, Switch, Checkbox, Radio group, Slider, Toggle, Toggle group, Tabs, Accordion, Collapsible | `src/kit/`, pages in `src/components/` |
| Blocks | Screens made of the kit: Dashboard, Settings, Mail (an app: mailboxes, conversations, Compose in a sheet), Sign-up form. Screens drawn in CSS: Boarding pass, Weather, Chat, Wallet, Day, Training | `src/blocks/` |
| Theme | Light, dark or system; five color themes; the radius | `src/theme/` |

**Pages** (`src/shell/doc.tsx`). An example is a live preview with its code below; chips switch a class or a value
where an example has some. The code shown is the code that runs:
`import code from './Row.tsx?source'` goes through the app's bundler plugin `showcase/bundler/source.ts`, which gives
the file's text, or the region between `// #region example` and `// #endregion`.

**Blocks as apps** (`src/blocks/app.tsx`). A block that is an app (Mail) is registered with `blockApp()`: its
first screen is pushed full-screen from the Blocks list, its other screens are routes of the same native stack
(`<app>-<screen>`), and a "Source" row on its first screen opens the app's files as code in a native sheet
(`<app>-source`). Blocks' own icons are in `src/blocks/icons/`, drawn as the kit's are.

**Screens drawn in CSS** (`src/blocks/<screen>/`). Each has its own palette (`light-dark()` on its root class, not the
kit's theme) and draws its pictures with gradients and masks:

| Screen | What draws it |
|---|---|
| Boarding pass | Notches cut by composited radial-gradient masks, a perforation and a barcode of repeating gradients, fields in named grid areas, a stack of passes, skies of gradients and a photo |
| Weather | Skies stacked and cross-faded by condition, day and night by the scheme, clouds and rain in `@keyframes`, ten-day bars that are windows onto one `in oklch` gradient, a horizontal `List` of hours |
| Chat | Bubble corners by `:first-child` / `:last-child` in a run, reactions given room by `:has()`, a poll, a photo, typing dots, a sent message entering by `@starting-style`, a `List` that opens at the newest message |
| Wallet | Card materials of gradients only (conic hairlines, crossed hatching, radial lights, blended guilloche), cards overlapping by a margin from their aspect ratio, a 3D tilt on press |
| Day | Events placed from their times and set in columns, narrowed by `@container`, tinted by `color-mix()`, a hatched focus block |
| Training | Conic arcs cut to rings by masks with round caps, entering by `@starting-style`, bars, zones, a stats grid |

The photos are CC0 (`LICENSE.md` beside each). Where a platform draws something differently, the gaps are listed
below.

**Theme** (`src/theme.css`, `src/theme/ThemeProvider.tsx`). shadcn/ui's tokens (`--background`, `--primary`,
`--radius`, …) are on `:root`, each as `light-dark(<light>, <dark>)`, and mapped into Tailwind with `@theme inline`.

- A round button in the corner of every screen switches the app between light and dark
  (`src/shell/ThemeButton.tsx`); the Theme tab has the full setting. NitroUI's navigation has no button in its native
  bar, so the shell draws this one inside each screen, above the tab bar.
- The app's scheme is set through NitroUI's `Appearance.setColorScheme`, so native bars, sheets and the keyboard
  follow it. A part of a screen in another scheme is a view with `.light` or `.dark` (`color-scheme`): Docs,
  "Theming".
- The theme's classes (`dark`, `theme-blue`, `radius-lg`) are on `documentElement`, as a web app puts them on
  `<html>` ([values in JS](../docs/JS-VALUES.md)), so `useCSSVariable` reads them too.
- The System theme builds every token from CSS system colors and the platform's color roles.
- shadcn's `--background` and `--accent` replace the platform's roles of the same names in this app.

**Icons** (`src/kit/icon.tsx`, `src/kit/icons.css`). Lucide's SVGs are masks over a box painted `bg-current`, so an
icon has the color of its text.

**No overlays.** The kit has no Dialog, Alert dialog, Sheet, Popover, Tooltip, Dropdown menu or Toast: components on the
platform's own controls are planned as a separate package. The CSS that overlays use is on the Docs pages "Stacking
and presses" (`fixed`, `z-index`, `pointer-events`, `visibility`) and "Transitions and animations" (enter and exit by
`data-state`). The platform's own sheet (NitroUI's `presentation: 'modal'`) is on "Platform variants".

## Tests

| Test | Command | Checks |
|---|---|---|
| `harness/pages.harness.tsx`, in the app | `bun run test:ios -- --device <UDID>` (or `test:android`) | Every page of Docs and Components mounts and lays out; every page of Blocks, an app's screens and sheets too, mounts when pushed |
| `harness/theme.harness.tsx`, in the app | the same command | A switch of the app's scheme puts `dark` on the document root and renders no page again |
| `harness/paint.harness.tsx`, in the app | the same command | Docs → Paint's repeating gradients mount and lay out at the sizes their CSS gives |
| `test/*.test.ts` | `bun test test/` | The `?source` plugin; `cn()` with the platform's theme names; the Mail app's state (`src/blocks/mail/store.ts`) |
| `bench/harness/kit/`, in the bench app | `scripts/bench-test.sh ios <UDID> --kit`, after `scripts/bench-setup.sh` | The kit's values read back from UIKit and Android views, some against Chrome |

`scripts/capture-showcase.sh <ios|android> <agent-device command> <dir> [dev server URL] [filter]` takes a screenshot
of every page, light and dark. It opens each page by launch arguments (`ShowcaseRoute docs/grid`,
`ShowcaseScheme dark`), so the device's settings are not changed.

## The Dashboard as a benchmark

```sh
scripts/showcase-bench.sh ios <UDID> [--json run.json] [--no-build] [--runs n]      # or: android <serial>
```

The script builds the bench app's flavor `kit` in Release: the showcase's Dashboard block with the showcase's
stylesheet (`bench/src/dashboard.tsx`, `bench/src/kit.css`). A run mounts the Dashboard, switches it to the dark
theme and unmounts it, 7 times. Run it with the system in light appearance: in dark appearance the switch changes
nothing. Each step is timed from the start of React's render to its layout effect. The result
is a nuc-bench run file (scenario `app/dashboard/1`; operations `mount`, `theme dark`, `unmount`) for
`scripts/nuc-bench compare` ([benchmarks](../docs/internals/BENCH.md)).

## Gaps

What the kit needs and nucss or NitroUI does not do. Each page that meets a gap says so.

| Gap | Where it shows | Whose |
|---|---|---|
| Transitions of inline values (the `layout` prop) | Progress | The engine ([motion internals](../docs/internals/MOTION.md)) |
| A Debug app shows a new SVG icon only after an app build | Icons, while editing | NitroUI's dev server ([NitroUI](../docs/internals/NITRO-UI.md)) |
| A gesture's touch location | Slider (a tap on the track) | NitroUI |
| Buttons, a large title and a search field in the native navigation bar; a bottom toolbar; hiding the tab bar on a pushed screen | Mail: Compose, Reply, Archive, Delete and Star are in a toolbar drawn in CSS above the tab bar; search is a field at the top of the list | NitroUI |
| Buttons in a sheet's navigation bar | Mail's Compose: Cancel and Send are a row of the sheet | NitroUI |
| A text field's keyboard type, return key and focus when shown | Mail's Compose and search | NitroUI |
| A `repeating-linear-gradient` over a tall box loses its first lines and softens the rest | Day: the hour lines | The engine |
| Android: a view moved by `transform` takes presses at its untransformed box | Boarding pass: a press on a peeking pass (the trip list switches passes) | The engine |
| Android: an icon goes blank in a `List` cell that is reused for another row | Weather: some hours scrolled into view | The engine |
| A value from data in a paint property (an inline custom property, as `style={{ '--p': 0.72 }}` on the web) | Training: today's arcs are written in its CSS | The engine |
| `headerTintColor` gives the navigation bar a background at the top too; a transparent bar | Weather: the title keeps the system's color over a haze | NitroUI |
| Android, Samsung's One UI: the navigation bar's title keeps its color when the app sets the color scheme itself | Every stack: the title takes the theme's text color through `headerTintColor` (`src/App.tsx`) | NitroUI |
| Starting a `ScrollView` at its end, or scrolling it there | Chat: the thread is a `List` with an anchor | NitroUI |
