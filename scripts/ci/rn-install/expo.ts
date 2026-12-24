import assert from 'node:assert/strict'
import { copyFileSync, existsSync, mkdirSync, realpathSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { write } from '../rn-compat/project'
import { json, profiles, read, type Profile } from '../rn-compat/verify'
import { hash, here, output, run } from './io'
import { releases, type Selection } from './matrix'

export const routes = ['app/index.tsx', 'app/probe.tsx', 'app/_layout.tsx']

export function routerFixture(app: string) {
  mkdirSync(join(app, 'app'))
  writeFileSync(join(app, 'index.js'), "import 'expo-router/entry'\n")
  writeFileSync(join(app, 'app/index.tsx'), "export { default } from '../App'\n")
  writeFileSync(join(app, 'app/_layout.tsx'), [
    "import { Stack } from 'expo-router'",
    "export default function Layout() { return <Stack id='root' screenOptions={{ headerShown: false }} /> }", '',
  ].join('\n'))
  copyFileSync(join(here, 'fixtures/Router.tsx'), join(app, 'app/probe.tsx'))
  const file = join(app, 'App.tsx')
  writeFileSync(file, "import { router } from 'expo-router'\n" + read(file).replace('<Cold />',
    '<Cold />\n      <Text className="button" onPress={() => router.push("/probe")}>Router checks</Text>'))
  const css = join(app, 'styles.css')
  writeFileSync(css, read(css) + [
    '', '.router-card { display: flex; flex-direction: column; width: 256px; background-color: #f1efdf; }',
    '.router-row { width: 240px; height: 36px; background-color: #8ee0c0; }', '',
  ].join('\n'))
  const ts = join(app, 'tsconfig.json')
  write(ts, { ...json(ts), include: ['App.tsx', 'app/**/*.tsx'] })
}

export function expoVersions(app: string, sdk: keyof typeof releases) {
  const modules = join(app, 'node_modules')
  const supported = json(join(modules, 'expo/bundledNativeModules.json'))
  const pkg = json(join(app, 'package.json'))
  const lock = json(join(app, 'package-lock.json')).packages
  const installed: Record<string, string> = {}
  for (const [key, version] of Object.entries(releases[sdk])) {
    assert.equal(pkg.dependencies[key], version, key + ' pin')
    assert.equal(lock[''].dependencies[key], version, key + ' lock pin')
    if (key !== 'expo') assert(Bun.semver.satisfies(version, supported[key]), key + ' unsupported by Expo SDK ' + sdk)
    const path = join(modules, key)
    assert.equal(realpathSync(path), path, key + ' must resolve locally')
    installed[key] = json(join(path, 'package.json')).version
    assert.equal(installed[key], version, key + ' installation')
    assert.equal(lock['node_modules/' + key].version, version, key + ' lock')
  }
  // The registry worker survives npm installs. Resolve from Expo in a fresh Node process.
  const cli = output('node', '-p', "require.resolve('@expo/cli/package.json', { paths: [process.argv[1]] })", join(modules, 'expo'))
  assert(cli.startsWith(modules + '/'))
  installed['@expo/cli'] = json(cli).version
  assert.equal(lock[cli.slice(app.length + 1, -'/package.json'.length)].version, installed['@expo/cli'])
  return installed
}

// Upgrade the same disposable CNG project, retaining the old dependency lock and native configuration as evidence.
export function startUpgrade(work: string, app: string, name: string, npm: string[]) {
  const before = join(work, 'sdk58')
  mkdirSync(before)
  run(app, join(before, 'npm.log'), 'npm', [...npm, name])
  const installed = expoVersions(app, '58')
  run(app, join(before, 'prebuild.log'), join(app, 'node_modules/.bin/expo'), ['prebuild', '--no-install', '--platform', 'all'])
  assert.equal(json('app.json').expo.ios.useCocoaPods, undefined)
  assert(read('ios/Podfile').includes('use_expo_modules!'))
  assert(!existsSync('ios/ReactNativeSPM'))
  for (const file of ['app.json', 'package.json', 'package-lock.json', 'ios/Podfile', 'android/gradle.properties']) {
    copyFileSync(file, join(before, file.split('/').pop()!))
  }
  write(join(before, 'versions.json'), installed)
  const pkg = json('package.json')
  write('package.json', { ...pkg, dependencies: { ...pkg.dependencies, ...releases['59'] } })
  routerFixture(app)
}

export function checkProduct(graph: string, profile: Profile) {
  const { pod } = profiles[profile]
  const product = '.product(name: "' + pod + '", package: "' + pod + '")'
  assert.equal(graph.split(product).length, 2, 'expected one SwiftPM product for ' + pod)
}

export function checkAbis(properties: string) {
  const abis = [...properties.matchAll(/^[ \t]*reactNativeArchitectures[ \t]*[=:][ \t]*(.*)$/gm)]
  assert.equal(abis.length, 1, 'expected one ABI setting from the config plugin')
  const value = abis[0][1].trim()
  assert.deepEqual(value.split(',').sort(), ['arm64-v8a', 'x86_64'])
  return value
}

export function checkManager(app: string, stem: string, profile: Profile, manager: Selection['manager']) {
  const ios = join(app, 'ios')
  const project = read(join(ios, stem + '.xcodeproj/project.pbxproj'))
  const swift = manager === 'swiftpm'
  assert.equal(project.includes('ReactNativeSPM'), swift, 'wrong iOS dependency manager in Xcode')
  if (swift) {
    const { name, pod } = profiles[profile]
    const dir = join(ios, 'build/generated/autolinking')
    const graph = join(dir, 'Package.swift')
    assert(!existsSync(join(ios, 'Pods')), 'unexpected CocoaPods integration')
    assert.equal(realpathSync(join(dir, 'libs', pod)), join(app, 'node_modules', name))
    checkProduct(read(graph), profile)
    return hash(graph)
  }
  const podfile = read(join(ios, 'Podfile'))
  if (stem === 'Consumer') assert(podfile.includes('use_expo_modules!'))
}
