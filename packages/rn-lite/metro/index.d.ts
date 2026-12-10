import type {
  CompiledGlobalCssModule,
  CompileGlobalCssAsyncOptions,
  CompileGlobalCssOptions,
  MetroCssPreprocessor,
  MetroCssPreprocessorInput,
  MetroCssPreprocessorOutput,
} from './transformer.d.ts'
import type {
  Compiled,
  Diagnostic,
  Files,
  RnLiteCompileTarget,
  Source,
} from './compiler.d.ts'

export interface MetroResolutionContext {
  originModulePath?: string
  resolveRequest: (
    context: MetroResolutionContext,
    moduleName: string,
    platform: string | null,
  ) => MetroResolution
  [key: string]: unknown
}

export type MetroResolution =
  | { type: 'sourceFile'; filePath: string }
  | { type: 'assetFiles'; filePaths: string[] }
  | { type: 'empty' }

export type MetroCustomResolver = (
  context: MetroResolutionContext,
  moduleName: string,
  platform: string | null,
) => MetroResolution

export interface MetroConfigLike {
  projectRoot?: string
  watchFolders?: string[]
  transformerPath?: string
  resolver?: {
    sourceExts?: string[]
    assetExts?: string[]
    resolveRequest?: MetroCustomResolver
    [key: string]: unknown
  }
  transformer?: {
    babelTransformerPath?: string
    [key: string]: unknown
  }
  serializer?: {
    getModulesRunBeforeMainModule?: (entryFilePath: string) => string[]
    [key: string]: unknown
  }
  [key: string]: unknown
}

export interface WithNucssOptions {
  /** Path to the single global CSS entry (relative to `projectRoot` or absolute). */
  input?: string
  /** Enable Tailwind CSS 4 via `@nucss/tailwind/metro` (`'auto'` detects installation). Default: `'auto'`. */
  tailwind?: boolean | 'auto'
  /** Explicit path to `@nucss/tailwind/metro` (advanced / testing). */
  tailwindModulePath?: string
  /** Verify matching Tailwind package versions. Default: `true`. */
  checkTailwindVersions?: boolean
  /** Custom CSS preprocessor override (e.g. from `@nucss/tailwind/metro`). */
  preprocess?: MetroCssPreprocessor
  /** Suppress `rn-lite` build-time compiler warnings. Default: `false`. */
  silentWarnings?: boolean
  /**
   * Print each compiler warning with its source. By default a warning is printed once per Metro process,
   * grouped by message with a count. Default: `false`.
   */
  verboseWarnings?: boolean
  /** Explicit project root override (defaults to `metroConfig.projectRoot ?? process.cwd()`). */
  projectRoot?: string
  /**
   * Start background dev file watcher for Hot CSS reload when `input` is provided.
   * Defaults to `false` under `NODE_ENV === 'production'` or `CI === 'true'`, otherwise `true`.
   */
  watch?: boolean
  /** Custom warning sink (defaults to `console.warn`). */
  warn?: (message: string) => void
}

export interface GlobalCssWatcher {
  readonly cacheFile: string
  readonly closed: boolean
  /** Runs one compile pass and writes `cacheFile` only when stylesheet bytes hash changed. */
  rebuild(): Promise<{ updated: boolean; result: CompiledGlobalCssModule }>
  /** Starts recursive `fs.watch` over `projectRoot` with debounce. */
  start(): void
  /** Stops watching and clears pending debounce timers. */
  close(): void
}

export type WithNucssMetroConfig<T extends MetroConfigLike> = T & {
  resolver: NonNullable<T['resolver']> & {
    sourceExts: string[]
    assetExts: string[]
    resolveRequest: MetroCustomResolver
  }
  transformer: NonNullable<T['transformer']> & {
    babelTransformerPath: string
  }
  serializer: NonNullable<T['serializer']> & {
    getModulesRunBeforeMainModule: (entryFilePath: string) => string[]
  }
}

/** Closes all active Hot CSS watchers registered by `withNucss()` (useful for clean test teardown). */
export declare function closeGlobalCssWatchers(): void

/** Returns the active Hot CSS watcher registered for `cacheFile`, if any (diagnostics/tests). */
export declare function getActiveGlobalCssWatcher(cacheFile: string): GlobalCssWatcher | undefined

/**
 * Resolves the exact React Native private interface file installed in `projectRoot`:
 * - RN 0.88+: `react-native/react-private-interface`
 * - RN 0.82–0.87: `react-native/Libraries/ReactPrivate/ReactNativePrivateInterface`
 */
/**
 * The index in Metro's modules run before the main module where `withNucss` puts its bootstrap: right after React
 * Native's setup (`InitializeCore` or `src/setup-env.js`), or first when the list has neither. The bootstrap has to run
 * before anything loads `ReactFabric`, which keeps the Fabric functions it finds when it loads.
 */
export declare function bootstrapInsertIndex(modules: readonly string[], initializeCorePath: string | undefined): number

export declare function resolveRnPrivateInterfacePath(projectRoot: string): string

/**
 * Creates a hash-deduplicated Hot CSS reload manager for a single `global.css` entry.
 */
export declare function createGlobalCssWatcher(options: {
  projectRoot: string
  input: string
  cacheFile?: string
  tailwind?: boolean | 'auto'
  tailwindModulePath?: string
  checkTailwindVersions?: boolean
  preprocess?: MetroCssPreprocessor
  silentWarnings?: boolean
  verboseWarnings?: boolean
  warn?: (message: string) => void
  debounceMs?: number
}): GlobalCssWatcher

/**
 * Wraps a React Native / Expo Metro configuration for `@nucss/rn-lite`.
 */
export declare function withNucss<T extends MetroConfigLike>(
  metroConfig: T,
  options?: WithNucssOptions,
): WithNucssMetroConfig<T>

export {
  compileGlobalCss,
  compileGlobalCssAsync,
  generateSheetModuleCode,
} from './transformer.d.ts'
export { compileRnLite, formatDiagnostics, stylesheetFiles } from './compiler.d.ts'
export { shutdownTailwindWorker } from './tailwindWorker.d.ts'
export type {
  Compiled,
  Diagnostic,
  Files,
  RnLiteCompileTarget,
  Source,
  CompiledGlobalCssModule,
  CompileGlobalCssAsyncOptions,
  CompileGlobalCssOptions,
  MetroCssPreprocessor,
  MetroCssPreprocessorInput,
  MetroCssPreprocessorOutput,
}
