import { Android, iOS } from 'nitro-core'
import type { View } from 'nitro-ui-renderer/hybrids'

export * from '#nitro/CssRichText'

/** System font weights of a text's `fontWeight` prop (NitroUI's `FontWeight`). */
export type CssFontWeight = 'regular' | 'medium' | 'semibold' | 'bold'
/** Truncation at the line limit (NitroUI's `EllipsizeMode`). */
export type CssEllipsizeMode = 'tail' | 'clip'
/** Alignment relative to the layout direction (NitroUI's `TextAlignment`). */
export type CssTextAlignment = 'start' | 'center' | 'end' | 'justify'

/**
 * The native view behind a `Text` that has nested texts: a label of our own that takes run children
 * ({@link CssTextRun}), which NitroUI's `Label` cannot. It owns the platform's label (iOS `UILabel`, Android
 * `TextView`), which measures, breaks lines and draws as for any text; its props are NitroUI's `Label`'s, with the
 * same rules.
 *
 * Its string is assembled from `content` and its runs': `content` is the strings around its element children,
 * `n + 1` strings for `n` child positions, and a run with `slot` `i` goes between strings `i` and `i + 1`.
 */
@iOS({ language: 'swift', implementation: { className: 'HybridCssRichText' } })
@Android({ language: 'kotlin', implementation: { className: 'HybridCssRichText' } })
export declare class CssRichText extends View {
  public constructor()

  /** The strings around the element children. */
  content: string[]
  /** Text color as 0xRRGGBBAA. Defaults to opaque black. */
  color: number
  /** Positive text size, in points on iOS and scaled pixels on Android. Defaults to 17. */
  fontSize: number
  /** System font weight. Defaults to regular. */
  fontWeight: CssFontWeight
  /** Resource identifier from an imported .ttf or .otf file; removing it selects the system font. */
  font?: string
  /** Positive line spacing in the units of `fontSize`. Undefined uses the font's metrics. */
  lineHeight?: number
  /** Paragraph alignment. Undefined keeps the native alignment. */
  textAlign?: CssTextAlignment
  /** Maximum number of lines; zero allows any number. Defaults to zero. */
  numberOfLines: number
  /** Truncation at the line limit. Defaults to tail. */
  ellipsizeMode: CssEllipsizeMode
  /**
   * Number of lines the text took in its last layout, up to `numberOfLines`; zero for empty text. For development
   * checks, as NitroUI's `Label.lineCount`: on iOS only Debug builds have it (Release returns 0) and the count
   * ignores padding.
   */
  readonly lineCount: number
}
