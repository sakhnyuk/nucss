#!/usr/bin/env bun
// One version for the published packages (scripts/release/packages.json) and the exact dependencies between them.
//
//   bun scripts/release/set-version.ts <version>     write it
//   bun scripts/release/set-version.ts --check       fail unless the manifests agree
//   bun scripts/release/set-version.ts --nitro <NitroUI version> --nitro-core <nitro-core version>
//       the NitroUI release the packages are built against: `~<version>` for nitro-ui-renderer, nitro-ui-bundler
//       and nitro-ui-layout, the exact nitro-core that release pins (docs/internals/NITRO-UI.md, "Versions we declare")
//
// The main package depends on the layout package and the Tailwind package has the main one as a peer, both at the
// exact version: the engine binary and the code that calls it are one build. The Rust crates keep `0.0.0`: no
// binary shows a crate's version.
import { readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { parseArgs } from 'node:util'

const root = resolve(import.meta.dir, '../..')
const { values, positionals } = parseArgs({
  args: process.argv.slice(2),
  allowPositionals: true,
  options: { check: { type: 'boolean', default: false }, nitro: { type: 'string' }, 'nitro-core': { type: 'string' } },
})
const roles = JSON.parse(readFileSync(join(root, 'scripts/release/packages.json'), 'utf8')) as Record<'layout' | 'main' | 'tailwind', string>

interface Manifest {
  name: string
  version: string
  dependencies?: Record<string, string>
  peerDependencies?: Record<string, string>
}

const paths = { layout: join(root, roles.layout, 'package.json'), main: join(root, roles.main, 'package.json'), tailwind: join(root, roles.tailwind, 'package.json') }
const read = (path: string) => JSON.parse(readFileSync(path, 'utf8')) as Manifest
const layout = read(paths.layout)
const main = read(paths.main)
const tailwind = read(paths.tailwind)

if (values.check) {
  const problems: string[] = []
  const version = main.version
  if (/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version) === false) problems.push(`${main.name}: "${version}" is not a version`)
  for (const manifest of [layout, tailwind]) {
    if (manifest.version !== version) problems.push(`${manifest.name} is ${manifest.version}, ${main.name} is ${version}`)
  }
  if (main.dependencies?.[layout.name] !== version) problems.push(`${main.name} must depend on ${layout.name} at exactly ${version}, found ${main.dependencies?.[layout.name]}`)
  if (tailwind.peerDependencies?.[main.name] !== version) problems.push(`${tailwind.name} must have the peer ${main.name} at exactly ${version}, found ${tailwind.peerDependencies?.[main.name]}`)
  const tailwindVersion = tailwind.peerDependencies?.tailwindcss
  for (const name of ['@tailwindcss/node', '@tailwindcss/oxide']) {
    if (tailwind.dependencies?.[name] !== tailwindVersion) problems.push(`${tailwind.name}: ${name} ${tailwind.dependencies?.[name]} is not the peer tailwindcss ${tailwindVersion}`)
  }
  if (tailwindVersion === undefined || /^\d+\.\d+\.\d+$/.test(tailwindVersion) === false) problems.push(`${tailwind.name}: the peer tailwindcss must be one exact version, found ${tailwindVersion}`)
  for (const problem of problems) console.error(`FAIL ${problem}`)
  if (problems.length !== 0) process.exit(1)
  console.log(`ok   ${layout.name}, ${main.name}, ${tailwind.name} at ${version}; Tailwind ${tailwindVersion}`)
  process.exit(0)
}

const [version] = positionals
if (version !== undefined) {
  if (/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version) === false) throw new Error(`"${version}" is not a version`)
  for (const manifest of [layout, main, tailwind]) manifest.version = version
  main.dependencies = { ...main.dependencies, [layout.name]: version }
  tailwind.peerDependencies = { ...tailwind.peerDependencies, [main.name]: version }
}
if (values.nitro !== undefined) {
  const range = `~${values.nitro}`
  main.peerDependencies = { ...main.peerDependencies, 'nitro-ui-renderer': range, 'nitro-ui-bundler': range }
  layout.peerDependencies = { ...layout.peerDependencies, 'nitro-ui-layout': range }
}
if (values['nitro-core'] !== undefined) main.peerDependencies = { ...main.peerDependencies, 'nitro-core': values['nitro-core'] }
if (version === undefined && values.nitro === undefined && values['nitro-core'] === undefined) throw new Error('Usage: set-version.ts <version> | --check | --nitro <version> [--nitro-core <version>]')
writeFileSync(paths.layout, `${JSON.stringify(layout, undefined, 2)}\n`)
writeFileSync(paths.main, `${JSON.stringify(main, undefined, 2)}\n`)
writeFileSync(paths.tailwind, `${JSON.stringify(tailwind, undefined, 2)}\n`)
console.log(`${layout.name}, ${main.name}, ${tailwind.name}: ${main.version}`)
