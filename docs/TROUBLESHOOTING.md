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
| The box is wider than its `width` | `content-box`. Import `@nucss/nitro-ui/base.css` |
| A `View` with `overflow: scroll` does not scroll | Use `ScrollView` |
| A `ScrollView` does not scroll | It grew to its content. Give it a height or `flex: 1` |
| `:hover` does nothing under a finger | It follows a pointer (an iPad's trackpad or mouse). Use `:active` |
| Tailwind's `hover:` does nothing | `@media (hover: hover)` never matches. Use `active:` |
| A style loses to a prop | The `layout` and `style` props, and a `Text`'s own props, beat CSS, except `!important` |
| A class on a NitroUI component or a third-party view does nothing | Only nucss's components take `className` |

## The app does not see a change

- After editing `app.json`, restart the dev server and build the app again.
- After updating `@nucss/nitro-ui`, restart the dev server: it keeps the old compiler loaded.
- A new SVG file shows after the app is built again.

## The app does not build

| The build says | Cause and fix |
|---|---|
| `app.json has no "layoutEngine"`, or `"layoutEngine" is "…", which is not the bundled CSS provider` (a bundle; the dev server's terminal when the app connects, while the app shows its last bundle as offline) | Set `"layoutEngine": "@nucss/nitro-ui/layout"` in `app.json`, run `nitro-ui prepare`, build the app again |
| `@nucss/nitro-ui needs its own layout engine, and the app is built with another` (Xcode, Gradle) | The same. If `app.json` is right, `nitro-ui prepare` has not run since it was edited: the native projects still link the earlier engine |
| `the app cannot resolve this provider` | Install `@nucss/nitro-ui` in the app. Check the provider path in `app.json` and [remove any old package references](MIGRATING-NITRO-UI.md) |
| `the layout engine … is … and @nucss/nitro-ui is …` | Reinstall `@nucss/nitro-ui` to restore the matching bundled engine. Run `nitro-ui prepare` and rebuild |
| `Tailwind's packages must be one version` | Install `tailwindcss` at the version the message names |
| `Bundling CSS is no longer supported`, pointing at a `.css` file (the dev server, a bundle) | The plugin is not in `bundler.plugins` of `app.json`, or the dev server was started before it was added: the bundler met the file without nucss. Add `"@nucss/nitro-ui/bundler"` and restart the dev server |
| `the stylesheet was not compiled into this bundle` (when the app starts) | The same cause, in a bundle that was made another way |
| npm refuses to install: a peer dependency on `nitro-ui-renderer` | The app is on another NitroUI minor version than nucss is built for ([install](GETTING-STARTED.md#install)) |
| `The CSS layout engine has no prebuilt library for …` | The device's ABI is not `arm64-v8a` or `x86_64` |

## The app opens on another device

The dev server's `i` and `a` choose the device themselves, by NitroUI's rules:

- `i` takes a booted simulator whose name starts with "iPhone"; with none booted it boots the first such simulator
  Xcode lists. A simulator under another name is not chosen.
- `a` takes the first device `adb devices` lists, a phone, a tablet or an emulator.

To build for one device, leave the dev server running and name it from another terminal:
`bun run nitro-ui ios --device <simulator UDID>` (`xcrun simctl list devices`) or
`bun run nitro-ui android --device <adb serial>` (`adb devices`).

## Reporting

[Open an issue](https://github.com/sakhnyuk/nucss/issues/new/choose) with the CSS, the component, the platform and OS
version, and the package versions.
