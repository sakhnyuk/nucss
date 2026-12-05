import { Android, iOS, type HybridObject } from 'nitro-core'
import type { ImageLoader } from 'nitro-ui-renderer/hybrids'

export * from '#nitro/CssImages'

/**
 * The images of the stylesheet's table, for the painters: `background-image` and `mask-image` layers name an image
 * by its index in the table. Each is an `ImageLoader` of NitroUI's (the module NitroUI's bundler makes of an imported
 * image file: the file is shipped with the app); the painters load it once and draw it at each tile's size.
 */
@Android({ language: 'kotlin', implementation: { className: 'HybridCssImages' } })
@iOS({ language: 'swift', implementation: { className: 'HybridCssImages' } })
export declare class CssImages extends HybridObject {
  public constructor()

  /**
   * Gives the painters the loader of the image at `index` of the stylesheet's table; they load it now and draw the
   * layers that wait for it when it is there. `undefined`: the table has no such image any more.
   */
  setImage(index: number, loader: ImageLoader | undefined): void

  /** The table's size: images at this index and after it are forgotten (a new stylesheet). */
  setCount(count: number): void
}
