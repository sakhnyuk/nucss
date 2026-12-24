import { afterEach, expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { write } from '../rn-compat/project'
import { json, root, type Archives } from '../rn-compat/verify'
import { checkSheet, checkStartup, moduleSource } from './bundle.cjs'
import { hash, outside, type Inputs, type Project } from './io'
import { cells, managerSetting, select } from './matrix'
import { checkAbis, checkManager, checkProduct } from './expo'
import { checkCell, newObservations, verifyObservations, verifyQuick } from './report'
import { checkConsumer, checkErrors, checkR8 } from './verify'

const dirs: string[] = []
function temp() {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'consumer-test-')))
  dirs.push(dir)
  return dir
}
afterEach(() => {
  for (const path of dirs.splice(0)) rmSync(path, { recursive: true, force: true })
})

test('an iOS Simulator destination leaves Swift macro targets on the host SDK', () => {
  const work = temp()
  mkdirSync(join(work, 'app/ios'), { recursive: true })
  writeFileSync(join(work, 'xcodebuild'), '#!/bin/sh\nprintf "%s\\n" "$@"\n', { mode: 0o755 })
  for (const mode of ['Release', 'Debug']) {
    const result = Bun.spawnSync(['bash', join(import.meta.dir, 'build.sh'), work, 'ios', mode,
      '@nucss/rn', 'arm64', '', '0.89.1', 'swiftpm', 'Consumer'], {
      env: { ...process.env, PATH: work + ':' + process.env.PATH },
    })
    expect(result.exitCode, result.stderr.toString()).toBe(0)
    const args = result.stdout.toString().trim().split('\n')
    expect(args).toContain('Consumer.xcodeproj')
    expect(args[args.indexOf('-destination') + 1]).toBe('generic/platform=iOS Simulator')
    expect(args).not.toContain('-sdk')
    expect(args.some(arg => arg.startsWith('SDKROOT='))).toBe(false)
  }
})

const rn = '0.88.2'
const origin = 'http://localhost:4567'
const name = '@nucss/rn-lite'
const shared = '@nucss/rn-shared'
const tailwind = '@nucss/tailwind'
const inputs: Inputs = { publisher: { commit: 'abc', tree: 'def' }, tool: { commit: 'ghi', tree: 'jkl' }, sums: 'abc', all: {} }
const project: Project = { inputs, rn, manager: 'cocoapods', profile: 'lite', kind: 'bare', id: 'consumer' }

test('both source and tool checkout paths are excluded even through symlinks', () => {
  const work = temp()
  const source = temp()
  symlinkSync(source, join(work, 'linked'))
  expect(() => outside(join(work, 'linked'), source)).toThrow()
  expect(() => outside(root, source)).toThrow()
  expect(outside(work, source)).toBe(work)
})

test('the real registry port, SRI, direct Tailwind dependency and transitive Shared are mandatory', () => {
  const app = temp()
  const deps: Record<string, string> = { [name]: '1.0.0', [tailwind]: '1.0.0', tailwindcss: '4.3.5', 'react-native': rn, react: '19.3.0' }
  const pkg: any = { dependencies: deps }
  const selected: Archives = {}
  const packages: Record<string, any> = { '': pkg }
  for (const [id, version] of Object.entries({ ...deps, [shared]: '1.0.0', '@react-native/codegen': rn })) {
    const path = 'node_modules/' + id
    mkdirSync(join(app, path), { recursive: true })
    write(join(app, path, 'package.json'), { name: id, version, ...(id === name && {
      dependencies: { [shared]: version }, codegenConfig: { name: 'NucRnLiteSpec' },
    }) })
    packages[path] = { version, integrity: id, resolved: origin + '/' + id }
    if (id.startsWith('@nucss/')) selected[id] = { version, integrity: id, file: id }
  }
  const check = () => {
    write(join(app, 'package.json'), pkg)
    write(join(app, 'package-lock.json'), { packages })
    checkConsumer(app, selected, origin, 'lite', rn)
  }
  check()
  pkg.overrides = {}
  expect(check).toThrow(/overrides/)
  delete pkg.overrides
  delete deps.tailwindcss
  expect(check).toThrow(/direct tailwindcss/)
  deps.tailwindcss = '4.3.5'
  deps[shared] = '1.0.0'
  expect(check).toThrow(/direct packages/)
  delete deps[shared]
  const entry = packages['node_modules/' + shared]
  packages['node_modules/other/node_modules/' + shared] = entry
  expect(check).toThrow(/nested/)
  delete packages['node_modules/other/node_modules/' + shared]
  entry.resolved = 'http://localhost:7654/'
  expect(check).toThrow(/registry/)
  entry.resolved = origin
  entry.integrity = 'wrong'
  expect(check).toThrow(/integrity/)
})

