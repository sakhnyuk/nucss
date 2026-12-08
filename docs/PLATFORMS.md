# iOS and Android

The same CSS runs on both: one engine computes styles and layout, and each platform has its own painter. To target
one platform, use `@media (platform: ios)` or `@media (platform: android)`; with Tailwind, the `ios:` and `android:`
variants.

## Differences

| | iOS | Android |
|---|---|---|
| `overflow: hidden` with a border | Clips children at the outer edge and draws the border over them | Clips them to the padding box, as a browser |
| `clip-path`, `mix-blend-mode` | Drawn | Not drawn |
| `perspective` on a parent | Applied | Not applied to children |
| A press on a box transformed by a skew or a perspective | Lands where the box is drawn | Lands where the box is laid out (translate, rotate and scale: where it is drawn) |
| `text-decoration-style` other than `solid` | Drawn; `wavy` is drawn solid | Only with a thickness, an offset or an overline |
| `::placeholder` of a multiline `TextInput` | Color only | Applied |
| Animations while the UI thread is busy ([motion](MOTION.md)) | Those that Core Animation plays keep running | Drop frames: a 50 ms commit drops three frames of every running animation |
| A `drop-shadow()` or a mask over a subtree that animates ([motion](MOTION.md)) | The layer's shadow and mask keep the animation's pace | A `mask-image` and an invariant `drop-shadow()` silhouette are cached as `ALPHA_8` bitmaps; a `drop-shadow()` whose own silhouette changes blurs at `1/k` resolution on API 31+ ([Android performance](internals/ANDROID-PERF.md)) |
| Platform color roles (`var(--label)`) and CSS system colors (`Canvas`) ([values in JS](JS-VALUES.md)) | UIKit's system colors | Material 3 colors |
| `@media (prefers-contrast: more)` | Follows Increase Contrast | Never matches |
| A press on a nested `Text` in a pressable view ([nested text](TEXT.md)) | Only the text's `onPress` runs | The outer view's tap recognizer runs too |
| A bold text in a family without a bold face ([fonts](FONTS-AND-IMAGES.md)) | Drawn with the lighter face | The lighter face is emboldened |
| `aria-live` (`polite`, `assertive`, `role="status"`/`"alert"`) ([accessibility](COMPONENTS.md#accessibility)) | Coalesced `UIAccessibility.post(.announcement)` on post-mount label or descendant text updates (iOS 17+ speech priority; queued for `polite`) | Native `View.accessibilityLiveRegion` (`POLITE` / `ASSERTIVE`) |
| `aria-level` on `role="heading"` | `.header` trait only (UIKit has no heading level property) | `isHeading = true` and `roleDescription = "Heading level N"` (1–6) |
| `aria-roledescription` | Prepended to `accessibilityHint` (UIKit has no separate role description field) | `AccessibilityNodeInfoCompat.roleDescription` |
| `aria-checked`, `aria-expanded`, `aria-current` | `accessibilityValue` strings (`"checked"`, `"mixed"`, `"expanded"`, `"collapsed"`, `"1"`/`"0"` for `switch`) and `.selected` trait | Native `isCheckable`/`isChecked`/`isSelected`, and `stateDescription` where no boolean exists (`"expanded"` / `"collapsed"`, `"partially checked"`) |
| `TextInput` alignment under `direction` | `direction` aligns default (`.natural`) fields to the start edge without overriding an explicit alignment; CSS `text-align` on `TextInput` is not applied | `direction` aligns default (`Gravity.START`) fields to the start edge without overriding an explicit alignment; CSS `text-align` on `TextInput` is also applied |
| `text-align: justify` under `direction: rtl` | Last line aligns to the CSS `direction` start edge | Last line follows Android's view `layoutDirection` (without `android:supportsRtl="true"`, stays left-aligned on LTR-locale devices) |
| `direction` on `EditText` without `android:supportsRtl="true"` | Applied natively via `semanticContentAttribute` | Gravity aligns to the start edge, while AOSP `View.resolveTextDirection()` ignores `TEXT_DIRECTION_RTL`/`LTR` on `EditText` unless the app's `AndroidManifest.xml` declares `android:supportsRtl="true"` (plain and nested `Text` apply CSS `direction` regardless) |

A debug build reports, once each, what a painter does not draw.
