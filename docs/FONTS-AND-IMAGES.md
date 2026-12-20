# Images and fonts

For React Native Full and Lite, see [Fonts and images](RN-STYLING.md#fonts-and-images).

In NitroUI the bundler plugin finds image and font files in the stylesheet and ships them with the app. There
is no asset catalog to edit, no `Info.plist` entry and no call from JavaScript.

## Images

```css
.hero { background-image: url("./images/hero.webp"); background-size: cover; }
.icon { background-color: currentColor; mask-image: url("./icons/check.svg"); }
```

`url()` works in `background-image` and `mask-image`, in their shorthands and in `image-set()`. It names a file by
its path from the CSS file, or holds a `data:` URL.

| | |
|---|---|
| Types | `.svg`, `.png`, `.jpg`, `.jpeg`, `.webp`. Other types (GIF) and remote URLs are not shipped |
| iOS | An asset catalog. An SVG keeps its vector data and is drawn at any size |
| Android | Drawable resources. An SVG becomes a `VectorDrawable` at build time; a feature that can't be converted fails the app's build |
| Sizes | Read from the files at build time, so `background-size`, `-position` and `-repeat` are resolved before a file is loaded |
| An SVG's size | Its root `width` and `height` in absolute units, else its `viewBox` ratio |
| Development | iOS: a new bitmap shows at once. Android: a bitmap the installed app wasn't built with needs the app built again; until then NitroUI's loader for development images ends the app at launch. A new SVG shows after the app is built again, on both |

## Fonts

Use `@font-face` to name a family and let CSS choose the face for each weight and style.

```css
@font-face { font-family: "Brand"; src: url("./fonts/Brand-Regular.ttf"); }
@font-face { font-family: "Brand"; src: url("./fonts/Brand-Bold.ttf"); font-weight: 700; }
@font-face { font-family: "Brand"; src: url("./fonts/Brand-Italic.ttf"); font-style: italic; }
@font-face { font-family: "Inter"; src: url("./fonts/Inter-Variable.ttf"); font-weight: 100 900; }
@font-face { font-family: "Icons"; src: url("./fonts/icons.ttf"); }

.title { font-family: "Brand", system-ui; font-weight: 700; }
.icon { font-family: "Icons"; }            /* a glyph of a private-use code point, as text */
```

- **Files** are `.ttf` and `.otf`, named by a path from the CSS file that holds the rule. A file that doesn't exist
  fails the build at its `url()`.
- **The first render** already has the faces: no fallback font first, no second layout. A face that arrives later (a
  hot update, a `.css` file reached only through `import()`) restyles and measures the texts on screen again.
- **Matching** follows CSS Fonts 4 on both platforms. A family that `@font-face` declares stands for its name before
  an installed family. Among its faces the width decides first, then the style, then the weight.
- **A variable font** is a face with a range (`font-weight: 100 900`, `font-stretch: 75% 125%`): its `wght` or `wdth`
  axis is set to what the text asks for.
- **The `font-family` list** is walked as on the web. A character that the first family lacks comes from the next
  `@font-face` families of the list (on Android from Android 10), then from the system's fonts.
- **`src`** is walked in order, and the first entry the platform loads is the face. `format()` is read: an entry of
  another format is skipped.
- **`local("Name")`** is an installed font: by its full or PostScript name on iOS, by a family name on Android.
- **The face's own `font-feature-settings` and `font-variation-settings`** apply under the element's.
- **Development.** A new font, a replaced file and an edited `@font-face` reach a running app with no app build.
- **Tailwind.** A theme's `--font-*` families (`font-sans`, `font-brand`) and `font-[family-name:Brand]` name the
  faces as any `font-family` does.

### Imported fonts and nested text

To give a paragraph a single font file, import it and set `font` on the outer `Text`. To change the family
of a word inside it, use `font-family` in CSS on the [nested text](TEXT.md#properties).

```tsx
import { Text } from '@nucss/nitro-ui'
import brand from './fonts/Brand-Regular.ttf'

export function Greeting() {
  return <Text font={brand}>Hello <Text className="name">Sam</Text></Text>
}
```

Plain text uses NitroUI's label. A paragraph with nested text uses a NuCSS label so each range can have
its own styles. In development the NuCSS plugin includes an extra copy of the imported font in the JS
bundle so the label can measure the paragraph on first render. In a release build it reads the font
from the installed app's resources.

### Shipping font changes

**Ship new or changed font files in a native app build** before using them in an over-the-air (OTA)
update. An OTA update can reuse fonts already packaged in the installed version. Check the oldest
app version that will receive the update. Replacing a file changes its asset name even if the filename
stays the same.

NuCSS cannot read a font supplied only by NitroUI's OTA store or `Fonts.registerFont` on iOS or Android.
If a font works in plain text but fails after adding a nested `Text`, check how the app received the file.

| Where the missing file is used | What to expect |
|---|---|
| `font` on a paragraph with nested text | The label reports a missing font asset error. Import the file in the app and rebuild it. |
| CSS `@font-face` | NuCSS tries the next usable source or fallback family. Text width and line breaks can change. |

## Limits

| What | Result |
|---|---|
| A `src` entry that is `.woff` or `.woff2`, a remote or `data:` URL, or an absolute path | A warning identifies a skipped source. Any supported fallback remains available. The rule is dropped if no usable source remains |
| A face under `@media` or `@supports` | A warning; the rule is dropped |
| `unicode-range` | A warning; the face is kept and covers every character it has |
| `size-adjust`, `ascent-override`, `descent-override`, `line-gap-override`, `font-named-instance` | A warning; the descriptor is dropped |
| `font-display` | Accepted, no effect: an app's font has nothing to load |
| A missing italic | An upright face is slanted, on both platforms. An oblique face stands in for italic |
| A missing bold | Android emboldens a lighter face for a weight of 600 or more. iOS doesn't: give the bold face |
| Text width on Android | Each glyph's advance is on whole device pixels. From Android 15 a synthesized slant widens the text's box |
| The `nuc-css` CLI | Ships nothing: the app imports its images itself and has no `@font-face` fonts |

## How it is tested

- The matcher runs 65 requests on iOS, on Android and in Chrome 158, with the same answers
  (`packages/nitro-ui/test/vectors/font-match.txt`, `conformance/css/fonts.ts`).
- A probe stylesheet of 28 texts is rendered in Chrome and in the bench app on iOS 27, Android 16 and Android 9. Each
  text has its face's width right after its first render (`bench/harness/fonts.harness.tsx`).
- The same harness measures a paragraph with nested text on first render and after switching its imported
  `font` from regular to bold and back.
- The plugin's builds and hot updates, and Tailwind's families, have their own tests (`packages/nitro-ui/bundler/test`,
  `packages/tailwind/test/fonts.test.ts`).

How the plugin ships the files: [how CSS reaches the app](CSS-LOADING.md).
