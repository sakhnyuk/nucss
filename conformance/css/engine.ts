// The engine side: compiles each scenario's CSS with nuc-css, loads it into the CSS provider, builds the tree
// with the provider contract plus nuc_* calls, solves at the viewport and reads every node's frame (NLGetFrame,
// unrounded: nodes are created with NLCreate(0), which turns pixel snapping off). For the value checks
// (tailwind.ts) it is also the engine's painter: it keeps the paint records the engine sends for each node.
import { dlopen, JSCallback, suffix, toArrayBuffer, type Pointer } from 'bun:ffi'
import { mkdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProvider, NITRO } from '../lib/provider'
import { layoutMask } from '../../packages/nitro-ui/src/layoutMask'
import { recorded, recordLabel, recordMeasure } from '../lib/record'
import { engineHits } from './hits'
import { measureWords } from './measure'
import { enginePaint } from './paint-dump'
import {
  DEFAULT_LINE_HEIGHT,
  DEFAULT_VIEWPORT,
  DEFAULT_WORD_WIDTH,
  flatten,
  type CNode,
  type CssScenario,
  type Frame,
  type LayoutProp,
  type NodeState,
} from './types'

/** The parts of a NitroUI view NitroUI's `applyLayoutProps` touches. */
class LayoutView {
  clipsToBounds = false
  borderWidth: number | undefined
  constructor(private readonly node: number) {}
  /** View.swift: the node's address as the bits of a double. */
  get layoutNodePtr(): number {
    const bits = new ArrayBuffer(8)
    new BigUint64Array(bits)[0] = BigInt(this.node)
    return new Float64Array(bits)[0]!
  }
}

const DISPLAY = { block: 1, flex: 2, grid: 3, none: 4 } as const

export const ROOT = resolve(import.meta.dir, '../..')
export const NUC_CSS = resolve(ROOT, 'target/debug/nuc-css')
export const CSS_DYLIB = resolve(ROOT, `conformance/build/libprovider-css.${suffix}`)

export interface EngineResult {
  frames?: Record<string, Frame>
  /** The node a press lands on at each of the scenario's `hits` points (hits.ts). */
  hits?: (string | null)[]
  /** nuc-css's message when the stylesheet does not compile. */
  compileError?: string
  error?: string
}

const VIEW = 1 // NUCElementView
const TEXT = 2 // NUCElementText
const SCROLL = 3 // NUCElementScrollView
const SCROLL_CONTENT = 6 // NUCElementScrollContent
const TEXT_INPUT = 5 // NUCElementTextInput
// NUCFlag bits.
const FLAG_CONTROL = 1
const FLAG_DISABLED = 2
const FLAG_READ_ONLY = 4
const FLAG_INERT = 8

interface Words {
  words: number
  wordWidth: number
  lineHeight: number
}

/** NUCState bits of the forced states. */
const STATE_BITS: Record<NodeState, number> = { active: 1, focus: 2, hover: 16 }
/** The measured size of a text whose styles are read: any, its frame is not compared. */
const STYLED_TEXT = { words: 2, wordWidth: 30, lineHeight: 20 }

/** What `@media`, viewport units and `rem` read. */
export interface EngineEnvironment {
  width: number
  height: number
  dark?: boolean
  reducedMotion?: boolean
}

/** One buffer of paint records (crates/css-paint's wire) the engine sent for a node, in the order they came. */
export interface PaintBuffer {
  id: string
  bytes: Uint8Array
}

export interface Layout {
  frames: Record<string, Frame>
  /** Only when the session keeps paint. */
  paint: PaintBuffer[]
}

/** The engine with one stylesheet loaded at a time and trees laid out in it one after another. */
export interface EngineSession {
  /** Loads a compiled stylesheet (the bytes nuc-css or the plugin's compiler writes). */
  load(bytes: Uint8Array): void
  setEnvironment(env: EngineEnvironment): void
  /**
   * Builds the tree, solves it at `width` x `height`, reads frames (and paint), and destroys it. `label`: the prefix
   * of its nodes' names in a recording (lib/record.ts).
   */
  layout(root: CNode, width: number, height: number, text?: CssScenario['text'], label?: string): Layout
  /** The document root's classes and attributes (a scenario's `document`); none given clears them. */
  setDocument(doc?: CssScenario['document']): void
}

