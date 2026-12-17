#!/usr/bin/env bun
// CSS conformance: lays out every scenario in headless Chrome and in nucss's engine and compares every
// node's frame (x, y relative to the parent's border box, width, height).
//
//   bun compare.ts [--tolerance 0.05] [--filter <substring>] [--jobs 6] [--all] [--details] [--check]
//
// Prints a Markdown table (one row per differing / failing scenario, or every scenario with --all), with --details
// every differing node of every differing scenario, and a summary;
// writes build/report.json. Needs target/debug/nuc-css and the CSS provider (see README.md).
import { mkdirSync } from 'node:fs'
import { basename, resolve } from 'node:path'
import { parseArgs } from 'node:util'
import { chromeVersion, runChrome } from './chrome'
import { CSS_DYLIB, NUC_CSS, ROOT, runEngine } from './engine'
import { allScenarios } from './scenarios'
import { flatten, type Frame } from './types'

const HERE = import.meta.dir
const BUILD = resolve(HERE, 'build')

const { values } = parseArgs({
  options: {
    tolerance: { type: 'string', default: '0.05' },
    filter: { type: 'string' },
    jobs: { type: 'string', default: '6' },
    all: { type: 'boolean', default: false },
    check: { type: 'boolean', default: false },
    details: { type: 'boolean', default: false },
  },
})
const tolerance = Number(values.tolerance)
if (!Number.isFinite(tolerance) || tolerance < 0) throw new Error('--tolerance must be a finite nonnegative number')
const scenarios = allScenarios.filter((s) => !values.filter || s.name.includes(values.filter))
if (values.check && !scenarios.length) throw new Error('No CSS scenarios selected')
{
  const names = new Set<string>()
  for (const s of allScenarios) {
    if (names.has(s.name)) throw new Error(`duplicate scenario name ${s.name}`)
    names.add(s.name)
  }
}
mkdirSync(BUILD, { recursive: true })

type Status = 'identical' | 'differs' | 'unsupported' | 'error'
interface Row {
  scenario: string
  status: Status
  differingNodes?: number
  maxDelta?: number
  first?: { id: string; cls: string; chrome: Frame; engine: Frame }
  differences?: { id: string; cls: string; chrome: Frame; engine: Frame }[]
  /** Hit points where the element hit differs (not counting the departures). */
  hitDifferences?: HitRow[]
  /** The departures' points, both answers. */
  departures?: HitRow[]
  /** The frames of `CssScenario.frameDepartures`, both answers. */
  frameDepartures?: { id: string; departs: string; chrome?: Frame; engine?: Frame }[]
  message?: string
}
interface HitRow {
  at: [number, number]
  chrome: string | null
  engine: string | null
  departs?: string
}

const delta = (a: Frame, b: Frame) => Math.max(...a.map((v, i) => Math.abs(v - b[i])))
// Keep both values readable even when a strict tolerance catches a subpixel difference.
const fmt = (f: Frame) => '[' + f.map((x) => (tolerance < 0.01 ? x : Math.round(x * 100) / 100)).join(' ') + ']'

const [version, chrome, engine] = await Promise.all([
  chromeVersion(),
  runChrome(scenarios, BUILD, Number(values.jobs)),
  runEngine(scenarios, BUILD),
])
const nitroCommit = (await Bun.$`git -C ${resolve(ROOT, 'third_party/nitro-ui')} rev-parse HEAD`.quiet().text()).trim()
const repoCommit = (await Bun.$`git -C ${ROOT} rev-parse HEAD`.quiet().text()).trim()
// The dylib is built from the working tree: say whether the engine's sources differed from the commit.
const engineDirty = (await Bun.$`git -C ${ROOT} status --porcelain -- crates vendor Cargo.toml Cargo.lock`.quiet().text())
  .split('\n')
  .filter(Boolean)
const dylibBuilt = (await Bun.file(CSS_DYLIB).stat()).mtime.toISOString()

