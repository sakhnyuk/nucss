import type { RnCompileTarget } from './compiler.d.ts'

export interface MetroWorkerTransformOptions {
  dev?: boolean
  minify?: boolean
  platform?: string | null
  type?: string
  [key: string]: unknown
}

export declare function createMetroWorker(defaults?: {
  envVar?: string
  packageName?: string
  target?: RnCompileTarget
  selfPath?: string
}): {
  transform: (
    config: Record<string, unknown>,
    projectRoot: string,
    filename: string,
    data: Buffer,
    options: MetroWorkerTransformOptions,
  ) => Promise<unknown>
  getCacheKey: (config: Record<string, unknown>) => string
}

/** Metro `transformerPath` entrypoint wrapping upstream Metro/Expo transform workers. */
export declare function transform(
  config: Record<string, unknown>,
  projectRoot: string,
  filename: string,
  data: Buffer,
  options: MetroWorkerTransformOptions,
): Promise<unknown>

/** Metro `transformerPath` cache key entrypoint. */
export declare function getCacheKey(config: Record<string, unknown>): string
