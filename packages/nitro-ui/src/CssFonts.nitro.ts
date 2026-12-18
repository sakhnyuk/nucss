import { Android, iOS, type HybridObject } from 'nitro-core'

export * from '#nitro/CssFonts'

/**
 * The faces of the stylesheet's `@font-face` rules, for the painters: which font a text gets for its family list,
 * weight, style and width is decided there (CSS Fonts 4 §5.2). The module the bundler plugin makes of a `.css` file
 * registers that file's faces (`src/fonts.ts`); a font file is an asset NitroUI's bundler packaged, named by the
 * module it made of the import.
 */
@Android({ language: 'kotlin', implementation: { className: 'HybridCssFonts' } })
@iOS({ language: 'swift', implementation: { className: 'HybridCssFonts' } })
export declare class CssFonts extends HybridObject {
  public constructor()

  /**
   * The faces `file` (a `.css` file's name) declares, as JSON (`FontFace[]` of `src/fonts.ts`), in place of the ones
   * it declared before. Texts styled before this get their fonts again.
   */
  setFaces(file: string, faces: string): void

  /**
   * A font file's bytes, in base64, under the name its faces know it by: a development build's way, where the file
   * is not packaged with the app. Throws if the bytes are not a TrueType or OpenType font. (Text, not an
   * `ArrayBuffer`: a Swift module that uses NitroUI's renderer can't name that type in its own interface, both
   * generated headers define its Swift traits.)
   */
  registerData(name: string, base64: string): void
}
