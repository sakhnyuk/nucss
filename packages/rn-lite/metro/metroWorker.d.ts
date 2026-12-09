export interface MetroWorkerTransformOptions {
  dev?: boolean
  minify?: boolean
  platform?: string | null
  type?: string
  [key: string]: unknown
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
