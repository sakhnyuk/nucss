// What the npm tarballs hold. Run after scripts/release/pack.sh:
//
//   bun test scripts/release/tarballs.test.ts
//   NUC_TARBALLS=<dir>          the folder with the tarballs (default dist/npm)
//   NUC_UPDATE_EXPECTED=1       rewrite scripts/release/expected/*.txt from the tarballs (read the diff before committing)
//
// The lists are normally written by `bun scripts/release/expected-list.ts` (from what git tracks, no build needed),
// with the change that adds or removes a package's file; this test then proves the real tarballs hold exactly that.
//
// It reads archives and object files itself (no lipo, no readelf), so it runs on a Mac and on Linux alike.
import { expect, test } from 'bun:test'
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dir, '../..')
const folder = resolve(root, process.env.NUC_TARBALLS ?? 'dist/npm')
const roles = JSON.parse(readFileSync(join(root, 'scripts/release/packages.json'), 'utf8')) as Record<'main' | 'tailwind' | 'rn-shared' | 'rn-lite' | 'rn', string>
const sizesPath = join(folder, 'sizes.json')
if (existsSync(sizesPath) === false) throw new Error(`No tarballs in ${folder}: run scripts/release/pack.sh first.`)
const sizes = JSON.parse(readFileSync(sizesPath, 'utf8')) as Record<string, { name: string; version: string; archive: string; packed: number }>

interface Manifest {
  name: string
  version: string
  exports?: Record<string, unknown>
  private?: boolean
  publishConfig?: { access?: string }
  dependencies?: Record<string, string>
  peerDependencies?: Record<string, string>
  peerDependenciesMeta?: Record<string, { optional?: boolean }>
  devDependencies?: unknown
  scripts?: unknown
}

const work = mkdtempSync(join(tmpdir(), 'nuc-tarballs-'))
process.on('exit', () => rmSync(work, { recursive: true, force: true }))

function walk(directory: string, prefix = ''): string[] {
  const found: string[] = []
  for (const entry of readdirSync(directory).sort()) {
    const path = join(directory, entry)
    if (statSync(path).isDirectory()) found.push(...walk(path, `${prefix}${entry}/`))
    else found.push(`${prefix}${entry}`)
  }
  return found
}

const unpacked = {} as Record<keyof typeof roles, { directory: string; files: string[]; manifest: Manifest }>
for (const role of Object.keys(roles) as (keyof typeof roles)[]) {
  const directory = join(work, role)
  const made = Bun.spawnSync(['mkdir', '-p', directory])
  const extracted = Bun.spawnSync(['tar', '-xzf', join(folder, sizes[role]!.archive), '-C', directory])
  if (made.exitCode !== 0 || extracted.exitCode !== 0) throw new Error(`cannot unpack ${sizes[role]!.archive}: ${extracted.stderr.toString()}`)
  const inner = join(directory, 'package')
  unpacked[role] = { directory: inner, files: walk(inner), manifest: JSON.parse(readFileSync(join(inner, 'package.json'), 'utf8')) as Manifest }
}

// --- archives and object files ---

type Architecture = 'arm64' | 'x86_64' | 'unknown'
interface ObjectFile { format: 'macho' | 'elf'; architecture: Architecture; platform?: number; minimum?: string; debug: boolean }

