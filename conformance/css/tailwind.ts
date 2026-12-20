#!/usr/bin/env bun
// Tailwind parity, by values: every class of Tailwind's own list (and an arbitrary value of every functional
// utility, and every variant) is compiled by Tailwind and then by nucss, and what compiles is laid out and
// painted twice, in headless Chrome and in nucss's engine. Compared: every element's frame, and the paint
// values (colours, borders, radii, shadows, transforms, text styles …) of Chrome's `getComputedStyle` against the
// records the engine sends a native painter. No pixels.
//
//   bun tailwind.ts [--filter <family or class substring>] [--kind utility|arbitrary|variant] [--details]
//                   [--dump <class>]     both sides as read, for one class
//                   [--out <file.md>]    also write the report there (docs/TAILWIND-PARITY.md)
//                   [--used-in <file|folder>]   only the classes Tailwind's scanner finds there
//                   [--record <file.json>]      with NUC_RECORD set: the engine's calls of every batch and both
//                                               sides' frames and values, for nuc-bench (conformance/bench/export.ts)
//
// Prints a summary and writes build/tailwind-report.json, build/tailwind-report.md and
// build/tailwind-expected.json (Chrome's side alone: every fixture with its frames and values). Needs
// target/debug/nuc-paint-dump, ../build/libprovider-css.dylib, packages/nitro-ui/bundler/nuc_css.wasm and the
// Tailwind of packages/tailwind (see README.md).
//
// A class is one of:
//   compile error   nucss refuses the CSS Tailwind writes for it
//   layout differs  a frame differs from Chrome's
//   paint differs   a paint value differs from Chrome's, or one side has a value the other has not
//   uncompared      it shows in Chrome, in a value this check has no common form for yet (filters, gradients …)
//   equal           it shows in Chrome, and every frame and compared value is the same
//   unobserved      the fixture looks the same in Chrome with and without it: nothing to compare
// and, beside that, `warning`: nucss compiled it and said it has no effect here.
import { mkdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { parseArgs } from 'node:util'
import { compile, type Diagnostic } from '../../packages/nitro-ui/bundler/compiler'
import { beginRecording, endRecording, type Recording } from '../lib/record'
import { Browser, type Page } from './cdp'
import { openEngine, ROOT, type EngineSession } from './engine'
import { enginePaint } from './paint-dump'
import { pointerOf, readBrowser, supported, type BrowserRead, type Case } from './tailwind/browser'
import { census, type Entry } from './tailwind/census'
import { FIXTURE_CSS, placements, tree, type Kind } from './tailwind/fixtures'
import { flatten, type CNode, type Frame } from './types'
import { differences, fromBrowser, fromEngine, show, type Difference } from './values'

const HERE = import.meta.dir
const BUILD = resolve(HERE, 'build')
const TOLERANCE = 0.05
/** Classes compiled and laid out together. */
const BATCH = 250

const { values: args } = parseArgs({
  options: {
    filter: { type: 'string' },
    kind: { type: 'string' },
    details: { type: 'boolean', default: false },
    dump: { type: 'string' },
    out: { type: 'string' },
    'used-in': { type: 'string' },
    record: { type: 'string' },
  },
})

/** What `--record` writes: per batch the engine's calls, and per node both sides' frame and values. */
interface RecordedNode {
  label: string
  text: boolean
  chrome: { frame: Frame; values: ReturnType<typeof fromBrowser> }
  engine: { frame: Frame; values: ReturnType<typeof fromEngine> }
}
const recorded: { classes: string[]; css: string; environments: string[]; cases: { id: string; tree: CNode }[]; recording: Recording; nodes: RecordedNode[] }[] = []

/** What `@media` reads, in both worlds. Utilities are tried in the first; variants in all, so that each condition is met in one and not in another. */
const ENVIRONMENTS = [
  { name: '800x600 light', width: 800, height: 600, dark: false, reducedMotion: false },
  { name: '1600x900 dark, reduced motion', width: 1600, height: 900, dark: true, reducedMotion: true },
  { name: '400x900 light', width: 400, height: 900, dark: false, reducedMotion: false },
]

type Status = 'compile error' | 'layout differs' | 'paint differs' | 'uncompared' | 'equal' | 'unobserved'
const WORST: Status[] = ['unobserved', 'equal', 'uncompared', 'paint differs', 'layout differs', 'compile error']

interface Result {
  cls: string
  kind: Entry['kind']
  family: string
  category: string
  status: Status
  /** nucss compiled it with a warning. */
  warning?: string
  /** The compiler's message, or the first difference. */
  detail?: string
}

// ---- Compiling a batch, and saying which class a diagnostic belongs to ----

/** The rules and at-rules around a place in CSS, innermost last (as the plugin's own messages find them). */
function enclosing(css: string, at: number): string[] {
  const preludes: string[] = []
  let closed = 0
  for (let i = at - 1; i >= 0; i--) {
    const char = css[i]
    if (char === '}') closed += 1
    else if (char === '{' && closed > 0) closed -= 1
    else if (char === '{') {
      let start = i - 1
      while (start >= 0 && css[start] !== ';' && css[start] !== '{' && css[start] !== '}') start -= 1
      preludes.unshift(css.slice(start + 1, i).trim())
      i = start + 1
    }
  }
  return preludes
}

/** The class names a selector mentions, unescaped. */
function classesIn(selector: string): string[] {
  const names: string[] = []
  for (const match of selector.matchAll(/\.((?:\\[0-9a-fA-F]{1,6} ?|\\.|[^\s.:>~+,()[\]{}#\\])+)/g)) {
    names.push(match[1].replace(/\\([0-9a-fA-F]{1,6}) ?|\\(.)/g, (_, hex: string | undefined, char: string | undefined) => (hex !== undefined ? String.fromCodePoint(Number.parseInt(hex, 16)) : char!)))
  }
  return names
}

function owner(css: string, found: Diagnostic, known: Set<string>): string | undefined {
  const at = Buffer.from(css).subarray(0, found.offset).toString().length
  // A mistake in a selector is in the prelude of its own rule, which opens after it.
  let start = at
  while (start > 0 && !';{}'.includes(css[start - 1])) start -= 1
  let end = at
  while (end < css.length && !';{}'.includes(css[end])) end += 1
  const own = css[end] === '{' ? [css.slice(start, end)] : []
  for (const prelude of [...own, ...enclosing(css, at).reverse()]) {
    const name = classesIn(prelude).find((candidate) => known.has(candidate))
    if (name !== undefined) return name
  }
  // A mistake in the condition of an at-rule (`@media (forced-colors: active)`) around a rule: the rule is inside.
  if (css[end] === '{') {
    let depth = 0
    let close = end
    for (; close < css.length; close++) {
      if (css[close] === '{') depth += 1
      else if (css[close] === '}' && --depth === 0) break
    }
    return classesIn(css.slice(end, close)).find((candidate) => known.has(candidate))
  }
  return undefined
}

interface Compiled {
  /** The stylesheet of the classes that compile, as text and as the engine's bytes. */
  css: string
  bytes: Uint8Array
  errors: Map<string, string>
  warnings: Map<string, string>
}

async function compileBatch(build: (classes: string[]) => Promise<string>, classes: string[], needs: Map<string, string[]>): Promise<Compiled> {
  const errors = new Map<string, string>()
  const warnings = new Map<string, string>()
  let left = [...classes]
  for (;;) {
    const companions = [...new Set(left.flatMap((cls) => needs.get(cls) ?? []))]
    const css = FIXTURE_CSS + (await build([...left, ...companions]))
    const result = compile([{ name: 'batch.css', css }])
    const known = new Set(left)
    if (result.ok) {
      for (const warning of result.warnings) {
        const name = owner(css, warning, known)
        if (name !== undefined && !warnings.has(name)) warnings.set(name, warning.message)
      }
      return { css, bytes: result.bytes, errors, warnings }
    }
    const failing = new Set<string>()
    for (const error of result.errors) {
      const name = owner(css, error, new Set([...known, ...companions]))
      if (name === undefined) continue
      // A companion that does not compile takes with it the classes tried with it.
      const names = known.has(name) ? [name] : left.filter((cls) => needs.get(cls)?.includes(name))
      for (const cls of names) {
        failing.add(cls)
        if (!errors.has(cls)) errors.set(cls, cls === name ? error.message : `tried with \`${name}\`, which does not compile: ${error.message}`)
      }
    }
    if (failing.size === 0) {
      // A mistake no class of the batch owns (the theme, a companion): nothing of the batch can be tried.
      const message = `not attributed to a class: ${result.errors[0]?.message ?? 'unknown'}`
      for (const name of left) errors.set(name, message)
      return { css: FIXTURE_CSS, bytes: compile([{ name: 'batch.css', css: FIXTURE_CSS }]).bytes, errors, warnings }
    }
    left = left.filter((name) => !failing.has(name))
  }
}


// ---- One class in one fixture, in one environment ----

/**
 * What Chrome says of one class in one fixture: the tree, and each node's frame and values in values.ts's form.
 * Written to build/tailwind-expected.json: what a check that reads the values elsewhere (native views in an app)
 * compares with, without a browser.
 */
interface Expected {
  cls: string
  fixture: Kind
  companions: string[]
  environment: string
  forced: boolean
  nodes: { id: string; cls: string; parent: string | null; text: boolean; states?: string[]; frame: Frame; values: ReturnType<typeof fromBrowser> }[]
}
const expected: Expected[] = []

interface Run {
  entry: Entry
  kind: Kind
  companions: string[]
  forced: boolean
}

const caseId = (index: number, forced: boolean): string => `c${index}${forced ? 'f' : ''}`
const bareId = (kind: Kind, forced: boolean): string => `bare-${kind}${forced ? '-f' : ''}`
const frameDelta = (a: Frame, b: Frame): number => Math.max(...a.map((v, i) => Math.abs(v - b[i])))

interface Verdict {
  status: Exclude<Status, 'compile error'>
  detail?: string
}

/** Whether CSS reads one of the platform stylesheet's roles (`var(--label)`, `var(--font-body)`). */
export function readsPlatformRole(css: string): boolean {
  return PLATFORM_ROLE.test(css)
}
const PLATFORM_ROLE = new RegExp(
  `var\\(--(${[
    'label', 'secondary-label', 'tertiary-label', 'quaternary-label', 'placeholder', 'link', 'accent', 'on-accent',
    'separator', 'background', 'secondary-background', 'tertiary-background', 'grouped-background',
    'secondary-grouped-background', 'fill', 'secondary-fill', 'system-[a-z]+', 'font-[a-z0-9-]+',
  ].join('|')})\\)`,
)

function judge(id: string, bare: string, root: CNode, browser: BrowserRead, engineFrames: Record<string, Frame>, paint: ReturnType<typeof enginePaint>): Verdict {
  let layout: string | undefined
  const paintDifferences: (Difference & { node: string })[] = []
  let observed = false
  for (const node of flatten(root)) {
    const key = `${id}/${node.id}`
    const expected = browser.nodes[key]
    const bareNode = browser.nodes[`${bare}/${node.id}`]
    if (expected === undefined || bareNode === undefined) return { status: 'layout differs', detail: `the page has no element ${key}` }
    // A `display: contents` element has no box in Chrome; the engine's view of it spans its parent's box.
    if (!node.styledText && expected.style.display !== 'contents') {
      const [c, e] = [browser.frames[key], engineFrames[key]]
      if (layout === undefined && !(frameDelta(c, e) <= TOLERANCE)) layout = `${node.cls}: Chrome [${c.map((n) => Math.round(n * 100) / 100).join(' ')}], engine [${e.map((n) => Math.round(n * 100) / 100).join(' ')}]`
      if (frameDelta(c, browser.frames[`${bare}/${node.id}`]) > TOLERANCE) observed = true
    }
    const values = fromBrowser(expected)
    if (JSON.stringify(values) !== JSON.stringify(fromBrowser(bareNode))) observed = true
    const size = { width: engineFrames[key]?.[2] ?? 0, height: engineFrames[key]?.[3] ?? 0 }
    for (const difference of differences(values, fromEngine(paint[key] ?? {}, node.styledText === true, size))) paintDifferences.push({ ...difference, node: node.cls })
  }
  if (layout !== undefined) return { status: 'layout differs', detail: layout }
  const differing = paintDifferences.find((d) => d.verdict === 'differs')
  if (differing !== undefined) {
    return { status: 'paint differs', detail: `${differing.property} of ${differing.node}: Chrome ${show(differing.expected)}, engine ${show(differing.actual)}` }
  }
  if (!observed) return { status: 'unobserved' }
  const uncompared = paintDifferences[0]
  if (uncompared !== undefined) return { status: 'uncompared', detail: `${uncompared.property}: Chrome ${show(uncompared.expected)}` }
  return { status: 'equal' }
}

async function runBatch(entries: Entry[], build: (classes: string[]) => Promise<string>, page: Page, engine: EngineSession, fixtureProblems: Set<string>): Promise<Result[]> {
  const runs: Run[] = []
  for (const entry of entries) {
    for (const placement of placements(entry)) {
      for (const forced of entry.kind === 'variant' ? [false, true] : [false]) runs.push({ entry, kind: placement.kind, companions: placement.companions, forced })
    }
  }
  const needs = new Map<string, string[]>()
  for (const run of runs) needs.set(run.entry.cls, [...new Set([...(needs.get(run.entry.cls) ?? []), ...run.companions])])
  const compiled = await compileBatch(build, entries.map((entry) => entry.cls), needs)
  const results = new Map<string, Result>()
  const settle = (entry: Entry, status: Status, detail?: string): void => {
    const known = results.get(entry.cls)
    if (known !== undefined && WORST.indexOf(known.status) >= WORST.indexOf(status)) return
    results.set(entry.cls, { cls: entry.cls, kind: entry.kind, family: entry.family, category: entry.category, status, detail, warning: compiled.warnings.get(entry.cls) })
  }
  for (const entry of entries) {
    const error = compiled.errors.get(entry.cls)
    if (error !== undefined) settle(entry, 'compile error', error)
  }
  const live = runs.filter((run) => !compiled.errors.has(run.entry.cls))
  if (live.length === 0) return [...results.values()]

  const cases: (Case & { run?: Run; bare: string })[] = live.map((run, i) => ({
    id: caseId(i, run.forced),
    run,
    bare: bareId(run.kind, run.forced),
    tree: tree(run.kind, [run.entry.cls, ...run.companions].join(' '), run.forced),
  }))
  // The bare fixtures: what a class is compared with to see whether it shows at all. A companion is part of the
  // bare fixture: `ring-red-500` is observed against `ring-2` alone.
  const bares = new Map<string, Case & { bare: string }>()
  for (const c of cases) {
    const key = `${c.bare}${c.run!.companions.length > 0 ? `-${c.run!.companions.join('-')}` : ''}`
    c.bare = key
    if (!bares.has(key)) bares.set(key, { id: key, bare: key, tree: tree(c.run!.kind, c.run!.companions.join(' '), c.run!.forced) })
  }
  const all = [...cases, ...bares.values()]
  const environments = entries.some((entry) => entry.kind === 'variant') ? ENVIRONMENTS : ENVIRONMENTS.slice(0, 1)
  const recording = args.record !== undefined
  const recordedNodes: RecordedNode[] = []
  if (recording) beginRecording()
  engine.load(compiled.bytes)
  for (const [envIndex, env] of environments.entries()) {
    await page.setEnvironment(env)
    const browser = await readBrowser(page, compiled.css, all)
    engine.setEnvironment(env)
    const engineFrames: Record<string, Frame> = {}
    const buffers: { id: string; bytes: Uint8Array }[] = []
    for (const c of all) {
      const laid = engine.layout(c.tree, env.width, env.height, undefined, `${envIndex}:${c.id}/`)
      for (const [id, frame] of Object.entries(laid.frames)) engineFrames[`${c.id}/${id}`] = frame
      for (const buffer of laid.paint) buffers.push({ id: `${c.id}/${buffer.id}`, bytes: buffer.bytes })
    }
    const paint = enginePaint(buffers)
    if (recording) {
      for (const c of all) {
        for (const node of flatten(c.tree)) {
          const key = `${c.id}/${node.id}`
          const frame = engineFrames[key]
          recordedNodes.push({
            label: `${envIndex}:${key}`,
            text: node.styledText === true,
            chrome: { frame: browser.frames[key], values: fromBrowser(browser.nodes[key]) },
            engine: { frame, values: fromEngine(paint[key] ?? {}, node.styledText === true, { width: frame?.[2] ?? 0, height: frame?.[3] ?? 0 }) },
          })
        }
      }
    }
    // The fixtures themselves must be the same in both worlds, or nothing tried in them means anything.
    for (const bare of bares.values()) {
      const verdict = judge(bare.id, bare.id, bare.tree, browser, engineFrames, paint)
      if (verdict.status === 'layout differs' || verdict.status === 'paint differs') fixtureProblems.add(`${bare.id} (${env.name}): ${verdict.detail}`)
    }
    for (const c of cases) {
      if (args.dump !== undefined && c.run!.entry.cls === args.dump) {
        // Both sides as they were read, for one class: what a difference in the report came from.
        console.log(`--- ${args.dump} [${c.run!.kind}${c.run!.forced ? ', forced' : ''}, ${env.name}]`)
        for (const node of flatten(c.tree)) {
          const key = `${c.id}/${node.id}`
          const style = Object.fromEntries(Object.entries(browser.nodes[key].style).filter(([name, value]) => value !== browser.nodes[`${c.bare}/${node.id}`]?.style[name]))
          console.log(`${node.id} .${node.cls}\n  Chrome frame ${JSON.stringify(browser.frames[key])} changed styles ${JSON.stringify(style)}\n  engine frame ${JSON.stringify(engineFrames[key])} paint ${JSON.stringify(paint[key] ?? {})}`)
        }
      }
      expected.push({
        cls: c.run!.entry.cls,
        fixture: c.run!.kind,
        companions: c.run!.companions,
        environment: env.name,
        forced: c.run!.forced,
        nodes: flatten(c.tree).map((node) => ({
          id: node.id,
          cls: node.cls,
          parent: node.parent,
          text: node.styledText === true,
          states: node.states,
          frame: browser.frames[`${c.id}/${node.id}`],
          values: fromBrowser(browser.nodes[`${c.id}/${node.id}`]),
        })),
      })
      const judged = judge(c.id, c.bare, c.tree, browser, engineFrames, paint)
      // A platform role (`text-label`, `bg-accent`: @nucss/tailwind's theme, docs/JS-VALUES.md) is the platform's
      // color; Chrome has no such variable. Its paint is not compared, whatever Chrome shows.
      const verdict: Verdict =
        judged.status === 'paint differs' && readsPlatformRole(c.run!.entry.css)
          ? { status: 'uncompared', detail: `a platform role, the platform's color (${judged.detail})` }
          : judged
      const where = [c.run!.kind, environments.length > 1 ? env.name : '', c.run!.forced ? 'hovered, pressed, focused' : ''].filter((part) => part !== '').join(', ')
      settle(c.run!.entry, verdict.status, verdict.detail === undefined ? undefined : `[${where}] ${verdict.detail}`)
    }
  }
  if (recording) {
    recorded.push({
      classes: entries.map((entry) => entry.cls),
      css: compiled.css,
      environments: environments.map((env) => env.name),
      cases: all.map((c) => ({ id: c.id, tree: c.tree })),
      recording: endRecording(),
      nodes: recordedNodes,
    })
  }
  return [...results.values()]
}

// ---- The run ----

mkdirSync(BUILD, { recursive: true })
const started = performance.now()
const tailwind = await census()
const browser = await Browser.launch()
const chrome = await browser.version()
const page = await browser.newPage(ENVIRONMENTS[0])
const pointer = await pointerOf(page)

// An arbitrary value Chrome does not take for the property is a typo, not a utility: it is not part of the check.
const arbitrary = tailwind.entries.filter((entry) => entry.kind === 'arbitrary')
const declarations: { entry: Entry; property: string; value: string }[] = []
for (const entry of arbitrary) {
  for (const line of entry.css.split('\n')) {
    const declaration = /^\s*([a-z-]+)\s*:\s*(.*);\s*$/.exec(line)
    if (declaration !== null && !declaration[1].startsWith('--')) declarations.push({ entry, property: declaration[1], value: declaration[2] })
  }
}
const takes = await supported(page, declarations.map(({ property, value }) => [property, value]))
const typos = new Set(declarations.filter((_, i) => !takes[i]).map(({ entry }) => entry.cls))

// `--used-in`: the classes Tailwind's own scanner finds in those files.
let used: Set<string> | undefined
if (args['used-in'] !== undefined) {
  const { createRequire } = await import('node:module')
  const { PACKAGE } = await import('./tailwind/census')
  const { statSync } = await import('node:fs')
  const where = resolve(process.cwd(), args['used-in'])
  const folder = statSync(where).isDirectory()
  const { Scanner } = createRequire(resolve(PACKAGE, 'package.json'))('@tailwindcss/oxide') as {
    Scanner: new (options: { sources: { base: string; pattern: string; negated: boolean }[] }) => { scan(): string[] }
  }
  const scanner = new Scanner({ sources: [{ base: folder ? where : resolve(where, '..'), pattern: folder ? '**/*' : where.split('/').pop()!, negated: false }] })
  used = new Set(scanner.scan())
}

const wanted = tailwind.entries.filter(
  (entry) =>
    !typos.has(entry.cls) &&
    (used === undefined || used.has(entry.cls)) &&
    (args.kind === undefined || entry.kind === args.kind) &&
    (args.filter === undefined || entry.family.includes(args.filter) || entry.cls.includes(args.filter)),
)
const families = new Map<string, Entry[]>()
for (const entry of wanted) {
  const key = `${entry.kind === 'variant' ? 'variant ' : ''}${entry.family}`
  families.set(key, [...(families.get(key) ?? []), entry])
}

const engine = await openEngine({ paint: true })
const results: Result[] = []
const fixtureProblems = new Set<string>()
let done = 0
for (const [, entries] of families) {
  for (let i = 0; i < entries.length; i += BATCH) {
    results.push(...(await runBatch(entries.slice(i, i + BATCH), tailwind.build, page, engine, fixtureProblems)))
  }
  done += 1
  if (done % 50 === 0) console.error(`${done} / ${families.size} families, ${((performance.now() - started) / 1000).toFixed(0)} s`)
}
await page.close()
await browser.close()

// ---- The report ----

const STATUSES: Status[] = ['compile error', 'layout differs', 'paint differs', 'uncompared', 'equal', 'unobserved']
type Counts = Record<Status, number> & { total: number; warning: number }
const empty = (): Counts => ({ total: 0, warning: 0, 'compile error': 0, 'layout differs': 0, 'paint differs': 0, uncompared: 0, equal: 0, unobserved: 0 })
const count = (rows: Result[]): Counts => {
  const counts = empty()
  for (const row of rows) {
    counts.total += 1
    counts[row.status] += 1
    if (row.warning !== undefined) counts.warning += 1
  }
  return counts
}
const group = (key: (row: Result) => string): Map<string, Result[]> => {
  const groups = new Map<string, Result[]>()
  for (const row of results) groups.set(key(row), [...(groups.get(key(row)) ?? []), row])
  return groups
}
const nitroCommit = (await Bun.$`git -C ${resolve(ROOT, 'third_party/nitro-ui')} rev-parse HEAD`.quiet().text()).trim()
const repoCommit = (await Bun.$`git -C ${ROOT} rev-parse HEAD`.quiet().text()).trim()
const dirty = (await Bun.$`git -C ${ROOT} status --porcelain -- crates vendor Cargo.toml Cargo.lock conformance packages`.quiet().text()).split('\n').filter(Boolean)

const utilities = results.filter((row) => row.kind !== 'variant')
const line = (name: string, c: Counts): string =>
  `| ${name} | ${c.total} | ${c['compile error']} | ${c['layout differs']} | ${c['paint differs']} | ${c.uncompared} | ${c.equal} | ${c.unobserved} | ${c.warning} |`
const header = '| | classes | compile error | layout differs | paint differs | uncompared | equal | unobserved | warning |\n|---|---|---|---|---|---|---|---|---|'
/** The fixed text of the committed page (`--out`), before the run's own lines. */
const PREFACE = `<!-- Generated by \`bun tailwind.ts --out ../../docs/TAILWIND-PARITY.md\` in conformance/css. Do not edit. -->

Every class of Tailwind's list, an arbitrary value of every functional utility and every variant is compiled by
Tailwind and then by nucss. What compiles is laid out and painted in headless Chrome and in nucss's engine, and the
frames and paint values of the two are compared. [Tailwind for NitroUI](NITRO-TAILWIND.md#parity-with-chrome)
explains how to read the result.

| Column | Meaning |
|---|---|
| compile error | nucss refuses the CSS that Tailwind writes for the class |
| layout differs | A frame differs from Chrome's |
| paint differs | A paint value differs from Chrome's, or one side has a value the other lacks |
| uncompared | The class shows in Chrome in a value the check cannot compare: gradients, masks |
| equal | The class shows in Chrome, and every frame and compared value is the same |
| unobserved | The fixture looks the same in Chrome with and without the class: nothing to compare |
| warning | nucss compiled the class with a warning that it has no effect. Counted in the other columns too |
`
const lines: string[] = []
lines.push(`- Versions: Tailwind CSS ${tailwind.version}, ${chrome}, NitroUI ${nitroCommit.slice(0, 12)}.`)
lines.push(`- Tolerance: ${TOLERANCE} px for frames and lengths, 1 / 255 for a color channel.`)
lines.push(`- Pointer: Chrome's page has \`hover: ${pointer.hover ? 'hover' : 'none'}\` and \`pointer: ${pointer.coarse ? 'coarse' : 'fine'}\`; the engine has \`hover: none\` and \`pointer: coarse\`.`)
lines.push(`- ${typos.size} arbitrary-value probes are left out: Chrome does not accept the value for the property.`)
if (fixtureProblems.size > 0) lines.push(`\n**Fixtures that differ by themselves** (every class tried in them is suspect):\n${[...fixtureProblems].map((problem) => `- ${problem}`).join('\n')}`)
lines.push('\n## By kind\n', header)
for (const kind of ['utility', 'arbitrary', 'variant'] as const) lines.push(line(kind === 'utility' ? "classes of Tailwind's list" : kind === 'arbitrary' ? 'arbitrary values and modifiers' : 'variants (one probe each form)', count(results.filter((row) => row.kind === kind))))
lines.push('\n## Utilities by category\n', header)
for (const [category, rows] of [...group((row) => row.category)].sort()) if (category !== 'Variants') lines.push(line(category, count(rows)))
lines.push(line('all utilities', count(utilities)))
lines.push('\n## By family\n', 'A family is Tailwind\'s utility root (`bg`, `border-x`). For a static utility it is the property the utility sets, in parentheses. The last column shows the first class that is not equal and what differs.\n')
lines.push('| family | category | classes | compile error | layout differs | paint differs | uncompared | equal | unobserved | warning | first |\n|---|---|---|---|---|---|---|---|---|---|---|')
for (const [family, rows] of [...group((row) => `${row.kind === 'variant' ? 'variant ' : ''}${row.family}`)].sort()) {
  const c = count(rows)
  const first = rows.find((row) => row.status === 'compile error' || row.status === 'layout differs' || row.status === 'paint differs') ?? rows.find((row) => row.warning !== undefined)
  const note = first === undefined ? '' : `\`${first.cls}\`: ${(first.status === 'equal' || first.status === 'unobserved' || first.status === 'uncompared' ? first.warning : first.detail) ?? ''}`.replace(/\|/g, '\\|').replace(/\n/g, ' ').slice(0, 220)
  lines.push(`| ${family} | ${rows[0].category} | ${c.total} | ${c['compile error']} | ${c['layout differs']} | ${c['paint differs']} | ${c.uncompared} | ${c.equal} | ${c.unobserved} | ${c.warning} | ${note} |`)
}
const markdown = lines.join('\n') + '\n'
await Bun.write(resolve(BUILD, 'tailwind-report.md'), markdown)
if (args.out !== undefined) await Bun.write(resolve(process.cwd(), args.out), `# Tailwind parity: nucss against Chrome\n\n${PREFACE}\n${markdown}`)
await Bun.write(
  resolve(BUILD, 'tailwind-report.json'),
  JSON.stringify({ tailwind: tailwind.version, chrome, nitroCommit, repoCommit, dirty, environments: ENVIRONMENTS, pointer, tolerance: TOLERANCE, typos: [...typos], fixtureProblems: [...fixtureProblems], summary: count(results), results }, null, 1),
)

if (args.record !== undefined) {
  await Bun.write(resolve(process.cwd(), args.record), JSON.stringify({ tailwind: tailwind.version, chrome, environments: ENVIRONMENTS, batches: recorded }))
}

await Bun.write(
  resolve(BUILD, 'tailwind-expected.json'),
  JSON.stringify({ tailwind: tailwind.version, chrome, environments: ENVIRONMENTS, fixtureCss: FIXTURE_CSS, cases: expected }),
)

const total = count(results)
console.log(lines.slice(0, 3).join('\n'))
if (fixtureProblems.size > 0) console.log(`\n${fixtureProblems.size} fixture(s) differ by themselves:\n${[...fixtureProblems].slice(0, 10).map((p) => `  ${p}`).join('\n')}`)
console.log(`\n${total.total} classes in ${families.size} families, ${((performance.now() - started) / 1000).toFixed(0)} s: ` + STATUSES.map((status) => `${total[status]} ${status}`).join(', ') + `; ${total.warning} with a warning`)
if (args.details) {
  for (const row of results) if (row.status !== 'equal' && row.status !== 'unobserved') console.log(`${row.status.padEnd(15)} ${row.cls}  ${row.detail ?? ''}`)
}
console.log(`report: ${resolve(BUILD, 'tailwind-report.md')}`)
