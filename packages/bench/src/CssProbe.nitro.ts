import { Android, iOS, type HybridObject } from 'nitro-core'
import type { View } from 'nitro-ui-renderer/hybrids'

export * from '#nitro/CssProbe'

/**
 * nuc-bench's eyes in the real app (docs/internals/BENCH.md, layer 2): reads what the platform's views actually hold after a
 * commit — frames, layer values, label text styles — and gives the bench a clock and a file to write its results to.
 * A development tool: an app built for users doesn't link this package.
 */
@Android({ language: 'kotlin', implementation: { className: 'HybridCssProbe' } })
@iOS({ language: 'swift', implementation: { className: 'HybridCssProbe' } })
export declare class CssProbe extends HybridObject {
  public constructor()

  /**
   * The view and every view below it as JSON: for each, its frame in its superview, its layer's values (opacity,
   * background, corner radius, border, shadow, transform) and those of the layers nucss's painter added, and
   * for a label its font and text colour. iOS: `UIView` / `CALayer`; Android: `View`.
   */
  read(view: View): string

  /** A monotonic clock, ns (`mach_absolute_time` / `System.nanoTime`). */
  now(): number

  /** A launch argument's value (iOS `-name value`, Android an intent extra), or an empty string. */
  argument(name: string): string

  /**
   * The engine's timed phases and counters since the last call, as JSON, when the app links an engine built with
   * its `trace` feature (`NUC_ENGINE_FEATURES=trace scripts/build-engine.sh`); otherwise an empty string. Creating
   * a probe in such a build also forwards the engine's stage-wide phases to `os_signpost` (iOS) / `android.os.Trace`.
   */
  engineTrace(): string

  /**
   * Writes `contents` to `name` in the app's documents (iOS) or external files (Android: `adb pull` reaches it also in a
   * Release app) directory; returns the path.
   */
  write(name: string, contents: string): string

  /**
   * Begins (`begin`) or ends the trace section `name` on the calling (UI) thread: the bench's steps as sections in a
   * profile beside the painter's and the engine's (Android `android.os.Trace`, Perfetto; iOS a signpost interval,
   * Instruments). Sections nest; each end closes the latest begin.
   */
  section(name: string, begin: boolean): void

  /**
   * The views under `view` that asked for a layout the platform hasn't given them yet (Android `isLayoutRequested`;
   * NitroUI's splash screen holds a new activity's window while one is pending). JSON: `[{ class, text? }]`. iOS:
   * always `[]`.
   */
  pendingLayout(view: View): string

  /**
   * Has nucss's painter resolve its colors again, as it does when the configuration (light / dark) changes:
   * the painter's own path outside a layout pass (Android `CssPaint.traitsChanged`; iOS: nothing).
   */
  colorSchemeChanged(): void

  /**
   * Android: the system color resource `android.R.color.<name>` (`system_primary_light`, `system_neutral1_50`) as
   * `0xAARRGGBB`, or -1 when the device has none. iOS: -1. What the Material 3 roles are checked against.
   */
  systemColor(name: string): number

  /**
   * Android: the color the view draws at (`x`, `y`) in dp from its top left, its subviews included, as `0xAARRGGBB`
   * (the view drawn as the screen draws it, by the GPU, from Android 10; iOS: as the screen composites it, `drawHierarchy`); -1 outside it. What nucss's
   * painted backgrounds, masks and images are checked with
   * where the probe can't read them as values.
   */
  sample(view: View, x: number, y: number): number

  /** The visible scene in physical pixels as JSON (base64 sRGB PNG, scale and window coordinates). */
  capture(view: View): Promise<string>

  /**
   * The view's own measure function (NitroUI's label for a text) under the given constraints, called directly
   * through the engine (`nuc_node_measure`: no reuse, nothing kept): `[width, height]`, or `[]` for a view without
   * one. Modes as NitroUI's: 0 undefined, 1 exactly, 2 at most. What the layout's text rule relies on is checked
   * with it (bench/harness/measure.harness.tsx, docs/internals/TAFFY-PERF.md).
   */
  measure(view: View, width: number, widthMode: number, height: number, heightMode: number): number[]

