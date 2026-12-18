import { Android, iOS } from 'nitro-core'
import type { View } from 'nitro-ui-renderer/hybrids'

export * from '#nitro/CssTextRun'

/**
 * A nested text: a run of its text's string ({@link CssRichText}). A host instance like any view, so that React can
 * nest texts through any component, with a layout node the cascade styles and no view on screen: its text draws its
 * characters.
 */
@iOS({ language: 'swift', implementation: { className: 'HybridCssTextRun' } })
@Android({ language: 'kotlin', implementation: { className: 'HybridCssTextRun' } })
export declare class CssTextRun extends View {
  public constructor()

  /** The strings around the element children, as {@link CssRichText.content}. */
  content: string[]
  /** Which child position of its parent it fills: it goes between the parent's strings `slot` and `slot + 1`. */
  slot: number
}
