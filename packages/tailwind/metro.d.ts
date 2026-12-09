import type { TailwindInput, TailwindOutput, TailwindProcessor } from './core.mjs'

export type MetroTailwindInput = TailwindInput
export type MetroTailwindOutput = TailwindOutput
export type MetroCssPreprocessor = TailwindProcessor

export interface MetroTailwindOptions {
  /** Verify matching Tailwind package versions (`@tailwindcss/node`, `@tailwindcss/oxide`, `tailwindcss`). Default: true. */
  checkVersions?: boolean
}

export declare function checkVersions(appRoot: string): void

/**
 * Creates a Tailwind CSS 4 preprocessor for Metro (`@nucss/rn-lite/metro`).
 * Does not import `@nucss/core`.
 */
export declare function createMetroTailwind(
  appRoot: string,
  options?: MetroTailwindOptions,
): MetroCssPreprocessor