const rows: Row[] = []
for (const sc of scenarios) {
  const c = chrome[sc.name]
  const e = engine[sc.name]
  if (e.compileError) {
    rows.push({ scenario: sc.name, status: 'unsupported', message: e.compileError })
    continue
  }
  if (c.error || e.error || !c.frames || !e.frames) {
    const message = [c.error && `chrome: ${c.error}`, e.error && `engine: ${e.error}`].filter(Boolean).join('; ')
    rows.push({ scenario: sc.name, status: 'error', message })
    continue
  }
  const differences: NonNullable<Row['differences']> = []
  const frameDepartures: NonNullable<Row['frameDepartures']> = []
  let maxDelta = 0
  // Every node, and each scroll view's scrollable area (`<id>:scroll`).
  const compared = flatten(sc.root)
    .filter((n) => n.noFrame !== true)
    .flatMap((n) => (n.scroll ? [n, { ...n, id: `${n.id}:scroll` }] : [n]))
  for (const n of compared) {
    const cf = c.frames[n.id]
    const ef = e.frames[n.id]
    // A frame the engine departs from Chrome on purpose: checked against its own expectation.
    const departure = sc.frameDepartures?.find((f) => f.id === n.id)
    if (departure !== undefined) {
      frameDepartures.push({ id: n.id, departs: departure.departs, chrome: cf, engine: ef })
      const d = ef ? delta(departure.engine, ef) : Infinity
      maxDelta = Math.max(maxDelta, d)
      if (!(d <= tolerance)) differences.push({ id: n.id, cls: n.cls, chrome: departure.engine, engine: ef })
      continue
    }
    const d = cf && ef ? delta(cf, ef) : Infinity
    maxDelta = Math.max(maxDelta, d)
    if (!(d <= tolerance)) differences.push({ id: n.id, cls: n.cls, chrome: cf, engine: ef })
  }
  // Where a press lands: the element at each hit point.
  const hitRows: HitRow[] = (sc.hits ?? []).map((h, i) => ({
    at: h.at,
    chrome: c.hits?.[i] ?? null,
    engine: e.hits?.[i] ?? null,
    departs: h.departs,
  }))
  const hitDifferences = hitRows.filter((h) => h.departs === undefined && h.chrome !== h.engine)
  const departures = hitRows.filter((h) => h.departs !== undefined)
  const hitFields = {
    ...(hitDifferences.length > 0 ? { hitDifferences } : {}),
    ...(departures.length > 0 ? { departures } : {}),
    ...(frameDepartures.length > 0 ? { frameDepartures } : {}),
  }
  rows.push(
    differences.length === 0 && hitDifferences.length === 0
      ? { scenario: sc.name, status: 'identical', maxDelta, ...hitFields }
      : differences.length === 0
        ? { scenario: sc.name, status: 'differs', differingNodes: 0, maxDelta, ...hitFields }
        : {
            scenario: sc.name,
            status: 'differs',
            differingNodes: differences.length,
            maxDelta,
            first: differences[0],
            differences,
            ...hitFields,
          },
  )
}

