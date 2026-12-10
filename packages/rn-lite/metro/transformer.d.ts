import type { Diagnostic, RnLiteCompileTarget } from './compiler.d.ts'

export declare const NUC_RN_LITE_METRO_ENV: 'NUC_RN_LITE_METRO_CONFIG'

export interface MetroCssPreprocessorInput {
  file: string
  css: string
}

export interface MetroCssPreprocessorOutput {
  css: string
  dependencies?: string[]
}

export type MetroCssPreprocessor = (
  input: MetroCssPreprocessorInput,
) => Promise<MetroCssPreprocessorOutput> | MetroCssPreprocessorOutput

export interface SerializedMetroConfig {
  projectRoot: string
  upstreamTransformerPath?: string
  upstreamMetroWorkerPath?: string
  input?: string
  tailwind?: boolean | 'auto'
  tailwindModulePath?: string
  checkTailwindVersions?: boolean
  silentWarnings?: boolean
  verboseWarnings?: boolean
  cacheFile?: string
}

export interface CompileGlobalCssOptions {
  file: string
  css?: string
  projectRoot: string
  /** If set, rejects direct JS imports of any other `.css` file. */
  allowedInput?: string
  tailwind?: boolean | 'auto'
  tailwindModulePath?: string
  checkTailwindVersions?: boolean
  silentWarnings?: boolean
  /** Print each warning with its source instead of grouped by message. */
  verboseWarnings?: boolean
  target?: RnLiteCompileTarget
  warn?: (message: string) => void
}

export interface CompileGlobalCssAsyncOptions extends CompileGlobalCssOptions {
  preprocess?: MetroCssPreprocessor
}

export interface CompiledGlobalCssModule {
  code: string
  bytes: Uint8Array
  base64: string
  hash: string
  rules: number
  warnings: Diagnostic[]
  files: string[]
  dependencies: string[]
}

export interface MetroTransformArgs {
  filename: string
  src: string
  options: {
    projectRoot?: string
    dev?: boolean
    platform?: string
    [key: string]: unknown
  }
  plugins?: unknown[]
}

/** Resets auto-detected single global CSS tracking (for tests). */
export declare function resetLockedGlobalCssInput(): void

/**
 * Whether a `.css` file on iOS or Android styles DOM elements rather than native views: a
 * dependency's stylesheet (under `node_modules`) or a CSS module. The configured input never is.
 */
export declare function isForeignNativeCss(
  projectRoot: string,
  file: string,
  allowedInput?: string,
): boolean

/** The module that replaces foreign CSS on iOS and Android. */
export declare function foreignNativeCssModuleCode(file: string): string

/** Warns once per file that foreign CSS does not style native views. */
export declare function warnForeignNativeCss(
  projectRoot: string,
  file: string,
  warn?: (message: string) => void,
): void

/** Resets the once-per-file foreign CSS warnings (for tests). */
export declare function resetForeignCssWarnings(): void

/**
 * Prints a compile's warnings that this process has not printed before: grouped by message by default, each with
 * its source under `verboseWarnings`.
 */
export declare function reportCompileWarnings(
  relName: string,
  warnings: ReadonlyArray<import('./compiler.d.ts').Diagnostic>,
  options?: { warn?: (message: string) => void; verboseWarnings?: boolean },
): void

/** Forgets which warnings were printed (for tests). */
export declare function resetShownWarnings(): void

/** Resets cached blamed classes across rebuilds (for tests). */
export declare function resetBlamedClasses(): void

/** Unescapes a CSS identifier as a selector writes it: `w-\\[12ppx\\]` is `w-[12ppx]`. */
export declare function unescapeCssIdentifier(text: string): string

/**
 * The class of the rule around character `index` of Tailwind's CSS: the first class of the outermost style rule
 * there; `undefined` outside a style rule or in one without a class.
 */
export declare function classOfRuleAt(css: string, index: number): string | undefined

/** Attempts to resolve `@nucss/tailwind/metro` from `projectRoot`. */
export declare function resolveTailwindMetroModule(projectRoot: string): string | undefined

/** Generates the runtime JS module that registers the compiled stylesheet and accepts Hot CSS updates. */
export declare function generateSheetModuleCode(base64: string, order?: number): string

/**
 * Synchronously compiles the single global CSS file for `@nucss/rn-lite` (used inside Metro's
 * synchronous `babelTransformer.transform()`).
 */
export declare function compileGlobalCss(options: CompileGlobalCssOptions): CompiledGlobalCssModule

/**
 * Async version of `compileGlobalCss` used by the Hot CSS dev watcher and custom async preprocessors.
 */
export declare function compileGlobalCssAsync(
  options: CompileGlobalCssAsyncOptions,
): Promise<CompiledGlobalCssModule>

/** Metro `babelTransformerPath` entrypoint. */
export declare function transform(args: MetroTransformArgs): unknown

export declare function getCacheKey(): string
