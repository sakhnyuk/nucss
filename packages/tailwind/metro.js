// @nucss/tailwind's Metro entry: Tailwind CSS 4 preprocessing for `@nucss/rn-lite` without `@nucss/nitro-ui`.
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { resolve } from 'node:path'
import { checkVersions, createTailwind } from './core.mjs'

export { checkVersions }

/**
 * Creates a Tailwind CSS 4 preprocessor for Metro (`@nucss/rn-lite/metro`).
 * Does not import `@nucss/nitro-ui`.
 */
export function createMetroTailwind(appRoot, options) {
  appRoot = resolve(appRoot)
  if (options?.checkVersions !== false) {
    checkVersions(appRoot, options?.warn ? { warn: options.warn } : undefined)
  }
  return createTailwind(appRoot, options?.diagnostics, options?.platform === 'web' ? undefined : options?.platform)
}
