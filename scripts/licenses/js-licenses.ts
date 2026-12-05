#!/usr/bin/env bun
// Checks the licences of the JavaScript packages a package manager installs for the published packages' plain
// dependencies (today: the Tailwind package's @tailwindcss/node and @tailwindcss/oxide, with everything they bring).
// None of it is inside our tarballs, so this is a check against scripts/licenses/allow.json (`installed`) and a
// table, not a notice.
//
//   bun scripts/licenses/js-licenses.ts [--json]
//
// Reads what is installed in each package's own node_modules (scripts/link-package-deps.sh installs the Tailwind
// package's from its bun.lock). Optional dependencies for other platforms are not installed and not listed; the
// ones of this platform stand for them (same licence, same publisher).
import { existsSync, readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'

const root = resolve(import.meta.dir, '../..')
const roles = JSON.parse(readFileSync(join(root, 'scripts/release/packages.json'), 'utf8')) as Record<string, string>
const allowed = (JSON.parse(readFileSync(join(root, 'scripts/licenses/allow.json'), 'utf8')) as Record<string, string[]>).installed!
const ours = new Set(Object.values(roles).map((folder) => (JSON.parse(readFileSync(join(root, folder, 'package.json'), 'utf8')) as { name: string }).name))

interface Manifest {
  name: string
  version: string
  license?: string
  dependencies?: Record<string, string>
  optionalDependencies?: Record<string, string>
}

function manifestOf(name: string, from: string): { manifest: Manifest; directory: string } | undefined {
  // A package may not export its package.json: walk up from the folder it resolves into.
  for (let folder = from; ; folder = dirname(folder)) {
    const path = join(folder, 'node_modules', name, 'package.json')
    if (existsSync(path)) return { manifest: JSON.parse(readFileSync(path, 'utf8')) as Manifest, directory: dirname(path) }
    if (folder === dirname(folder)) return undefined
  }
}

function accepted(expression: string): boolean {
  return expression.replaceAll(/[()]/g, '').split(' AND ').every((part) => part.split(' OR ').some((item) => allowed.includes(item.trim())))
}

const rows = new Map<string, { license: string; via: string }>()
const problems: string[] = []
for (const folder of Object.values(roles)) {
  const directory = join(root, folder)
  const manifest = JSON.parse(readFileSync(join(directory, 'package.json'), 'utf8')) as Manifest
  const queue = Object.keys(manifest.dependencies ?? {}).filter((name) => ours.has(name) === false).map((name) => ({ name: name, from: directory, optional: false }))
  while (queue.length !== 0) {
    const { name, from, optional } = queue.pop()!
    const found = manifestOf(name, from)
    if (found === undefined) {
      if (optional === false) problems.push(`${manifest.name}: ${name} is not installed under ${from} (run scripts/link-package-deps.sh)`)
      continue
    }
    const key = `${found.manifest.name}@${found.manifest.version}`
    if (rows.has(key)) continue
    const license = found.manifest.license ?? ''
    rows.set(key, { license: license, via: manifest.name })
    if (accepted(license) === false) problems.push(`${key} (installed for ${manifest.name}) is under "${license}", which scripts/licenses/allow.json does not allow`)
    for (const dependency of Object.keys(found.manifest.dependencies ?? {})) queue.push({ name: dependency, from: found.directory, optional: false })
    for (const dependency of Object.keys(found.manifest.optionalDependencies ?? {})) queue.push({ name: dependency, from: found.directory, optional: true })
  }
}
const sorted = Array.from(rows).sort(([a], [b]) => a.localeCompare(b))
if (process.argv.includes('--json')) {
  console.log(JSON.stringify(Object.fromEntries(sorted), undefined, 2))
} else {
  for (const [key, row] of sorted) console.log(`${key}\t${row.license}\t(${row.via})`)
  console.log(`${sorted.length} packages`)
}
for (const problem of problems) console.error(`FAIL ${problem}`)
if (problems.length !== 0) process.exit(1)
