# iOS and Android

The same CSS runs on both platforms across React Native Full, React Native Lite, and NitroUI. To target one platform,
use `@media (platform: ios)` or `@media (platform: android)`; with Tailwind, use the `ios:` and `android:` variants.

## Differences

### Shared painting and platform behavior

These differences apply to the shared native painters (`@nucss/rn` and `@nucss/nitro-ui`) or to platform system signals
across all three packages:

| Feature | Packages | iOS | Android |
|---|---|---|---|
| `overflow: hidden` with a border | Full, NitroUI | Clips children at the outer edge and draws the border over them | Clips them to the padding box, as a browser |
| `clip-path`, `mix-blend-mode` | Full, NitroUI | Drawn | Not drawn (for `mix-blend-mode: plus-lighter` on Android 16 in Full, see [Full Android notes](RN-FULL.md#known-issues-on-android)) |
| `perspective` on a parent | Full, NitroUI | Applied | Not applied to children |
| Press on a box transformed by skew or perspective | Full, NitroUI | Lands where the box is drawn | Lands where the box is laid out (translate, rotate and scale: where it is drawn) |
| `text-decoration-style` other than `solid` | NitroUI | Drawn; `wavy` is drawn solid | Only with a thickness, an offset or an overline |
| `drop-shadow()` or mask over an animating subtree ([motion](MOTION.md)) | Full, NitroUI | The layer's shadow and mask keep the animation's pace | `mask-image` and invariant `drop-shadow()` silhouettes are cached as `ALPHA_8` bitmaps; changing `drop-shadow()` blurs at `1/k` resolution on API 31+ ([Android performance](internals/ANDROID-PERF.md)) |
| Platform color roles (`var(--label)`) and CSS system colors (`Canvas`) ([JS values](JS-VALUES.md#color-roles)) | Full, Lite, NitroUI | UIKit dynamic system colors | Material 3 dynamic / baseline roles |
| `@media (prefers-contrast: more)` ([JS values](JS-VALUES.md#prefers-contrast)) | Full, Lite, NitroUI | Follows Increase Contrast | Never matches |

For React Native Fabric–specific Android caveats (`text-shadow` radius `0`, `Animated.View` native-driver opacity, and
Lite border colors/direction), see [Shared Fabric limits](RN-STYLING.md#shared-fabric-limits),
[Full known issues](RN-FULL.md#known-issues-on-android), and [Lite known issues](RN-LITE.md#known-issues-on-android).

### NitroUI components

These differences apply specifically to `@nucss/nitro-ui` components and host views:

| Feature | iOS | Android |
|---|---|---|
| `::placeholder` of a multiline `TextInput` | Color only | Applied |
| Animations while the UI thread is busy ([NitroUI motion](NITRO-MOTION.md)) | Core Animation animations keep running | Drop frames: a 50 ms commit drops three frames of every running animation |
| Press on a nested `Text` in a pressable view ([nested text](TEXT.md)) | Only the text's `onPress` runs | The outer view's tap recognizer runs too |
| Bold text in a family without a bold face ([fonts](FONTS-AND-IMAGES.md)) | Drawn with the lighter face | The lighter face is emboldened |
| `aria-live` (`polite`, `assertive`, `role="status"`/`"alert"`) ([accessibility](COMPONENTS.md#accessibility)) | Coalesced `UIAccessibility.post(.announcement)` on post-mount label or descendant text updates (iOS 17+ speech priority; queued for `polite`) | Native `View.accessibilityLiveRegion` (`POLITE` / `ASSERTIVE`) |
| `aria-level` on `role="heading"` | `.header` trait only (UIKit has no heading level property) | `isHeading = true` and `roleDescription = "Heading level N"` (1–6) |
| `aria-roledescription` | Prepended to `accessibilityHint` (UIKit has no separate role description field) | `AccessibilityNodeInfoCompat.roleDescription` |
| `aria-checked`, `aria-expanded`, `aria-current` | `accessibilityValue` strings (`"checked"`, `"mixed"`, `"expanded"`, `"collapsed"`, `"1"`/`"0"` for `switch`) and `.selected` trait | Native `isCheckable`/`isChecked`/`isSelected`, and `stateDescription` where no boolean exists (`"expanded"` / `"collapsed"`, `"partially checked"`) |
| `TextInput` alignment under `direction` | `direction` aligns default (`.natural`) fields to the start edge without overriding an explicit alignment; CSS `text-align` on `TextInput` is not applied | `direction` aligns default (`Gravity.START`) fields to the start edge without overriding an explicit alignment; CSS `text-align` on `TextInput` is also applied |
| `text-align: justify` under `direction: rtl` | Last line aligns to the CSS `direction` start edge | Last line follows Android's view `layoutDirection` (without `android:supportsRtl="true"`, stays left-aligned on LTR-locale devices) |
| `direction` on `EditText` without `android:supportsRtl="true"` | Applied natively via `semanticContentAttribute` | Gravity aligns to the start edge, while AOSP `View.resolveTextDirection()` ignores `TEXT_DIRECTION_RTL`/`LTR` on `EditText` unless the app's `AndroidManifest.xml` declares `android:supportsRtl="true"` (plain and nested `Text` apply CSS `direction` regardless) |

A debug build reports, once each, what a painter does not draw.
