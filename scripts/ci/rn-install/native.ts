import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, readdirSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { checkApk, checkPods, json, nonempty, profiles, read } from '../rn-compat/verify'
import { write } from '../rn-compat/project'
import { hash, here, output, run, type Platform, type Project } from './io'
import { consumerEnv } from './prepare'
import { checkConsumer, checkR8 } from './verify'
import { checkManager, expoVersions, routes } from './expo'
import { supportsAndroid } from './matrix'
import { required, verifySteps } from './report'

function checkAndroidBundle(app: string, artifact: string) {
  const sdk = process.env.ANDROID_HOME ?? process.env.ANDROID_SDK_ROOT ?? join(homedir(), 'Library/Android/sdk')
  const tools = join(sdk, 'build-tools')
  const latest = readdirSync(tools).filter(dir => /^\d+\.\d+\.\d+$/.test(dir) && existsSync(join(tools, dir, 'zipalign')))
    .sort((a, b) => a.localeCompare(b, 'en', { numeric: true })).at(-1)
  assert(latest, 'missing Android SDK build tools')
  output(join(tools, latest, 'zipalign'), '-c', '-P', '16', '4', artifact)
  const bytes = execFileSync('unzip', ['-p', artifact, 'assets/index.android.bundle'], { maxBuffer: 128 * 1024 * 1024 })
  assert(bytes.length, 'empty JS bundle in APK')
  const bundle = createHash('sha256').update(bytes).digest('hex')
  const assets = join(app, 'android/app/build/generated/assets')
  const generated = [...new Bun.Glob('**/index.android.bundle').scanSync(assets)].filter(file => /release/i.test(file))
  assert(generated.some(file => hash(join(assets, file)) === bundle), 'APK does not contain the generated Release bundle')
  return { bundle, zipalign: latest }
}

