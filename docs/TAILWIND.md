# Tailwind CSS 4 and native utilities

Use `@nucss/tailwind` at the same version as your NuCSS package. Import the stylesheet once
before rendering the app.

```css
@import "@nucss/tailwind";
```

- **React Native Full and Lite.** Keep the profile's `withNucss` Metro wrapper. Install
  `@nucss/tailwind` and `tailwindcss@4`. Metro supplies the base styles without NitroUI.
  For an app that also uses React Native Web, use `@nucss/tailwind/react-native-web.css`
  instead. It keeps utilities outside layers so they can compete with the web reset.
- **NitroUI.** Replace `@nucss/nitro-ui/bundler` with `@nucss/tailwind/bundler` in `app.json`.
  Keep the NuCSS layout provider, run `bun run nitro-ui prepare` and rebuild the app.

See the [package setup](../packages/tailwind/README.md#setup) for the full configuration.

## Platform variants

Give a gate row different top padding on iOS and Android. Apply a dark background only on
Android in dark mode.

```tsx
<View className="gate ios:pt-4 android:pt-2 android:dark:bg-black" />
```

| Variant | When it applies |
|---|---|
| `ios:` | On iOS, through `@media (platform: ios)` |
| `android:` | On Android, through `@media (platform: android)` |
| `native:` | On either iOS or Android |
| `web:` | On the web through the React Native Metro integration |

Both React Native profiles discard rules that cannot match the build target. Metro resolves
the platform for the browser. On native, the engine evaluates remaining conditions such as
`prefers-color-scheme`. With plain Tailwind imports, add `@import "@nucss/tailwind/variants.css";`
to get these four variants.

If the padding stays the same, check for an unlayered `.gate { padding: 12px; }` rule.
It overrides the default entry's layered utilities. Move the base padding into
`@layer components` so the utilities can win. See [the cascade](CASCADE.md#class-order-and-layers).

## Screen size and control states

- `md:` tests window width. `@md:` tests an ancestor container in Full and NitroUI. Use
  window breakpoints in Lite. To reveal a hidden flex row in Lite, use `hidden md:flex`.
- `checked:` and `invalid:` match control states in Full and Lite. NitroUI warns that these
  selectors match nothing. Use `aria-checked:` or `data-[state=checked]:` with the corresponding
  attribute on the component.
- `dark:` follows the active scheme, including an override from
  [`setColorScheme`](JS-VALUES.md#color-scheme-and-custom-themes).

## Hairline borders

Use `border-b-hairline border-separator` for a divider below a row. Full and Lite use `1px` below
2× density, `0.5px` from 2× to below 3×, and `calc(1px / 3)` from 3× up. NitroUI lacks the pixel
ratio for the resolution queries, so it warns and keeps the `1px` width.

The package also adds [platform colors](#platform-colors-in-the-theme) and
[safe-area utilities](#safe-area-utilities). The pipeline and Chrome comparison below describe NitroUI.

## How it works

Tailwind generates CSS from class names. NuCSS compiles that CSS alongside your own rules.
A utility and its equivalent handwritten declaration have the same layout and paint limits.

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

NuCSS warns and drops valid declarations the selected package cannot apply. The NitroUI plugin
reports invalid CSS such as `w-[12ppx]` as a [build error](CSS-LOADING.md#warnings-and-errors).
In React Native, Metro warns and skips malformed arbitrary values found in scanned class names.
Invalid CSS written in the stylesheet still stops the build. See
[Fabric diagnostics](RN-LITE.md#supported-and-dropped-css-targetprofilernlite).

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