test('a type failure must be at both invalid ref sites and nowhere else', () => {
  const errors = [9, 10].map(n => 'invalid.tsx(' + n + ',12): error TS2769: No overload')
  checkErrors('invalid', errors.join('\n'))
  expect(() => checkErrors('invalid', errors[0])).toThrow()
  expect(() => checkErrors('invalid', [...errors, 'error TS5083: missing tsconfig'].join('\n'))).toThrow()
})

test('reject empty, placeholder and substituted payloads and missing startup calls', () => {
  const sheet = { rules: 1, bytes: Buffer.alloc(40), base64: 'sample' }
  checkSheet(sheet, 'sample', 'unused')
  expect(() => checkSheet({ ...sheet, rules: 0 }, 'sample', 'unused')).toThrow(/empty/)
  expect(() => checkSheet(sheet, 'sample unused', 'unused')).toThrow(/token/)
  expect(() => checkSheet(sheet, 'other', 'unused')).toThrow(/differs/)
  const init = '/react-native/src/setup-env.js'
  const boot = '/node_modules/' + name + '/src/bootstrap.ts'
  const entry = '/app/index.js'
  checkStartup([init, boot, entry], name)
  for (const order of [[init, entry], [boot, init, entry], [init, entry, boot], [init, boot, boot, entry]]) {
    expect(() => checkStartup(order, name)).toThrow()
  }
})

test('a skipped or cached shrinker task and stale mapping cannot stand in for R8', () => {
  const log = '> Task :app:minifyReleaseWithR8'
  const map = '# compiler: R8\ncom.example.App -> a:'
  checkR8(log, map)
  for (const status of ['SKIPPED', 'FROM-CACHE', 'UP-TO-DATE']) expect(() => checkR8(log + ' ' + status, map)).toThrow()
  expect(() => checkR8(log, '')).toThrow()
})

test('quick report requires both profiles, both platforms and each actual test log', () => {
  const out = temp()
  for (const profile of ['full', 'lite']) {
    const dir = join(out, profile)
    const steps: Record<string, string> = {}
    for (const phase of ['plain', 'tailwind']) {
      mkdirSync(join(dir, phase), { recursive: true })
      const proofs: Record<string, string> = { install: 'package-lock.json', types: 'types.log', link: 'link.json',
        android: 'android.json', ios: 'ios.json' }
      if (phase === 'plain') for (const test of ['consumer', 'forwarding', 'invalid', 'required']) proofs[test] = test + '.log'
      for (const [step, file] of Object.entries(proofs)) {
        const path = join(dir, phase, file)
        write(path, { phase, name: profile === 'full' ? '@nucss/rn' : name, rules: 2, bytes: 50 })
        steps[phase + '/' + step] = hash(path)
      }
    }
    write(join(dir, 'steps.json'), steps)
    write(join(dir, 'project.json'), { ...project, profile })
    write(join(dir, 'result.json'), { commit: inputs.publisher.commit, profile })
  }
  const missing = join(out, 'missing')
  mkdirSync(missing)
  write(join(missing, 'project.json'), { ...project, kind: 'missing' })
  writeFileSync(join(missing, 'missing.log'), 'E404')
  write(join(missing, 'steps.json'), { missing: hash(join(missing, 'missing.log')) })
  const check = () => verifyQuick(out, inputs, rn)
  expect(check()).toHaveLength(2)
  const path = join(out, 'lite/steps.json')
  const steps = json(path)
  for (const key of ['plain/invalid', 'tailwind/ios']) {
    write(path, { ...steps, [key]: undefined })
    expect(check).toThrow()
  }
  write(path, steps)
  writeFileSync(join(out, 'full/plain/types.log'), 'edited')
  expect(check).toThrow()
  rmSync(join(out, 'full'), { recursive: true })
  expect(check).toThrow()
})

