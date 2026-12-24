import assert from 'node:assert/strict'
import { existsSync, realpathSync } from 'node:fs'
import { join } from 'node:path'
import { write } from '../rn-compat/project'
import { checkPods, json, nonempty, profiles, read } from '../rn-compat/verify'
import { cells, managerSetting, releases, supportsAndroid } from './matrix'
import { checkR8 } from './verify'
import { checkAbis, checkProduct } from './expo'
import { hash, platforms, subset, tailwind, type Inputs, type Platform, type Project, type RN } from './io'

// Deliberately independent of the steps emitted by the runner.
const files = {
  install: 'package-lock.json', types: 'types.log', link: 'link.json', ios: 'ios.json', android: 'android.json',
}
const cases = { consumer: 'consumer.log', forwarding: 'forwarding.log', invalid: 'invalid.log', required: 'required.log' }
export function verifySteps(work: string) {
  const expected: Record<string, string> = {}
  for (const phase of ['plain', 'tailwind']) {
    const checks = { ...files, ...(phase === 'plain' && cases),
      ...(json(join(work, 'project.json')).kind === 'expo' && { 'link-android': 'link-android.json' }) }
    for (const [key, file] of Object.entries(checks)) {
      const path = join(work, phase, file)
      nonempty(path)
      expected[phase + '/' + key] = hash(path)
    }
    for (const platform of platforms) {
      const proof = json(join(work, phase, platform + '.json'))
      assert(proof.phase === phase && proof.rules > 0 && proof.bytes > 20, 'invalid stylesheet proof')
    }
  }
  assert.deepEqual(json(join(work, 'steps.json')), expected, 'incomplete consumer checks')
  return expected
}

export function verifyQuick(out: string, inputs: Inputs, rn: RN) {
  const results = []
  for (const profile of ['full', 'lite'] as const) {
    const work = join(out, profile)
    const project: Project = json(join(work, 'project.json'))
    const result = json(join(work, 'result.json'))
    assert.deepEqual(project.inputs, inputs)
    assert.equal(project.rn, rn)
    assert.equal(project.kind, 'bare')
    assert.equal(project.profile, profile)
    assert.equal(result.profile, profile)
    assert.equal(result.commit, inputs.publisher.commit)
    for (const platform of platforms) {
      for (const phase of ['plain', 'tailwind']) {
        assert.equal(json(join(work, phase, platform + '.json')).name, profiles[profile].name)
      }
    }
    results.push({ profile, rn, checks: verifySteps(work) })
  }
  const missing = join(out, 'missing')
  const control = json(join(missing, 'project.json'))
  assert.equal(control.kind, 'missing')
  assert.deepEqual(control.inputs, inputs)
  assert.equal(json(join(missing, 'steps.json')).missing, hash(join(missing, 'missing.log')))
  return results
}

export function required(project: Project, platform: Platform) {
  const checks = ['launch', 'first-style', 'theme', 'text', 'touch', 'modal', 'css', 'tailwind']
  if (project.kind === 'bare' && project.rn !== '0.87.0') {
    checks.push('inline', 'rows', 'selection', 'shadow', 'background', 'density', 'gap', 'motion',
      'unstyled', project.profile === 'full' ? 'grid-paint' : 'yoga')
    if (platform === 'android') {
      checks.push('remount', 'activity', 'reset', 'opacity', 'parent')
      if (project.rn === '0.86.3') checks.push('clipped')
    }
    if (project.profile === 'lite' && project.rn === '0.88.2') checks.push('hmr-change', 'hmr-remove')
  }
  if (project.sdk === '59') {
    checks.push('remount', 'inline', 'activity', 'rows', 'layout', 'router-navigation', 'router-expansion')
    if (platform === 'ios') checks.push('router-wrapper')
    if (project.manager === 'swiftpm') checks.push('hmr-change', 'hmr-remove')
  }
  return checks
}

export function newObservations(project: Project) {
  const selected = platforms.filter(platform => platform === 'ios' || supportsAndroid(project))
  return Object.fromEntries(selected.map(platform => [platform, {
    ...(required(project, platform).includes('hmr-change') && { debug: '' }),
    os: '', density: 0, release: '', checks: Object.fromEntries(required(project, platform).map(key => [
      key, { status: 'open', notes: '', evidence: [] },
    ])),
  }]))
}

export function verifyObservations(work: string, project: Project, platform: Platform, record: any, builds: any) {
  assert(record.os?.trim() && record.density > 0, 'missing device OS or density')
  const release = builds[platform]
  assert(release?.configuration === 'Release' && release.abi && release.digest, 'missing Release build')
  assert.equal(record.release, release.digest, 'wrong Release binary')
  const keys = required(project, platform)
  if (keys.includes('hmr-change')) {
    const debug = builds[platform + '-debug']
    assert(debug?.configuration === 'Debug' && debug.digest && debug.abi === release.abi, 'missing HMR build')
    assert.equal(record.debug, debug.digest, 'wrong Debug binary')
  }
  assert.deepEqual(Object.keys(record.checks).sort(), keys.sort())
  for (const key of keys) {
    const check = record.checks[key]
    assert(check.status === 'passed' && check.notes?.trim() && check.evidence?.length, platform + ' ' + key + ' is open')
    for (const item of check.evidence) {
      assert(realpathSync(join(work, item.path)).startsWith(realpathSync(work) + '/'), 'evidence must belong to this cell')
      assert.equal(hash(join(work, item.path)), item.sha256, 'changed observation ' + key)
      nonempty(join(work, item.path))
    }
  }
}

type Cell = ReturnType<typeof cells>[number]

