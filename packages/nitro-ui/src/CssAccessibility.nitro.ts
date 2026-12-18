import { Android, iOS, type HybridObject } from 'nitro-core'
import type { View } from 'nitro-ui-renderer/hybrids'

export * from '#nitro/CssAccessibility'

/**
 * Bridges ARIA attributes, `role`, `disabled`, `readOnly`, and `inert` from JS components to
 * UIAccessibility (iOS) and ViewCompat / AccessibilityNodeInfoCompat (Android) on any NitroUI view.
 */
@Android({ language: 'kotlin', implementation: { className: 'HybridCssAccessibility' } })
@iOS({ language: 'swift', implementation: { className: 'HybridCssAccessibility' } })
export declare class CssAccessibility extends HybridObject {
  public constructor()

  /** Sets (or clears when `undefined`) one accessibility attribute identified by its numeric `A11yKey`. */
  set(view: View, key: number, value?: string): void

  /** Notifies iOS that a live-region text view's text changed (no-op on Android, where liveRegion is native). */
  notifyTextChanged(view: View): void
}
