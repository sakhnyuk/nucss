import { afterEach, expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { write } from '../rn-compat/project'
import { json, root, type Archives } from '../rn-compat/verify'
import { checkSheet, checkStartup, moduleSource } from './bundle.cjs'
import { hash, outside, type Inputs, type Project } from './io'
import { newObservations, verifyObservations, verifyQuick } from './report'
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

const rn = '0.88.2'
const origin = 'http://localhost:4567'
const name = '@nucss/rn-lite'
const shared = '@nucss/rn-shared'
const tailwind = '@nucss/tailwind'
const inputs: Inputs = { publisher: { commit: 'abc', tree: 'def' }, tool: { commit: 'ghi', tree: 'jkl' }, sums: 'abc', all: {} }
const project: Project = { inputs, rn, profile: 'lite', kind: 'bare', id: 'consumer' }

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
