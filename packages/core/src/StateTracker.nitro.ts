import { Android, iOS, type HybridObject } from 'nitro-core'
import type { View } from 'nitro-ui-renderer/hybrids'

export * from '#nitro/StateTracker'

/**
 * Reports a view's `:active` (a touch is down on it or on a view inside it) and `:hover` (a
 * pointer is over it) to the engine. It watches touches without taking them: the view's own
 * gesture recognizers, its controls and scrolling work as before, and a scroll that starts ends
 * the press, as it un-highlights a UIButton.
 */
@Android({ language: 'kotlin', implementation: { className: 'HybridStateTracker' } })
@iOS({ language: 'swift', implementation: { className: 'HybridStateTracker' } })
export declare class StateTracker extends HybridObject {
  public constructor()

  /** Starts reporting the view's `:active` and `:hover`. A view is tracked once. */
  track(view: View): void

  /**
   * Starts telling the engine about the window the view is in: its size, its safe area
   * (`env(safe-area-inset-*)`) and the user's text size (`rem`), and their changes. Once per window.
   */
  observeWindow(view: View): void

  /**
   * Starts reporting `:focus` of a text input: the text field or text view inside the view
   * begins or ends editing.
   */
  trackFocus(view: View): void

  /**
   * Keeps the keyboard away from a read-only text input (the web's `readonly`: focus and selection stay, edits are
   * rejected in JS, nothing to type with); `false` gives it back.
   */
  setReadOnly(view: View, readOnly: boolean): void

  /**
   * Starts telling the engine a text's min-content width (its widest unbreakable run, by the
   * Unicode line breaking rules), which NitroUI's measure contract can't ask for. Once per view.
   */
  trackMinContent(view: View): void

  /**
   * Marks a text label as a CSS Text element and registers its min-content width callback
   * in one native call.
   */
  initText(view: View): void
}