export function build(work: string, project: Project, platform: Platform, requested: string | undefined, debug: boolean) {
  verifySteps(work)
  const { kind, profile, inputs, rn } = project
  const expo = kind === 'expo'
  const { name, spec } = profiles[profile]
  const android = platform === 'android'
  assert(!android || supportsAndroid(project), 'this cell only covers iOS')
  const abi = android && expo ? 'arm64-v8a,x86_64' : requested ?? (android ? '' : 'arm64')
  if (android && expo) assert(!requested, 'Expo must build both supported ABIs')
  else assert(android ? ['arm64-v8a', 'x86_64'].includes(abi) : abi === 'arm64', 'invalid ABI')
  const file = join(work, 'result.json')
  let result = json(file)
  const { builds, selected } = result
  assert.equal(result.commit, inputs.publisher.commit)
  assert.equal(result.profile, profile)
  assert.equal(result.id, project.id)
  assert.equal(result.rn, rn)
  assert.equal(result.sdk, project.sdk)
  assert.equal(result.manager, project.manager)
  assert.equal(result.upgradeFrom, project.upgradeFrom)
  for (const id of Object.keys(selected)) assert.deepEqual(selected[id], inputs.all[id])
  const app = join(work, 'app')
  checkConsumer(app, selected, result.origin, profile, rn)
  assert.equal(hash(join(app, 'package-lock.json')), hash(join(work, 'package-lock.json')))
  if (expo) {
    assert.deepEqual(expoVersions(app, project.sdk!), result.versions)
    assert.equal(hash(join(app, 'app.json')), hash(join(work, 'app.json')))
  }
  if (project.sdk === '59') for (const route of routes) {
    assert.equal(hash(join(app, route)), hash(join(work, 'routes', route.split('/')[1])), 'changed route ' + route)
  }
  for (const path of ['index.js', 'Checks.tsx', 'styles.css', 'hi.css', 'utilities.css']) {
    assert.equal(hash(join(app, path)), hash(join(work, path)), 'changed fixture ' + path)
  }
  for (const path of ['App.tsx', 'metro.config.js', 'tsconfig.json']) {
    assert.equal(hash(join(app, path)), hash(join(work, 'tailwind', path)), 'changed fixture ' + path)
  }
  const key = platform + (debug ? '-debug' : '')
  const configuration = debug ? 'Debug' : 'Release'
  assert(!builds[key], 'already built')
  if (debug) {
    assert(required(project, platform).includes('hmr-change') && builds[platform]?.abi === abi,
      'HMR uses the same app and ABI after Release')
  }
  consumerEnv(work)
  const log = join(work, key + '.log')
  const stem = expo ? 'Consumer' : 'HelloWorld'
  let artifact: string
  if (!expo && !debug && project.manager === 'cocoapods') {
    run(work, join(work, platform + '-compat.log'), join(here, '../rn-compat.sh'),
      ['build', '--platform', platform, '--abi', abi, '--work', work])
    result = json(file)
    artifact = result.builds[platform].artifact
  } else {
    const settings = expo ? json(join(work, 'prebuild.json')) : {}
    if (expo) assert.equal(settings.properties, hash(join(app, 'android/gradle.properties')))
    run(work, log, 'bash', [join(here, 'build.sh'), work, platform, configuration, name, abi, settings.flag ?? '', rn, project.manager, stem])
    const variant = configuration.toLowerCase()
    artifact = android ? join(app, 'android/app/build/outputs/apk', variant, 'app-' + variant + '.apk')
      : join(work, 'dd-' + configuration, 'Build/Products', configuration + '-iphonesimulator', stem + '.app')
  }
  assert(!existsSync(join(work, 'rust-used')))
  const proof: Record<string, string> = {}
  if (android) {
    nonempty(artifact)
    const entries = output('unzip', '-Z1', artifact).split('\n')
    assert(entries.includes('classes.dex'))
    const metadata = json(join(artifact, '../output-metadata.json'))
    assert.equal(metadata.applicationId, result.id)
    for (const arch of abi.split(',')) {
      if (!debug) checkApk(entries, arch, profile)
      for (const lib of ['libreactnative.so', 'libhermesvm.so', profiles[profile].library]) {
        assert(entries.includes('lib/' + arch + '/' + lib), 'missing ' + lib + ' for ' + arch)
      }
    }
    nonempty(join(app, 'node_modules', name, 'android/build/generated/source/codegen/jni', spec + '.h'))
    if (!debug) Object.assign(proof, checkAndroidBundle(app, artifact))
    if (expo && !debug) {
      assert(!entries.some(path => /^lib\/(x86|armeabi-v7a)\//.test(path)))
      const missing = new Set(['applyPreallocBatchFromNative', 'nativeClaimPrealloc'])
      for (const dex of entries.filter(path => /^classes[0-9]*\.dex$/.test(path))) {
        const bytes = execFileSync('unzip', ['-p', artifact, dex], { maxBuffer: 128 * 1024 * 1024 })
        for (const method of missing) if (bytes.includes(method + '\0')) missing.delete(method)
      }
      assert.equal(missing.size, 0, 'missing JNI names in DEX: ' + [...missing].join(', '))
      const mapping = join(app, 'android/app/build/outputs/mapping/release/mapping.txt')
      checkR8(read(log), read(mapping))
      copyFileSync(mapping, join(work, 'mapping.txt'))
      proof.mapping = hash(mapping)
    }
    proof.digest = hash(artifact)
  } else {
    const info = join(artifact, 'Info.plist')
    const field = (key: string) => output('/usr/libexec/PlistBuddy', '-c', 'Print :' + key, info)
    assert.equal(field('CFBundleIdentifier'), result.id)
    const binary = join(artifact, field('CFBundleExecutable'))
    assert(output('lipo', '-archs', binary).split(' ').includes('arm64'))
    if (project.manager === 'swiftpm') {
      proof.graph = checkManager(app, stem, profile, project.manager)!
      const graph = join(app, 'ios/build/generated/autolinking/Package.swift')
      copyFileSync(graph, join(work, key + '-Package.swift'))
      if (!debug) {
        // Swift imports the public Clang module without access to the app's C++ Codegen headers.
        const caller = profile === 'full'
          ? 'import NucssRnFabric\nNucRnFullPlatform.configure()'
          : 'import NucssRnLite\nNucRnPlatform.configure()\n_ = NucRnLiteModule.self'
        const sdk = output('xcrun', '--sdk', 'iphonesimulator', '--show-sdk-path')
        for (const flags of [[], ['-Xcc', '-DRCT_NEW_ARCH_ENABLED=1']]) {
          execFileSync('xcrun', ['swiftc', '-typecheck', '-sdk', sdk, '-target', 'arm64-apple-ios16.4-simulator',
            '-I', join(app, 'node_modules', name, 'ios/include'), ...flags, '-'], { input: caller })
        }
        const symbols = execFileSync('nm', [binary], { encoding: 'utf8', maxBuffer: 128 * 1024 * 1024 })
        const classes = profile === 'full' ? ['NucRnModule', 'CssViewComponentView', 'NucRnCssPaintBridge'] : ['NucRnLiteModule']
        const definitions = symbols.split('\n').filter(line => /^[0-9a-f]+ [A-Z] /.test(line))
        for (const suffix of ['_nuc_rn_create', ...classes.map(name => '_OBJC_CLASS_$_' + name)]) {
          assert.equal(definitions.filter(line => line.endsWith(' ' + suffix)).length,
            1, 'expected one linked definition of ' + suffix)
        }
      }
    } else {
      checkPods(read(join(work, 'Podfile.lock')), rn, profile, selected[name].version)
      proof.pods = hash(join(work, 'Podfile.lock'))
      assert.equal(hash(join(app, 'ios/Pods/Manifest.lock')), proof.pods)
    }
    if (!debug) {
      const header = new Bun.Glob('**/' + spec + '/' + spec + '.h').scanSync(join(app, 'ios/build/generated/ios')).next().value
      assert(header, 'missing app Codegen for ' + spec)
      nonempty(join(artifact, 'main.jsbundle'))
      proof.bundle = hash(join(artifact, 'main.jsbundle'))
    }
    copyFileSync(info, join(work, key + '-Info.plist'))
    proof.sdk = field('DTSDKName')
    proof.minimum = field('MinimumOSVersion')
    assert(parseFloat(proof.minimum) >= (profile === 'full' ? 16 : 15.1))
    proof.digest = hash(binary)
  }
  result.builds[key] = { artifact, abi, configuration, log, spec, logHash: hash(log), ...proof,
    projectHash: hash(join(work, 'project.json')), lock: hash(join(work, 'package-lock.json')),
    ...(expo && { prebuild: hash(join(work, 'prebuild.json')) }) }
  write(file, result)
  console.log(result.builds[key])
}