/** The object files of an `ar` archive (BSD or GNU member names), read enough to tell what they are built for. */
function archiveObjects(bytes: Uint8Array): ObjectFile[] {
  const text = new TextDecoder('latin1')
  if (text.decode(bytes.subarray(0, 8)) !== '!<arch>\n') throw new Error('not an ar archive')
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const objects: ObjectFile[] = []
  let offset = 8
  while (offset + 60 <= bytes.length) {
    const name = text.decode(bytes.subarray(offset, offset + 16))
    const size = Number.parseInt(text.decode(bytes.subarray(offset + 48, offset + 58)).trim(), 10)
    let data = offset + 60
    const extended = /^#1\/(\d+)/.exec(name)
    if (extended !== null) data += Number.parseInt(extended[1]!, 10)
    if (data + 20 <= bytes.length) {
      const magic = view.getUint32(data, true)
      if (magic === 0xfeedfacf) {
        const cpu = view.getUint32(data + 4, true)
        const object: ObjectFile = { format: 'macho', architecture: cpu === 0x0100000c ? 'arm64' : cpu === 0x01000007 ? 'x86_64' : 'unknown', debug: false }
        const commands = view.getUint32(data + 16, true)
        let command = data + 32
        for (let index = 0; index < commands && command + 8 <= bytes.length; index += 1) {
          const kind = view.getUint32(command, true)
          const length = view.getUint32(command + 4, true)
          if (kind === 0x32) { // LC_BUILD_VERSION: platform, minos as xxxx.yy.zz
            object.platform = view.getUint32(command + 8, true)
            const minimum = view.getUint32(command + 12, true)
            object.minimum = `${minimum >>> 16}.${(minimum >>> 8) & 0xff}`
          }
          if (kind === 0x19) { // LC_SEGMENT_64: its sections; debug information is the segment __DWARF
            const sections = view.getUint32(command + 64, true)
            for (let section = 0; section < sections; section += 1) {
              const segment = text.decode(bytes.subarray(command + 72 + section * 80 + 16, command + 72 + section * 80 + 32)).replaceAll('\0', '')
              if (segment === '__DWARF') object.debug = true
            }
          }
          if (kind === 0x25) { // LC_VERSION_MIN_IPHONEOS, what an object built for an iOS before 12 has: an
            // arm64 one is for devices, an x86_64 one can only be for the simulator
            object.platform = object.architecture === 'x86_64' ? 7 : 2
            const minimum = view.getUint32(command + 8, true)
            object.minimum = `${minimum >>> 16}.${(minimum >>> 8) & 0xff}`
          }
          if (length === 0) break
          command += length
        }
        objects.push(object)
      } else if (magic === 0x464c457f) {
        const machine = view.getUint16(data + 18, true)
        // ELF64: the section headers and the table of their names; debug information is the .debug_* sections.
        const headers = data + Number(view.getBigUint64(data + 0x28, true))
        const entry = view.getUint16(data + 0x3a, true)
        const count = view.getUint16(data + 0x3c, true)
        const names = data + Number(view.getBigUint64(headers + view.getUint16(data + 0x3e, true) * entry + 0x18, true))
        let debug = false
        for (let section = 0; section < count; section += 1) {
          const start = names + view.getUint32(headers + section * entry, true)
          const name = text.decode(bytes.subarray(start, start + 8))
          if (name.startsWith('.debug_') || name.startsWith('.zdebug')) debug = true
        }
        objects.push({ format: 'elf', architecture: machine === 183 ? 'arm64' : machine === 62 ? 'x86_64' : 'unknown', debug: debug })
      }
    }
    offset += 60 + size + (size % 2)
  }
  return objects
}

/** The thin archives of a static library: itself, or the slices of a universal (fat) file. */
function slices(bytes: Uint8Array): Uint8Array[] {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  if (view.getUint32(0, false) !== 0xcafebabe) return [bytes]
  const count = view.getUint32(4, false)
  const found: Uint8Array[] = []
  for (let index = 0; index < count; index += 1) {
    const entry = 8 + index * 20
    found.push(bytes.subarray(view.getUint32(entry + 8, false), view.getUint32(entry + 8, false) + view.getUint32(entry + 12, false)))
  }
  return found
}

function describe(path: string): { architectures: Architecture[]; objects: ObjectFile[] } {
  const bytes = new Uint8Array(readFileSync(path))
  const objects = slices(bytes).flatMap((slice) => archiveObjects(slice))
  return { architectures: Array.from(new Set(objects.map((item) => item.architecture))).sort(), objects: objects }
}

// --- tests ---

test('each tarball holds exactly the expected files', () => {
  for (const role of Object.keys(roles) as (keyof typeof roles)[]) {
    const listing = `${unpacked[role].files.join('\n')}\n`
    const path = join(root, 'scripts/release/expected', `${role}.txt`)
    if (process.env.NUC_UPDATE_EXPECTED === '1') writeFileSync(path, listing)
    const expected = existsSync(path) ? readFileSync(path, 'utf8') : ''
    expect(listing, `${sizes[role]!.archive} against scripts/release/expected/${role}.txt`).toBe(expected)
  }
})

