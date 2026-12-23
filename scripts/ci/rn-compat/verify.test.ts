import { afterEach, expect, test } from 'bun:test'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import roles from '../../release/packages.json'
import { prepareScenes } from './ios'
import { archives, checkApk, checkPods, installed, json, nonempty, root, type Archives } from './verify'

const temporary: string[] = []
function temp() {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'rn-compat-test-')))
  temporary.push(dir)
  return dir
}
afterEach(() => {
  for (const dir of temporary.splice(0)) rmSync(dir, { recursive: true, force: true })
})

test('the complete pack is tied to its commit, five roles, bytes and internal package identities', () => {
  const dir = temp()
  mkdirSync(join(dir, 'package'))
  const sizes: Record<string, any> = {}
  writeFileSync(join(dir, 'COMMIT'), 'abc\n')
  for (const [role, path] of Object.entries(roles)) {
    const source = join(root, path, 'package.json')
    const { name, version } = json(source)
    const archive = name.slice(1).replace('/', '-') + '-' + version + '.tgz'
    copyFileSync(source, join(dir, 'package/package.json'))
    execFileSync('tar', ['-czf', archive, 'package/package.json'], { cwd: dir })
    sizes[role] = { name, version, archive }
  }
  function sign() {
    const sums = Object.values(sizes).map(item => {
      const bytes = readFileSync(join(dir, item.archive))
      item.packed = bytes.length
      return createHash('sha256').update(bytes).digest('hex') + '  ' + item.archive
    })
    writeFileSync(join(dir, 'sizes.json'), JSON.stringify(sizes))
    writeFileSync(join(dir, 'SHA256SUMS'), sums.join('\n') + '\n')
  }
  sign()
  expect(Object.keys(archives(dir, 'abc')).sort()).toEqual(['@nucss/nitro-ui', '@nucss/rn', '@nucss/rn-lite', '@nucss/rn-shared', '@nucss/tailwind'])
  expect(() => archives(dir, 'def')).toThrow(/commit/)
  writeFileSync(join(dir, 'SHA256SUMS'), '')
  expect(() => archives(dir, 'abc')).toThrow(/SHA256SUMS/)
  sign()
  writeFileSync(join(dir, 'extra.tgz'), '')
  expect(() => archives(dir, 'abc')).toThrow(/unexpected tarballs/)
  rmSync(join(dir, 'extra.tgz'))
  copyFileSync(join(dir, sizes['rn-lite'].archive), join(dir, sizes.rn.archive))
  sign()
  expect(() => archives(dir, 'abc')).toThrow(/wrong archive/)
  delete sizes['rn-shared']
  sign()
  expect(() => archives(dir, 'abc')).toThrow(/roles/)
})

test('the installed profile, its transitive Shared and RN tools must match the requested build', () => {
  const app = temp()
  const rn = '0.86.3'
  const selected: Archives = {}
  const lock: Record<string, any> = {}
  const pkg = { dependencies: { react: '19.2.3', 'react-native': rn, '@nucss/rn': '1.0.0' },
    devDependencies: { '@react-native-community/cli': '20.1.0' } }
  function add(name: string, version: string, extra = {}) {
    const dir = join(app, 'node_modules', name)
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(dir, 'package.json'), JSON.stringify({ name, version, ...extra }))
    lock['node_modules/' + name] = { version, integrity: name, resolved: 'http://localhost:1234/' + name }
    if (name.startsWith('@nucss/')) selected[name] = { version, integrity: name, file: name }
  }
  for (const name of ['react-native', '@react-native/codegen', '@react-native/gradle-plugin', '@react-native/babel-preset',
    '@react-native/metro-config', '@react-native/typescript-config']) add(name, rn)
  add('react', '19.2.3')
  add('@react-native-community/cli', '20.1.0')
  add('@nucss/rn', '1.0.0', { codegenConfig: { name: 'NucRnSpec' }, dependencies: { '@nucss/rn-shared': '1.0.0' } })
  add('@nucss/rn-shared', '1.0.0')
  function check() {
    writeFileSync(join(app, 'package.json'), JSON.stringify(pkg))
    writeFileSync(join(app, 'package-lock.json'), JSON.stringify({ packages: lock }))
    return installed(app, rn, 'full', selected)
  }
  expect(check()['react-native']).toBe(rn)
  expect(() => installed(app, rn, 'lite', selected)).toThrow(/profile/)
  lock['node_modules/@nucss/nitro-ui'] = {}
  expect(check).toThrow(/duplicate/)
  delete lock['node_modules/@nucss/nitro-ui']
  const shared = lock['node_modules/@nucss/rn-shared']
  shared.integrity = 'other'
  expect(check).toThrow(/integrity/)
  shared.integrity = '@nucss/rn-shared'
  add('@react-native/codegen', '0.88.2')
  expect(check).toThrow(/codegen/)
})

