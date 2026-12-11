// @nucss/tailwind's Metro entry: Tailwind CSS 4 preprocessing for `@nucss/rn-lite` without `@nucss/core`.
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { checkVersions, createTailwind } from './core.mjs'

export { checkVersions }

/**
 * Creates a Tailwind CSS 4 preprocessor for Metro (`@nucss/rn-lite/metro`).
 * Does not import `@nucss/core`.
 */
export function createMetroTailwind(appRoot, options) {
  if (options?.checkVersions !== false) {
    checkVersions(appRoot, options?.warn ? { warn: options.warn } : undefined)
  }
  return createTailwind(appRoot)
}