const count = (s: Status) => rows.filter((r) => r.status === s).length
console.log(`Chrome: ${version}`)
console.log(
  `NitroUI: ${nitroCommit.slice(0, 12)}, repository: ${repoCommit.slice(0, 12)}` +
    `${engineDirty.length ? ` + ${engineDirty.length} uncommitted engine-side file(s)` : ''}, ` +
    `${basename(CSS_DYLIB)} built ${dylibBuilt}, tolerance ${tolerance} pt\n`,
)
console.log('| scenario | result | first differing node | Chrome | engine |')
console.log('|---|---|---|---|---|')
for (const r of rows) {
  if (r.status === 'identical' && !values.all) continue
  if (r.status === 'differs' && r.first === undefined) {
    const h = r.hitDifferences![0]
    console.log(
      `| ${r.scenario} | a press lands elsewhere (${r.hitDifferences!.length} point${r.hitDifferences!.length === 1 ? '' : 's'}) | at ${h.at.join(', ')} | ${h.chrome ?? '—'} | ${h.engine ?? '—'} |`,
    )
  } else if (r.status === 'differs') {
    const f = r.first!
    console.log(
      `| ${r.scenario} | differs (${r.differingNodes} node${r.differingNodes === 1 ? '' : 's'}) | ${f.id} \`.${f.cls.split(/\s+/).join('.')}\` | ${f.chrome ? fmt(f.chrome) : '—'} | ${f.engine ? fmt(f.engine) : '—'} |`,
    )
  } else if (r.status === 'identical') {
    console.log(`| ${r.scenario} | identical | | | |`)
  } else {
    const msg = (r.message ?? '').split('\n').filter((l) => l.trim()).slice(0, 2).join(' / ').replace(/\|/g, '\\|')
    console.log(`| ${r.scenario} | ${r.status} | ${msg} | | |`)
  }
}
if (values.details) {
  for (const r of rows.filter((r) => r.status === 'differs')) {
    console.log(`\n${r.scenario}`)
    for (const h of r.hitDifferences ?? []) {
      console.log(`  a press at ${h.at.join(', ')}: chrome ${h.chrome ?? '—'}  engine ${h.engine ?? '—'}`)
    }
    for (const d of r.differences ?? []) {
      console.log(`  ${d.id} .${d.cls.split(/\s+/).join('.')}: chrome ${d.chrome ? fmt(d.chrome) : '—'}  engine ${d.engine ? fmt(d.engine) : '—'}`)
    }
  }
}
const departed = rows.flatMap((r) => (r.departures ?? []).map((d) => ({ scenario: r.scenario, ...d })))
if (departed.length > 0) {
  // Where nucss departs from CSS on purpose (docs/STACKING.md): reported, not counted.
  console.log('\n| scenario | departure | press at | Chrome | engine |')
  console.log('|---|---|---|---|---|')
  for (const d of departed) {
    const same = d.chrome === d.engine ? ' (the same here)' : ''
    console.log(`| ${d.scenario} | ${d.departs}${same} | ${d.at.join(', ')} | ${d.chrome ?? '—'} | ${d.engine ?? '—'} |`)
  }
}
const departedFrames = rows.flatMap((r) => (r.frameDepartures ?? []).map((d) => ({ scenario: r.scenario, ...d })))
if (departedFrames.length > 0) {
  // Frames where nucss departs from Chrome on purpose: reported, not counted (the engine's is checked).
  console.log('\n| scenario | departure | frame | Chrome | engine |')
  console.log('|---|---|---|---|---|')
  for (const d of departedFrames) {
    console.log(`| ${d.scenario} | ${d.departs} | ${d.id} | ${d.chrome ? fmt(d.chrome) : '—'} | ${d.engine ? fmt(d.engine) : '—'} |`)
  }
}
console.log(
  `\n${rows.length} scenarios: ${count('identical')} identical, ${count('differs')} differ, ` +
    `${count('unsupported')} do not compile, ${count('error')} errors`,
)

const report = {
  chrome: version,
  nitroCommit,
  repoCommit,
  engineDirty,
  dylibBuilt,
  nucCss: NUC_CSS,
  dylib: CSS_DYLIB,
  tolerance,
  summary: {
    total: rows.length,
    identical: count('identical'),
    differs: count('differs'),
    unsupported: count('unsupported'),
    error: count('error'),
  },
  rows,
  frames: Object.fromEntries(
    scenarios.map((s) => [
      s.name,
      { chrome: chrome[s.name]?.frames, engine: engine[s.name]?.frames, chromeHits: chrome[s.name]?.hits, engineHits: engine[s.name]?.hits },
    ]),
  ),
}
await Bun.write(resolve(BUILD, 'report.json'), JSON.stringify(report, (_, v) => (v === Infinity ? 'Infinity' : v), 1))
console.log(`report: ${resolve(BUILD, 'report.json')}`)
if (values.check && count('identical') !== scenarios.length) process.exitCode = 1