export function checkCell(cell: Cell, project: Project, result: any) {
  for (const key of ['profile', 'rn', 'sdk', 'manager', 'upgradeFrom'] as const) {
    assert.equal(project[key], cell[key], 'wrong project ' + key)
    assert.equal(result[key], cell[key], 'wrong result ' + key)
  }
  assert.equal(project.kind, cell.kind)
  assert.equal(result.id, project.id)
  assert.equal(result.commit, project.inputs.publisher.commit)
  const selected = subset(project.inputs.all, [profiles[cell.profile].name, '@nucss/rn-shared', tailwind])
  assert.deepEqual(result.selected, selected)
}

function verifyBuild(cell: Cell, result: any, key: string) {
  const { work, sdk, platform, profile, manager, rn } = cell
  const build = result.builds?.[key]
  assert(build, 'missing build for ' + key)
  const log = join(work, key + '.log')
  assert.equal(build.log, log)
  assert.equal(hash(log), build.logHash)
  assert.equal(build.projectHash, hash(join(work, 'project.json')))
  assert.equal(build.lock, hash(join(work, 'package-lock.json')))
  assert.equal(build.spec, profiles[profile].spec)
  assert(/^[a-f0-9]{64}$/.test(build.digest), 'missing binary hash')
  if (sdk) assert.equal(build.prebuild, hash(join(work, 'prebuild.json')))
  if (platform === 'ios') {
    if (manager === 'swiftpm') {
      const graph = join(work, key + '-Package.swift')
      assert.equal(hash(graph), build.graph)
      checkProduct(read(graph), profile)
      assert(!build.pods, 'unexpected CocoaPods record')
    } else {
      assert.equal(hash(join(work, 'Podfile.lock')), build.pods)
      checkPods(read(join(work, 'Podfile.lock')), rn, profile, result.selected[profiles[profile].name].version)
    }
  } else if (key === 'android') {
    assert(build.zipalign, 'missing zip alignment check')
    if (sdk) {
      const mapping = join(work, 'mapping.txt')
      assert.equal(build.abi, 'arm64-v8a,x86_64')
      assert.equal(hash(mapping), build.mapping)
      checkR8(read(log), read(mapping))
    }
  }
  if (key === platform) assert(/^[a-f0-9]{64}$/.test(build.bundle), 'missing Release bundle hash')
  // Builds can be pruned after capture. Reject changed artifacts when they are still present.
  if (existsSync(build.artifact)) {
    const file = platform === 'android' ? build.artifact : join(build.artifact, sdk ? 'Consumer' : 'HelloWorld')
    assert.equal(hash(file), build.digest, 'changed application')
    if (key === 'ios') assert.equal(hash(join(build.artifact, 'main.jsbundle')), build.bundle)
  }
}

function checkExpo(cell: Cell, result: any) {
  const { work, sdk, upgradeFrom } = cell
  if (!sdk) return
  const config = json(join(work, 'prebuild.json'))
  for (const key of ['profile', 'rn', 'sdk', 'manager', 'upgradeFrom'] as const) assert.equal(config[key], cell[key])
  assert.equal(config.lock, hash(join(work, 'package-lock.json')))
  assert.equal(config.properties, hash(join(work, 'gradle.properties')))
  assert.equal(config.abis, checkAbis(read(join(work, 'gradle.properties'))))
  if (sdk === '59') assert.equal(config.repeat, hash(join(work, 'prebuild-repeat.log')))
  assert.deepEqual(config.resolved, result.versions)
  for (const [name, version] of Object.entries(releases[sdk])) assert.equal(config.resolved[name], version)
  assert.equal(json(join(work, 'app.json')).expo.ios.useCocoaPods, managerSetting(cell).useCocoaPods)
  if (upgradeFrom) {
    const before = join(work, 'sdk58')
    const lock = json(join(before, 'package-lock.json')).packages
    for (const [name, version] of Object.entries(releases[upgradeFrom])) {
      assert.equal(lock['node_modules/' + name].version, version)
    }
    assert.equal(json(join(before, 'app.json')).expo.ios.useCocoaPods, undefined)
    for (const file of ['Podfile', 'gradle.properties', 'prebuild.log']) nonempty(join(before, file))
  }
}

export function report(out: string, inputs: Inputs) {
  const rows = []
  const upgrades = []
  const errors: string[] = []
  for (const cell of cells(out)) {
    const { work, profile, platform } = cell
    try {
      const project: Project = json(join(work, 'project.json'))
      assert.deepEqual(project.inputs, inputs)
      const result = json(join(work, 'result.json'))
      checkCell(cell, project, result)
      verifySteps(work)
      for (const phase of ['plain', 'tailwind']) {
        assert.equal(json(join(work, phase, platform + '.json')).name, profiles[profile].name)
      }
      assert.equal(hash(join(work, 'package-lock.json')), hash(join(work, 'tailwind/package-lock.json')))
      checkExpo(cell, result)
      verifyBuild(cell, result, platform)
      const hmr = required(project, platform).includes('hmr-change')
      if (hmr) verifyBuild(cell, result, platform + '-debug')
      const record = json(join(work, 'observations.json'))[platform]
      verifyObservations(work, project, platform, record, result.builds)
      const row = { ...cell, versions: result.versions, record, build: result.builds[platform],
        ...(hmr && { debug: result.builds[platform + '-debug'] }) }
      if (cell.upgradeFrom) upgrades.push(row)
      else rows.push(row)
    } catch (error) {
      errors.push(work + '/' + platform + ' ' + error)
    }
  }
  write(join(out, 'matrix.json'), { inputs, rows, upgrades, errors })
  assert.equal(errors.length, 0, errors.join('\n'))
}