/**
 * Opens the engine. `paint`: register as the engine's painter and return, with each layout, the paint records of
 * its nodes; every node then has a frame owner, as a view has in an app.
 */
export async function openEngine(options: { paint?: boolean } = {}): Promise<EngineSession> {
  const texts = new Map<number, Words>()
  const provider = await loadProvider(
    CSS_DYLIB,
    () => {},
    (context, w, wm, h, hm) => {
      const t = texts.get(context)
      if (!t) throw new Error(`measure for unknown context ${context}`)
      return measureWords(t.words, t.wordWidth, t.lineHeight, w, wm, h, hm)
    },
  )
  const own = {
    NLAppendChild: { args: ['ptr', 'ptr'], returns: 'void' },
    NLSolve: { args: ['ptr', 'f32', 'f32'], returns: 'void' },
    NLApplyLayout: { args: ['ptr'], returns: 'void' },
    nuc_set_stylesheet: { args: ['ptr', 'usize'], returns: 'i32' },
    nuc_set_environment: {
      args: ['f32', 'f32', 'bool', 'f32', 'f32', 'f32', 'f32', 'f32'],
      returns: 'void',
    },
    nuc_set_reduced_motion: { args: ['bool'], returns: 'void' },
    nuc_set_painter: { args: ['ptr', 'ptr', 'ptr'], returns: 'void' },
    nuc_node_set_element: { args: ['ptr', 'u16'], returns: 'void' },
    nuc_node_set_class_name: { args: ['ptr', 'ptr', 'usize'], returns: 'void' },
    nuc_node_set_states: { args: ['ptr', 'u8'], returns: 'void' },
    nuc_node_set_flags: { args: ['ptr', 'u8'], returns: 'void' },
    nuc_node_set_attribute: { args: ['ptr', 'ptr', 'usize', 'ptr', 'usize'], returns: 'void' },
    nuc_node_set_min_content: { args: ['ptr', 'ptr', 'ptr'], returns: 'void' },
    nuc_node_set_inline_mask: { args: ['ptr', 'u64'], returns: 'void' },
    nuc_node_set_display: { args: ['ptr', 'u8'], returns: 'void' },
    nuc_document_root: { args: [], returns: 'ptr' },
  } as const
  const s = recorded(dlopen(CSS_DYLIB, own).symbols, own)
  const P = (n: number) => n as Pointer
  const { native } = provider
  // A component's `layout` prop as the app applies it: NitroUI's own setter (it reads `nitroLayout`, installed
  // first), then the package's field mask and `display`.
  provider.installNitroLayout()
  const { applyLayoutProps } = (await import(resolve(NITRO, 'packages/nitro-ui-renderer/src/LayoutPropSetters.ts'))) as {
    applyLayoutProps: (view: LayoutView, props: LayoutProp) => void
  }
  // A text leaf's min-content width: its words have no break opportunity inside, so one word.
  const minContent = new JSCallback(
    (context: Pointer) => {
      const t = texts.get(Number(context))
      if (!t) throw new Error(`min-content for unknown context ${String(context)}`)
      return t.words > 0 ? t.wordWidth : 0
    },
    { args: ['ptr'], returns: 'f32' },
  )
  // The painter: a node's owner is the context its frame callback was bound with.
  const owners = new Map<number, string>()
  let painted: PaintBuffer[] = []
  if (options.paint === true) {
    const paint = new JSCallback(
      (owner: Pointer, records: Pointer, length: number | bigint) => {
        const id = owners.get(Number(owner))
        if (id === undefined) return
        const size = Number(length)
        painted.push({ id, bytes: size === 0 ? new Uint8Array(0) : new Uint8Array(toArrayBuffer(records, 0, size)).slice() })
      },
      { args: ['ptr', 'ptr', 'usize'], returns: 'void' },
    )
    const ignore = new JSCallback(() => {}, { args: ['ptr'], returns: 'void' })
    s.nuc_set_painter(paint.ptr, ignore.ptr, ignore.ptr)
  }
  let nextContext = 1
  let docAttrs: string[] = []
  let docSet = false

  return {
    setDocument(doc) {
      // Nothing to clear and nothing to set: the document root is left alone (and not made).
      if (doc === undefined && !docSet) return
      docSet = doc !== undefined
      const root = s.nuc_document_root()
      const cls = Buffer.from(doc?.cls ?? '')
      s.nuc_node_set_class_name(root, cls, cls.length)
      for (const name of docAttrs) {
        const n = Buffer.from(name)
        s.nuc_node_set_attribute(root, n, n.length, null, 0)
      }
      docAttrs = Object.keys(doc?.attrs ?? {})
      for (const [k, v] of Object.entries(doc?.attrs ?? {})) {
        const name = Buffer.from(k)
        const value = Buffer.from(v)
        s.nuc_node_set_attribute(root, name, name.length, value.length > 0 ? value : Buffer.from([0]), value.length)
      }
    },
    load(bytes) {
      if (s.nuc_set_stylesheet(bytes, bytes.length) !== 0) throw new Error('nuc_set_stylesheet rejected the bytes')
    },
    setEnvironment(env) {
      s.nuc_set_environment(env.width, env.height, env.dark === true, 1, 0, 0, 0, 0)
      s.nuc_set_reduced_motion(env.reducedMotion === true)
    },
    layout(tree, width, height, text, label = '') {
      const nodes = flatten(tree)
      const refs = new Map<string, number>()
      // A scroll view's anonymous content node: where its children go, and the offset of their frames.
      const contents = new Map<string, number>()
      painted = []
      owners.clear()
      for (const n of nodes) {
        const ref = native.NLCreate(0)
        refs.set(n.id, ref)
        recordLabel(ref, label + n.id)
        s.nuc_node_set_element(P(ref), n.scroll ? SCROLL : n.styledText ? TEXT : n.tag === 'input' ? TEXT_INPUT : VIEW)
        if (options.paint === true) {
          const context = nextContext++
          owners.set(context, n.id)
          native.bindFrame(ref, context)
        }
        if (n.scroll) {
          const content = native.NLCreate(0)
          recordLabel(content, `${label}${n.id}:content`)
          s.nuc_node_set_element(P(content), SCROLL_CONTENT)
          s.NLAppendChild(P(ref), P(content))
          contents.set(n.id, content)
        }
        const cls = Buffer.from(n.cls)
        s.nuc_node_set_class_name(P(ref), cls, cls.length)
        if (n.layout !== undefined) {
          applyLayoutProps(new LayoutView(ref), n.layout)
          s.nuc_node_set_inline_mask(P(ref), BigInt(layoutMask(n.layout as never)))
          if (n.layout.display !== undefined) s.nuc_node_set_display(P(ref), DISPLAY[n.layout.display])
        }
        for (const [k, v] of Object.entries(n.attrs ?? {})) {
          const name = Buffer.from(k)
          const value = Buffer.from(v)
          s.nuc_node_set_attribute(P(ref), name, name.length, value.length > 0 ? value : Buffer.from([0]), value.length)
        }
        // A `<button>` is a control (a `View` given `disabled`); an input always is.
        const flags =
          (n.tag === undefined ? 0 : FLAG_CONTROL) |
          (n.disabled === true ? FLAG_DISABLED : 0) |
          (n.readOnly === true ? FLAG_READ_ONLY : 0) |
          (n.inert === true ? FLAG_INERT : 0)
        if (flags !== 0) s.nuc_node_set_flags(P(ref), flags)
        if (n.states !== undefined && n.states.length > 0) {
          s.nuc_node_set_states(P(ref), n.states.reduce((bits, state) => bits | STATE_BITS[state], 0))
        }
        if (n.words !== undefined || n.styledText) {
          const context = nextContext++
          texts.set(
            context,
            n.words === undefined
              ? STYLED_TEXT
              : { words: n.words, wordWidth: text?.wordWidth ?? DEFAULT_WORD_WIDTH, lineHeight: text?.lineHeight ?? DEFAULT_LINE_HEIGHT },
          )
          recordMeasure(context, { model: 'words', ...texts.get(context)! })
          native.bindMeasure(ref, context)
          // Its min-content width: one word (the words have no break opportunity inside).
          s.nuc_node_set_min_content(P(ref), P(context), minContent.ptr)
          native.NLMarkDirty(ref)
        }
        if (n.parent !== null) s.NLAppendChild(P(contents.get(n.parent) ?? refs.get(n.parent)!), P(ref))
      }
      const root = refs.get(nodes[0].id)!
      s.NLSolve(P(root), width, height)
      s.NLApplyLayout(P(root))
      const rtlScrollShift = new Map<string, number>()
      if (options.paint === true && contents.size > 0) {
        const scrollBuffers = painted.filter((b) => contents.has(b.id))
        if (scrollBuffers.length > 0) {
          const dumped = enginePaint(scrollBuffers)
          for (const [id, content] of contents) {
            const styles = dumped[id]
            const dir = styles?.direction
            if (typeof dir === 'object' && dir !== null && dir.keyword === 'rtl') {
              const p = native.getFrame(refs.get(id)!)
              const c = native.getFrame(content)
              const br = typeof styles['border-right-width'] === 'number' ? styles['border-right-width'] : 0
              const padW = Math.max(0, p[2] - c[0] - br)
              const overflowX = Math.max(0, c[2] - padW)
              if (overflowX > 0) rtlScrollShift.set(id, overflowX)
            }
          }
        }
      }
      const frames: Record<string, Frame> = {}
      for (const n of nodes) {
        const f = native.getFrame(refs.get(n.id)!)
        const content = n.parent === null ? undefined : contents.get(n.parent)
        if (content !== undefined) {
          // Relative to the scroll view, as Chrome reports it (the content is at its border, not scrolled).
          // In RTL with horizontal overflow, the engine shifts children right by `overflowX` into `[0 .. contentWidth]`
          // while the native scroller starts at `scrollX = overflowX` (`ScrollBox`), matching Chrome's `scrollLeft = 0`.
          const c = native.getFrame(content)
          f[0] += c[0] - (rtlScrollShift.get(n.parent!) ?? 0)
          f[1] += c[1]
        }
        frames[n.id] = f
        const own = contents.get(n.id)
        if (own !== undefined) frames[`${n.id}:scroll`] = native.getFrame(own)
      }
      const paint = painted
      painted = []
      owners.clear()
      // Leaves first, so the stylesheet of the next scenario restyles nothing of this one.
      for (const n of [...nodes].reverse()) {
        const content = contents.get(n.id)
        if (content !== undefined) native.NLDestroy(content)
        native.NLDestroy(refs.get(n.id)!)
      }
      return { frames, paint }
    },
  }
}


