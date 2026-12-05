#!/usr/bin/env bun
// Layout speed of one NitroUI layout provider on a list of cards, through the same C contract NitroUI calls.
//
//   bun bench.ts --provider build/libprovider-yoga.dylib --mode props [--cards 100,1000] [--runs 15]
//   bun bench.ts --provider build/libprovider-css.dylib  --mode css   [--cards 100,1000] [--runs 15]
//
// `props`: every node gets NitroUI's `layout` prop through the NLSet* calls (any provider). `css`: the same tree with
// classes and a stylesheet (nucss's engine only); the leaf sizes it can't know (the avatar) still come from CSS.
// bench-all.ts runs every provider in its own process and prints the table.
//
// The tree, per card: a row (padding 12, gap 10, centered) holding a 40 x 40 avatar, a column (flex 1, gap 2) with a
// title (3 words) and a subtitle (8 words), and on every third card a 24 x 24 badge: 5–6 nodes, 2 measured texts.
// Nodes are made with NLCreate(1), as NitroUI does on iOS. No frame callbacks are bound (NitroUI's are Swift; a JS
// callback per node would measure Bun, not the provider). Text leaves get a JS measure callback: its cost is the same
// per call for every provider, so the number of calls is reported too. Times are medians of `runs` runs, in ms, and
// include the FFI calls from JS, as NitroUI's JS layer makes them.
import { dlopen, type Pointer } from 'bun:ffi'
import { mkdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { parseArgs } from 'node:util'
import { BENCH_CSS } from './bench/cards'
import { loadProvider, Mode } from './lib/provider'

const { values } = parseArgs({
  options: {
    provider: { type: 'string' },
    mode: { type: 'string', default: 'props' },
    cards: { type: 'string', default: '100,1000' },
    runs: { type: 'string', default: '15' },
  },
})
const dylib = resolve(values.provider ?? '')
const mode = values.mode as 'props' | 'css'
const cardCounts = values.cards!.split(',').map(Number)
const RUNS = Number(values.runs)
const WIDTH = 430
const HEIGHT = 932

// The cards' stylesheet, shared with nuc-bench's recordings.
const STYLESHEET = BENCH_CSS

// Text: words of 30 x 20 that wrap at the width given (as lib/text.ts, simplified).
const words = new Map<number, number>()
let measureCalls = 0
function measure(context: number, w: number, wm: Mode, h: number, hm: Mode): [number, number] {
  measureCalls++
  const n = words.get(context) ?? 1
  const natural = n * 30
  const width = wm === Mode.Exactly ? w : wm === Mode.AtMost ? Math.min(natural, w) : natural
  const perLine = Math.max(1, Math.floor((width + 0.001) / 30))
  const height = Math.ceil(n / perLine) * 20
  return [width, hm === Mode.Exactly ? h : hm === Mode.AtMost ? Math.min(height, h) : height]
}

const provider = await loadProvider(dylib, () => {}, measure)
provider.installNitroLayout()
const L = (globalThis as unknown as { nitroLayout: Record<string, any> }).nitroLayout
const N = provider.native
const P = (n: number) => n as Pointer

// nucss's own calls, for `css` mode.
type Css = {
  nuc_set_stylesheet(bytes: Uint8Array, len: number): number
  nuc_set_environment(...a: (number | boolean)[]): void
  nuc_node_set_element(n: Pointer, e: number): void
  nuc_node_set_class_name(n: Pointer, s: Uint8Array, len: number): void
}
let css: Css | undefined
if (mode === 'css') {
  css = dlopen(dylib, {
    nuc_set_stylesheet: { args: ['ptr', 'usize'], returns: 'i32' },
    nuc_set_environment: { args: ['f32', 'f32', 'bool', 'f32', 'f32', 'f32', 'f32', 'f32'], returns: 'void' },
    nuc_node_set_element: { args: ['ptr', 'u16'], returns: 'void' },
    nuc_node_set_class_name: { args: ['ptr', 'ptr', 'usize'], returns: 'void' },
  }).symbols as unknown as Css
  const dir = resolve(import.meta.dir, 'build/bench')
  mkdirSync(dir, { recursive: true })
  await Bun.write(resolve(dir, 'bench.css'), STYLESHEET)
  const nuc = resolve(import.meta.dir, '../target/debug/nuc-css')
  const r = Bun.spawnSync([nuc, resolve(dir, 'bench.css'), '-o', resolve(dir, 'bench.bin')], { stderr: 'pipe' })
  if (r.exitCode !== 0) throw new Error(r.stderr.toString())
  const bytes = new Uint8Array(await Bun.file(resolve(dir, 'bench.bin')).arrayBuffer())
  if (css.nuc_set_stylesheet(bytes, bytes.length) !== 0) throw new Error('stylesheet rejected')
  css.nuc_set_environment(WIDTH, HEIGHT, false, 1, 0, 0, 0, 0)
}

const VIEW = 1
const TEXT = 2
let nextContext = 1
const classOf = (n: number, s: string) => {
  const b = Buffer.from(s)
  css!.nuc_node_set_class_name(P(n), b, b.length)
}

function create(element: number, cls: string): number {
  const n = N.NLCreate(1)
  if (css) {
    css.nuc_node_set_element(P(n), element)
    classOf(n, cls)
  }
  return n
}

function text(cls: string, count: number): number {
  const n = create(TEXT, cls)
  const context = nextContext++
  words.set(context, count)
  N.bindMeasure(n, context)
  return n
}

type Tree = { root: number; list: number; nodes: number[]; firstAvatar: number; firstCard: number }

function build(cards: number): Tree {
  const nodes: number[] = []
  const root = N.NLCreate(1)
  nodes.push(root)
  const list = create(VIEW, 'list')
  nodes.push(list)
  if (!css) {
    L.NLSetFlexDirection(list, L.NLColumn)
    L.NLSetPadding(list, L.NLLeft, 12, L.NLPoint)
    L.NLSetPadding(list, L.NLRight, 12, L.NLPoint)
    L.NLSetPadding(list, L.NLTop, 12, L.NLPoint)
    L.NLSetPadding(list, L.NLBottom, 12, L.NLPoint)
    L.NLSetRowGap(list, 8, L.NLPoint)
  }
  L.NLAppendChild(root, list)
  let firstAvatar = 0
  let firstCard = 0
  for (let i = 0; i < cards; i++) {
    const card = create(VIEW, 'card')
    const avatar = create(VIEW, 'avatar')
    const col = create(VIEW, 'col')
    const title = text('title', 3)
    const subtitle = text('subtitle', 8)
    if (!css) {
      L.NLSetFlexDirection(card, L.NLRow)
      L.NLSetAlignItems(card, L.NLAlignCenter)
      for (const e of [L.NLLeft, L.NLRight, L.NLTop, L.NLBottom]) L.NLSetPadding(card, e, 12, L.NLPoint)
      L.NLSetColumnGap(card, 10, L.NLPoint)
      L.NLSetWidth(avatar, 40, L.NLPoint)
      L.NLSetHeight(avatar, 40, L.NLPoint)
      L.NLSetFlexShrink(avatar, 0)
      L.NLSetFlexDirection(col, L.NLColumn)
      L.NLSetFlexGrow(col, 1)
      L.NLSetFlexShrink(col, 1)
      L.NLSetRowGap(col, 2, L.NLPoint)
    }
    L.NLAppendChild(col, title)
    L.NLAppendChild(col, subtitle)
    L.NLAppendChild(card, avatar)
    L.NLAppendChild(card, col)
    nodes.push(card, avatar, col, title, subtitle)
    if (i % 3 === 0) {
      const badge = create(VIEW, 'badge')
      if (!css) {
        L.NLSetWidth(badge, 24, L.NLPoint)
        L.NLSetHeight(badge, 24, L.NLPoint)
        L.NLSetFlexShrink(badge, 0)
      }
      L.NLAppendChild(card, badge)
      nodes.push(badge)
    }
    L.NLAppendChild(list, card)
    if (i === 0) {
      firstAvatar = avatar
      firstCard = card
    }
  }
  return { root, list, nodes, firstAvatar, firstCard }
}

function destroy(t: Tree) {
  for (const n of [...t.nodes].reverse()) N.NLDestroy(n)
}

function layout(t: Tree, width = WIDTH) {
  L.NLSolve(t.root, width, HEIGHT)
  L.NLApplyLayout(t.root)
}

const time = (f: () => void) => {
  const start = Bun.nanoseconds()
  f()
  return (Bun.nanoseconds() - start) / 1e6
}
const median = (xs: number[]) => {
  const s = [...xs].sort((a, b) => a - b)
  return s[Math.floor(s.length / 2)]
}

type Row = Record<string, number>
const results: Record<string, Row> = {}
for (const cards of cardCounts) {
  const samples: Record<string, number[]> = {}
  const add = (k: string, v: number) => (samples[k] ??= []).push(v)
  let nodeCount = 0
  for (let run = 0; run < RUNS + 2; run++) {
    const warm = run < 2 // the first runs warm up the JIT and the allocator
    let t!: Tree
    const b = time(() => (t = build(cards)))
    nodeCount = t.nodes.length
    measureCalls = 0
    const first = time(() => layout(t))
    const firstMeasures = measureCalls
    const again = time(() => layout(t))
    // One leaf's size, as a `layout` prop change.
    const leaf = time(() => {
      L.NLSetWidth(t.firstAvatar, run % 2 ? 44 : 48, L.NLPoint)
      layout(t)
    })
    measureCalls = 0
    const rotate = time(() => layout(t, HEIGHT))
    const rotateMeasures = measureCalls
    layout(t)
    let cls = 0
    let theme = 0
    if (css) {
      cls = time(() => {
        classOf(t.firstCard, 'card selected')
        layout(t)
      })
      classOf(t.firstCard, 'card')
      layout(t)
      theme = time(() => {
        classOf(t.list, 'list roomy')
        layout(t)
      })
      classOf(t.list, 'list')
      layout(t)
    }
    destroy(t)
    if (warm) continue
    add('build', b)
    add('first layout', first)
    add('measure calls (first)', firstMeasures)
    add('unchanged', again)
    add('one leaf size', leaf)
    add('rotate', rotate)
    add('measure calls (rotate)', rotateMeasures)
    if (css) {
      add('class of one card', cls)
      add('theme class on the list', theme)
    }
  }
  const row: Row = { nodes: nodeCount }
  for (const [k, v] of Object.entries(samples)) row[k] = median(v)
  results[String(cards)] = row
}
console.log(JSON.stringify({ provider: dylib, mode, runs: RUNS, results }))
