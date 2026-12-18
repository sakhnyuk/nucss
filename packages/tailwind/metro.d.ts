import type { CheckVersionsOptions, TailwindInput, TailwindOutput, TailwindProcessor } from './core.mjs'

export type { CheckVersionsOptions }
export type MetroTailwindInput = TailwindInput
export type MetroTailwindOutput = TailwindOutput
export type MetroCssPreprocessor = TailwindProcessor

export interface MetroTailwindOptions {
  /** Native scan target. Web and an omitted target use Tailwind's full source set. */
  platform?: 'ios' | 'android' | 'native' | 'web'
  /** Verify compatible Tailwind CSS v4 package versions (`@tailwindcss/node`, `@tailwindcss/oxide`, optional `tailwindcss`). Default: true. */
  checkVersions?: boolean
  /** Include source positions for native Metro diagnostics. */
  diagnostics?: boolean
  /** Logger for non-fatal minor/patch version mismatch warnings. Defaults to `console.warn`. */
  warn?: (message: string) => void
}

export declare function checkVersions(appRoot: string, options?: CheckVersionsOptions): void

/**
 * Creates a Tailwind CSS 4 preprocessor for Metro (`@nucss/rn-lite/metro`).
 * Does not import `@nucss/nitro-ui`.
 */
export declare function createMetroTailwind(
  appRoot: string,
  options?: MetroTailwindOptions,
): MetroCssPreprocessor