export async function runEngine(scenarios: CssScenario[], buildDir: string): Promise<Record<string, EngineResult>> {
  const cssDir = resolve(buildDir, 'engine')
  mkdirSync(cssDir, { recursive: true })
  // Scenarios with hit points read what the engine paints (ranks, hit modes): every node then gets a view's owner. One
  // session: the provider's measure callback is the dylib's one.
  const hasScroll = (n: CNode): boolean => n.scroll === true || (n.children?.some(hasScroll) ?? false)
  const engine = await openEngine({ paint: scenarios.some((s) => s.hits !== undefined || hasScroll(s.root)) })

  const results: Record<string, EngineResult> = {}
  for (const sc of scenarios) {
    const slug = sc.name.replace(/[^a-z0-9]+/gi, '_')
    const cssPath = resolve(cssDir, `${slug}.css`)
    const binPath = resolve(cssDir, `${slug}.bin`)
    await Bun.write(cssPath, sc.css)
    const compile = Bun.spawnSync([NUC_CSS, cssPath, '-o', binPath], { stderr: 'pipe', stdout: 'pipe' })
    if (compile.exitCode !== 0) {
      results[sc.name] = { compileError: (compile.stderr.toString() + compile.stdout.toString()).trim() }
      continue
    }
    const bytes = new Uint8Array(await Bun.file(binPath).arrayBuffer())
    const vp = sc.viewport ?? DEFAULT_VIEWPORT
    try {
      engine.load(bytes)
      engine.setEnvironment({ width: vp.width, height: vp.height })
      engine.setDocument(sc.document)
      const { frames, paint } = engine.layout(sc.root, vp.width, vp.height, sc.text)
      results[sc.name] =
        sc.hits === undefined
          ? { frames }
          : { frames, hits: engineHits(flatten(sc.root), frames, enginePaint(paint), sc.hits.map((h) => h.at)) }
    } catch (e) {
      results[sc.name] = { error: e instanceof Error ? e.message : String(e) }
    }
  }
  return results
}
