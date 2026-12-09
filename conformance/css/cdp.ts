// Headless Chrome driven over the DevTools protocol: one browser process, many pages, each with its own viewport,
// media features (colour scheme, reduced motion, contrast) and forced element states (`:hover`, `:active`,
// `:focus`), which the `--dump-dom` driver of chrome.ts cannot set. The value checks (tailwind.ts) use it; the 193
// layout scenarios stay on chrome.ts.
//
// Only what those checks need of the protocol: targets, `Page.setDocumentContent`, `Runtime.evaluate`,
// `Emulation.*` and `CSS.forcePseudoState`.
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { CHROME } from './chrome'

interface Pending {
  resolve(value: unknown): void
  reject(error: Error): void
}

/** What `@media` reads in a page. */
export interface PageEnvironment {
  width: number
  height: number
  dark?: boolean
  /** Device pixels per CSS px (1 if absent): a screenshot then holds that many pixels per CSS px. */
  scale?: number
  reducedMotion?: boolean
  /** `prefers-contrast: more`. */
  moreContrast?: boolean
}

/** A state CSS selectors read that only the user's pointer or keyboard sets. */
export type ForcedState = 'hover' | 'active' | 'focus' | 'focus-within' | 'focus-visible'

export class Page {
  constructor(
    private readonly browser: Browser,
    private readonly sessionId: string,
    private readonly targetId: string,
  ) {}

  private send<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
    return this.browser.send<T>(method, params, this.sessionId)
  }

  async setEnvironment(env: PageEnvironment): Promise<void> {
    await this.send('Emulation.setDeviceMetricsOverride', { width: env.width, height: env.height, deviceScaleFactor: env.scale ?? 1, mobile: false })
    // A phone: the primary pointer is a finger (`pointer: coarse`, `hover: none`), as in the engine's environment.
    await this.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 })
    await this.send('Emulation.setEmulatedMedia', {
      features: [
        { name: 'prefers-color-scheme', value: env.dark === true ? 'dark' : 'light' },
        { name: 'prefers-reduced-motion', value: env.reducedMotion === true ? 'reduce' : 'no-preference' },
        { name: 'prefers-contrast', value: env.moreContrast === true ? 'more' : 'no-preference' },
      ],
    })
  }

  /** Replaces the page's document and waits until it is laid out. */
  async setContent(html: string): Promise<void> {
    const { frameTree } = await this.send<{ frameTree: { frame: { id: string } } }>('Page.getFrameTree')
    await this.send('Page.setDocumentContent', { frameId: frameTree.frame.id, html })
    await this.evaluate('new Promise((done) => requestAnimationFrame(() => done(true)))')
  }

  /** The value of a JavaScript expression in the page (a promise is awaited); it must be JSON. */
  async evaluate<T>(expression: string): Promise<T> {
    const answer = await this.send<{ result: { value?: T }; exceptionDetails?: { text: string; exception?: { description?: string } } }>(
      'Runtime.evaluate',
      { expression, returnByValue: true, awaitPromise: true },
    )
    if (answer.exceptionDetails !== undefined) {
      throw new Error(`the page threw: ${answer.exceptionDetails.exception?.description ?? answer.exceptionDetails.text}`)
    }
    return answer.result.value as T
  }

  /**
   * Makes the elements each selector matches behave as in its states, for selectors and computed styles; an
   * element several selectors match gets all of their states. One call for a document: asking Chrome for the
   * document again (`DOM.getDocument`) drops the states forced before (ran, Chrome 158).
   */
  async forceStates(rules: [selector: string, states: ForcedState[]][]): Promise<number> {
    await this.send('DOM.enable')
    await this.send('CSS.enable')
    const { root } = await this.send<{ root: { nodeId: number } }>('DOM.getDocument', { depth: 0 })
    const forced = new Map<number, Set<ForcedState>>()
    for (const [selector, states] of rules) {
      const { nodeIds } = await this.send<{ nodeIds: number[] }>('DOM.querySelectorAll', { nodeId: root.nodeId, selector })
      for (const nodeId of nodeIds) {
        const known = forced.get(nodeId) ?? new Set<ForcedState>()
        for (const state of states) known.add(state)
        forced.set(nodeId, known)
      }
    }
    for (const [nodeId, states] of forced) await this.send('CSS.forcePseudoState', { nodeId, forcedPseudoClasses: [...states] })
    return forced.size
  }

  /** A PNG of the page's area `clip` (CSS px), as Chrome draws it: at the page's `scale` device pixels per CSS px. */
  async screenshot(clip: { x: number; y: number; width: number; height: number }): Promise<Uint8Array> {
    const { data } = await this.send<{ data: string }>('Page.captureScreenshot', { format: 'png', clip: { ...clip, scale: 1 }, captureBeyondViewport: true })
    return Uint8Array.from(Buffer.from(data, 'base64'))
  }

  async close(): Promise<void> {
    await this.browser.send('Target.closeTarget', { targetId: this.targetId })
  }
}

