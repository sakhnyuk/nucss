# Warnings and troubleshooting

## Warnings and errors

- **A warning** is valid CSS that is not supported (`float: left`, `::before`, `forced-colors`). It is printed once
  in the dev server's terminal and in a Release build's log, not on the device. The declaration or rule is dropped,
  and the app builds.
- **An error** is text that is not CSS (`colr: red`, `float: lft`). In development the app shows NitroUI's build
  error screen and keeps the last stylesheet that compiled until the file is fixed. A Release build fails.

What each name does: [CSS support](CSS-SUPPORT.md).

## A rule has no effect

First look for a warning in the dev server's terminal.

| Symptom | Cause and fix |
|---|---|
| `top`, `left` do nothing | The box is `position: static`. Add `position: relative` |
| `gap`, `align-items` do nothing | The box is not `display: flex` or `grid` |
| The box is wider than its `width` | `content-box`. Import `@nucss/core/base.css` |
| A `View` with `overflow: scroll` does not scroll | Use `ScrollView` |
| A `ScrollView` does not scroll | It grew to its content. Give it a height or `flex: 1` |
| A horizontal `ScrollView` does not scroll on Android | NitroUI's Android scroll view is vertical only ([scrolling](SCROLL.md)) |
| `:hover` does nothing under a finger | It follows a pointer (an iPad's trackpad or mouse). Use `:active` |
| Tailwind's `hover:` does nothing | `@media (hover: hover)` never matches. Use `active:` |
| A style loses to a prop | The `layout` and `style` props, and a `Text`'s own props, beat CSS, except `!important` |
| A class on a NitroUI component or a third-party view does nothing | Only nucss's components take `className` |

## The app does not see a change

- After editing `app.json`, restart the dev server and build the app again.
- After updating `@nucss/core`, restart the dev server: it keeps the old compiler loaded.
- A new SVG file shows after the app is built again.

## The app does not link

`layoutEngine` in `app.json` is not `@nucss/layout`. On iOS the build stops with a linker error about `nuc_*`
symbols. On Android it stops because `nucss_engine.h` is not found.

## Reporting

[Open an issue](https://github.com/sakhnyuk/nucss/issues/new/choose) with the CSS, the component, the platform and OS
version, and the package versions.