test('no tests, fixtures or harness files are published', () => {
  const shapes = [/(^|\/)(tests?|__tests__|jvm-tests|fixtures|harness|vectors|bench)\//i, /\.(test|spec|harness)\.[cm]?[jt]sx?$/, /Tests?\.(swift|kt)$/]
  const found: string[] = []
  for (const role of Object.keys(roles) as (keyof typeof roles)[]) {
    for (const file of unpacked[role].files) {
      if (shapes.some((shape) => shape.test(file))) found.push(`${role}: ${file}`)
    }
  }
  expect(found).toEqual([])
})

test('no file names a path of the machine that built it', () => {
  // The checkout, the user's home and the tool homes as they are here, and the usual shapes of a home folder.
  const exact = [root, homedir(), process.env.CARGO_HOME, process.env.RUSTUP_HOME, process.env.NUC_TOOLS, process.env.GITHUB_WORKSPACE]
    .filter((item): item is string => item !== undefined && item.length > 3)
  const shapes = [/\/Users\/[A-Za-z0-9._-]+\//, /\/home\/[a-z_][a-z0-9_-]*\//, /\/private\/var\/folders\//, /\.cargo\/registry/, /\.rustup\/toolchains/]
  // The shapes' fixed parts, looked for in the bytes first: the archives are tens of megabytes.
  const hints = ['/Users/', '/home/', '/private/var/folders/', '.cargo/registry', '.rustup/toolchains']
  const found: string[] = []
  for (const role of Object.keys(roles) as (keyof typeof roles)[]) {
    for (const file of unpacked[role].files) {
      const bytes = readFileSync(join(unpacked[role].directory, file))
      for (const needle of exact) if (bytes.includes(needle)) found.push(`${role}: ${file} contains ${needle}`)
      if (hints.some((hint) => bytes.includes(hint)) === false) continue
      const text = bytes.toString('latin1')
      for (const shape of shapes) {
        const match = shape.exec(text)
        if (match !== null) found.push(`${role}: ${file} contains ${text.slice(match.index, match.index + 80).split(/[\0\n]/)[0]}`)
      }
    }
  }
  expect(found).toEqual([])
})

test('no file holds a local address or an e-mail address that is not listed', () => {
  // Every e-mail address a tarball may hold is in scripts/release/expected/emails.txt (the third-party notices quote
  // their authors'); any other one fails, the address of this machine's git identity always.
  const listed = new Set(readFileSync(join(root, 'scripts/release/expected/emails.txt'), 'utf8').split('\n').filter((line) => line.length > 0 && line.startsWith('#') === false))
  const identity = Bun.spawnSync(['git', 'config', 'user.email'], { cwd: root }).stdout.toString().trim()
  const own = [identity, process.env.GIT_AUTHOR_EMAIL, process.env.GIT_COMMITTER_EMAIL].filter((item): item is string => item !== undefined && item.length > 3)
  const words = [/localhost/i]
  // Anchor scans on `@` bytes (SIMD memchr) so large static archives cannot trigger quadratic regex scanning.
  const email = /^[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}/
  const isLocal = (c: number) =>
    (c >= 48 && c <= 57) || (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c === 46 || c === 95 || c === 37 || c === 43 || c === 45
  const isDomain = (c: number) =>
    (c >= 48 && c <= 57) || (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c === 46 || c === 45
  const found: string[] = []
  for (const role of Object.keys(roles) as (keyof typeof roles)[]) {
    for (const file of unpacked[role].files) {
      const bytes = readFileSync(join(unpacked[role].directory, file))
      for (const address of own) if (bytes.includes(address)) found.push(`${role}: ${file} contains this machine's git address`)
      const text = bytes.toString('latin1')
      for (const word of words) {
        const match = word.exec(text)
        if (match !== null) found.push(`${role}: ${file} contains ${JSON.stringify(text.slice(Math.max(0, match.index - 20), match.index + 30))}`)
      }
      let pos = 0
      while ((pos = bytes.indexOf(0x40, pos)) !== -1) {
        let start = pos
        while (start > 0 && isLocal(bytes[start - 1]!)) start -= 1
        let end = pos + 1
        while (end < bytes.length && isDomain(bytes[end]!)) end += 1
        if (start < pos && end > pos + 1) {
          const match = email.exec(bytes.subarray(start, end).toString('latin1'))
          // A file name with a scale (`icon@2x.png`) is not an address.
          if (match !== null && /@\d+x\./.test(match[0]) === false && listed.has(match[0]) === false) {
            found.push(`${role}: ${file} contains the address ${match[0]}`)
          }
        }
        pos = end
      }
    }
  }
  expect(found).toEqual([])
})

test('the manifests: one version, exact dependencies between the packages, nothing local', () => {
  const { main, tailwind, rn } = unpacked
  const rnShared = unpacked['rn-shared']
  const rnLite = unpacked['rn-lite']
  for (const role of Object.keys(roles) as (keyof typeof roles)[]) {
    expect(unpacked[role].manifest.private, role).toBeUndefined()
    expect(unpacked[role].manifest.publishConfig?.access, role).toBe('public')
  }
  const version = main.manifest.version
  const provider = JSON.parse(readFileSync(join(main.directory, 'layout/package.json'), 'utf8')) as Manifest
  expect(provider.name).toBe('nucss-layout-provider')
  expect(provider.private).toBe(true)
  expect(provider.version).toBe(version)
  expect(main.manifest.name).toBe('@nucss/nitro-ui')
  expect(main.manifest.exports).toMatchObject({
    '.': './src/index.ts',
    './css': { types: './css.d.ts' },
    './bundler': './bundler/index.ts',
    './base.css': './base.css',
    './package.json': './package.json',
    './layout/package.json': './layout/package.json',
  })
  expect(main.manifest.peerDependencies?.['nitro-ui-layout']).toBeDefined()
  expect(main.manifest.peerDependencies?.['nitro-ui-layout']).toBe(main.manifest.peerDependencies?.['nitro-ui-renderer'])
  expect(tailwind.manifest.peerDependenciesMeta?.[main.manifest.name]?.optional).toBe(true)
  expect(readdirSync(folder).filter((file) => file.endsWith('.tgz')).sort()).toEqual(Object.values(sizes).map((pkg) => pkg.archive).sort())
  expect(Object.keys(sizes).sort()).toEqual(Object.keys(roles).sort())
  expect(tailwind.manifest.version).toBe(version)
  expect(rnShared.manifest.version).toBe(version)
  expect(rnLite.manifest.version).toBe(version)
  expect(rn.manifest.version).toBe(version)
  expect(main.manifest.dependencies).toBeUndefined()
  expect(tailwind.manifest.peerDependencies?.[main.manifest.name]).toBe(version)
  expect(rnShared.manifest.dependencies).toBeUndefined()
  expect(rnShared.manifest.peerDependencies?.react).toBe('*')
  expect(rnShared.manifest.peerDependenciesMeta?.['react-native']?.optional).toBe(true)
  for (const pkg of [rnLite, rn]) {
    expect(pkg.manifest.dependencies).toEqual({ [rnShared.manifest.name]: version })
    expect(pkg.manifest.peerDependencies?.[tailwind.manifest.name]).toBe(version)
    expect(pkg.manifest.peerDependenciesMeta?.[tailwind.manifest.name]?.optional).toBe(true)
    expect(pkg.manifest.peerDependencies?.react).toBe('*')
    expect(pkg.manifest.peerDependenciesMeta?.['react-native']?.optional).not.toBe(true)
  }
  for (const pkg of [rnShared, rnLite, rn]) {
    const range = pkg.manifest.peerDependencies?.['react-native'] ?? ''
    expect(range).toBe('>=0.86.3 <0.90.0')
    for (const version of ['0.86.3', '0.87.0', '0.88.2', '0.89.1']) expect(Bun.semver.satisfies(version, range)).toBe(true)
    for (const version of ['0.85.0', '0.86.2', '0.90.0']) expect(Bun.semver.satisfies(version, range)).toBe(false)
    for (const dep of Object.keys({ ...pkg.manifest.dependencies, ...pkg.manifest.peerDependencies })) {
      expect([main.manifest.name, 'nitro-core']).not.toContain(dep)
      expect(dep.startsWith('nitro-ui-')).toBe(false)
    }
  }
  const tailwindPeer = tailwind.manifest.peerDependencies?.tailwindcss
  expect(tailwindPeer).toMatch(/^\^4\.\d+\.\d+$/)
  expect(tailwind.manifest.peerDependenciesMeta?.tailwindcss?.optional).toBe(true)
  const tailwindDep = tailwind.manifest.dependencies?.['@tailwindcss/node']
  expect(tailwindDep).toMatch(/^\^4\.\d+\.\d+$/)
  expect(tailwind.manifest.dependencies).toEqual({ '@tailwindcss/node': tailwindDep!, '@tailwindcss/oxide': tailwindDep! })
  for (const { manifest } of [{ manifest: provider }, main, tailwind, rnShared, rnLite, rn]) {
    for (const dep of Object.keys({ ...manifest.dependencies, ...manifest.peerDependencies })) {
      expect(['@nucss/core', '@nucss/layout', provider.name]).not.toContain(dep)
    }
    expect(manifest.devDependencies, manifest.name).toBeUndefined()
    expect(manifest.scripts, manifest.name).toBeUndefined()
    for (const range of Object.values({ ...manifest.dependencies, ...manifest.peerDependencies })) {
      expect(range, manifest.name).not.toMatch(/^(link|workspace|file|catalog|portal):/)
    }
  }
})

test('the licences are in every package and are the repository\'s', () => {
  const license = readFileSync(join(root, 'LICENSE'), 'utf8')
  for (const role of Object.keys(roles) as (keyof typeof roles)[]) {
    expect(readFileSync(join(unpacked[role].directory, 'LICENSE'), 'utf8'), role).toBe(license)
    expect(readFileSync(join(root, roles[role], 'LICENSE'), 'utf8'), `${roles[role]}/LICENSE`).toBe(license)
  }
  expect(readFileSync(join(unpacked.main.directory, 'layout/LICENSE'), 'utf8')).toBe(license)
  for (const file of ['LICENSE', 'THIRD-PARTY-NOTICES.md']) {
    expect(readFileSync(join(unpacked.main.directory, 'layout', file), 'utf8')).toBe(readFileSync(join(root, roles.main, 'layout', file), 'utf8'))
  }
  for (const role of ['main', 'rn-shared', 'rn-lite', 'rn'] as const) {
    const packed = readFileSync(join(unpacked[role].directory, 'THIRD-PARTY-NOTICES.md'), 'utf8')
    expect(packed, role).toBe(readFileSync(join(root, roles[role], 'THIRD-PARTY-NOTICES.md'), 'utf8'))
  }
  const rnSharedNotices = readFileSync(join(unpacked['rn-shared'].directory, 'THIRD-PARTY-NOTICES.md'), 'utf8')
  expect(rnSharedNotices).toMatch(/nuc-css-wasm/i)
  expect(rnSharedNotices).not.toMatch(/NitroUI|margelo|@nucss\/(?:core|layout|nitro-ui)/i)
  const rnLiteNotices = readFileSync(join(unpacked['rn-lite'].directory, 'THIRD-PARTY-NOTICES.md'), 'utf8')
  expect(rnLiteNotices).not.toMatch(/\btaffy\b/i)
  expect(rnLiteNotices).not.toMatch(/\bMPL-2\.0\b/i)
  expect(rnLiteNotices).not.toMatch(/NitroUI|margelo|@nucss\/(?:core|layout|nitro-ui)/i)
  const rnNotices = readFileSync(join(unpacked.rn.directory, 'THIRD-PARTY-NOTICES.md'), 'utf8')
  expect(rnNotices).toMatch(/\btaffy\b/i)
  expect(rnNotices).not.toMatch(/\bMPL-2\.0\b/i)
  expect(rnNotices).not.toMatch(/NitroUI|margelo|@nucss\/(?:core|layout|nitro-ui)/i)
})

test('the engine: every slice, its architecture, its header, no debug information', () => {
  const directory = join(unpacked.main.directory, 'layout')
  const header = readFileSync(join(root, 'crates/nucss-engine/include/nucss_engine.h'), 'utf8')
  const framework = join(directory, 'NucssEngine.xcframework')
  const plist = readFileSync(join(framework, 'Info.plist'), 'utf8')
  const identifiers = Array.from(plist.matchAll(/<key>LibraryIdentifier<\/key>\s*<string>([^<]+)<\/string>/g), (match) => match[1]!).sort()
  // The simulator slice is arm64, or arm64 and x86_64 when the build had the x86_64 target (scripts/build-engine.sh).
  const simulator = identifiers.find((item) => item.endsWith('-simulator'))
  expect(identifiers).toEqual(['ios-arm64', simulator!].sort())
  expect(['ios-arm64-simulator', 'ios-arm64_x86_64-simulator']).toContain(simulator!)
  const expected: Record<string, Architecture[]> = {
    'ios-arm64': ['arm64'],
    'ios-arm64-simulator': ['arm64'],
    'ios-arm64_x86_64-simulator': ['arm64', 'x86_64'],
  }
  for (const identifier of identifiers) {
    const library = join(framework, identifier, 'libnucss_engine.a')
    const { architectures, objects } = describe(library)
    expect(architectures, identifier).toEqual(expected[identifier]!)
    expect(objects.every((item) => item.format === 'macho'), identifier).toBe(true)
    // Platform 2 is iOS, 7 the iOS simulator; NitroUI's apps are built for iOS 16.0.
    const built = objects.filter((item) => item.platform !== undefined)
    expect(built.length, identifier).toBeGreaterThan(0)
    for (const item of built) {
      expect(item.platform, identifier).toBe(identifier === 'ios-arm64' ? 2 : 7)
      expect(Number.parseFloat(item.minimum!), `${identifier} minimum iOS ${item.minimum}`).toBeLessThanOrEqual(16)
    }
    expect(objects.filter((item) => item.debug).length, `${identifier}: objects with debug information`).toBe(0)
    expect(readFileSync(join(framework, identifier, 'Headers/nucss_engine.h'), 'utf8'), identifier).toBe(header)
  }
  const android: Record<string, Architecture> = { 'arm64-v8a': 'arm64', x86_64: 'x86_64' }
  expect(readdirSync(join(directory, 'android')).sort()).toEqual(['arm64-v8a', 'include', 'x86_64'])
  for (const [abi, architecture] of Object.entries(android)) {
    const library = join(directory, 'android', abi, 'libnucss_engine.a')
    const { architectures, objects } = describe(library)
    expect(architectures, abi).toEqual([architecture])
    expect(objects.every((item) => item.format === 'elf'), abi).toBe(true)
    expect(objects.filter((item) => item.debug).length, `${abi}: objects with debug information`).toBe(0)
  }
  expect(readFileSync(join(directory, 'android/include/nucss_engine.h'), 'utf8')).toBe(header)
})

for (const [role, product, minimum] of [['rn', 'NucssRn', '16.0'], ['rn-lite', 'NucssRnLite', '15.1']] as const) {
  test(`${role} ships a SwiftPM product matching its pod and native sources`, () => {
    const { directory, files } = unpacked[role]
    expect(files).toContain(`${product}.podspec`)
    expect(files).toContain('Package.swift')
    if (process.platform !== 'darwin') return

    // Describe the packed product without resolving the host app's React Native packages.
    const result = Bun.spawnSync(['swift', 'package', '--disable-automatic-resolution', 'describe', '--type', 'json'], { cwd: directory })
    expect(result.exitCode, result.stderr.toString()).toBe(0)
    const graph = JSON.parse(result.stdout.toString()) as {
      platforms: { name: string; version: string }[]
      targets: { path: string; sources: string[]; type: string; product_memberships?: string[] }[]
    }
    expect(graph.platforms).toContainEqual({ name: 'ios', version: minimum })
    const targets = graph.targets.filter(target => target.product_memberships?.includes(product))
    expect(targets.filter(target => target.type === 'binary').map(target => target.path)).toEqual([`ios/${product}.xcframework`])
    const sources = targets.flatMap(target => target.sources.map(file => join(target.path, file)))
    expect(sources.sort()).toEqual(files.filter(file => /^(cpp|ios)\/.*\.(cpp|m|mm|swift)$/.test(file)))
  }, 30_000)
}

test('the rn-lite runtime: every slice, its architecture, its header, no debug information, no taffy', () => {
  const { directory } = unpacked['rn-lite']
  const header = readFileSync(join(root, 'crates/nucss-rn/include/nucss_rn.h'), 'utf8')
  const framework = join(directory, 'ios/NucssRnLite.xcframework')
  const plist = readFileSync(join(framework, 'Info.plist'), 'utf8')
  const identifiers = Array.from(plist.matchAll(/<key>LibraryIdentifier<\/key>\s*<string>([^<]+)<\/string>/g), (match) => match[1]!).sort()
  const simulator = identifiers.find((item) => item.endsWith('-simulator'))
  expect(identifiers).toEqual(['ios-arm64', simulator!].sort())
  expect(['ios-arm64-simulator', 'ios-arm64_x86_64-simulator']).toContain(simulator!)
  const expected: Record<string, Architecture[]> = {
    'ios-arm64': ['arm64'],
    'ios-arm64-simulator': ['arm64'],
    'ios-arm64_x86_64-simulator': ['arm64', 'x86_64'],
  }
  for (const identifier of identifiers) {
    const library = join(framework, identifier, 'libnucss_rn.a')
    const { architectures, objects } = describe(library)
    expect(architectures, identifier).toEqual(expected[identifier]!)
    expect(objects.every((item) => item.format === 'macho'), identifier).toBe(true)
    const built = objects.filter((item) => item.platform !== undefined)
    expect(built.length, identifier).toBeGreaterThan(0)
    for (const item of built) {
      expect(item.platform, identifier).toBe(identifier === 'ios-arm64' ? 2 : 7)
      expect(Number.parseFloat(item.minimum!), `${identifier} minimum iOS ${item.minimum}`).toBeLessThanOrEqual(15.1)
    }
    expect(objects.filter((item) => item.debug).length, `${identifier}: objects with debug information`).toBe(0)
    expect(readFileSync(join(framework, identifier, 'Headers/nucss_rn.h'), 'utf8'), identifier).toBe(header)
    expect(readFileSync(library).includes('taffy'), `${identifier}: unexpected taffy symbol`).toBe(false)
  }
  const android: Record<string, Architecture> = { 'arm64-v8a': 'arm64', x86_64: 'x86_64' }
  expect(readdirSync(join(directory, 'android/prebuilt')).sort()).toEqual(['arm64-v8a', 'include', 'x86_64'])
  for (const [abi, architecture] of Object.entries(android)) {
    const library = join(directory, 'android/prebuilt', abi, 'libnucss_rn.a')
    const { architectures, objects } = describe(library)
    expect(architectures, abi).toEqual([architecture])
    expect(objects.every((item) => item.format === 'elf'), abi).toBe(true)
    expect(objects.filter((item) => item.debug).length, `${abi}: objects with debug information`).toBe(0)
    expect(readFileSync(library).includes('taffy'), `${abi}: unexpected taffy symbol`).toBe(false)
  }
  expect(readFileSync(join(directory, 'android/prebuilt/include/nucss_rn.h'), 'utf8')).toBe(header)
})

test('the rn full runtime: every slice, its architecture, its header, no debug information, includes taffy', () => {
  const { directory } = unpacked.rn
  const header = readFileSync(join(root, 'crates/nucss-rn/include/nucss_rn.h'), 'utf8')
  const framework = join(directory, 'ios/NucssRn.xcframework')
  const plist = readFileSync(join(framework, 'Info.plist'), 'utf8')
  const identifiers = Array.from(plist.matchAll(/<key>LibraryIdentifier<\/key>\s*<string>([^<]+)<\/string>/g), (match) => match[1]!).sort()
  const simulator = identifiers.find((item) => item.endsWith('-simulator'))
  expect(identifiers).toEqual(['ios-arm64', simulator!].sort())
  expect(['ios-arm64-simulator', 'ios-arm64_x86_64-simulator']).toContain(simulator!)
  const expected: Record<string, Architecture[]> = {
    'ios-arm64': ['arm64'],
    'ios-arm64-simulator': ['arm64'],
    'ios-arm64_x86_64-simulator': ['arm64', 'x86_64'],
  }
  for (const identifier of identifiers) {
    const library = join(framework, identifier, 'libnucss_rn.a')
    const { architectures, objects } = describe(library)
    expect(architectures, identifier).toEqual(expected[identifier]!)
    expect(objects.every((item) => item.format === 'macho'), identifier).toBe(true)
    const built = objects.filter((item) => item.platform !== undefined)
    expect(built.length, identifier).toBeGreaterThan(0)
    for (const item of built) {
      expect(item.platform, identifier).toBe(identifier === 'ios-arm64' ? 2 : 7)
      expect(Number.parseFloat(item.minimum!), `${identifier} minimum iOS ${item.minimum}`).toBeLessThanOrEqual(16)
    }
    expect(objects.filter((item) => item.debug).length, `${identifier}: objects with debug information`).toBe(0)
    expect(readFileSync(join(framework, identifier, 'Headers/nucss_rn.h'), 'utf8'), identifier).toBe(header)
    expect(readFileSync(library).includes('taffy'), `${identifier}: expected taffy symbol in full runtime`).toBe(true)
  }
  const android: Record<string, Architecture> = { 'arm64-v8a': 'arm64', x86_64: 'x86_64' }
  expect(readdirSync(join(directory, 'android/prebuilt')).sort()).toEqual(['arm64-v8a', 'include', 'x86_64'])
  for (const [abi, architecture] of Object.entries(android)) {
    const library = join(directory, 'android/prebuilt', abi, 'libnucss_rn.a')
    const { architectures, objects } = describe(library)
    expect(architectures, abi).toEqual([architecture])
    expect(objects.every((item) => item.format === 'elf'), abi).toBe(true)
    expect(objects.filter((item) => item.debug).length, `${abi}: objects with debug information`).toBe(0)
    expect(readFileSync(library).includes('taffy'), `${abi}: expected taffy symbol in full runtime`).toBe(true)
  }
  expect(readFileSync(join(directory, 'android/prebuilt/include/nucss_rn.h'), 'utf8')).toBe(header)
})

test('the CSS compiler is the plugin\'s version', async () => {
  const checks: Array<{ role: 'main' | 'rn-shared'; compiler: string; wasm: string }> = [
    { role: 'main', compiler: 'bundler/compiler.ts', wasm: 'bundler/nuc_css.wasm' },
    { role: 'rn-shared', compiler: 'metro/compiler.js', wasm: 'metro/nuc_css.wasm' },
  ]
  for (const item of checks) {
    const { directory } = unpacked[item.role]
    const source = readFileSync(join(directory, item.compiler), 'utf8')
    const expected = Number.parseInt(/const ABI_VERSION = (\d+)/.exec(source)![1]!, 10)
    const module = new WebAssembly.Module(readFileSync(join(directory, item.wasm)))
    // The module's imports are the plugin's callbacks; reading the version calls none of them.
    const imports: Record<string, Record<string, () => number>> = {}
    for (const imp of WebAssembly.Module.imports(module)) (imports[imp.module] ??= {})[imp.name] = () => 0
    const instance = new WebAssembly.Instance(module, imports)
    const version = (instance.exports.nuc_abi_version as () => number)()
    expect(version, item.role).toBe(expected)
  }
})

test('the native tarballs stay under 15 MB', () => {
  expect(sizes.main!.packed).toBeLessThan(15_000_000)
  expect(sizes['rn-lite']!.packed).toBeLessThan(15_000_000)
  expect(sizes.rn!.packed).toBeLessThan(15_000_000)
})