export class Browser {
  private nextId = 1
  private pending = new Map<number, Pending>()

  private constructor(
    private readonly process: ReturnType<typeof Bun.spawn>,
    private readonly socket: WebSocket,
    private readonly profile: string,
  ) {
    socket.addEventListener('message', (event) => {
      const message = JSON.parse(String(event.data)) as { id?: number; result?: unknown; error?: { message: string } }
      if (message.id === undefined) return
      const waiting = this.pending.get(message.id)
      if (waiting === undefined) return
      this.pending.delete(message.id)
      if (message.error !== undefined) waiting.reject(new Error(message.error.message))
      else waiting.resolve(message.result)
    })
    socket.addEventListener('close', () => {
      for (const waiting of this.pending.values()) waiting.reject(new Error('Chrome closed the connection'))
      this.pending.clear()
    })
  }

  static async launch(): Promise<Browser> {
    const profile = mkdtempSync(join(tmpdir(), 'nuc-chrome-'))
    const process = Bun.spawn(
      [
        CHROME,
        '--headless=new',
        '--disable-gpu',
        '--no-first-run',
        '--no-default-browser-check',
        '--disable-extensions',
        '--use-mock-keychain',
        '--hide-scrollbars',
        '--force-device-scale-factor=1',
        `--user-data-dir=${profile}`,
        '--remote-debugging-port=0',
        'about:blank',
      ],
      { stdout: 'ignore', stderr: 'pipe' },
    )
    // Chrome prints the address it listens on to stderr.
    const reader = (process.stderr as ReadableStream<Uint8Array>).getReader()
    const decoder = new TextDecoder()
    let printed = ''
    let url: string | undefined
    const deadline = Date.now() + 30_000
    while (url === undefined && Date.now() < deadline) {
      const { value, done } = await reader.read()
      if (done) break
      printed += decoder.decode(value)
      url = printed.match(/DevTools listening on (ws:\/\/\S+)/)?.[1]
    }
    reader.releaseLock()
    if (url === undefined) {
      process.kill()
      rmSync(profile, { recursive: true, force: true })
      throw new Error(`Chrome did not say where its DevTools listen: ${printed.slice(0, 400)}`)
    }
    const socket = new WebSocket(url)
    await new Promise<void>((opened, failed) => {
      socket.addEventListener('open', () => opened())
      socket.addEventListener('error', () => failed(new Error(`can't connect to Chrome's DevTools at ${url}`)))
    })
    return new Browser(process, socket, profile)
  }

  send<T>(method: string, params: Record<string, unknown> = {}, sessionId?: string): Promise<T> {
    const id = this.nextId++
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, { resolve: (value) => resolve(value as T), reject })
      this.socket.send(JSON.stringify({ id, method, params, ...(sessionId === undefined ? {} : { sessionId }) }))
    })
  }

  async version(): Promise<string> {
    const { product } = await this.send<{ product: string }>('Browser.getVersion')
    return product
  }

  async newPage(env: PageEnvironment): Promise<Page> {
    const { targetId } = await this.send<{ targetId: string }>('Target.createTarget', { url: 'about:blank' })
    const { sessionId } = await this.send<{ sessionId: string }>('Target.attachToTarget', { targetId, flatten: true })
    const page = new Page(this, sessionId, targetId)
    await this.send('Page.enable', {}, sessionId)
    await page.setEnvironment(env)
    return page
  }

  async close(): Promise<void> {
    await this.send('Browser.close').catch(() => {})
    this.socket.close()
    await this.process.exited
    rmSync(this.profile, { recursive: true, force: true })
  }
}
