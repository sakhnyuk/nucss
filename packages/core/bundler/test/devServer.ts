// NitroUI's dev server, as far as a plugin sees it, in this process: Rolldown's dev engine with the options of
// NitroUI's packages/bundler/src/dev.ts (pin 15814d51d052), and NitroUI's own HMR client applying the patches to
// this process's globals. The app's bundle is served as NitroUI serves `/app.js`: the latest output, built again if
// a hot update left it stale.
import { resolve } from 'node:path'
import { appPlugins } from 'nitro-ui-bundler/internal'
import type { BundleError } from 'rolldown'
import { dev, type DevEngine } from 'rolldown/experimental'
import { plugin, stub, type App } from './app'

export interface Patch {
  type: 'Patch'
  code: string
  changedIds: string[]
  filename: string
}
export type Event = Patch | { type: 'Noop' } | { type: 'FullReload' } | { type: 'Error'; error: BundleError }

declare global {
  var __sheets: number[][]
  var __runs: number
  /** What the stub of the painters' face registry recorded (stubEngine.ts). */
  var __fonts: import('./app').FontCall[]
}

/** How long a test waits for something it knows must come, in ms: a slow machine's time, not a quiet spell. */
export const WAIT = 20000

export class DevServer {
  private events: Event[] = []
  private waiting: ((event: Event) => void)[] = []
  private output: string | BundleError = ''
  private apply: ((patch: Patch) => boolean) | undefined
  /** What would have ended NitroUI's dev server. */
  fatal: Error | undefined

  private constructor(private engine: DevEngine) {}

  /** `entries`: the app's `bundler.plugins`, for a package that wraps the plugin (@nucss/tailwind's tests). */
  static async start(made: App, clientId = 'test-client', entries: string[] = [plugin, stub]): Promise<DevServer> {
    let server: DevServer | undefined
    const pending: (() => void)[] = []
    const engine = await dev({
      input: made.entry,
      plugins: [appPlugins({ root: made.root, entries }, 'ios', 'development')],
      platform: 'neutral',
      resolve: { conditionNames: ['nitro-ui'], mainFields: ['module', 'main'] },
      transform: { define: { __DEV__: 'true', 'process.env.NODE_ENV': '"development"' } },
      preserveEntrySignatures: false,
      experimental: { devMode: { implement: '', lazy: false } },
    }, { file: 'app.js', sourcemap: 'hidden', format: 'esm', codeSplitting: false }, {
      watch: { skipWrite: true },
      onOutput(result) {
        const record = () => {
          if (result instanceof Error) server!.output = result
          else {
            const chunk = result.output[0]
            // NitroUI's dev server refuses a bundle without a source map.
            if (chunk.map == null) throw new Error('App bundle has no source map.')
            server!.output = chunk.code
          }
        }
        if (server === undefined) pending.push(record)
        else record()
      },
      onHmrUpdates(result) {
        if (result instanceof Error) return server?.push({ type: 'Error', error: result })
        for (const { clientId: id, update } of result.updates) {
          if (id !== clientId) continue
          if (update.type === 'Patch') {
            // NitroUI's dev server throws here, and the throw ends its process.
            if (update.sourcemap == null) server!.fatal = new Error('HMR patch has no source map.')
            server?.push({ type: 'Patch', code: update.code, changedIds: update.changedIds, filename: update.filename })
          }
          else server?.push({ type: update.type })
        }
      },
    })
    server = new DevServer(engine)
    for (const record of pending) record()
    // Rolldown rejects run() when the first build fails; the failure is in `output`, as in NitroUI.
    await engine.run().catch(() => {})
    await engine.registerClient(clientId)
    return server
  }

  private push(event: Event): void {
    if (this.fatal !== undefined) event = { type: 'Error', error: Object.assign(this.fatal, { errors: [] }) as BundleError }
    const waiter = this.waiting.shift()
    if (waiter !== undefined) waiter(event)
    else this.events.push(event)
  }

  /** The next thing the dev server would send the app; fails the test when nothing comes. */
  next(timeout = WAIT): Promise<Event> {
    const ready = this.events.shift()
    if (ready !== undefined) return Promise.resolve(ready)
    return new Promise((resolveEvent, reject) => {
      const timer = setTimeout(() => {
        this.waiting = this.waiting.filter((waiter) => waiter !== deliver)
        reject(new Error(`no hot update within ${timeout} ms`))
      }, timeout)
      const deliver = (event: Event) => {
        clearTimeout(timer)
        resolveEvent(event)
      }
      this.waiting.push(deliver)
    })
  }