  /**
   * Where a press at (`x`, `y`) — points (iOS) / dp (Android) from `root`'s top left — lands: the index in `candidates`
   * of the view the platform gives it to, or of its nearest ancestor among them; -1 when none. iOS: `UIView.hitTest`
   * (what UIKit delivers touches by). Android: a down event through `root`'s own touch dispatch with every candidate
   * taking it (an `OnTouchListener`), then a cancel; the candidates' listeners are removed after.
   */
  hit(root: View, x: number, y: number, candidates: View[]): number

  /**
   * A press (`down`) or its end at (`x`, `y`) of `root` through the window's own touch path (Android: the activity
   * window's callback, which nucss's `:active` observer wraps); `false` where the probe can't make one (iOS: UIKit
   * has no public way to make a touch).
   */
  press(root: View, x: number, y: number, down: boolean): boolean

  /**
   * Sets nucss's hit mode on the view (`CssHitTarget.cssHitMode`: 0 a target, 1 not itself, 3 not its subtree),
   * which in the app only the painter sets; `false` when the view is not one of nucss's own view classes.
   */
  setHitMode(view: View, mode: number): boolean

  /**
   * What the platform's scroll view behind `view` holds, in points (iOS) / dp (Android), each axis counted from where
   * it rests at its start: `[x, y, rangeX, rangeY, canX, canY]` — the offset, how far it can go (0: nothing to scroll)
   * and whether the platform would pan the axis under a finger (1 / 0). The scroll view is the view itself, else the
   * first one below it (a list inside a wrapper); `[]` when there is none. iOS: `UIScrollView` (offset and range with
   * its adjusted content inset). Android: a `ScrollView` and, for x, a `HorizontalScrollView` it is or holds; another
   * scrolling view (a `RecyclerView`) through `androidx.core.view.ScrollingView`.
   */
  scrollState(view: View): number[]

  /**
   * Scrolls the platform's scroll view behind `view` to the offset (as `scrollState` counts it), without animation,
   * clamped to its range as the platform clamps it at the end of a scroll; with `beyond`, not clamped: an offset
   * outside the range, as a bounce passes through (iOS; Android's scrollers never leave their range). `false` when the
   * view is no scroll view.
   */
  scrollTo(view: View, x: number, y: number, beyond: boolean): boolean

  /**
   * Starts the platform's own animated scroll to the offset (iOS `setContentOffset(animated:)`, Android
   * `smoothScrollTo`, a list's `smoothScrollBy`): the offset then changes frame by frame, as in a deceleration; `false`
   * when the view is no scroll view. Read `scrollState` and `sample` while it runs. A list lays out the cells ahead of
   * where it goes as a finger's scroll does (Android: before they are in the window).
   */
  scrollAnimated(view: View, x: number, y: number): boolean

  /**
   * Gives the view a trait that changes no colour the painter resolves, yet one UIKit counts as changing the appearance
   * of colours (`UITraitDefinition.affectsColorAppearance`), as a container's own traits are: a navigation
   * controller's floating bar adds one to a pushed screen once it is in the window. iOS 17 and later; `false` elsewhere.
   */
  addColorAppearanceTrait(view: View): boolean

  /**
   * The platform accessibility properties currently exposed by `view` as JSON. iOS: `UIAccessibility`
   * (`isAccessibilityElement`, `accessibilityLabel`, `accessibilityHint`, `accessibilityValue`, `accessibilityTraits`,
   * `accessibilityElementsHidden`, `accessibilityViewIsModal`, `accessibilityContainerType`). Android:
   * `AccessibilityNodeInfo` from `createAccessibilityNodeInfo()`, `importantForAccessibility`, `accessibilityLiveRegion`,
   * and whether an `AccessibilityDelegateCompat` is installed.
   */
  accessibility(view: View): string
}
