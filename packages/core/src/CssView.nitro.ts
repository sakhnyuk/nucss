import { Android, iOS } from 'nitro-core'
import type { View } from 'nitro-ui-renderer/hybrids'

export * from '#nitro/CssView'

/** A point in normalized view coordinates (NitroUI's `Point`). */
export type CssGradientPoint = {
  x: number
  y: number
}

/**
 * The `style` prop's linear gradient background, as NitroUI's `LinearGradientOptions`: colors as `0xRRGGBBAA`,
 * optional stop locations from zero to one, start and end in normalized view coordinates.
 */
export type CssLinearGradient = {
  colors: number[]
  locations?: number[]
  start?: CssGradientPoint
  end?: CssGradientPoint
}

/** One shadow of the `style` prop's `boxShadow`, as NitroUI's `BoxShadowOptions`, in points. */
export type CssBoxShadow = {
  offsetX: number
  offsetY: number
  blurRadius: number
  spreadDistance: number
  color: number
  inset: boolean
}

/**
 * The native view behind nucss's `View`: a view class of our own (iOS a `UIView` subclass, Android a
 * `NitroViewGroup` subclass) built on NitroUI's view protocol, as NitroUI's own glass views are. It does everything
 * NitroUI's container view does, and lets the painter make it no hit target (`CssHitTarget`: `pointer-events`,
 * `visibility`).
 */
@iOS({ language: 'swift', implementation: { className: 'HybridCssView' } })
@Android({ language: 'kotlin', implementation: { className: 'HybridCssView' } })
export declare class CssView extends View {
  public constructor()

  /**
   * Replaces the background with a linear gradient (the `style` prop's `background`), drawn by nucss's
   * painter as an inline style. `setBackgroundColor` replaces or removes it.
   */
  setBackgroundGradient(gradient: CssLinearGradient): void

  /** Replaces the `style` prop's box shadows, the first frontmost; an empty array clears them. */
  setBoxShadows(shadows: CssBoxShadow[]): void
}
