import assert from 'node:assert/strict'
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { project, renderSample, write } from '../rn-compat/project'
import { json, profiles, read, type Profile } from '../rn-compat/verify'
import { hash, here, run, tailwind, type Inputs, type Project } from './io'
import { managerSetting, releases, type Selection } from './matrix'
import { checkAbis, checkManager, routerFixture, routes, expoVersions } from './expo'
import { verifySteps } from './report'

function expoProject(app: string, profile: Profile, options: Selection) {
  const { name } = profiles[profile]
  const sdk = options.upgradeFrom ?? options.sdk!
  const id = 'com.nucss.expo.' + profile
  mkdirSync(app)
  write(join(app, 'package.json'), {
    name: 'consumer', private: true, version: '1.0.0', main: 'index.js',
    dependencies: releases[sdk],
    devDependencies: { '@types/react': '^19.2.0', typescript: '5.9.3' },
  })
  write(join(app, 'app.json'), { expo: {
    name: 'Consumer', slug: 'consumer', version: '1.0.0', userInterfaceStyle: 'automatic',
    android: { package: id }, ios: { bundleIdentifier: id, ...managerSetting(options) }, plugins: [name],
  } })
  write(join(app, 'tsconfig.json'), { extends: 'expo/tsconfig.base',
    compilerOptions: { jsx: 'react-jsx', jsxImportSource: name, types: ['react-native', name + '/css'] }, include: ['App.tsx'] })
  writeFileSync(join(app, 'metro.config.js'), [
    "const { getDefaultConfig } = require('expo/metro-config')",
    "const { withNucss } = require('" + name + "/metro')",
    "module.exports = withNucss({ ...getDefaultConfig(__dirname), maxWorkers: 2 })", '',
  ].join('\n'))
  writeFileSync(join(app, 'index.js'), "import { registerRootComponent } from 'expo'\nimport App from './App'\nregisterRootComponent(App)\n")
  renderSample(app, profile, false)
  return id
}

function addChecks(app: string, name: string) {
  const source = join(app, 'App.tsx')
  const css = join(app, 'styles.css')
  const code = read(source)
  assert(code.includes('{/* COLD */}') && code.includes('{/* CHECKS */}'))
  writeFileSync(source, "import {Cold, Checks} from './Checks'\n" +
    code.replace('{/* COLD */}', '<Cold />').replace('{/* CHECKS */}', '<Checks />'))
  writeFileSync(join(app, 'Checks.tsx'), read(join(here, 'fixtures/Checks.tsx')).replaceAll('@PROFILE@', name))
  writeFileSync(join(app, 'hi.css'), '.hi { opacity: .625 }\n')
  writeFileSync(css, read(join(here, 'fixtures/styles.css')) + read(css))
}

// Do not let the consumer or a transitive postinstall silently depend on a publisher's Rust tools.
export function consumerEnv(work: string) {
  const guards = join(work, 'guards')
  if (!existsSync(guards)) {
    mkdirSync(guards)
    for (const binary of ['cargo', 'rustc', 'rustup']) {
      const path = join(guards, binary)
      writeFileSync(path, '#!/bin/sh\necho "$0" >> "$(dirname "$0")/../rust-used"\nexit 1\n')
      chmodSync(path, 0o755)
    }
  }
  for (const key of Object.keys(process.env)) {
    if (/^(npm_config_|npm_token$|node_auth_token$|node_path$|cargo$|rustc$)/i.test(key)) delete process.env[key]
  }
  Object.assign(process.env, { PATH: guards + ':' + process.env.PATH, CI: '1', EXPO_NO_TELEMETRY: '1',
    npm_config_userconfig: '/dev/null', npm_config_globalconfig: join(guards, 'global.npmrc') })
}