test('missing JS, wrong platform, wrong native profile or wrong React-Core fail the build', () => {
  const entries = ['assets/index.android.bundle', 'lib/x86_64/libnucss_rn_fabric.so']
  checkApk(entries, 'x86_64', 'full')
  expect(() => checkApk(entries.slice(1), 'x86_64', 'full')).toThrow(/bundle/)
  expect(() => checkApk(entries, 'arm64-v8a', 'full')).toThrow(/arm64/)
  expect(() => checkApk(entries, 'x86_64', 'lite')).toThrow(/lite/)
  const pods = '  - React-Core (0.86.3):\n  - ReactCodegen (0.86.3):\n  - NucssRnLite (1.0.0):\n'
  checkPods(pods, '0.86.3', 'lite', '1.0.0')
  for (const replacement of ['', '    - ReactCodegen (0.86.3)', '  - ReactCodegen (0.87.0):']) {
    const wrong = pods.replace('  - ReactCodegen (0.86.3):', replacement)
    expect(() => checkPods(wrong, '0.86.3', 'lite', '1.0.0')).toThrow(/ReactCodegen/)
  }
  expect(() => checkPods(pods, '0.88.2', 'lite', '1.0.0')).toThrow(/React-Core/)
  expect(() => checkPods(pods, '0.86.3', 'full', '1.0.0')).toThrow(/NucssRn/)
  expect(() => nonempty(join(temp(), 'HelloWorld'))).toThrow()
})

test('check cannot silently drop a profile or accept an unpinned RN', () => {
  for (const [version, targets, error] of [['0.86.3', 'full', '--profiles'], ['0.87.x', 'full,lite', '--rn']]) {
    const result = Bun.spawnSync([join(root, 'scripts/ci/rn-compat.sh'), 'check', '--rn', version, '--profiles', targets,
      '--platform', 'ios', '--tarballs', temp(), '--out', temp()])
    expect(result.exitCode).not.toBe(0)
    expect(result.stderr.toString()).toContain(error)
  }
})

test('Metro can load the native entry points without browser redirects', () => {
  for (const folder of ['rn', 'rn-lite', 'rn-shared']) {
    const pkg = json(join(root, 'packages', folder, 'package.json'))
    // Metro also applies object-valued browser mappings to native imports,
    // including the relative bootstrap import in the JSX runtime.
    expect(pkg.browser).toBe(pkg.exports['.'].browser)
    for (const entry of Object.values<any>(pkg.exports)) {
      if (!entry['react-native']) continue
      expect(entry['react-native']).not.toBe(entry.browser)
      expect(entry.browser).toBe(entry.default)
    }
  }
})

test('all Fabric peers match the tested interval and only Shared makes RN optional', () => {
  for (const folder of ['rn', 'rn-lite', 'rn-shared']) {
    const manifest = json(join(root, 'packages', folder, 'package.json'))
    const range = manifest.peerDependencies['react-native']
    expect(range).toBe('>=0.86.3 <0.90.0')
    expect(manifest.peerDependenciesMeta?.['react-native']?.optional === true).toBe(folder === 'rn-shared')
    for (const version of ['0.86.3', '0.87.0', '0.88.2', '0.89.1']) expect(Bun.semver.satisfies(version, range)).toBe(true)
    for (const version of ['0.85.0', '0.86.2', '0.90.0']) expect(Bun.semver.satisfies(version, range)).toBe(false)
  }
})

function legacyHost() {
  const dir = temp()
  const app = join(dir, 'AppDelegate.swift')
  const info = join(dir, 'Info.plist')
  const swift = `@main
class AppDelegate: UIResponder, UIApplicationDelegate {
  var window: UIWindow?

  func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
  ) -> Bool {
    window = UIWindow(frame: UIScreen.main.bounds)

    factory.startReactNative(
      withModuleName: "HelloWorld",
      in: window,
      launchOptions: launchOptions
    )

    return true
  }
}`
  writeFileSync(app, swift)
  writeFileSync(info, '<dict>\n\t<key>UILaunchStoryboardName</key>\n\t<string>LaunchScreen</string>\n</dict>')
  return { dir, app, info, swift }
}

