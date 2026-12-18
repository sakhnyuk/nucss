#!/usr/bin/env bun
// One version for the published packages (scripts/release/packages.json) and the exact dependencies between them.
//
//   bun scripts/release/set-version.ts <version>     write it (the published and nested manifests and showcase/package.json)
//   bun scripts/release/set-version.ts --check       fail unless the manifests agree, with each other and with every
//       other place that writes one of these versions (the showcase app's manifest, the packed version of the pin)
//   bun scripts/release/set-version.ts --check --release-tag
//       also: scripts/nitro-pin is the commit of NitroUI's tag `v<the version the ranges name>` (asks NitroUI's
//       repository). A release is built against a NitroUI release; between two of them the pin may be a later
//       commit of `main`, and then no release tag is accepted
//   bun scripts/release/set-version.ts --nitro <NitroUI version> --nitro-core <nitro-core version>
//       the NitroUI release the packages are built against: `~<version>` for nitro-ui-renderer, nitro-ui-bundler
//       and nitro-ui-layout, the exact nitro-core that release pins (docs/internals/NITRO-UI.md, "Versions we
//       declare"); also showcase/package.json's NitroUI entries and the version scripts/clean-install/nitro-pack.sh
//       packs the pin under
//
// The bundled provider and Tailwind's optional peer track the NitroUI package at the
// exact version: the engine binary and the code that calls it are one build. The Rust crates keep `0.0.0`: no
// binary shows a crate's version.
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { parseArgs } from 'node:util'

const root = resolve(import.meta.dir, '../..')
const { values, positionals } = parseArgs({
  args: process.argv.slice(2),
  allowPositionals: true,
  options: {
    check: { type: 'boolean', default: false },
    'release-tag': { type: 'boolean', default: false },
    nitro: { type: 'string' },
    'nitro-core': { type: 'string' },
  },
})
const roles = JSON.parse(readFileSync(join(root, 'scripts/release/packages.json'), 'utf8')) as Record<'main' | 'tailwind' | 'rn-shared' | 'rn-lite' | 'rn', string>

interface Manifest {
  name: string
  private?: boolean
  version: string
  dependencies?: Record<string, string>
  peerDependencies?: Record<string, string>
  peerDependenciesMeta?: Record<string, { optional?: boolean }>
}

const paths = {
  layout: join(root, roles.main, 'layout/package.json'),
  main: join(root, roles.main, 'package.json'),
  tailwind: join(root, roles.tailwind, 'package.json'),
  rnShared: join(root, roles['rn-shared'], 'package.json'),
  rnLite: join(root, roles['rn-lite'], 'package.json'),
  rn: join(root, roles.rn, 'package.json'),
}
const read = (path: string) => JSON.parse(readFileSync(path, 'utf8')) as Manifest
const layout = read(paths.layout)
const main = read(paths.main)
const tailwind = read(paths.tailwind)
const rnShared = read(paths.rnShared)
const rnLite = read(paths.rnLite)
const rn = read(paths.rn)

