#!/usr/bin/env bun
// How often each utility family and each variant occurs in a code base, by Tailwind's own scanner, beside what the
// parity check (build/tailwind-report.json, from `bun tailwind.ts`) says of the classes used: what decides which
// gaps matter first.
//
//   bun tailwind/usage.ts <folder> [<folder> ...] [--top 60]
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { extname, resolve } from 'node:path'
import { parseArgs } from 'node:util'
import { INPUT, PACKAGE } from './census'

const { values: args, positionals } = parseArgs({ options: { top: { type: 'string', default: '60' } }, allowPositionals: true })
const require = createRequire(resolve(PACKAGE, 'package.json'))
const { Scanner } = require('@tailwindcss/oxide') as {
  Scanner: new (options: { sources: { base: string; pattern: string; negated: boolean }[] }) => {
    scan(): string[]
    files: string[]
    getCandidatesWithPositions(input: { file: string; extension: string }): { candidate: string }[]
  }
}
const node = require('@tailwindcss/node') as {
  __unstable__loadDesignSystem(css: string, options: { base: string }): Promise<{
    parseCandidate(candidate: string): Iterable<{ kind: string; root?: string; variants: { kind: string; root?: string; value?: unknown }[] }>
    candidatesToCss(candidates: string[]): (string | null)[]
  }>
}
const design = await node.__unstable__loadDesignSystem(INPUT, { base: PACKAGE })

interface Reported {
  cls: string
  kind: string
  family: string
  status: string
  warning?: string
}
const report = JSON.parse(readFileSync(resolve(import.meta.dir, '../build/tailwind-report.json'), 'utf8')) as { results: Reported[] }
const byClass = new Map(report.results.filter((row) => row.kind !== 'variant').map((row) => [row.cls, row]))
const byVariant = new Map<string, Reported[]>()
for (const row of report.results) if (row.kind === 'variant') byVariant.set(row.family, [...(byVariant.get(row.family) ?? []), row])

// Occurrences of each candidate over the folders.
const occurrences = new Map<string, number>()
let files = 0
for (const folder of positionals) {
  const scanner = new Scanner({ sources: [{ base: resolve(folder), pattern: '**/*', negated: false }] })
  scanner.scan()
  for (const file of scanner.files) {
    files += 1
    for (const { candidate } of scanner.getCandidatesWithPositions({ file, extension: extname(file).slice(1) })) occurrences.set(candidate, (occurrences.get(candidate) ?? 0) + 1)
  }
}
const candidates = [...occurrences.keys()]
const sheets = design.candidatesToCss(candidates)

interface Family {
  uses: number
  classes: Map<string, number>
}
const families = new Map<string, Family>()
const variants = new Map<string, number>()
let utilities = 0
candidates.forEach((candidate, i) => {
  if (sheets[i] === null) return
  const parsed = [...design.parseCandidate(candidate)][0]
  if (parsed === undefined) return
  const uses = occurrences.get(candidate)!
  utilities += uses
  for (const variant of parsed.variants) {
    const name = variant.root ?? variant.kind
    variants.set(name, (variants.get(name) ?? 0) + uses)
  }
  // The utility without its variants: the last part outside brackets.
  let depth = 0
  let start = 0
  for (let at = 0; at < candidate.length; at++) {
    if (candidate[at] === '[' || candidate[at] === '(') depth += 1
    else if (candidate[at] === ']' || candidate[at] === ')') depth -= 1
    else if (candidate[at] === ':' && depth === 0) start = at + 1
  }
  const bare = candidate.slice(start).replace(/^!|!$/g, '')
  const reported = byClass.get(bare)
  const family = reported?.family ?? (parsed.kind === 'functional' && parsed.root !== undefined ? parsed.root.replace(/^-/, '') : parsed.kind === 'arbitrary' ? '[arbitrary property]' : bare)
  const known = families.get(family) ?? { uses: 0, classes: new Map<string, number>() }
  known.uses += uses
  known.classes.set(bare, (known.classes.get(bare) ?? 0) + uses)
  families.set(family, known)
})

const top = Number(args.top)
const statusOf = (cls: string): string => {
  const row = byClass.get(cls)
  if (row === undefined) return 'not in the list'
  return row.warning !== undefined && (row.status === 'equal' || row.status === 'unobserved') ? 'warning' : short[row.status]
}
const short: Record<string, string> = { 'compile error': 'error', 'layout differs': 'layout', 'paint differs': 'paint', uncompared: 'uncompared', equal: 'equal', unobserved: 'unobserved' }
console.log(`${files} files, ${utilities} uses of ${families.size} utility families\n`)
// The uses by what the parity check says of the class used (variants apart: `md:flex` is a use of `flex`).
const byStatus = new Map<string, number>()
for (const { classes } of families.values()) for (const [cls, uses] of classes) byStatus.set(statusOf(cls), (byStatus.get(statusOf(cls)) ?? 0) + uses)
console.log('| of the uses | | |\n|---|---|---|')
for (const [status, uses] of [...byStatus].sort((a, b) => b[1] - a[1])) console.log(`| ${status} | ${uses} | ${((uses / utilities) * 100).toFixed(1)} % |`)
console.log('')
console.log('| family | uses | share | distinct classes | of them, by the parity check | first that is not equal |')
console.log('|---|---|---|---|---|---|')
for (const [family, { uses, classes }] of [...families].sort((a, b) => b[1].uses - a[1].uses).slice(0, top)) {
  const counts = new Map<string, number>()
  let first = ''
  for (const cls of [...classes.keys()].sort((a, b) => classes.get(b)! - classes.get(a)!)) {
    const status = statusOf(cls)
    counts.set(status, (counts.get(status) ?? 0) + 1)
    if (first === '' && status !== 'equal' && status !== 'unobserved' && status !== 'not in the list') first = `\`${cls}\` ${status}`
  }
  console.log(`| ${family} | ${uses} | ${((uses / utilities) * 100).toFixed(1)} % | ${classes.size} | ${[...counts].map(([status, n]) => `${n} ${status}`).join(', ')} | ${first} |`)
}
console.log('\n| variant | uses | by the parity check (its forms) |')
console.log('|---|---|---|')
for (const [variant, uses] of [...variants].sort((a, b) => b[1] - a[1]).slice(0, top)) {
  const rows = byVariant.get(variant) ?? []
  const counts = new Map<string, number>()
  for (const row of rows) counts.set(short[row.status], (counts.get(short[row.status]) ?? 0) + 1)
  console.log(`| ${variant} | ${uses} | ${rows.length === 0 ? 'not a named variant (arbitrary or a selector)' : [...counts].map(([status, n]) => `${n} ${status}`).join(', ')} |`)
}