test('only linked device evidence for both Release and clean Lite Debug satisfies HMR', () => {
  const work = temp()
  const file = join(work, 'screen')
  writeFileSync(file, 'observed')
  const record: any = newObservations(project).ios
  const builds = { ios: { configuration: 'Release', abi: 'arm64', digest: 'one' },
    'ios-debug': { configuration: 'Debug', abi: 'arm64', digest: 'two' } }
  const check = () => verifyObservations(work, project, 'ios', record, builds)
  Object.assign(record, { os: 'iOS', density: 3, release: 'one', debug: 'two' })
  expect(check).toThrow()
  for (const key in record.checks) record.checks[key] = {
    status: 'passed', notes: 'observed', evidence: [{ path: 'screen', sha256: hash(file) }],
  }
  check()
  record.debug = 'other'
  expect(check).toThrow(/Debug binary/)
  record.debug = 'two'
  delete record.checks['hmr-remove']
  expect(check).toThrow()
})

test('a Metro mapping can end early but cannot come from an earlier factory', () => {
  const file = {
    getLineAndCharacterOfPosition: (character: number) => ({ line: 0, character }),
    getPositionOfLineAndCharacter: (_line: number, column: number) => column,
  }
  const map = { findEntry: (_line: number, column: number) => column >= 80
    ? { generatedLine: 0, generatedColumn: 80 }
    : { generatedLine: 0, generatedColumn: 50, originalSource: 'global.sheet.js' } }
  expect(moduleSource(map, file, { pos: 20, end: 120 })).toBe('global.sheet.js')
  expect(moduleSource(map, file, { pos: 65, end: 120 })).toBeUndefined()
})

test('SDKs pin RN, select a manager and keep existing Expo apps on their previous default', () => {
  expect(select('expo', {})).toEqual({ rn: '0.88.2', sdk: '58', manager: 'cocoapods' })
  const next = select('expo', { sdk: '59' })
  expect(next).toEqual({ rn: '0.89.1', sdk: '59', manager: 'swiftpm' })
  expect(managerSetting(next)).toEqual({ useCocoaPods: false })
  expect(managerSetting(select('expo', { sdk: '59', 'ios-manager': 'cocoapods' }))).toEqual({ useCocoaPods: true })
  expect(managerSetting(select('expo', { sdk: '59', 'upgrade-from': '58' }))).toEqual({})
  for (const args of [{ sdk: '57' }, { sdk: '58', 'ios-manager': 'swiftpm' }, { sdk: '59', 'upgrade-from': '59' },
    { sdk: '59', 'ios-manager': 'pods' }, { sdk: '59', 'upgrade-from': '58', 'ios-manager': 'cocoapods' }]) {
    expect(() => select('expo', args)).toThrow()
  }
  expect(() => select('bare', { rn, 'ios-manager': 'swiftpm' })).toThrow()
})

test('Release coverage includes 28 rows and four independent upgrades', () => {
  const matrix = cells('/out')
  expect(matrix.filter(x => !x.upgradeFrom)).toHaveLength(28)
  expect(matrix.filter(x => x.upgradeFrom)).toHaveLength(4)
  expect(matrix.filter(x => x.sdk === '59' && !x.upgradeFrom && x.platform === 'android')).toHaveLength(2)
  expect(new Set(matrix.map(x => x.work + '/' + x.platform)).size).toBe(32)
})

test('SDK 59 records Android once and requests HMR only for fresh default projects', () => {
  const app = { ...project, kind: 'expo' as const, ...select('expo', { sdk: '59' }) }
  const fresh = newObservations(app)
  for (const platform of ['ios', 'android']) {
    expect(fresh[platform].checks['router-navigation']).toBeDefined()
    expect(fresh[platform].checks['hmr-change']).toBeDefined()
  }
  const pods = newObservations({ ...app, manager: 'cocoapods' })
  expect(pods.android).toBeUndefined()
  expect(pods.ios.checks['hmr-change']).toBeUndefined()
  const upgrade = newObservations({ ...app, manager: 'cocoapods', upgradeFrom: '58' })
  expect(upgrade.android.checks['hmr-change']).toBeUndefined()
  expect(upgrade.ios.checks['router-wrapper']).toBeDefined()
})

