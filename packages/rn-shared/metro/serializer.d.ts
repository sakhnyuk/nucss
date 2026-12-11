import type {
  CompiledGlobalCssModule,
  MetroCssPreprocessor,
} from './transformer.d.ts'
import type { RnCompileTarget } from './compiler.d.ts'

export interface MetroGraphDependency {
  absolutePath?: string
  data?: {
    name?: string
    data?: {
      asyncType?: string | null
      [key: string]: unknown
    }
  }
}

export interface MetroModuleOutput {
  type: string
  data: {
    code?: string
    lineCount?: number
    [key: string]: unknown
  }
}

export interface MetroGraphModule {
  path: string
  dependencies: Map<string, MetroGraphDependency>
  output: ReadonlyArray<MetroModuleOutput>
  [key: string]: unknown
}

export interface MetroGraphLike {
  entryPoints?: ReadonlySet<string>
  transformOptions?: {
    platform?: string | null
    dev?: boolean
    [key: string]: unknown
  }
  dependencies: ReadonlyMap<string, MetroGraphModule>
  [key: string]: unknown
}

export type MetroCustomSerializer = (
  entryPoint: string,
  preModules: ReadonlyArray<MetroGraphModule>,
  graph: MetroGraphLike,
  options: Record<string, unknown>,
) => Promise<string | { code: string; map: string }> | string | { code: string; map: string }

export interface CreateNucssSerializerOptions {
  projectRoot: string
  sheetFile: string
  packageName?: string
  target?: RnCompileTarget
  input?: string
  tailwind?: boolean | 'auto'
  tailwindModulePath?: string
  checkTailwindVersions?: boolean
  preprocess?: MetroCssPreprocessor
  silentWarnings?: boolean
  verboseWarnings?: boolean
  warn?: (message: string) => void
  upstreamCustomSerializer?: MetroCustomSerializer
  onCompiled?: (orderedCssFiles: string[], compiled: CompiledGlobalCssModule) => void
  onChunkCss?: (entryPoint: string, chunkCssFiles: string[]) => void
  getExtraCssFiles?: () => string[]
}

/**
 * Traverses Metro's module graph in deterministic post-order DFS from `entryPoint` to collect
 * all reachable non-foreign app `.css` files (static imports first, dynamic `import()` after).
 */
export declare function collectOrderedCssFiles(
  entryPoint: string,
  graph: MetroGraphLike,
  options?: { projectRoot?: string; input?: string },
): string[]

/**
 * Replaces the stylesheet placeholder (or existing `registerEncodedStyles(...)` payload on dev
 * reloads) inside the transformed JS code of the shared sheet module without changing line counts.
 */
export declare function replaceSheetPayloadInCode(code: string, base64: string): string

/** Finds the key of `sheetFile` inside `graph.dependencies`, tolerating symlinks. */
export declare function findSheetModuleKey(graph: MetroGraphLike, sheetFile: string): string | undefined

/**
 * Returns a non-mutating `Proxy` around `graph` replacing only `sheetKey` with a cloned `Module`
 * whose JS output carries `base64`.
 */
export declare function cloneGraphWithSheetModule(
  graph: MetroGraphLike,
  sheetKey: string,
  base64: string,
  packageName?: string,
): MetroGraphLike

/**
 * Loads Metro's default serializer (`baseJSBundle` + `bundleToString`), supporting both
 * `metro/private/*` (Metro >=0.83) and `metro/src/*`.
 */
export declare function loadDefaultMetroSerializer(
  projectRoot: string,
  packageName?: string,
): MetroCustomSerializer

/** Creates the `@nucss/rn-lite` `serializer.customSerializer` wrapper. */
export declare function createNucssSerializer(
  config: CreateNucssSerializerOptions,
): MetroCustomSerializer
