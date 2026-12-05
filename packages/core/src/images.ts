import type { ImageLoader } from 'nitro-ui-renderer/hybrids'

/**
 * The images the app's stylesheet names (`url()` in `background-image`, `mask-image`, …), by their key in the
 * stylesheet's image table: the file's path from the app folder, or `data:<hash>.<ext>` for a `data:` URL. The bundler
 * plugin imports each file in the `.css` module that names it — NitroUI's bundler ships it with the app (an asset
 * catalog on iOS, resources on Android) and gives its `ImageLoader` — and registers the loader here, before the
 * stylesheet is loaded. The painters draw them (docs/FONTS-AND-IMAGES.md, "Images").
 */
const images = new Map<string, ImageLoader>()
const listeners = new Set<() => void>()

/** Registers the loader of an image of the stylesheet. Called by the module the bundler plugin makes of a `.css` file. */
export function registerImage(key: string, loader: ImageLoader): void {
  if (images.get(key) === loader) return
  images.set(key, loader)
  for (const listener of listeners) listener()
}

/** The loader registered for an image key. */
export function imageLoader(key: string): ImageLoader | undefined {
  return images.get(key)
}

/** Calls `listener` when an image is registered; returns the call that stops it. */
export function onImagesRegistered(listener: () => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}
