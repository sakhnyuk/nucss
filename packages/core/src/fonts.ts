import { CssFonts } from './CssFonts.nitro'

/** One entry of a face's `src`: a font file NitroUI's bundler packaged (the name its module gives), or `local()`. */
export type FontFaceSource = { asset: string } | { local: string }

/** An `@font-face` rule, as the bundler plugin hands it over (bundler/compiler.ts `StyleFontFace`). */
export interface FontFace {
  family: string
  /** The weights it covers, 1–1000: one weight twice, or a variable font's range. */
  weight: [number, number]
  style: 'normal' | 'italic' | 'oblique'
  /** An oblique face's angles in degrees, lowest first. */
  oblique: [number, number]
  /** The widths it covers, percentages. */
  stretch: [number, number]
  /** The face's `font-feature-settings` and `font-variation-settings`: OpenType tags and their values. */
  features: [string, number][]
  variations: [string, number][]
  /** The sources to try, in order: the first the platform loads is the face. */
  src: FontFaceSource[]
}

/** The painters' face registry (native: ios/HybridCssFonts.swift, HybridCssFonts.kt), made with the first face. */
let fonts: CssFonts | undefined

/**
 * Registers the `@font-face` rules of a `.css` file (`file`: its name from the app folder) in place of the ones it
 * registered before. Called by the module the bundler plugin makes of the `.css` file, when the module runs: before
 * the app's first render, so the first text is measured with its face; again on a hot update.
 */
export function registerFontFaces(file: string, faces: FontFace[]): void {
  fonts ??= new CssFonts()
  fonts.setFaces(file, JSON.stringify(faces))
}

/**
 * Hands the painters a font file's bytes (`base64`) under `name`, the name its faces are registered with. Called by
 * the module the bundler plugin makes of a font file in a development build; a production build packages the file.
 */
export function registerFontData(name: string, base64: string): void {
  fonts ??= new CssFonts()
  fonts.registerData(name, base64)
}