if (values.check) {
  const problems: string[] = []
  const version = main.version
  if (/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version) === false) problems.push(`${main.name}: "${version}" is not a version`)
  for (const manifest of [layout, tailwind, rnShared, rnLite, rn]) {
    if (manifest.version !== version) problems.push(`${manifest.name} is ${manifest.version}, ${main.name} is ${version}`)
  }
  if (layout.name !== 'nucss-layout-provider') problems.push('Unexpected layout provider name')
  if (layout.private !== true) problems.push('The bundled layout provider must remain private')
  for (const manifest of [main, tailwind, rnShared, rnLite, rn]) {
    for (const dep of Object.keys({ ...manifest.dependencies, ...manifest.peerDependencies })) {
      if (['@nucss/core', '@nucss/layout', layout.name].includes(dep)) problems.push(`${manifest.name} depends on ${dep}`)
    }
  }
  const rnForbidden = [main.name, 'nitro-core']
  for (const manifest of [rnShared, rnLite, rn]) {
    for (const dep of Object.keys({ ...manifest.dependencies, ...manifest.peerDependencies })) {
      if (rnForbidden.includes(dep) || dep.startsWith('nitro-ui-')) {
        problems.push(`${manifest.name} must stay independent of ${dep}`)
      }
    }
  }
  if (Object.keys(rnShared.dependencies ?? {}).length !== 0) {
    problems.push(`${rnShared.name} must have no runtime dependencies, found ${Object.keys(rnShared.dependencies ?? {}).join(', ')}`)
  }
  if (tailwind.peerDependenciesMeta?.[main.name]?.optional !== true) problems.push(`${tailwind.name} must keep ${main.name} optional`)
  if (tailwind.peerDependencies?.[main.name] !== version) problems.push(`${tailwind.name} must have the peer ${main.name} at exactly ${version}, found ${tailwind.peerDependencies?.[main.name]}`)
  for (const manifest of [rnLite, rn]) {
    if (manifest.dependencies?.[rnShared.name] !== version) {
      problems.push(`${manifest.name} must depend on ${rnShared.name} at exactly ${version}, found ${manifest.dependencies?.[rnShared.name]}`)
    }
    if (manifest.peerDependencies?.[tailwind.name] !== version) {
      problems.push(`${manifest.name} must have the optional peer ${tailwind.name} at exactly ${version}, found ${manifest.peerDependencies?.[tailwind.name]}`)
    }
  }
  const tailwindPeer = tailwind.peerDependencies?.tailwindcss
  const tailwindNodeRange = tailwind.dependencies?.['@tailwindcss/node']
  const tailwindOxideRange = tailwind.dependencies?.['@tailwindcss/oxide']
  if (tailwindPeer === undefined || /^\^4\.\d+\.\d+$/.test(tailwindPeer) === false) {
    problems.push(`${tailwind.name}: the peer tailwindcss must be a ^4.x range, found ${tailwindPeer}`)
  }
  if (tailwind.peerDependenciesMeta?.tailwindcss?.optional !== true) {
    problems.push(`${tailwind.name}: the peer tailwindcss must be marked optional in peerDependenciesMeta`)
  }
  if (tailwindNodeRange === undefined || /^\^4\.\d+\.\d+$/.test(tailwindNodeRange) === false) {
    problems.push(`${tailwind.name}: @tailwindcss/node must be a ^4.x range, found ${tailwindNodeRange}`)
  }
  if (tailwindOxideRange !== tailwindNodeRange) {
    problems.push(`${tailwind.name}: @tailwindcss/oxide ${tailwindOxideRange} must match @tailwindcss/node ${tailwindNodeRange}`)
  }

  // NitroUI: one release in the three ranges, the exact nitro-core, and the same release wherever else it is written.
  const ranges: [string, string | undefined][] = [
    [`${main.name}: nitro-ui-renderer`, main.peerDependencies?.['nitro-ui-renderer']],
    [`${main.name}: nitro-ui-bundler`, main.peerDependencies?.['nitro-ui-bundler']],
    [`${main.name}: nitro-ui-layout`, main.peerDependencies?.['nitro-ui-layout']],
  ]
  const nitro = /^~(\d+\.\d+\.\d+)$/.exec(ranges[0]![1] ?? '')?.[1]
  for (const [where, range] of ranges) {
    if (nitro === undefined || range !== `~${nitro}`) problems.push(`${where} is ${range}: the three NitroUI ranges must be ~<one release> (set-version.ts --nitro <version>)`)
  }
  const nitroCore = main.peerDependencies?.['nitro-core']
  if (nitroCore === undefined || /^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(nitroCore) === false) problems.push(`${main.name}: the peer nitro-core must be one exact version, found ${nitroCore}`)
  if (nitro !== undefined) {
    const showcase = JSON.parse(readFileSync(join(root, 'showcase/package.json'), 'utf8')) as { dependencies?: Record<string, string>; devDependencies?: Record<string, string> }
    for (const [name, found] of Object.entries({ ...showcase.dependencies, ...showcase.devDependencies })) {
      if (name.startsWith('nitro-ui-') && found !== nitro) problems.push(`showcase/package.json: ${name} is ${found}, the packages are built against NitroUI ${nitro}`)
      if ([main.name, tailwind.name].includes(name) && found !== version) problems.push(`showcase/package.json: ${name} is ${found}, the packages are ${version}`)
      if (name === 'tailwindcss' && /^\^?4\.\d+\.\d+$/.test(found) === false) problems.push(`showcase/package.json: tailwindcss is ${found}, ${tailwind.name} expects Tailwind ${tailwindPeer}`)
    }
    const packed = /NUC_NITRO_VERSION:-([^}]+)\}/.exec(readFileSync(join(root, 'scripts/clean-install/nitro-pack.sh'), 'utf8'))?.[1]
    if (packed !== nitro) problems.push(`scripts/clean-install/nitro-pack.sh packs the pin as ${packed}, the ranges name ${nitro}`)
    // The pinned checkout, where there is one (scripts/nitro-checkout.sh): its packages say the same version.
    const pinned = join(root, 'third_party/nitro-ui/packages/nitro-ui-renderer/package.json')
    if (existsSync(pinned)) {
      const found = (JSON.parse(readFileSync(pinned, 'utf8')) as { version: string }).version
      if (found !== nitro) problems.push(`third_party/nitro-ui is NitroUI ${found}, the ranges name ${nitro}`)
    }
    if (values['release-tag']) {
      const pin = readFileSync(join(root, 'scripts/nitro-pin'), 'utf8').split('\n').find((line) => line !== '' && line.startsWith('#') === false)?.trim()
      const listed = Bun.spawnSync(['git', 'ls-remote', '--tags', 'https://github.com/margelo/nitro-ui.git', `v${nitro}`, `v${nitro}^{}`])
      // An annotated tag lists its commit as `<tag>^{}`; a lightweight one is the commit.
      const lines = listed.stdout.toString().split('\n').filter((line) => line !== '')
      const commit = (lines.find((line) => line.endsWith('^{}')) ?? lines[0])?.split(/\s+/)[0]
      if (listed.exitCode !== 0 || commit === undefined) problems.push(`NitroUI's repository has no tag v${nitro} (git ls-remote exited with ${listed.exitCode})`)
      else if (commit !== pin) problems.push(`scripts/nitro-pin is ${pin?.slice(0, 12)}, NitroUI's tag v${nitro} is ${commit.slice(0, 12)}: a release is built and tested against a NitroUI release`)
    }
  }
  for (const problem of problems) console.error(`FAIL ${problem}`)
  if (problems.length !== 0) process.exit(1)
  console.log(`ok   ${main.name}, ${tailwind.name}, ${rnShared.name}, ${rnLite.name}, ${rn.name} at ${version}; Tailwind ${tailwindPeer} (deps ${tailwindNodeRange}); NitroUI ${nitro}${values['release-tag'] ? ', the pin is its tag' : ''}`)
  process.exit(0)
}

