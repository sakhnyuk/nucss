#!/usr/bin/env bun
// Packs the published packages (scripts/release/packages.json) into npm tarballs.
//
//   bun scripts/release/stage.ts [--out dist/npm] [--publishable] [--name-map <file.json>] [--only <role,...>]
//
// For each package: its `files` (every entry must exist: the binaries are built first, scripts/release/pack.sh), with
// README.md, LICENSE and a manifest without `devDependencies` and `scripts`, are copied into <out>/stage/<folder>
// and packed with `bun pm pack` into <out>/<name>-<version>.tgz. Beside them: SHA256SUMS and sizes.json. A `files`
// entry that starts with `!` names a folder or file inside the others that is left out (tests kept beside sources).
//
// --publishable drops `private` from a packed manifest that has it (the six published ones don't: the flag stays
// for a package marked private on a branch). --name-map takes {"old name": "new name"}, for example
//   {"@nucss/core": "@nuc-probe/core", "@nucss/layout": "@nuc-probe/layout", "@nucss/tailwind": "@nuc-probe/tailwind"}
// and renames the packages in the packed manifests only (names, dependencies, peers): for trying another set of
// names without touching the sources. The sources still import their own names, so such tarballs install and are found
// by NitroUI, but do not bundle. --only packs the named roles of scripts/release/packages.json (for example
// `rn-shared,rn-lite,tailwind` or `rn-shared,rn,tailwind`, scripts/pack-for-app.sh) the same way and leaves the others out.
import { createHash } from 'node:crypto'
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { basename, dirname, join, resolve } from 'node:path'
import { parseArgs } from 'node:util'

const root = resolve(import.meta.dir, '../..')
const { values } = parseArgs({
  args: process.argv.slice(2),
  options: {
    out: { type: 'string', default: 'dist/npm' },
    publishable: { type: 'boolean', default: false },
    'name-map': { type: 'string' },
    only: { type: 'string' },
  },
})
const out = resolve(root, values.out)
const names = values['name-map'] === undefined ? {} : JSON.parse(readFileSync(resolve(values['name-map']), 'utf8')) as Record<string, string>
const allRoles = JSON.parse(readFileSync(join(root, 'scripts/release/packages.json'), 'utf8')) as Record<string, string>
const only = values.only?.split(',').map((role) => role.trim()).filter((role) => role !== '')
for (const role of only ?? []) {
  if (allRoles[role] === undefined) throw new Error(`--only: no package ${role} in scripts/release/packages.json (${Object.keys(allRoles).join(', ')})`)
}
const roles = only === undefined ? allRoles : Object.fromEntries(Object.entries(allRoles).filter(([role]) => only.includes(role)))
const skipped = new Set(['.DS_Store', 'node_modules', '.build', '.swiftpm', '.gradle', '.cxx', '.kotlin', 'build'])

type Manifest = Record<string, unknown> & {
  name: string
  version: string
  files?: string[]
  dependencies?: Record<string, string>
  peerDependencies?: Record<string, string>
  peerDependenciesMeta?: Record<string, unknown>
}

function renamed<T>(record: Record<string, T> | undefined): Record<string, T> | undefined {
  if (record === undefined) return undefined
  return Object.fromEntries(Object.entries(record).map(([name, value]) => [names[name] ?? name, value]))
}

function sizeOf(path: string): { bytes: number; files: number } {
  const stats = statSync(path)
  if (stats.isDirectory() === false) return { bytes: stats.size, files: 1 }
  let bytes = 0
  let files = 0
  for (const entry of readdirSync(path)) {
    const inner = sizeOf(join(path, entry))
    bytes += inner.bytes
    files += inner.files
  }
  return { bytes: bytes, files: files }
}

rmSync(join(out, 'stage'), { recursive: true, force: true })
mkdirSync(out, { recursive: true })
for (const entry of readdirSync(out)) {
  if (entry.endsWith('.tgz') || entry === 'SHA256SUMS' || entry === 'sizes.json') rmSync(join(out, entry))
}
const sums: string[] = []
const sizes: Record<string, unknown> = {}
for (const [role, folder] of Object.entries(roles)) {
  const source = join(root, folder)
  const manifest = JSON.parse(readFileSync(join(source, 'package.json'), 'utf8')) as Manifest
  if (manifest.files === undefined) throw new Error(`${folder}/package.json has no "files"`)
  const stage = join(out, 'stage', basename(folder))
  mkdirSync(stage, { recursive: true })
  const parts: Record<string, number> = {}
  const excluded = manifest.files.filter((entry) => entry.startsWith('!')).map((entry) => entry.slice(1))
  manifest.files = manifest.files.filter((entry) => entry.startsWith('!') === false)
  for (const entry of excluded) {
    if (existsSync(join(source, entry)) === false) throw new Error(`${folder}: "files" leaves out ${entry}, which does not exist`)
  }
  const leftOut = (path: string) => excluded.some((entry) => path === join(source, entry) || path.startsWith(`${join(source, entry)}/`))
  for (const file of [...manifest.files, 'README.md', 'LICENSE']) {
    const from = join(source, file)
    if (existsSync(from) === false) throw new Error(`${folder}: ${file} is in "files" but does not exist (build the binaries first: scripts/release/pack.sh)`)
    const to = join(stage, file)
    mkdirSync(dirname(to), { recursive: true })
    cpSync(from, to, { recursive: true, dereference: true, filter: (path) => skipped.has(basename(path)) === false && leftOut(path) === false })
    parts[file] = sizeOf(to).bytes
  }
  delete manifest.devDependencies
  delete manifest.scripts
  if (values.publishable) delete manifest.private
  manifest.name = names[manifest.name] ?? manifest.name
  manifest.dependencies = renamed(manifest.dependencies)
  manifest.peerDependencies = renamed(manifest.peerDependencies)
  manifest.peerDependenciesMeta = renamed(manifest.peerDependenciesMeta)
  for (const key of ['dependencies', 'peerDependencies', 'peerDependenciesMeta'] as const) {
    if (manifest[key] === undefined) delete manifest[key]
  }
  writeFileSync(join(stage, 'package.json'), `${JSON.stringify(manifest, undefined, 2)}\n`)
  const archiveName = `${manifest.name.replace('@', '').replace('/', '-')}-${manifest.version}.tgz`
  const archive = join(out, archiveName)
  const packed = Bun.spawnSync(['bun', 'pm', 'pack', '--ignore-scripts', '--quiet', '--filename', archive], { cwd: stage, stdout: 'inherit', stderr: 'inherit' })
  if (packed.exitCode !== 0) throw new Error(`bun pm pack failed in ${stage}`)
  const bytes = readFileSync(archive)
  sums.push(`${createHash('sha256').update(bytes).digest('hex')}  ${archiveName}`)
  const unpacked = sizeOf(stage)
  sizes[role] = { name: manifest.name, version: manifest.version, archive: archiveName, packed: bytes.length, unpacked: unpacked.bytes, files: unpacked.files, parts: parts }
  console.log(`${archiveName}: ${(bytes.length / 1e6).toFixed(2)} MB packed, ${(unpacked.bytes / 1e6).toFixed(2)} MB unpacked, ${unpacked.files} files`)
}
writeFileSync(join(out, 'SHA256SUMS'), `${sums.join('\n')}\n`)
writeFileSync(join(out, 'sizes.json'), `${JSON.stringify(sizes, undefined, 2)}\n`)
rmSync(join(out, 'stage'), { recursive: true, force: true })
console.log(`packed ${sums.length} packages in ${out}`)
