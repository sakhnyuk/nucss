import assert from 'node:assert/strict'
import { join } from 'node:path'
import { write } from '../rn-compat/project'
import { json, nonempty, profiles, read, type Profile } from '../rn-compat/verify'
import templates from '../rn-compat/versions.json'
import { checkR8 } from './verify'
import { hash, platforms, targets, type Inputs, type Platform, type Project, type RN } from './io'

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
  return checks
}

export function newObservations(project: Project) {
  const hmr = project.profile === 'lite' && project.rn === '0.88.2' && project.kind === 'bare'
  return Object.fromEntries(platforms.map(platform => [platform, {
    ...(hmr && { debug: '' }),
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
      assert.equal(hash(join(work, item.path)), item.sha256, 'changed observation ' + key)
      nonempty(join(work, item.path))
    }
  }
}

export function report(out: string, inputs: Inputs) {
  const rows = []
  const errors: string[] = []
  function check(work: string, kind: string, rn: string, profile: Profile, platform: Platform) {
    const project: Project = json(join(work, 'project.json'))
    assert.deepEqual(project.inputs, inputs)
    assert.equal(project.kind, kind)
    assert.equal(project.profile, profile)
    assert.equal(project.rn, rn)
    const result = json(join(work, 'result.json'))
    assert.equal(result.commit, inputs.publisher.commit)
    assert.equal(result.id, project.id)
    assert.equal(result.profile, profile)
    assert.equal(result.rn, rn)
    verifySteps(work)
    for (const phase of ['plain', 'tailwind']) {
      assert.equal(json(join(work, phase, platform + '.json')).name, profiles[profile].name)
    }
    const release = result.builds[platform]
    const log = join(work, platform + '.log')
    assert.equal(hash(log), release.logHash)
    if (kind === 'expo' && platform === 'android') {
      const mapping = join(work, 'mapping.txt')
      assert.equal(release.abi, 'arm64-v8a,x86_64')
      assert.equal(hash(mapping), release.mapping)
      checkR8(read(log), read(mapping))
    }
    if (required(project, platform).includes('hmr-change')) {
      const debug = platform + '-debug'
      assert.equal(hash(join(work, debug + '.log')), result.builds[debug].logHash)
    }
    const record = json(join(work, 'observations.json'))[platform]
    verifyObservations(work, project, platform, record, result.builds)
    rows.push({ kind, rn, profile, platform, record, build: result.builds[platform] })
  }
  for (const profile of targets) {
    for (const platform of platforms) {
      const cells = Object.keys(templates).map(rn => ({ kind: 'bare', rn, work: join(out, 'bare', rn, profile) }))
      cells.push({ kind: 'expo', rn: '0.88.2', work: join(out, 'expo', profile) })
      for (const cell of cells) {
        try { check(cell.work, cell.kind, cell.rn, profile, platform) }
        catch (error) { errors.push(cell.work + '/' + platform + ' ' + error) }
      }
    }
  }
  write(join(out, 'matrix.json'), { inputs, rows, errors })
  assert.equal(errors.length, 0, errors.join('\n'))
}
