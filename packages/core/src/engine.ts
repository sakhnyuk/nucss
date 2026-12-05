import { Appearance } from 'nitro-ui-renderer'
import { CssEngine } from './CssEngine.nitro'
import { CssImages } from './CssImages.nitro'
import { imageLoader, onImagesRegistered } from './images'

/** The one engine object: the engine's state is per UI thread, as the tree is. */
export const engine = new CssEngine()

let following = false

/**
 * Makes the engine follow the color scheme (the system's, or `Appearance.setColorScheme`'s) with no
 * code of the app's. Called when the first view is created: NitroUI knows the scheme only once the
 * app's first window exists, after modules are loaded.
 */
export function followEnvironment(): void {
  if (following) return
  try {
    engine.setDark(Appearance.getColorScheme() === 'dark')
    Appearance.addOnColorSchemeChangedListener((scheme) => engine.setDark(scheme === 'dark'))
    following = true
  } catch {
    // No window yet: the next view created tries again.
  }
}

/** The elements of the engine's `NUCElement`, as CSS type selectors name them. */
export const Element = {
  View: 1,
  Text: 2,
  ScrollView: 3,
  Image: 4,
  TextInput: 5,
  /** A scroll view's content view: no element for CSS (see `ScrollView`). */
  ScrollContent: 6,
  /** A nested text: CSS's `Text` element as a run of its text's string, with no box (src/Text.ts). */
  TextRun: 7,
} as const

/**
 * Loads the app's stylesheet: the module `nuc-css --ts` generates from the app's `.css` files.
 * Call it once, before the first render; calling it again replaces the stylesheet and restyles
 * every view.
 */
export function registerStyles(stylesheet: Uint8Array): void {
  const copy = stylesheet.slice().buffer
  engine.setStylesheet(copy)
  syncImages()
}

/** The painters' images (native: ios/HybridCssImages.swift, HybridCssImages.kt), made with the first image. */
let images: CssImages | undefined
/** The loaders the painters were last given, by table index. */
let given: unknown[] = []

/**
 * Gives the painters the loader of every image of the stylesheet's table that the app's bundle registered
 * (`registerImage`, by key), by its index in the table: after a stylesheet is loaded and when an image is registered.
 */
function syncImages(): void {
  const keys = engine.imageKeys()
  if (keys.length === 0 && given.length === 0) return
  images ??= new CssImages()
  if (keys.length !== given.length) images.setCount(keys.length)
  const next = keys.map((key) => imageLoader(key))
  next.forEach((loader, index) => {
    if (loader !== given[index]) images!.setImage(index, loader)
  })
  given = next
}

onImagesRegistered(syncImages)
