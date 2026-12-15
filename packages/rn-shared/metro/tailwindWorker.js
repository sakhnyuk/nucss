// Synchronous `worker_threads` + `Atomics.wait` runner for calling async `@nucss/tailwind/metro`
// from Metro's synchronous `babelTransformer.transform()`.
//
// Pure ESM JavaScript so stock Node.js >=22.18 and Bun can spawn this file directly as a worker
// from inside `node_modules/` without a build step.
import { fileURLToPath, pathToFileURL } from 'node:url'
import {
  isMainThread,
  MessageChannel,
  parentPort,
  receiveMessageOnPort,
  Worker,
  workerData,
} from 'node:worker_threads'

// Worker thread entrypoint
if (!isMainThread && workerData?.nucssTailwindWorker === true) {
  const processors = new Map()
  let currentTask

  const notifyWorkerFatal = (error) => {
    const task = currentTask
    if (task === undefined) return
    currentTask = undefined
    try {
      const reply = {
        ok: false,
        error: error instanceof Error ? error.stack || error.message : String(error),
      }
      task.replyPort.postMessage(reply)
      task.replyPort.close()
    } catch {
      // Port may already be closed.
    }
    Atomics.store(task.signal, 0, 3)
    Atomics.notify(task.signal, 0, 1)
  }

  process.on('uncaughtException', (err) => {
    notifyWorkerFatal(err)
    process.exit(1)
  })
  process.on('unhandledRejection', (reason) => {
    notifyWorkerFatal(reason)
    process.exit(1)
  })

  parentPort?.on('message', async (task) => {
    currentTask = task
    try {
      const cacheKey = `${task.tailwindModulePath}\0${task.appRoot}\0${task.checkVersions ? '1' : '0'}\0${task.diagnostics}\0${task.platform ?? ''}`
      let processor = processors.get(cacheKey)
      if (processor === undefined) {
        const modUrl = task.tailwindModulePath.startsWith('file://')
          ? task.tailwindModulePath
          : pathToFileURL(task.tailwindModulePath).href
        const mod = await import(modUrl)
        if (typeof mod.createMetroTailwind !== 'function') {
          throw new Error(`Module "${task.tailwindModulePath}" does not export createMetroTailwind`)
        }
        processor = mod.createMetroTailwind(task.appRoot, { checkVersions: task.checkVersions, diagnostics: task.diagnostics, platform: task.platform })
        processors.set(cacheKey, processor)
      }
      const result = await processor({ file: task.file, css: task.css, exclude: task.exclude })
      const reply = { ok: true, result }
      task.replyPort.postMessage(reply)
    } catch (error) {
      const reply = {
        ok: false,
        error: error instanceof Error ? error.stack || error.message : String(error),
      }
      task.replyPort.postMessage(reply)
    } finally {
      if (currentTask === task) {
        currentTask = undefined
      }
      task.replyPort.close()
      Atomics.store(task.signal, 0, 1)
      Atomics.notify(task.signal, 0, 1)
    }
  })
}

let sharedWorker
let activeSignal
let workerFailure

function takeWorkerFailure() {
  const err = workerFailure
  workerFailure = undefined
  return err
}

function getWorker() {
  if (sharedWorker !== undefined) return sharedWorker
  workerFailure = undefined
  const workerFile = fileURLToPath(import.meta.url)
  const worker = new Worker(workerFile, {
    workerData: { nucssTailwindWorker: true },
  })
  worker.unref()
  worker.on('error', (error) => {
    if (sharedWorker !== worker) return
    workerFailure = error instanceof Error ? error : new Error(String(error))
    sharedWorker = undefined
    if (activeSignal !== undefined) {
      Atomics.store(activeSignal, 0, 2)
      Atomics.notify(activeSignal, 0, 1)
    }
  })
  worker.on('exit', (code) => {
    if (sharedWorker !== worker) return
    sharedWorker = undefined
    if (activeSignal !== undefined && Atomics.load(activeSignal, 0) === 0) {
      if (workerFailure === undefined && code !== 0) {
        workerFailure = new Error(`Tailwind worker exited unexpectedly with code ${code}`)
      }
      Atomics.store(activeSignal, 0, 2)
      Atomics.notify(activeSignal, 0, 1)
    }
  })
  sharedWorker = worker
  return worker
}

/**
 * Runs `@nucss/tailwind/metro` synchronously from Metro's synchronous transform hook via a reusable
 * `worker_threads` worker and `Atomics.wait`.
 */
export function runTailwindSync(request, timeoutMs = 30_000) {
  const worker = getWorker()
  const signal = new Int32Array(new SharedArrayBuffer(4))
  const channel = new MessageChannel()

  const task = {
    appRoot: request.appRoot,
    file: request.file,
    css: request.css,
    exclude: request.exclude,
    tailwindModulePath: request.tailwindModulePath,
    checkVersions: request.checkVersions !== false,
    diagnostics: request.diagnostics === true,
    platform: request.platform,
    signal,
    replyPort: channel.port2,
  }

  workerFailure = undefined
  activeSignal = signal
  try {
    worker.postMessage(task, [channel.port2])
  } catch (error) {
    activeSignal = undefined
    channel.port1.close()
    if (sharedWorker === worker) {
      sharedWorker = undefined
    }
    void worker.terminate()
    throw error
  }

  const waited = Atomics.wait(signal, 0, 0, timeoutMs)
  activeSignal = undefined

  if (waited === 'timed-out') {
    channel.port1.close()
    if (sharedWorker === worker) {
      sharedWorker = undefined
    }
    void worker.terminate()
    throw new Error(
      `[@nucss/rn-lite] Tailwind preprocessing timed out after ${timeoutMs}ms for ${request.file}`,
    )
  }

  const status = Atomics.load(signal, 0)
  if (status === 3 && sharedWorker === worker) {
    sharedWorker = undefined
  }
  const err = takeWorkerFailure()
  if (status === 2 || err !== undefined) {
    channel.port1.close()
    throw new Error(
      `[@nucss/rn-lite] Tailwind worker failed for ${request.file}: ${err?.message ?? 'unknown error'}`,
      err ? { cause: err } : undefined,
    )
  }

  const received = receiveMessageOnPort(channel.port1)
  channel.port1.close()

  const reply = received?.message
  if (!reply) {
    throw new Error(`[@nucss/rn-lite] Tailwind worker returned no response for ${request.file}`)
  }
  if (!reply.ok || !reply.result) {
    throw new Error(
      `[@nucss/rn-lite] Tailwind preprocessing failed for ${request.file}:\n${reply.error ?? 'unknown error'}`,
    )
  }
  return reply.result
}

/** Terminates the reusable Tailwind worker thread (for clean test shutdown). */
export async function shutdownTailwindWorker() {
  if (sharedWorker === undefined) return
  const worker = sharedWorker
  sharedWorker = undefined
  await worker.terminate()
}