  /** The next patch or error, passing over updates that change nothing. */
  async nextChange(timeout = WAIT): Promise<Patch | Extract<Event, { type: 'Error' }>> {
    for (;;) {
      const event = await this.next(timeout)
      if (event.type === 'Patch' || event.type === 'Error') return event
      if (event.type === 'FullReload') throw new Error('the dev server asked for a full reload')
    }
  }

  /**
   * Everything that arrives until nothing has for `quiet` ms, every patch applied in turn as the app applies them
   * (it reloads on a patch out of sequence).
   */
  async settle(quiet = 600): Promise<Event[]> {
    const seen: Event[] = []
    for (;;) {
      const event = await this.next(quiet).catch(() => undefined)
      if (event === undefined) return seen
      if (event.type === 'Patch' && this.apply !== undefined && !(await this.applyPatch(event))) throw new Error('the app would reload on this patch')
      seen.push(event)
    }
  }

  /**
   * Applies what arrives until `done` holds (it is given what arrived so far), however long the dev server takes to
   * notice an edit and however many rounds it takes, then `settle`s; fails after `timeout` ms. This is the wait
   * after an edit whose result the test knows: `settle` alone takes silence for the end, and on a slow or busy
   * machine the answer to an edit can come after its quiet spell.
   */
  async until(done: (seen: Event[]) => boolean, timeout = WAIT): Promise<Event[]> {
    const seen: Event[] = []
    const end = Date.now() + timeout
    while (!done(seen)) {
      const left = end - Date.now()
      if (left <= 0) throw new Error(`what the test waits for did not happen within ${timeout} ms; arrived: ${seen.map((event) => event.type).join(', ') || 'nothing'}`)
      const event = await this.next(left).catch(() => undefined)
      if (event === undefined) continue
      if (event.type === 'Patch' && this.apply !== undefined && !(await this.applyPatch(event))) throw new Error('the app would reload on this patch')
      seen.push(event)
    }
    return [...seen, ...(await this.settle())]
  }

  /** Waits until the dev server has a bundle of the app as it is (a build that failed is built again once fixed). */
  async built(timeout = WAIT): Promise<void> {
    const end = Date.now() + timeout
    while (typeof (await this.bundle()) !== 'string') {
      if (Date.now() > end) throw new Error(`no bundle within ${timeout} ms`)
      await Bun.sleep(100)
    }
  }

  /** The next patch, applied, or the next error. */
  async change(timeout = WAIT): Promise<Patch | Extract<Event, { type: 'Error' }>> {
    const event = await this.nextChange(timeout)
    if (event.type === 'Patch' && !(await this.applyPatch(event))) throw new Error('the app would reload on this patch')
    return event
  }

  /** What `/app.js` answers: the app's current bundle, or the build's error. */
  async bundle(): Promise<string | BundleError> {
    const state = await this.engine.getBundleState()
    if (state.lastErrorStage === 'Hmr') this.engine.triggerFullBuild()
    // A failed build rejects here and is in `output` already.
    await this.engine.ensureLatestBuildOutput().catch(() => {})
    return this.output
  }

  /** Starts the app in this process: its bundle evaluated with NitroUI's HMR client behind it. */
  async open(): Promise<void> {
    // NitroUI's client by path: its package exports no entry for it.
    const client: { createHMR(id: string): (patch: Patch) => boolean } = await import(resolve(import.meta.dir, '../node_modules/nitro-ui-bundler/src/client/hmr.ts'))
    const code = await this.bundle()
    if (typeof code !== 'string') throw code
    globalThis.__sheets = []
    globalThis.__fonts = []
    globalThis.__runs = 0
    this.apply = client.createHMR('test-client')
    globalThis.eval(code)
    await this.engine.notifyPayloadDelivered('app.js')
  }

  /** Applies a patch as the app would; false means the app would reload instead. */
  async applyPatch(patch: Patch): Promise<boolean> {
    if (this.apply === undefined) throw new Error('open() first')
    const applied = this.apply(patch)
    if (applied) await this.engine.notifyPayloadDelivered(patch.filename)
    return applied
  }

  async close(): Promise<void> {
    await this.engine.close()
    if (this.fatal !== undefined) throw this.fatal
  }
}
