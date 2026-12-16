import type {
  CompiledGlobalCssModule,
  CompileGlobalCssAsyncOptions,
  CompileGlobalCssOptions,
  CompileStylesheetsAsyncOptions,
  CompileStylesheetsOptions,
  CssFileEntry,
  MetroCssPreprocessor,
  MetroCssPreprocessorInput,
  MetroCssPreprocessorOutput,
} from './transformer.d.ts'
import type {
  Compiled,
  Diagnostic,
  Files,
  RnCompileTarget,
  RnLiteCompileTarget,
  Source,
} from './compiler.d.ts'
import type {
  CreateNucssSerializerOptions,
  MetroCustomSerializer,
  MetroGraphDependency,
  MetroGraphLike,
  MetroGraphModule,
  MetroModuleOutput,
} from './serializer.d.ts'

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
    customSerializer?: MetroCustomSerializer
    [key: string]: unknown
  }
  [key: string]: unknown
}

export interface WithNucssOptions {
  /**
   * Optional path to a base/global CSS entry (relative to `projectRoot` or absolute).
   * When imported in JS it stays at its DFS position; when omitted, all reachable app `.css`
   * files are discovered automatically from Metro's module graph.
   */
  input?: string
  /** Optional override for the shared sheet cache file (default: `node_modules/.cache/nucss/global.sheet.js`). */
  cacheFile?: string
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
   * Start background dev file watcher for Hot CSS reload.
   * Defaults to `false` under `NODE_ENV === 'production'` or `CI === 'true'`, otherwise `true`.
   */
  watch?: boolean
  /**
   * Automatically redirect `react/jsx-runtime` and `react/jsx-dev-runtime` to `@nucss/rn-lite`'s
   * JSX runtime for app source files (and symlinked workspace packages outside `node_modules`) so
   * no Babel config changes are required. Set to `false` to opt out (e.g. when using `withCss()`).
   * Default: `'auto'`.
   */
  jsxRuntime?: 'auto' | false
  /**
   * Optional predicate to include specific files inside `node_modules/` in automatic JSX runtime
   * redirection (e.g. internal UI packages installed under `node_modules/@acme/ui/`).
   */
  jsxInclude?: (filePath: string) => boolean
  /** Custom warning sink (defaults to `console.warn`). */
  warn?: (message: string) => void
}

export interface GlobalCssWatcher {
  readonly cacheFile: string
  readonly closed: boolean
  /** Returns the current effective list of watched `.css` files in compilation order. */
  getFiles(): string[]
  /** Returns DFS-ordered `.css` files recorded from lazy split chunks (`modulesOnly: true`). */
  getChunkFiles(): string[]
  /** Updates the authoritative DFS-ordered `.css` file list. */
  setFiles(files: ReadonlyArray<string>): void
  /** Records DFS-ordered `.css` files from a lazy split chunk (`modulesOnly: true`) additively. */
  recordChunkFiles(entryPoint: string, files: ReadonlyArray<string>): void
  /** Synchronizes the watcher with the latest `customSerializer` pass without writing `cacheFile`. */
  syncFromSerializer(files: ReadonlyArray<string>, hash?: string): void
  /** Runs one compile pass and writes `cacheFile` only when stylesheet bytes hash changed. */
  rebuild(): Promise<{ updated: boolean; result: CompiledGlobalCssModule | undefined }>
  /** Starts recursive `fs.watch` over `projectRoot` (and `discoveredFile` if configured) with debounce. */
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
    customSerializer: MetroCustomSerializer
  }
}

/** Closes all active Hot CSS watchers registered by `withNucss()` (useful for clean test teardown). */
export declare function closeGlobalCssWatchers(): void

/** Returns the active Hot CSS watcher registered for `cacheFile`, if any (diagnostics/tests). */
export declare function getActiveGlobalCssWatcher(cacheFile: string): GlobalCssWatcher | undefined

/**
 * The index in Metro's modules run before the main module where `withNucss` puts its bootstrap: right after React
 * Native's setup (`InitializeCore` or `src/setup-env.js`), or first when the list has neither. The bootstrap has to run
 * before anything loads `ReactFabric`, which keeps the Fabric functions it finds when it loads.
 */
export declare function bootstrapInsertIndex(modules: readonly string[], initializeCorePath: string | undefined): number

/**
 * Resolves the exact React Native private interface file installed in `projectRoot`:
 * - RN 0.88+: `react-native/react-private-interface`
 * - RN 0.82–0.87: `react-native/Libraries/ReactPrivate/ReactNativePrivateInterface`
 */
export declare function resolveRnPrivateInterfacePath(
  projectRoot: string,
  packageName?: string,
): string

/**
 * Creates a hash-deduplicated Hot CSS reload manager for one or more app `.css` files.
 */
export declare function createGlobalCssWatcher(options: {
  platform?: 'ios' | 'android'
  projectRoot: string
  packageName?: string
  target?: RnCompileTarget
  watchFolders?: ReadonlyArray<string>
  input?: string
  inputs?: ReadonlyArray<string>
  cacheFile?: string
  discoveredFile?: string
  tailwind?: boolean | 'auto'
  tailwindModulePath?: string
  checkTailwindVersions?: boolean
  preprocess?: MetroCssPreprocessor
  silentWarnings?: boolean
  verboseWarnings?: boolean
  warn?: (message: string) => void
  debounceMs?: number
}): GlobalCssWatcher

export interface CreateWithNucssDefaults {
  packageName: string
  target: RnCompileTarget
  packageRoot: string
  bootstrapModulePath: string
  nativeJsxRuntimePath: string
  nativeJsxDevRuntimePath: string
  webJsxRuntimePath: string
  webJsxDevRuntimePath: string
  transformerModulePath: string
  metroWorkerModulePath: string
  envVar?: string
  extraPrivateInterfaceTargetPaths?: ReadonlyArray<string>
}

export declare function createWithNucss(
  defaults: CreateWithNucssDefaults,
): <T extends MetroConfigLike>(metroConfig: T, options?: WithNucssOptions) => WithNucssMetroConfig<T>

export {
  compileGlobalCss,
  compileGlobalCssAsync,
  compileStylesheets,
  compileStylesheetsAsync,
  createMetroTransformer,
  generatePlaceholderSheetModuleCode,
  generateSheetModuleCode,
  getNucssCacheKeySegment,
  NUC_RN_LITE_METRO_ENV,
  NUC_RN_METRO_ENV,
  SHEET_PLACEHOLDER,
} from './transformer.d.ts'
export { createMetroWorker } from './metroWorker.d.ts'
export {
  collectOrderedCssFiles,
  createNucssSerializer,
  replaceSheetPayloadInCode,
} from './serializer.d.ts'
export { compileCss, compileRnFull, compileRnLite, formatDiagnostics, stylesheetFiles } from './compiler.d.ts'
export { shutdownTailwindWorker } from './tailwindWorker.d.ts'
export type {
  Compiled,
  Diagnostic,
  Files,
  RnCompileTarget,
  RnLiteCompileTarget,
  Source,
  CompiledGlobalCssModule,
  CompileGlobalCssAsyncOptions,
  CompileGlobalCssOptions,
  CompileStylesheetsAsyncOptions,
  CompileStylesheetsOptions,
  CssFileEntry,
  MetroCssPreprocessor,
  MetroCssPreprocessorInput,
  MetroCssPreprocessorOutput,
  CreateNucssSerializerOptions,
  MetroCustomSerializer,
  MetroGraphDependency,
  MetroGraphLike,
  MetroGraphModule,
  MetroModuleOutput,
}
