import assert from 'node:assert/strict'
import { readdirSync, realpathSync } from 'node:fs'
import { join } from 'node:path'
import { json, profiles, type Archives, type Profile } from '../rn-compat/verify'
import { tailwind } from './io'

export function checkConsumer(app: string, selected: Archives, origin: string, profile: Profile, rn: string) {
  const pkg = json(join(app, 'package.json'))
  const lock = json(join(app, 'package-lock.json')).packages
  const { name, spec } = profiles[profile]
  const tw = tailwind in selected
  const direct = { [name]: selected[name].version, ...(tw && { [tailwind]: selected[tailwind].version }) }
  for (const manifest of [pkg, lock['']]) {
    assert(!manifest.overrides && !manifest.workspaces, 'unexpected overrides or workspace')
    for (const section of ['dependencies', 'devDependencies', 'optionalDependencies', 'peerDependencies']) {
      const deps = Object.entries(manifest[section] ?? {}).filter(([id]) => id.startsWith('@nucss/'))
      assert.deepEqual(Object.fromEntries(deps), section === 'dependencies' ? direct : {}, 'unexpected direct packages')
    }
    assert.equal(manifest.dependencies['react-native'], rn)
    assert.equal(manifest.dependencies.tailwindcss, tw ? '4.3.5' : undefined, 'direct tailwindcss')
  }
  for (const entry of Object.values<any>(lock)) {
    assert(!entry.link && !/^(file:|link:|workspace:)/.test(entry.resolved ?? ''), 'linked dependency')
  }
  const ids = Object.keys(selected).sort()
  assert.deepEqual(ids, [...Object.keys(direct), '@nucss/rn-shared'].sort())
  assert.deepEqual(Object.keys(lock).filter(k => k.includes('node_modules/@nucss/')).sort(),
    ids.map(id => 'node_modules/' + id), 'unexpected or nested nucss dependency')
  const modules = join(app, 'node_modules')
  assert.deepEqual(readdirSync(join(modules, '@nucss')).map(id => '@nucss/' + id).sort(), ids)
  for (const id of [...ids, 'react', 'react-native', '@react-native/codegen', ...(tw ? ['tailwindcss'] : [])]) {
    const path = join(modules, id)
    assert.equal(realpathSync(path), path, id + ' must resolve inside this app')
    const installed = json(join(path, 'package.json'))
    const entry = lock['node_modules/' + id]
    assert.equal(installed.name, id)
    assert.equal(installed.version, entry.version)
    if (id in selected) {
      assert.equal(entry.version, selected[name].version)
      assert.equal(entry.version, selected[id].version)
      assert.equal(new URL(entry.resolved).origin, origin, id + ' registry')
      assert.equal(entry.integrity, selected[id].integrity, id + ' integrity')
    } else {
      assert.equal(entry.version, pkg.dependencies[id] ?? rn, id + ' version')
    }
    if (id === name) {
      assert.equal(installed.dependencies['@nucss/rn-shared'], installed.version)
      assert.equal(installed.codegenConfig.name, spec)
    }
  }
}

export function checkLinks(config: any, app: string, profile: Profile) {
  const { name, pod } = profiles[profile]
  const dir = join(app, 'node_modules', name)
  assert.deepEqual(Object.keys(config.dependencies).filter(id => id.startsWith('@nucss/')), [name])
  const dep = config.dependencies[name]
  assert.equal(realpathSync(dep.root), dir)
  assert.equal(realpathSync(dep.platforms.ios.podspecPath), join(dir, pod + '.podspec'))
  assert.equal(realpathSync(dep.platforms.android.sourceDir), join(dir, 'android'))
}

const expected = {
  invalid: [[9, 2769], [10, 2769]],
  required: [[10, 2741], [11, 2322], [12, 2741]],
}

export function checkErrors(file: keyof typeof expected, log: string) {
  const errors = [...log.matchAll(/^(.+?)\((\d+),\d+\): error TS(\d+):/gm)]
  assert.equal(errors.length, log.match(/error TS/g)?.length, 'unexpected TypeScript diagnostic')
  assert.deepEqual(errors.map(([, path, line, code]) => [path, +line, +code]),
    expected[file].map(([line, code]) => [file + '.tsx', line, code]), 'wrong TypeScript failure')
}

export function checkR8(log: string, mapping: string) {
  assert(/^> Task :app:minifyReleaseWithR8\s*$/m.test(log), 'R8 task did not run')
  assert(/^# compiler: R8\s*$/m.test(mapping) && /^\S+ -> \S+:$/m.test(mapping), 'missing R8 mapping')
}
