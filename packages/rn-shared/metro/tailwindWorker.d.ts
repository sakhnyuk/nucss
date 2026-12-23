export interface TailwindWorkerRequest {
  appRoot: string
  file: string
  css: string
  tailwindModulePath: string
  checkVersions?: boolean
  diagnostics?: boolean
  platform?: 'ios' | 'android' | 'native'
  /** Scanned classes to leave out (their CSS did not compile). */
  exclude?: string[]
}

export interface TailwindWorkerResult {
  /** Optional metadata for native Metro. All indices count UTF-16 code units. */
  diagnostics?: {
    sources: Array<{ file: string; hash?: string; preflight?: boolean; auxiliary?: boolean; comment?: boolean }>
    /** Repeated [generatedStart, generatedEnd, sourceIndex, originalStart, originalEnd]. */
    ranges: Uint32Array
    usages: Map<string, Array<[sourceIndex: number, index: number]>>
  }
  css: string
  dependencies?: string[]
  /** The classes of `exclude` the scan found and left out, with where they were found. */
  excluded?: Array<{ candidate: string; at: Array<{ file: string; line?: number; column?: number; auxiliary?: boolean; comment?: boolean }> }>
}

/**
 * Runs `@nucss/tailwind/metro` synchronously from Metro's synchronous transform hook via a reusable
 * `worker_threads` worker and `Atomics.wait`.
 */
export declare function runTailwindSync(
  request: TailwindWorkerRequest,
  timeoutMs?: number,
): TailwindWorkerResult

/** Terminates the reusable Tailwind worker thread (for clean test shutdown). */
export declare function shutdownTailwindWorker(): Promise<void>
