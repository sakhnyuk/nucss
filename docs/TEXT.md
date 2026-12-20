# Nested text

A `Text` inside a `Text` is a part of the outer text's paragraph, and CSS styles it as it styles an inline element on
the web. The paragraph is one native label: it is measured once, and the platform breaks its lines.

```tsx
<Text className="legal">
  I accept the <Text className="link" onPress={openTerms}>terms of service</Text>.
</Text>
```

```css
.legal { font-size: 14px; color: #6b7280; }
.legal .link { color: #2563eb; font-weight: 600; text-decoration-line: underline; }
.legal .link:active { opacity: 0.6; }
```

## Nesting

Nesting works as in React Native, to any depth. An inner text can be written directly or come from a component, a
fragment or an array. It inherits from the text around it: a bold word inside a link has the link's color and
underline.

Only text goes inside a text:

- A `View` or an `Image` inside a `Text` is an error.
- A component inside a `Text` must render a `Text` or nothing, never a bare string. A development build names the
  component ("`<Price>` inside a `<Text>` rendered a string"). A release build stops with the renderer's error
  ("This should never be reached as we use the performance optimized shouldSetTextContent").

The two usual causes are a space between two texts in a component's fragment (write it inside one of the texts) and a
component that returns a translated string (call a function instead: `<Text>{t('title')}</Text>`).

## Props and presses

A nested text takes `className`, `dir`, `role`, `data-*` and `aria-*` attributes, `onPress`, and `color`, `fontSize` and
`fontWeight`, which override its CSS.

Set an imported `font` on the outer `Text`. For a different family on an inner `Text`, use CSS
`font-family`. [Shipping font changes](FONTS-AND-IMAGES.md#shipping-font-changes) explains which files
must be in the installed app for an over-the-air update.

`onPress` on a nested text is a press on its characters. On the outer text it is a press anywhere in its box, except
on a nested text with a handler of its own. A press calls one handler, the innermost around the pressed character.

## Selectors

A selector sees a nested text as an element named `Text`: `.note Text`, `.legal > .link`, `Text:first-child`,
`:nth-child()` among the nested texts of one text, `.p:has(.link)`, `data-*` and `aria-*` attributes. `:active`
matches the nested text under the touch and the nested texts around it. `:hover` and `:focus` never match.

Custom properties and `em` work as for any element. `em` is the font size of the text around the nested text.

## Properties

A nested text takes:

- `color`, `background-color`, `opacity`;
- `font-family` (families of `@font-face` rules too), `font-size`, `font-weight`, `font-style`, `font-width`,
  `font-kerning`, `font-optical-sizing`, `font-feature-settings`, `font-variation-settings`, the `font-variant-*`
  properties;
- `letter-spacing`, `text-transform`;
- `text-decoration-line` (`underline`, `line-through`), `text-decoration-color`, `text-decoration-style`.

An underline runs under everything inside the text that declares it, in that text's color.
`text-decoration-line: none` on a text inside doesn't remove it, as in CSS.

| | iOS | Android |
|---|---|---|
| `text-decoration-color` | underline and line-through | underline only, from API 29; a line-through keeps the text's color |
| `text-decoration-style` | `solid`, `double`, `dotted`, `dashed`; `wavy` is drawn solid | every style is drawn solid |

## Limits

A nested text is a range of the label's string, not a box.

| What | Result |
|---|---|
| `padding`, `margin`, `border`, `border-radius`, sizes, `display`, `position`, transforms, `box-shadow` | Ignored |
| `text-align`, `line-height`, `line-clamp`, `text-overflow`, `white-space`, `text-indent`, `hyphens`, `word-break` | Ignored. They are the paragraph's: declare them on the outer text |
| `text-decoration-thickness`, `text-underline-offset`, an overline, `text-shadow` | Not drawn |
| Transitions and animations | Don't run: the values apply at once |
| `em` when the outer text's size comes from its `fontSize` prop | `em` doesn't follow the prop. Set the size in CSS |
| A line with a larger nested text | At least the paragraph's `line-height`. iOS grows it to that font's natural line height; Chrome, to the nested text's `line-height` |
| `background-color` | Covers the line's height. Chrome: the font's content area, the same only at `line-height: normal` |
| `opacity` | The alpha of the glyphs, lines and background. Equal to CSS's group opacity where glyphs don't overlap |
| Screen readers | Read the paragraph as one element. A nested text is not a separate link |
| Right-to-left text | Presses and `:active` work in RTL and mixed bidirectional text on iOS and Android. The paragraph's base direction comes from the outer `Text`; `unicode-bidi` and explicit isolate characters (`LRI`/`RLI`/`PDI`) are not added on nested `Text` runs, so mixed scripts reorder by UAX #9 |
| A text inside a pressable view, Android | The view's tap recognizer runs too. On iOS only the text's handler runs, as in React Native |

The compiler can't warn about an ignored property, because the same rule can match a `View`. A debug build reports
each ignored or not drawn property once at run time.

## White space

A paragraph's string is its texts' strings exactly as written, as in React Native: `{'\n'}` breaks the line, and two
spaces stay two, also one on each side of a nested text's edge. CSS would collapse them. JSX already removes the indentation and line breaks between the lines of a
text, so a paragraph written across several lines comes out as on the web.

## How it is tested

- The engine's tests cover the cascade for nested texts, restyling and presses (`crates/nucss-engine/tests/runs.rs`).
- The app's tests on iOS and Android read each nested text's color, weight, italic, size and background back from the
  native label (`bench/harness/text-runs.harness.tsx`), verify RTL text alignment, `dir="auto"`, and mixed-bidi presses
  (`bench/harness/rtl.harness.tsx`), and read decoration lines as drawn pixels
  (`bench/harness/text-decoration.harness.tsx`).
- No device test covers `letter-spacing`, `text-transform`, font features, variations and width, `@font-face`
  families, `opacity`, and decoration styles other than `solid`.
- A press and `:active` are tested through a real touch on Android and checked by hand on iOS.
- Nested texts are not compared with Chrome's `<span>`s.

## How it works

A `Text` whose children are only strings is NitroUI's own label. A `Text` with element children is nucss's label,
which takes nested texts as children with no view on screen. The engine styles each nested text as an element and
gives the label the ranges of the string whose styles differ. A `Text` that gains its first element child between two
renders gets a new native label.
