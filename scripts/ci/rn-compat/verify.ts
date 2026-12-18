import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFileSync, readdirSync, realpathSync, statSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import roles from '../../release/packages.json'

export const root = realpathSync(resolve(import.meta.dir, '../../..'))
export const read = (path: string) => readFileSync(path, 'utf8')
export const json = (path: string) => JSON.parse(read(path))
export const head = () => execFileSync('git', ['rev-parse', 'HEAD'], { cwd: root, encoding: 'utf8' }).trim()
export const integrity = (bytes: Buffer) => 'sha512-' + createHash('sha512').update(bytes).digest('base64')
export const profiles = {
  full: { name: '@nucss/rn', spec: 'NucRnSpec', pod: 'NucssRn', library: 'libnucss_rn_fabric.so' },
  lite: { name: '@nucss/rn-lite', spec: 'NucRnLiteSpec', pod: 'NucssRnLite', library: 'libnucss_rn_lite_fabric.so' },
}
export type Profile = keyof typeof profiles
export type Archive = { file: string, version: string, integrity: string }
export type Archives = Record<string, Archive>

// Check against the checkout, not just a self-consistent sizes.json and SHA256SUMS.
export function archives(dir: string, commit: string, checkout = root): Archives {
  assert.equal(read(join(dir, 'COMMIT')).trim(), commit, 'tarballs must come from this exact clean commit')
  const sizes = json(join(dir, 'sizes.json'))
  assert.deepEqual(Object.keys(sizes).sort(), Object.keys(roles).sort(), 'unexpected package roles')
  const files = readdirSync(dir).filter(f => f.endsWith('.tgz'))
  const sums = read(join(dir, 'SHA256SUMS')).trimEnd().split('\n')
  const result: Archives = {}
  const expected: string[] = []
  for (const [role, folder] of Object.entries(roles)) {
    const source = json(join(checkout, folder, 'package.json'))
    const { name, version } = source
    const filename = name.slice(1).replace('/', '-') + '-' + version + '.tgz'
    const file = join(dir, filename)
    const bytes = readFileSync(file)
    expected.push(createHash('sha256').update(bytes).digest('hex') + '  ' + filename)
    const entry = sizes[role]
    assert(entry.name === name && entry.version === version && entry.archive === filename && entry.packed === bytes.length,
      'unexpected sizes.json entry for ' + role)
    const manifest = JSON.parse(execFileSync('tar', ['-xzOf', file, 'package/package.json'], { encoding: 'utf8' }))
    assert(manifest.name === name && manifest.version === version && !manifest.private, 'wrong archive for ' + name)
    assert.deepEqual(manifest.dependencies, source.dependencies, name + ' dependencies')
    assert.deepEqual(manifest.peerDependencies, source.peerDependencies, name + ' peer dependencies')
    assert.deepEqual(manifest.peerDependenciesMeta, source.peerDependenciesMeta, name + ' peer metadata')
    assert.deepEqual(manifest.codegenConfig, source.codegenConfig, name + ' codegen')
    result[name] = { file, version, integrity: integrity(bytes) }
  }
  assert.deepEqual(files.sort(), Object.values(result).map(a => basename(a.file)).sort(), 'unexpected tarballs')
  assert.deepEqual(sums.sort(), expected.sort(), 'SHA256SUMS does not match the five tarballs')
  return result
}

export function installed(app: string, rn: string, profile: Profile, selected: Archives) {
  const { name, spec } = profiles[profile]
  const manifest = json(join(app, 'package.json'))
  const lock = json(join(app, 'package-lock.json')).packages
  const modules = join(app, 'node_modules')
  const installedPackage = (id: string) => json(join(modules, id, 'package.json'))
  const direct = Object.keys({ ...manifest.dependencies, ...manifest.devDependencies }).filter(n => n.startsWith('@nucss/'))
  const wanted = [name, ...('@nucss/tailwind' in selected ? ['@nucss/tailwind'] : [])]
  assert.deepEqual(direct.sort(), wanted.sort(), 'install one profile and no direct Shared')
  assert(!manifest.overrides, 'overrides are not allowed')
  assert.deepEqual(Object.keys(selected).sort(), [...wanted, '@nucss/rn-shared'].sort())
  assert.deepEqual(Object.keys(lock).filter(p => p.includes('node_modules/@nucss/')).sort(),
    Object.keys(selected).map(n => 'node_modules/' + n).sort(), 'unexpected or duplicate nucss package')
  for (const [id, archive] of Object.entries(selected)) {
    const entry = lock['node_modules/' + id]
    assert(!entry.link && new URL(entry.resolved).hostname === 'localhost', id + ' must come from the local registry')
    assert.equal(entry.integrity, archive.integrity, id + ' tarball integrity')
    assert.equal(entry.version, archive.version)
    assert.equal(realpathSync(join(modules, id)), join(modules, id), id + ' must be installed in the app')
    const pkg = installedPackage(id)
    assert(pkg.name === id && pkg.version === archive.version, 'unexpected installed ' + id)
  }
  assert.equal(installedPackage(name).codegenConfig.name, spec)
  assert.equal(manifest.dependencies[name], selected[name].version)
  assert.equal(manifest.dependencies['react-native'], rn)
  assert.equal(installedPackage(name).dependencies['@nucss/rn-shared'], selected[name].version)
  assert.equal(selected['@nucss/rn-shared'].version, selected[name].version)
  const versions: Record<string, string> = {}
  for (const id of ['react-native', '@react-native/codegen', '@react-native/gradle-plugin', '@react-native/metro-config',
    '@react-native/babel-preset', '@react-native/typescript-config', 'react', '@react-native-community/cli']) {
    const expected = manifest.dependencies[id] ?? manifest.devDependencies[id] ?? rn
    assert.equal(realpathSync(join(modules, id)), join(modules, id), id + ' must resolve locally')
    const version = installedPackage(id).version
    assert.equal(version, id.startsWith('@react-native/') || id === 'react-native' ? rn : expected, id)
    assert.equal(lock['node_modules/' + id].version, version, id + ' lock')
    versions[id] = version
  }
  return versions
}

export function nonempty(path: string) {
  const stat = statSync(path)
  assert(stat.isFile() && stat.size > 0, 'expected a nonempty file at ' + path)
}

export function checkApk(entries: string[], abi: string, profile: Profile) {
  for (const item of ['assets/index.android.bundle', 'lib/' + abi + '/' + profiles[profile].library]) {
    assert(entries.includes(item), 'missing APK entry ' + item)
  }
}

export function checkPods(lock: string, rn: string, profile: Profile, version: string) {
  const lines = lock.split('\n')
  for (const item of ['React-Core (' + rn + ')', 'ReactCodegen (' + rn + ')', profiles[profile].pod + ' (' + version + ')']) {
    assert(lines.some(line => line === '  - ' + item + ':' || line === '  - ' + item), 'missing Pod ' + item)
  }
}