const [version] = positionals
if (version !== undefined) {
  if (/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version) === false) throw new Error(`"${version}" is not a version`)
  for (const manifest of [layout, main, tailwind, rnShared, rnLite, rn]) manifest.version = version
  tailwind.peerDependencies = { ...tailwind.peerDependencies, [main.name]: version }
  rnLite.dependencies = { ...rnLite.dependencies, [rnShared.name]: version }
  rnLite.peerDependencies = { ...rnLite.peerDependencies, [tailwind.name]: version }
  rn.dependencies = { ...rn.dependencies, [rnShared.name]: version }
  rn.peerDependencies = { ...rn.peerDependencies, [tailwind.name]: version }
}
if (values.nitro !== undefined) {
  const range = `~${values.nitro}`
  main.peerDependencies = { ...main.peerDependencies, 'nitro-ui-renderer': range, 'nitro-ui-bundler': range, 'nitro-ui-layout': range }
}
if (values['nitro-core'] !== undefined) main.peerDependencies = { ...main.peerDependencies, 'nitro-core': values['nitro-core'] }
if (version === undefined && values.nitro === undefined && values['nitro-core'] === undefined) throw new Error('Usage: set-version.ts <version> | --check | --nitro <version> [--nitro-core <version>]')
// The showcase app's manifest lists what a reader installs: the same versions.
const showcasePath = join(root, 'showcase/package.json')
const showcase = JSON.parse(readFileSync(showcasePath, 'utf8')) as { dependencies: Record<string, string>; devDependencies: Record<string, string> }
for (const section of [showcase.dependencies, showcase.devDependencies]) {
  for (const name of Object.keys(section)) {
    if (version !== undefined && [main.name, tailwind.name].includes(name)) section[name] = version
    if (values.nitro !== undefined && name.startsWith('nitro-ui-')) section[name] = values.nitro
  }
}
writeFileSync(showcasePath, `${JSON.stringify(showcase, undefined, 2)}\n`)
if (values.nitro !== undefined) {
  // The version the pin is packed under for a clean install with `--nitro pin`.
  const packPath = join(root, 'scripts/clean-install/nitro-pack.sh')
  writeFileSync(packPath, readFileSync(packPath, 'utf8').replaceAll(/(NUC_NITRO_VERSION:-|NUC_NITRO_VERSION \(default )[0-9][^})]*/g, `$1${values.nitro}`))
}
writeFileSync(paths.layout, `${JSON.stringify(layout, undefined, 2)}\n`)
writeFileSync(paths.main, `${JSON.stringify(main, undefined, 2)}\n`)
writeFileSync(paths.tailwind, `${JSON.stringify(tailwind, undefined, 2)}\n`)
writeFileSync(paths.rnShared, `${JSON.stringify(rnShared, undefined, 2)}\n`)
writeFileSync(paths.rnLite, `${JSON.stringify(rnLite, undefined, 2)}\n`)
writeFileSync(paths.rn, `${JSON.stringify(rn, undefined, 2)}\n`)
console.log(`${main.name}, ${tailwind.name}, ${rnShared.name}, ${rnLite.name}, ${rn.name}: ${main.version}`)