test('legacy iOS templates start React once in a connected scene using their own factory API', () => {
  for (const rn of ['0.86.3', '0.87.0']) {
    const { dir, app, info } = legacyHost()
    prepareScenes(dir, rn)
    const source = readFileSync(app, 'utf8')
    const [delegate, scene] = source.split('class SceneDelegate: UIResponder, UIWindowSceneDelegate')
    expect(delegate).not.toContain('UIWindow')
    expect(scene).toContain('willConnectTo session: UISceneSession')
    expect(scene).toContain('UIWindow(windowScene: windowScene)')
    expect(scene).toContain('launchOptions: nil')
    expect(source.match(/startReactNative\(/g)).toHaveLength(1)
    expect(source).not.toContain('UIScreen.main')
    expect(readFileSync(info, 'utf8')).toContain('$(PRODUCT_MODULE_NAME).SceneDelegate')
  }
})

test('the existing scene lifecycle is preserved and incomplete or changed templates fail before writing', () => {
  const { dir, app, info, swift } = legacyHost()
  expect(() => prepareScenes(dir, '0.88.2')).toThrow(/scene lifecycle/)
  writeFileSync(app, swift.replace('HelloWorld', 'Other'))
  expect(() => prepareScenes(dir, '0.87.0')).toThrow(/unexpected iOS template/)
  expect(readFileSync(info, 'utf8')).not.toContain('UIApplicationSceneManifest')
  writeFileSync(app, swift)
  prepareScenes(dir, '0.86.3')
  const plist = readFileSync(info, 'utf8')
  writeFileSync(app, '@main class AppDelegate: UIResponder, UIApplicationDelegate {}')
  expect(() => prepareScenes(dir, '0.86.3')).toThrow(/unexpected scene lifecycle/)
  expect(() => prepareScenes(dir, '0.88.2')).toThrow(/scene lifecycle/)
  const scene = join(dir, 'SceneDelegate.swift')
  writeFileSync(scene, `class SceneDelegate: RCTDefaultReactNativeFactoryDelegate, UIWindowSceneDelegate {
  func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options connectionOptions: UIScene.ConnectionOptions) {
    guard let windowScene = scene as? UIWindowScene else { return }
    window = UIWindow(windowScene: windowScene)
    reactNativeFactory?.startReactNative(withModuleName: "HelloWorld", in: window, connectionOptions: connectionOptions)
  }
}`)
  const files = [app, info, scene]
  const before = files.map(path => readFileSync(path, 'utf8'))
  prepareScenes(dir, '0.88.2')
  prepareScenes(dir, '0.89.1')
  expect(files.map(path => readFileSync(path, 'utf8'))).toEqual(before)
  writeFileSync(info, plist.replace('SceneDelegate</string>', 'Other</string>'))
  expect(() => prepareScenes(dir, '0.88.2')).toThrow(/scene lifecycle/)
})

test('prepare rejects a work directory under a symlink to the checkout', () => {
  const dir = temp()
  const checkout = join(dir, 'checkout')
  symlinkSync(root, checkout, 'dir')
  const result = Bun.spawnSync([join(checkout, 'scripts/ci/rn-compat.sh'), 'prepare', '--rn', '0.86.3',
    '--profile', 'lite', '--tarballs', dir, '--work', join(checkout, 'scripts')])
  expect(result.exitCode).not.toBe(0)
  expect(result.stderr.toString()).toContain('--work must be outside the checkout')
})

test('both Android runtimes agree on the preallocation callback descriptor and keep it under R8', () => {
  for (const [profile, namespace] of [['rn', 'rn'], ['rn-lite', 'rnlite']]) {
    const android = join(root, 'packages', profile, 'android')
    const source = (file: string) => readFileSync(join(android, file), 'utf8').replace(/\s+/g, '')
    const cpp = source('src/main/cpp/NucRnAndroidRuntime.cpp')
    const kotlin = source(`src/main/java/com/nucss/${namespace}/NucRnNativeRuntime.kt`)
    expect(cpp).toContain(
      'getMethod<local_ref<JArrayInt>(jint,alias_ref<JArrayInt>,jlong,jlong,alias_ref<ReadableNativeMap::javaobject>)>("applyPreallocBatchFromNative")',
    )
    expect(kotlin).toContain(
      '@DoNotStrip@Suppress("unused")funapplyPreallocBatchFromNative(surfaceId:Int,tags:IntArray,generation:Long,ticket:Long,props:ReadableNativeMap,):IntArray?',
    )
    expect(cpp).toContain('makeNativeMethod("nativeClaimPrealloc",NucRnAndroidRuntime::nativeClaimPrealloc)')
    expect(cpp).toContain('jlongNucRnAndroidRuntime::nativeClaimPrealloc(jintsurfaceId,jinttag,jlonggeneration,jlongticket)')
    expect(kotlin).toContain('privateexternalfunnativeClaimPrealloc(surfaceId:Int,tag:Int,generation:Long,ticket:Long):Long')
    const rules = source('consumer-rules.pro')
    expect(rules).toContain('publicint[]applyPreallocBatchFromNative(int,int[],long,long,com.facebook.react.bridge.ReadableNativeMap);')
    expect(rules).toContain(profile === 'rn' ? 'native<methods>;' : 'privatenativelongnativeClaimPrealloc(int,int,long,long);')
  }
})