test('reject stale profiles, archives and managers in an otherwise valid SDK 59 cell', () => {
  const cell = cells('/out').find(x => x.sdk === '59' && x.manager === 'swiftpm' && x.platform === 'ios' && x.profile === 'lite')!
  const all = Object.fromEntries([name, shared, tailwind].map(id => [id, { file: id, integrity: id, version: '1.0.0' }]))
  const consumer = { ...cell, id: 'consumer', inputs: { ...inputs, all } }
  const result = { ...cell, id: consumer.id, commit: inputs.publisher.commit, selected: all }
  checkCell(cell, consumer, result)
  for (const changed of [{ manager: 'cocoapods' }, { sdk: '58' }, { rn }, { profile: 'full' }, { commit: 'old' },
    { selected: { ...all, [name]: { ...all[name], integrity: 'old' } } }]) {
    expect(() => checkCell(cell, consumer, { ...result, ...changed })).toThrow()
  }
  expect(() => checkCell(cell, { ...consumer, manager: 'cocoapods' }, result)).toThrow()
})

test('an Xcode reference alone cannot stand in for the SwiftPM product or displace Pods', () => {
  const app = temp()
  const ios = join(app, 'ios')
  const generated = join(ios, 'build/generated/autolinking')
  const product = '.product(name: "NucssRnLite", package: "NucssRnLite")'
  mkdirSync(join(ios, 'Consumer.xcodeproj'), { recursive: true })
  mkdirSync(join(generated, 'libs'), { recursive: true })
  mkdirSync(join(app, 'node_modules', name), { recursive: true })
  symlinkSync(join(app, 'node_modules', name), join(generated, 'libs/NucssRnLite'))
  writeFileSync(join(ios, 'Consumer.xcodeproj/project.pbxproj'), 'ReactNativeSPM')
  writeFileSync(join(ios, 'Podfile'), 'use_expo_modules!')
  const check = () => checkManager(app, 'Consumer', 'lite', 'swiftpm')
  expect(() => checkManager(app, 'Consumer', 'lite', 'cocoapods')).toThrow()
  for (const invalid of ['', product + product]) {
    writeFileSync(join(generated, 'Package.swift'), invalid)
    expect(check).toThrow(/product/)
  }
  writeFileSync(join(generated, 'Package.swift'), product)
  expect(check()).toEqual(hash(join(generated, 'Package.swift')))
  mkdirSync(join(ios, 'Pods'))
  expect(check).toThrow(/CocoaPods/)
})

test('bare CocoaPods projects do not need Expo modules', () => {
  const app = temp()
  for (const stem of ['HelloWorld', 'Consumer']) {
    const dir = join(app, 'ios', stem + '.xcodeproj')
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(dir, 'project.pbxproj'), '')
  }
  writeFileSync(join(app, 'ios/Podfile'), 'use_react_native!')
  expect(() => checkManager(app, 'HelloWorld', 'full', 'cocoapods')).not.toThrow()
  expect(() => checkManager(app, 'Consumer', 'full', 'cocoapods')).toThrow()
})

test('the stored SwiftPM graph must include the selected product exactly once', () => {
  const full = '.product(name: "NucssRn", package: "NucssRn")'
  expect(() => checkProduct(full, 'full')).not.toThrow()
  expect(() => checkProduct(full, 'lite')).toThrow(/product/)
  expect(() => checkProduct(full + full, 'full')).toThrow(/product/)
})

test('Expo prebuild must preserve one setting with both supported ABIs', () => {
  const line = 'reactNativeArchitectures=arm64-v8a,x86_64'
  expect(checkAbis(line)).toBe('arm64-v8a,x86_64')
  for (const properties of ['', line + '\n' + line, line + '\n reactNativeArchitectures = armeabi-v7a', line + ',x86']) {
    expect(() => checkAbis(properties)).toThrow()
  }
})
