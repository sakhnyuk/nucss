# NuCSS documentation

## Start here

| App | Install and configure | Run an example | Upgrade |
|---|---|---|---|
| React Native (Fabric) | [Full](RN-FULL.md#setup) · [Lite](RN-LITE.md#setup) | [Expo showcase](../apps/rn-showcase/README.md) | [Update Lite or switch to Full](RN-LITE.md#updating-lite) |
| NitroUI | [New or existing app](GETTING-STARTED.md) | [NitroUI showcase](../showcase/README.md) | [Migrate from separate packages](MIGRATING-NITRO-UI.md) |

[Compare packages](../README.md#install) · [Tailwind CSS 4](TAILWIND.md) · [Roadmap](../ROADMAP.md)

## Writing CSS

[What CSS brings to native apps](CSS-FOR-NATIVE-APPS.md) · [How NuCSS works](HOW-IT-WORKS.md) · [The CSS cascade](CASCADE.md) ·
[Hooks and packages](JS-VALUES.md#hooks-and-packages) · [Tailwind platform variants](TAILWIND.md#platform-variants)

| Topic | React Native | NitroUI |
|---|---|---|
| CSS support | [Full](RN-FULL.md#supported-css-targetprofilernfull) · [Lite](RN-LITE.md#supported-and-dropped-css-targetprofilernlite) · [Limits](RN-FULL.md#current-boundaries) | [Compiler reference](CSS-SUPPORT.md) · [iOS and Android](PLATFORMS.md) |
| Components | [Styling components](RN-STYLING.md) · [Custom targets](RN-LITE.md#targets-and-composite-props) | [Components and props](COMPONENTS.md) · [Third-party views](THIRD-PARTY-VIEWS.md) |
| Layout | [Full layout](RN-FULL.md#layout-taffy-via-css-layout) · [Yoga in Lite](RN-LITE.md#supported) | [CSS defaults](FROM-REACT-NATIVE.md) · [Layout](LAYOUT.md) |
| Selectors | [Inheritance and states](RN-LITE.md#inheritance-selectors-and-interactive-states) | [Attributes and states](SELECTORS.md) |
| Themes | [Hooks and theming](RN-HOOKS.md) | [Hooks and theming](NITRO-HOOKS.md) |
| Fonts | [Local fonts](RN-FULL.md#local-fonts) | [Images and fonts](FONTS-AND-IMAGES.md) |
| Motion | [Fabric support](RN-MOTION.md) · [Lite](RN-LITE.md#css-motion) | [Transitions and animations](NITRO-MOTION.md) |
| Tailwind CSS 4 | [Metro](RN-TAILWIND.md) | [Bundler plugin](NITRO-TAILWIND.md) · [Parity with Chrome](TAILWIND-PARITY.md) |
| Troubleshooting | [Full](RN-FULL.md#troubleshooting) · [Lite](RN-LITE.md#troubleshooting) | [Warnings and troubleshooting](TROUBLESHOOTING.md) |

Both Fabric profiles share the JSX, selector and theming APIs described in the Lite guide.
See [Full](RN-FULL.md#motion-selectors-cascade--js-api) for the corresponding APIs in `@nucss/rn`.

For NitroUI, also see [CSS loading and hot reload](CSS-LOADING.md), [stacking and presses](STACKING.md),
[scrolling](SCROLL.md) and [nested text](TEXT.md).

## Working on NuCSS

- [Build the documentation site](../site/README.md)
- [Contributing](../CONTRIBUTING.md): rules, building and testing
- [Architecture](internals/ARCHITECTURE.md)
- [NitroUI](internals/NITRO-UI.md): what nucss uses from it, and the gaps
- [Motion](internals/MOTION.md) · [Android](internals/ANDROID.md)
- [Benchmarks](internals/BENCH.md) · [App size](internals/SIZE.md) · [Layout performance](internals/TAFFY-PERF.md) ·
  [Android performance](internals/ANDROID-PERF.md)
- [Releasing](internals/RELEASE.md)
