# Tailwind CSS on nucss

How Tailwind CSS 4 works on nucss, how closely its classes match Chrome, and what the limits are. Setup and the
variants are in the [package's README](../packages/tailwind/README.md).

For React Native, follow the [Fabric setup](../packages/tailwind/README.md#react-native-fabric).
[Full](RN-FULL.md) supports Grid and container queries. [Lite](RN-LITE.md) uses Yoga.
For [NitroUI](../packages/tailwind/README.md#nitroui), install `@nucss/tailwind` at the same version as
`@nucss/nitro-ui`. Use `@nucss/tailwind/bundler` as the CSS plugin. Fabric uses `@nucss/tailwind/metro`
through its profile and needs no NitroUI packages. The diagram and Chrome comparison below use NitroUI.

## How it works

Tailwind is a compiler from class names to CSS, and nucss executes CSS. So nothing translates utilities: Tailwind's
own compiler writes the stylesheet, and the engine runs it. A utility does what its CSS does. A gap is a gap of the
CSS engine, the same for hand-written CSS.

```
app.css  @import "@nucss/tailwind";        TSX  className="flex gap-4 dark:bg-zinc-900"
   │                                                │ scanned from the app's folder
   ▼ preprocess (@nucss/tailwind/bundler)           ▼
 @tailwindcss/node compile()  ◀── candidates ── @tailwindcss/oxide Scanner
   │ CSS as Tailwind wrote it, and every file it was made from
   ▼
 @nucss/nitro-ui/bundler: nucss's compiler → the app's one stylesheet → the engine
```

- **The package** is nucss's bundler plugin with Tailwind as its `preprocess` hook
  ([how CSS reaches the app](CSS-LOADING.md#for-packages-that-generate-css)). It never edits what Tailwind wrote. A
  `.css` file that uses nothing of Tailwind passes through untouched.
- **Hot reload.** Every scanned file is a dependency of the stylesheet. Saving a TSX file runs Tailwind again and
  replaces the stylesheet. No view is recreated, and a value with a `transition` plays it. A scanned file saved
  while the dev engine is busy with a round is not reported by it; the plugin finds it when the round has ended
  ([how the plugin works](CSS-LOADING.md#how-the-plugin-works)).
- **A removed class leaves the stylesheet.** Tailwind's own dev plugins keep it until the dev server restarts. Here
  a half-typed `w-[12p]` is a build error, and it must go away when the class is finished.
- **A class is found as text**, as in Tailwind: `'bg-' + color` is not found. Nothing rewrites `className`.
- **URLs in imported files** are rebased onto the importing file, as Tailwind's Vite plugin does:
  `url("../assets/x.svg")` in `src/kit/icons.css`, imported by `src/app.css`, names `src/assets/x.svg`.
- **Preflight** is not part of the default entry. The package's README says why.

## Warnings and errors

CSS that nucss does not apply is a warning and is dropped, as a browser drops what it lacks. Text that is not CSS is
a build error ([warnings and errors](CSS-LOADING.md#warnings-and-errors)). So only two kinds of class can stop a
build: one whose CSS no browser accepts either (`justify-baseline` writes `justify-content: baseline`), and a
mistyped arbitrary value (`w-[12ppx]`). An error in generated CSS names the class, not a line of the author's file.

## Parity with Chrome

[Tailwind parity](TAILWIND-PARITY.md) is the report of a check that runs in about 20 seconds:

1. It takes every class of Tailwind's own list, an arbitrary value of every functional utility, and every variant.
2. It compiles each with Tailwind and then with nucss.
3. It lays out and paints what compiles in headless Chrome and in the engine.
4. It compares values: every element's frame, and Chrome's `getComputedStyle` against the records the engine sends
   a native painter (colors, borders, radii, shadows, filters, transforms, text styles). No pixels.

How to read its columns:

- **Equal** means equal in the fixtures a class is tried in, which are chosen by the properties its CSS declares. It
  is not a proof for every context an app can build.
- **Unobserved** is not a pass. It holds real no-ops (`static`, `opacity-100`), properties that do nothing on a
  native screen (`cursor`, `user-select`), and `pointer-events`: the engine applies it to presses, and the check
  compares frames and paint values only.
- **Uncompared** holds gradients (`bg-linear-*`, `from-*`) and masks: they reach the painter, but the check has no
  common value for them.
- **A warning** says the compiler knows the declaration does nothing. The next section says how often that matters.

The check compares what the engine tells a painter, not what the painter draws. It does not compare text measured by
the platform or motion (`transition-*`, `animate-*`).

## What real code uses

The size of a family in Tailwind's list says little about its use: the list has 317 `scrollbar-thumb-*` classes. The
table below scans two public code bases with Tailwind's own scanner (`bun tailwind/usage.ts <folder>` in
`conformance/css`) and looks each use of a class up in the report:

| Of the class uses | react-native-reusables (mobile, `7df9e76`) | shadcn/ui v4 registry (web, `f4f76b7`) |
|---|---|---|
| uses | 7 292 | 49 087 |
| equal to Chrome | 73.6 % | 74.9 % |
| unobserved | 12.2 % | 13.3 % |
| arbitrary values, not in Tailwind's list (`w-[42px]`) | 5.7 % | 5.4 % |
| warning | 7.1 % | 4.5 % |
| paint differs | 1.1 % | 0.9 % |
| layout differs | 0.2 % | 0.4 % |
| uncompared | 0.1 % | 0.6 % |

The warnings and differences in react-native-reusables come from these utilities:

| Utility | Uses | On nucss |
|---|---|---|
| `cursor-*` | 146 | No effect: a touch screen has no pointer |
| `pointer-events-none` | 138 | Applies ([stacking](STACKING.md)) |
| `outline-hidden` | 116 | `outline-style: none` applies; its `forced-colors` part is false |
| `z-*` | 71 | Applies among a parent's children ([stacking](STACKING.md)). Counted as a paint difference: the engine sends a rank, not `z-index` |
| `select-none` | 65 | No effect: native text is not selectable unless made so |
| `scroll-m-*` | 53 | Not followed by a `ScrollView` |
| `fixed` | part of 169 | Applies; inside a `ScrollView` it scrolls with the content |
| `contents` | part of 426 | Applies; on a `Text` or a `ScrollView` the box stays |

`data-*:` is the most used variant of the web code base (2 078 uses), and `aria-*:` has 186. They apply: every
component takes `data-*` and `aria-*` props ([selectors](SELECTORS.md)).

## Platform colors in the theme

`@nucss/tailwind` adds the platform's color and text roles to the theme: `text-label`, `bg-background`,
`border-separator`, `bg-accent text-on-accent`, `bg-system-red/50`, `text-body`, `text-headline`
([color roles](JS-VALUES.md#color-roles)). An app that declares a role's name, as shadcn/ui does with `--background`
and `--accent` on `:root`, replaces the role where its declaration reaches. The parity check reports a role's paint
as uncompared, because Chrome has no such color.

## Safe-area utilities

`@nucss/tailwind` (and `@nucss/tailwind/react-native-web.css`) includes `safe-area.css`, which defines Tailwind 4
`@utility` rules over `env(safe-area-inset-*, 0px)`:

- Static utilities: `p/m/inset-*-safe` (all physical sides, `x`/`y` axes, and RTL-aware logical sides `ps`/`pe`/`ms`/`me`/`start`/`end` via `&:where(:dir(rtl))`).
- Functional offset utilities: `*-safe-offset-*` (`calc(env(safe-area-inset-*, 0px) + ...)`) accepting spacing scale numbers, `--spacing-*` theme tokens, and CSS `<length>` arbitrary values (for CSS variables, include Tailwind's length type hint such as `pt-safe-offset-[length:var(--gap)]`).
- Functional minimum utilities: `*-safe-or-*` (`max(env(safe-area-inset-*, 0px), ...)`), accepting the same spacing scale, theme tokens, and `<length>` arbitrary values.

## Limits

| What | Result |
|---|---|
| `inline-flex`, `inline-block`, `inline-grid`, `inline` | No line boxes. As a flex or grid item the box is its block-level twin, as in CSS. In a block container two of them stack instead of standing side by side: put them in a flex row |
| `backdrop-filter` | Not drawn |
| Wavy decorations | Drawn solid |
| `float-*`, `columns-*` | Dropped |
| `table-*` displays, `lh` units (`h-lh`), `safe` and `baseline-last` alignment, `subgrid` | Layout differs from Chrome |
| `fit-content`, `min-content`, `max-content` in `min-*` and `max-*` | Layout differs from Chrome (Taffy 0.16) |
| `mask-*` composed of several gradients | Not drawn: the engine sends no mask |
| `overflow-x-auto` alone | The other axis stays `visible`; CSS makes it `auto` |
| Negative conic gradients | Paint differs from Chrome |
| `checked:`, `invalid:` | In both Fabric profiles, match checked and invalid control states (`:checked`, `:invalid`, including `not-checked:`, `peer-checked:`, `group-checked:`, `has-checked:`). In NitroUI (`@nucss/nitro-ui`), select nothing with a warning; use `aria-checked:`, `aria-invalid:`, `data-[state=checked]:` |
| `indeterminate:` | Selects nothing, with a warning. Use `aria-checked="mixed"` or `data-[state=indeterminate]:` |
| `disabled:`, `enabled:`, `read-only:`, `read-write:` | Follow a `View` given `disabled` and a `TextInput` ([selectors](SELECTORS.md#form-states)) |
| `aria-*:`, `inert:` | Match the props, forward supported `aria-*` attributes and `role` to VoiceOver and TalkBack, and `inert` hides the subtree from screen readers while blocking touches and focus ([accessibility](COMPONENTS.md#accessibility)) |
| `hover:` | Never applies on a touch screen, as Tailwind writes it |
| `contrast-more:`, `contrast-less:` | `contrast-more:` follows Increase Contrast on iOS. On Android, and for `contrast-less:`, never applies |
| `border-hairline` (`@nucss/tailwind`), `min-resolution:` queries | 1px, with a warning: NitroUI's engine has no device pixel ratio. Both Fabric profiles answer `resolution` |
| Preflight (`@import "tailwindcss"`) | Its universal rule applies to every view. Its cost on a device is not measured |
| Tailwind versions | Tailwind CSS 4 (`^4.3.5`; tested with 4.3.5). `@nucss/tailwind` bundles `@tailwindcss/node` and `@tailwindcss/oxide` (`^4.3.5`) and resolves Tailwind CSS files from `@tailwindcss/node`; installing `tailwindcss` v4 in the app is optional (minor/patch skew logs a one-time warning; non-v4 major is an error) |

Images (`bg-[url(…)]`, `mask-[url(…)]`) are drawn on both platforms, and their files ship with the app
([images and fonts](FONTS-AND-IMAGES.md)).

## Speed of an edit

From a saved TSX file with a new class to the stylesheet applied in the app, median of 18 edits (Debug build, iPhone
18 Pro Max simulator, iOS 27.0, Apple M4 Pro):

| Edit | Time |
|---|---|
| A class is added | 86.7 ms (67.6–142.1) |
| A class replaces another | 83.3 ms (64.5–97.7) |
| A plain `.css` edit, for comparison | 67.9 ms |

In the dev server Tailwind's scan takes 6.0 ms and its build 2.8 ms, or 14.1 ms when a class is removed, and nucss's
compile 12.5 ms. In the app, decoding takes 10.4 ms and restyling 3.2 ms.
