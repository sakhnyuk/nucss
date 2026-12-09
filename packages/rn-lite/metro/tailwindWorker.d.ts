export interface TailwindWorkerRequest {
  appRoot: string
  file: string
  css: string
  tailwindModulePath: string
  checkVersions?: boolean
}

export interface TailwindWorkerResult {
  css: string
  dependencies?: string[]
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