function prebuild(work: string, app: string, profile: Profile, options: Selection) {
  const expo = join(app, 'node_modules/.bin/expo')
  const lock = hash(join(app, 'package-lock.json'))
  const resolved = expoVersions(app, options.sdk!)
  const config = json(join(app, 'app.json')).expo
  assert.equal(config.ios.useCocoaPods, managerSetting(options).useCocoaPods)
  assert.deepEqual(json(join(app, 'app.json')).expo.plugins, [[profiles[profile].name, { tailwind: true }]])
  run(app, join(work, 'expo-config.log'), expo, ['config', '--type', 'prebuild', '--json'])
  run(app, join(work, 'prebuild.log'), expo, ['prebuild', '--clean', '--no-install', '--platform', 'all'])
  const properties = join(app, 'android/gradle.properties')
  const abis = checkAbis(read(properties))
  const graph = checkManager(app, 'Consumer', profile, options.manager)
  let repeat: string | undefined
  if (options.sdk === '59') {
    // SDK 59 cleans by default. Prove both native projects survived the second pass.
    const markers = ['android', 'ios'].map(dir => join(app, dir, '.nucss-prebuild'))
    const log = join(work, 'prebuild-repeat.log')
    try {
      for (const path of markers) writeFileSync(path, lock, { flag: 'wx' })
      run(app, log, expo, ['prebuild', '--no-clean', '--no-install', '--platform', 'all'])
      for (const path of markers) assert.equal(read(path), lock)
      assert.equal(checkAbis(read(properties)), abis)
      assert.equal(checkManager(app, 'Consumer', profile, options.manager), graph)
      repeat = hash(log)
    } finally {
      for (const path of markers) rmSync(path, { force: true })
    }
  }
  assert.equal(json(join(app, 'app.json')).expo.ios.useCocoaPods, managerSetting(options).useCocoaPods)
  assert.equal(hash(join(app, 'package-lock.json')), lock, 'Expo changed the lock')
  const gradle = read(join(app, 'android/app/build.gradle'))
  const flag = ['android.enableMinifyInReleaseBuilds', 'android.enableProguardInReleaseBuilds'].find(key => gradle.includes(key))
  assert(flag, 'Expo template has no known Release minification flag')
  const project = read(join(app, 'ios/Consumer.xcodeproj/project.pbxproj'))
  const targets = [...project.matchAll(/IPHONEOS_DEPLOYMENT_TARGET = ([\d.]+);/g)].map(m => m[1])
  assert(targets.length && targets.every(v => parseFloat(v) >= (profile === 'full' ? 16 : 15.1)))
  for (const file of ['app.json', 'ios/Consumer/Info.plist', 'android/gradle.properties']) {
    copyFileSync(join(app, file), join(work, file.split('/').pop()!))
  }
  write(join(work, 'prebuild.json'), { ...options, profile, flag, targets, graph, resolved, abis, lock, repeat, properties: hash(properties) })
}

export function prepare(work: string, inputs: Inputs, options: Selection, profile: Profile, kind: Project['kind']) {
  const { name } = profiles[profile]
  const app = join(work, 'app')
  const scratch = mkdtempSync(join(work, 'scratch-'))
  const original = { ...process.env }
  try {
    consumerEnv(work)
    process.env.npm_config_cache = join(scratch, 'tools-cache')
    const id = kind === 'expo' ? expoProject(app, profile, options) : project(work, options.rn, profile, false).id
    write(join(work, 'project.json'), { inputs, ...options, profile, kind, id })
    if (kind !== 'missing') addChecks(app, name)
    if (options.sdk === '59' && !options.upgradeFrom) routerFixture(app)
    const names = kind === 'missing' ? [name] : [name, '@nucss/rn-shared', tailwind]
    run(work, join(work, 'registry.log'), 'bash',
      [join(here, 'registry.sh'), work, scratch, ...names.map(id => inputs.all[id].file)])
    assert(!existsSync(join(scratch, 'registry/npmrc')) && !existsSync(join(scratch, 'consumer.npmrc')))
    assert(!existsSync(join(work, 'rust-used')), 'unexpected Rust tool invocation')
    if (kind === 'missing') {
      assert.equal(json(join(work, 'steps.json')).missing, hash(join(work, 'missing.log')))
      return
    }
    verifySteps(work)
    if (kind === 'expo') prebuild(work, app, profile, options)
    else {
      if (options.manager === 'swiftpm') {
        const cli = join(app, 'node_modules/.bin/react-native')
        run(app, join(work, 'spm-sync.log'), cli, ['spm', 'sync', '--yes'])
        run(app, join(work, 'spm-add.log'), cli, ['spm', 'add', '--deintegrate', '--yes'])
        checkManager(app, 'HelloWorld', profile, options.manager)
      }
      for (const file of ['Info.plist', 'AppDelegate.swift', 'SceneDelegate.swift']) {
        const path = join(app, 'ios/HelloWorld', file)
        if (existsSync(path)) copyFileSync(path, join(work, file))
      }
    }
    if (options.sdk === '59') {
      mkdirSync(join(work, 'routes'))
      for (const route of routes) copyFileSync(join(app, route), join(work, 'routes', route.split('/')[1]))
    }
    for (const file of ['index.js', 'styles.css', 'hi.css', 'utilities.css', 'Checks.tsx']) copyFileSync(join(app, file), join(work, file))
  } finally {
    for (const key of Object.keys(process.env)) if (!(key in original)) delete process.env[key]
    Object.assign(process.env, original)
    rmSync(scratch, { recursive: true, force: true })
  }
}
