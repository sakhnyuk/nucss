#!/usr/bin/env bun
// Writes nuc-bench's fixtures (conformance/bench/fixtures/*.json): every scenario of the harnesses recorded as the
// calls its harness makes (lib/record.ts), with what each node's frame is expected to be and where that comes from.
//
//   bun conformance/bench/export.ts            record everything again (needs Chrome, conformance/build-providers.sh
//                                              and `cargo build -p nuc-css`); a minute or two
//   bun conformance/bench/export.ts --check    only say whether the fixtures are older than their scenarios (exit 1)
//
// Groups (one file each):
// - chrome: the Chrome harness's scenarios (css/scenarios) through css/engine.ts, expected from headless Chrome;
// - cards: the list of cards with classes (cards.ts), with bench.ts's sheet (expected from Chrome) and with the
//   bench app's gallery stylesheet (expected: the engine's own frames at export, a regression check);
// - m1: the M1 scenarios (scenarios/) and the cards with the `layout` prop through run.ts, expected from Yoga;
// - tailwind: the Tailwind classes the gallery's Tailwind page uses, through css/tailwind.ts (its batches, one
//   per utility family), expected from Chrome: frames, and paint values in css/values.ts's form.
// Each check also keeps the engine's own value at export ("golden"): a frame that differed from its expectation at
// export is a known difference, and nuc-bench says whether it is still the same, changed, or fixed.
import { createHash } from 'node:crypto'
import { mkdirSync, readdirSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { parseArgs } from 'node:util'

process.env.NUC_RECORD ||= '1'
const { values } = parseArgs({ options: { check: { type: 'boolean', default: false }, jobs: { type: 'string', default: '6' } } })

const HERE = import.meta.dir
const ROOT = resolve(HERE, '../..')
const FIXTURES = resolve(HERE, 'fixtures')
const BUILD = resolve(HERE, 'build')
const CARDS = 1000

const { beginRecording, endRecording } = await import('../lib/record')
type Recording = import('../lib/record').Recording
type Op = import('../lib/record').Op
const { allScenarios: cssScenarios } = await import('../css/scenarios')
const { allScenarios: m1Scenarios } = await import('../scenarios')
const { BENCH_CLASSES, EXAMPLE_CLASSES, cardsCss, cardsProps } = await import('./cards')
type CssScenario = import('../css/types').CssScenario
type Frame = [number, number, number, number]

// ---- What the fixtures are made of ----

/**
 * One frame to check: `node`'s frame (plus `offset`'s x and y: a scroll view's child, as Chrome reports it). Written
 * as an array (see `packCheck`).
 */
interface Check {
  label: string
  node: number
  offset?: number
  expect?: Frame
  golden: Frame
}
/** A change nuc-bench times: `do`, solve; then `undo`, solve (not timed). Node arguments are node ids. */
interface Named {
  do: Op[]
  undo: Op[]
}
interface Fixture {
  name: string
  group: string
  /** Where `expect` comes from. */
  source: 'chrome' | 'yoga' | 'golden'
  tolerance: number
  viewport: [number, number]
  /** Hash of the scenario's definition: a fixture older than its scenario is stale. */
  hash: string
  /** Stylesheets as CSS text; `nuc_set_stylesheet` ops name one by index (nuc-bench compiles it). */
  sheets: string[]
  /** The calls, each `[name index into the file's names, ...arguments]`, the recording's teardown left out. */
  ops: Op[]
  /** One list per layout pass (each NLApplyLayout), in order: `packCheck`'s arrays. */
  checks: PackedCheck[][]
  named: Record<string, Named>
  /** Paint values to check (tailwind): `[label, node, text, expected values (Chrome) | null, the engine's at export]`. */
  values?: [string, number, boolean, unknown, unknown][]
  /** Tailwind classes the scenario tries. */
  classes?: string[]
  error?: string
}

/**
 * A check as `[label, node, offset (-1: none), golden x, y, w, h, ...expect]`: no expect: no expectation; `"="`:
 * the expectation equals the golden frame; else its four numbers.
 */
type PackedCheck = (string | number)[]
const packCheck = (c: Check): PackedCheck => {
  const head: PackedCheck = [c.label, c.node, c.offset ?? -1, ...c.golden]
  if (c.expect === undefined) return head
  return c.expect.every((v, i) => Object.is(v, c.golden[i])) ? [...head, '='] : [...head, ...c.expect]
}

/** Op names of a file: an op is written with its name's index. */
const NAMES: string[] = []
const packOp = (op: Op): Op => {
  let i = NAMES.indexOf(op[0])
  if (i < 0) i = NAMES.push(op[0]) - 1
  return [i as unknown as string, ...op.slice(1)]
}

const hash = (v: unknown) => createHash('sha1').update(JSON.stringify(v)).digest('hex').slice(0, 16)
const { flatten: flattenCss } = await import('../css/types')
/** A CSS scenario's hash with its ids filled in (the harness fills them in place on first use). */
const hashCss = (sc: CssScenario) => {
  const c = structuredClone(sc)
  flattenCss(c.root)
  return hash(c)
}
const exampleCss = () => {
  // The gallery's stylesheet in import order (bench/src/gallery/CssDemoScreen.tsx), without tailwind.css, which needs
  // Tailwind's own compiler in front of ours (the bundler plugin does that in the app).
  const files = [resolve(ROOT, 'packages/nitro-ui/base.css')].concat(
    readdirSync(resolve(ROOT, 'bench/src/gallery/css'))
      .filter((f) => f.endsWith('.css'))
      .sort()
      .map((f) => resolve(ROOT, 'bench/src/gallery/css', f)),
  )
  return files.map((f) => readFileSync(f, 'utf8')).join('\n')
}
const cssGroup = (): { group: string; scenario: CssScenario; source: Fixture['source']; classes?: typeof BENCH_CLASSES }[] => [
  ...cssScenarios.map((scenario) => ({ group: 'chrome', scenario, source: 'chrome' as const })),
  { group: 'cards', scenario: cardsCss(CARDS), source: 'chrome', classes: BENCH_CLASSES },
  { group: 'cards', scenario: cardsCss(CARDS, `cards-example/${CARDS}`, exampleCss(), EXAMPLE_CLASSES), source: 'golden', classes: EXAMPLE_CLASSES },
]
const m1Group = () => [...m1Scenarios, cardsProps(CARDS)]
const TAILWIND_PAGE = resolve(ROOT, 'bench/src/gallery/pages/TailwindPage.tsx')

// ---- --check ----

function expectedHashes(): Record<string, string> {
  const out: Record<string, string> = {}
  for (const { scenario } of cssGroup()) out[scenario.name] = hashCss(scenario)
  for (const s of m1Group()) out[s.name] = hash(s)
  return out
}

if (values.check) {
  const want = expectedHashes()
  const have: Record<string, string> = {}
  for (const f of ['chrome', 'cards', 'm1']) {
    const file = resolve(FIXTURES, `${f}.json`)
    try {
      for (const s of (JSON.parse(readFileSync(file, 'utf8')) as { scenarios: Fixture[] }).scenarios) have[s.name] = s.hash
    } catch {
      console.error(`nuc-bench: no fixture ${file}; run bun conformance/bench/export.ts`)
      process.exit(1)
    }
  }
  // The Tailwind batches have no scenario object here (tailwind.ts makes them): their hash is the page's classes.
  const page = hash(readFileSync(TAILWIND_PAGE, 'utf8'))
  try {
    const tw = JSON.parse(readFileSync(resolve(FIXTURES, 'tailwind.json'), 'utf8')) as { page: string }
    if (tw.page !== page) {
      console.error('nuc-bench: fixtures/tailwind.json is older than bench/src/gallery/pages/TailwindPage.tsx; run bun conformance/bench/export.ts')
      process.exit(1)
    }
  } catch {
    console.error('nuc-bench: no fixture tailwind.json; run bun conformance/bench/export.ts')
    process.exit(1)
  }
  const stale = Object.keys(want).filter((n) => have[n] !== want[n])
  const gone = Object.keys(have).filter((n) => !(n in want))
  if (stale.length + gone.length > 0) {
    console.error(`nuc-bench: fixtures are older than their scenarios (${[...stale, ...gone].slice(0, 5).join(', ')}${stale.length + gone.length > 5 ? ', …' : ''}); run bun conformance/bench/export.ts`)
    process.exit(1)
  }
  process.exit(0)
}

// ---- Recording helpers ----

/** Node ids by label. */
const byLabel = (r: Recording) => new Map(Object.entries(r.labels).map(([id, label]) => [label, Number(id)]))

/** The ops nuc-bench replays: reads and deliveries left out (it reads what it checks itself), stylesheets by index. */
function replayOps(r: Recording, sheets: string[], sheetOf: (base64: string) => string): Op[] {
  const out: Op[] = []
  // The teardown (trailing NLDestroy calls): nuc-bench destroys a replayed tree itself.
  let end = r.ops.length
  while (end > 0 && r.ops[end - 1][0] === 'NLDestroy') end--
  for (const op of r.ops.slice(0, end)) {
    const name = op[0]
    if (name === 'NLGetFrame' || name === 'NLGetInsets' || name === 'delivered') continue
    if (name === 'nuc_set_stylesheet') {
      const css = sheetOf(op[1] as string)
      let i = sheets.indexOf(css)
      if (i < 0) i = sheets.push(css) - 1
      out.push(['nuc_set_stylesheet', i])
      continue
    }
    out.push(op)
  }
  return out
}

/** Named changes of the cards (bench.ts's): ops with node ids resolved through the labels. */
function cardChanges(labels: Map<string, number>, classes: typeof BENCH_CLASSES | undefined): Record<string, Named> {
  const id = (l: string) => {
    const n = labels.get(l)
    if (n === undefined) throw new Error(`no node ${l}`)
    return n
  }
  const named: Record<string, Named> = {
    'one leaf size': { do: [['NLSetWidth', id('avatar0'), 48, 0]], undo: [['NLSetWidth', id('avatar0'), 44, 0]] },
  }
  if (classes !== undefined) {
    const example = classes === EXAMPLE_CLASSES
    named['class of one card'] = {
      do: [['nuc_node_set_class_name', id('card0'), example ? 'bn-card bump' : 'card selected']],
      undo: [['nuc_node_set_class_name', id('card0'), classes.card]],
    }
    named['theme class on the list'] = {
      do: [['nuc_node_set_class_name', id('list'), example ? 'bn-list padded' : 'list roomy']],
      undo: [['nuc_node_set_class_name', id('list'), classes.list]],
    }
    named['class of one text'] = {
      do: [['nuc_node_set_class_name', id('title0'), `${classes.title} ${example ? 'bump' : 'selected'}`]],
      undo: [['nuc_node_set_class_name', id('title0'), classes.title]],
    }
    // A finger down on a card (NUCStatePressed). No rule names the card's `:active`; bench.ts's sheet reads `:active`
    // nowhere, the example's does elsewhere (`.st-group:active .st-meter`, 08-states.css).
    named['press one card'] = { do: [['nuc_node_set_states', id('card0'), 1]], undo: [['nuc_node_set_states', id('card0'), 0]] }
  }
  return named
}

// ---- chrome and cards: css/engine.ts and Chrome ----

async function exportCss(): Promise<Record<string, Fixture[]>> {
  const { runChrome } = await import('../css/chrome')
  const { openEngine, NUC_CSS } = await import('../css/engine')
  const { flatten, DEFAULT_VIEWPORT } = await import('../css/types')
  const items = cssGroup()
  const compileDir = resolve(BUILD, 'css')
  mkdirSync(compileDir, { recursive: true })
  const chromeWanted = items.filter((i) => i.source === 'chrome').map((i) => i.scenario)
  console.error(`chrome: ${chromeWanted.length} scenarios in headless Chrome…`)
  const chrome = await runChrome(chromeWanted, resolve(BUILD, 'chrome'), Number(values.jobs))
  const engine = await openEngine()
  const out: Record<string, Fixture[]> = { chrome: [], cards: [] }
  for (const { group, scenario: sc, source, classes } of items) {
    const slug = sc.name.replace(/[^a-z0-9]+/gi, '_')
    const cssPath = resolve(compileDir, `${slug}.css`)
    const binPath = resolve(compileDir, `${slug}.bin`)
    await Bun.write(cssPath, sc.css)
    const compile = Bun.spawnSync([NUC_CSS, cssPath, '-o', binPath], { stderr: 'pipe', stdout: 'pipe' })
    const vp = sc.viewport ?? DEFAULT_VIEWPORT
    const base = { name: sc.name, group, source, tolerance: 0.05, viewport: [vp.width, vp.height] as [number, number], hash: hashCss(sc) }
    if (compile.exitCode !== 0) {
      out[group].push({ ...base, sheets: [], ops: [], checks: [], named: {}, error: `does not compile: ${compile.stderr.toString().trim().split('\n')[0]}` })
      continue
    }
    const bytes = new Uint8Array(await Bun.file(binPath).arrayBuffer())
    beginRecording()
    engine.load(bytes)
    engine.setEnvironment({ width: vp.width, height: vp.height })
    const { frames } = engine.layout(sc.root, vp.width, vp.height, sc.text)
    const rec = endRecording()
    const labels = byLabel(rec)
    const c = chrome[sc.name]
    const checks: Check[] = []
    const flat = flatten(sc.root)
    for (const n of flat) {
      const node = labels.get(n.id)!
      const scrollParent = flat.find((p) => p.id === n.parent)?.scroll ? n.parent! : undefined
      const check: Check = { label: n.id, node, golden: frames[n.id] }
      if (scrollParent !== undefined) check.offset = labels.get(`${scrollParent}:content`)
      // A `display: contents` element has no box in Chrome (`CNode.noFrame`): the engine's frame is checked against
      // its own at export only.
      if (source === 'chrome' && n.noFrame !== true && c?.frames?.[n.id] !== undefined) check.expect = c.frames[n.id]
      checks.push(check)
      if (n.scroll) {
        const content = labels.get(`${n.id}:content`)!
        const sc2: Check = { label: `${n.id}:scroll`, node: content, golden: frames[`${n.id}:scroll`] }
        if (source === 'chrome' && c?.frames?.[`${n.id}:scroll`] !== undefined) sc2.expect = c.frames[`${n.id}:scroll`]
        checks.push(sc2)
      }
    }
    const sheets: string[] = []
    out[group].push({
      ...base,
      sheets,
      ops: replayOps(rec, sheets, () => sc.css),
      checks: [checks.map(packCheck)],
      named: group === 'cards' ? cardChanges(labels, classes) : {},
      ...(source === 'chrome' && !c?.frames ? { error: `Chrome: ${c?.error ?? 'no result'}` } : {}),
    })
  }
  return out
}

// ---- m1: run.ts with our provider and Yoga's ----

async function exportM1(): Promise<Fixture[]> {
  const run = (dylib: string) => {
    const p = Bun.spawnSync(['bun', resolve(HERE, 'record-m1.ts'), dylib, '--cards', String(CARDS)], {
      stdout: 'pipe',
      stderr: 'pipe',
      env: { ...process.env, NUC_RECORD: '1' },
    })
    if (p.exitCode !== 0) throw new Error(`record-m1 ${dylib}: ${p.stderr.toString()}`)
    return JSON.parse(p.stdout.toString()) as {
      results: Record<string, { recording: Recording; result: import('../lib/types').ScenarioResult }>
    }
  }
  console.error('m1: recording with nucss and Yoga…')
  const ours = run(resolve(ROOT, 'conformance/build/libprovider-css.dylib'))
  const yoga = run(resolve(ROOT, 'conformance/build/libprovider-yoga.dylib'))
  const out: Fixture[] = []
  for (const s of m1Group()) {
    const { recording: rec, result } = ours.results[s.name]
    const expected = yoga.results[s.name].result
    const labels = byLabel(rec)
    const checks: Check[][] = result.passes.map((pass, k) =>
      Object.entries(pass.nodes).map(([id, state]) => {
        const check: Check = { label: id, node: labels.get(id)!, golden: state.frame as Frame }
        const e = expected.passes[k]?.nodes[id]?.frame
        if (e) check.expect = e as Frame
        return check
      }),
    )
    const named: Record<string, Named> = s.group === 'cards' ? cardChanges(labels, undefined) : {}
    out.push({
      name: s.name,
      group: 'm1',
      source: 'yoga',
      tolerance: 0.001,
      viewport: [s.viewport.width, s.viewport.height],
      hash: hash(s),
      sheets: [],
      ops: replayOps(rec, [], () => ''),
      checks: checks.map((pass) => pass.map(packCheck)),
      named,
      ...(result.error ? { error: result.error } : {}),
    })
  }
  return out
}

// ---- tailwind: css/tailwind.ts on the example's Tailwind page ----

async function exportTailwind(): Promise<Fixture[]> {
  console.error('tailwind: the classes of bench/src/gallery/pages/TailwindPage.tsx through css/tailwind.ts…')
  const file = resolve(BUILD, 'tailwind-record.json')
  const p = Bun.spawnSync(['bun', resolve(HERE, '../css/tailwind.ts'), '--used-in', TAILWIND_PAGE, '--record', file], {
    cwd: resolve(HERE, '../css'),
    stdout: 'pipe',
    stderr: 'pipe',
    env: { ...process.env, NUC_RECORD: '1' },
  })
  if (p.exitCode !== 0) throw new Error(`tailwind.ts: ${p.stderr.toString()}`)
  type Frame4 = [number, number, number, number]
  const data = JSON.parse(readFileSync(file, 'utf8')) as {
    batches: {
      classes: string[]
      css: string
      recording: Recording
      nodes: { label: string; text: boolean; chrome: { frame: Frame4; values: unknown }; engine: { frame: Frame4; values: unknown } }[]
    }[]
  }
  return data.batches.map((b, i) => {
    const labels = byLabel(b.recording)
    // A pass per laid-out case, in the order the nodes were recorded (`<environment>:<case>/<node>`).
    const passes: string[] = []
    const checks: Check[][] = []
    const values: NonNullable<Fixture['values']> = []
    for (const n of b.nodes) {
      const prefix = n.label.slice(0, n.label.indexOf('/'))
      if (passes[passes.length - 1] !== prefix) {
        passes.push(prefix)
        checks.push([])
      }
      const node = labels.get(n.label)!
      // A text's frame is its measured size, the platform's business: not compared (tailwind.ts).
      const check: Check = { label: n.label, node, golden: n.engine.frame }
      if (!n.text && n.chrome.frame !== undefined) check.expect = n.chrome.frame
      checks[checks.length - 1].push(check)
      values.push([n.label, node, n.text, n.chrome.values ?? null, n.engine.values])
    }
    const sheets: string[] = []
    return {
      name: `tailwind/${String(i).padStart(2, '0')} ${b.classes.slice(0, 3).join(' ')}${b.classes.length > 3 ? ' …' : ''}`,
      group: 'tailwind',
      source: 'chrome',
      tolerance: 0.05,
      viewport: [0, 0],
      hash: hash(b.classes),
      sheets,
      ops: replayOps(b.recording, sheets, () => b.css),
      checks: checks.map((pass) => pass.map(packCheck)),
      named: {},
      values,
      classes: b.classes,
    }
  })
}

// ---- Write ----

const git = (args: string[]) => Bun.spawnSync(['git', '-C', ROOT, ...args]).stdout.toString().trim()
const { chromeVersion } = await import('../css/chrome')
const meta = {
  format: 1,
  repository: git(['rev-parse', 'HEAD']),
  dirty: git(['status', '--porcelain', '--', 'crates', 'vendor', 'conformance']).split('\n').filter(Boolean).length > 0,
  nitroUI: Bun.spawnSync(['git', '-C', resolve(ROOT, 'third_party/nitro-ui'), 'rev-parse', 'HEAD']).stdout.toString().trim(),
  chrome: await chromeVersion(),
  date: new Date().toISOString(),
}
mkdirSync(FIXTURES, { recursive: true })
const css = await exportCss()
const m1 = await exportM1()
const tailwind = await exportTailwind()
const extra: Record<string, object> = { tailwind: { page: hash(readFileSync(TAILWIND_PAGE, 'utf8')) } }
for (const [name, scenarios] of [['chrome', css.chrome], ['cards', css.cards], ['m1', m1], ['tailwind', tailwind]] as const) {
  const file = resolve(FIXTURES, `${name}.json`)
  NAMES.length = 0
  const packed = scenarios.map((s) => ({
    ...s,
    ops: s.ops.map(packOp),
    named: Object.fromEntries(Object.entries(s.named).map(([k, v]) => [k, { do: v.do.map(packOp), undo: v.undo.map(packOp) }])),
  }))
  await Bun.write(file, JSON.stringify({ ...meta, ...extra[name], names: NAMES, scenarios: packed }))
  console.error(`${file}: ${scenarios.length} scenarios, ${(Bun.file(file).size / 1024).toFixed(0)} KB`)
}
