import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { closeSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, openSync, realpathSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { parseArgs } from 'node:util'
import templates from './versions.json'
import { project, write } from './project'
import { archives, checkApk, checkPods, head, installed, json, nonempty, profiles, read, root, type Profile } from './verify'

const here = import.meta.dir
const output = (cmd: string, ...args: string[]) => execFileSync(cmd, args, { encoding: 'utf8' }).trim()
const commit = head()

function run(log: string, cmd: string, ...args: string[]) {
  console.log('==', cmd, ...args, '>', log)
  const fd = openSync(log, 'w')
  try {
    execFileSync(cmd, args, { stdio: ['ignore', fd, fd] })
  } catch (error) {
    console.error(output('tail', '-80', log))
    throw error
  } finally {
    closeSync(fd)
  }
}

function prepare(work: string, tarballs: string, rn: keyof typeof templates, profile: Profile, tailwind: boolean) {
  const all = archives(tarballs, commit)
  const { name } = profiles[profile]
  const ids = [name, '@nucss/rn-shared', ...(tailwind ? ['@nucss/tailwind'] : [])]
  const selected = Object.fromEntries(ids.map(id => [id, all[id]]))
  const { app, id, pkg } = project(work, rn, profile, tailwind)
  run(join(work, 'base.log'), 'npm', '--prefix', app, 'install', '--package-lock-only', '--ignore-scripts', '--no-audit', '--no-fund')
  copyFileSync(join(app, 'package-lock.json'), join(work, 'base-lock.json'))
  pkg.dependencies[name] = selected[name].version
  if (tailwind) pkg.dependencies['@nucss/tailwind'] = selected['@nucss/tailwind'].version
  write(join(app, 'package.json'), pkg)
  run(join(work, 'install.log'), 'bash', join(here, 'install.sh'), work, ...ids.map(id => all[id].file))
  const versions = installed(app, rn, profile, selected)
  copyFileSync(join(app, 'package-lock.json'), join(work, 'package-lock.json'))
  write(join(work, 'result.json'), { commit, rn, profile, id, selected, versions, template: templates[rn],
    node: output('node', '-v'), npm: output('npm', '-v'), builds: {} })
}

function build(work: string, platform: string, abi: string) {
  const report = join(work, 'result.json')
  const result = json(report)
  const { profile, selected, rn } = result
  const { name, pod, spec } = profiles[profile as Profile]
  const app = join(work, 'app')
  assert.equal(result.commit, commit, 'prepared at another commit')
  assert(Object.hasOwn(templates, rn) && result.template === templates[rn as keyof typeof templates], 'unexpected RN template')
  assert.deepEqual(installed(app, rn, profile, selected), result.versions)
  const android = platform === 'android'
  const lib = join(app, 'node_modules', name, 'android')
  const generated = android ? join(lib, 'build/generated/source/codegen/jni') : join(app, 'ios/build/generated/ios')
  for (const dir of android ? [join(lib, 'build'), join(lib, '.cxx'), join(app, 'android/app/build')] :
    [join(work, 'dd'), join(app, 'ios/Pods'), generated]) {
    assert(!existsSync(dir), 'expected a fresh project, found ' + dir)
  }
  const log = join(work, platform + '.log')
  run(log, 'bash', join(here, 'build.sh'), work, platform, abi, name, rn)
  let artifact: string
  if (android) {
    artifact = join(app, 'android/app/build/outputs/apk/release/app-release.apk')
    nonempty(join(generated, spec + '.h'))
    checkApk(output('unzip', '-Z1', artifact).split('\n'), abi, profile)
    const metadata = json(join(app, 'android/app/build/outputs/apk/release/output-metadata.json'))
    assert.equal(metadata.applicationId, result.id)
  } else {
    artifact = join(work, 'dd/Build/Products/Release-iphonesimulator/HelloWorld.app')
    checkPods(read(join(work, 'Podfile.lock')), rn, profile, selected[name].version)
    const header = new Bun.Glob('**/' + spec + '/' + spec + '.h').scanSync(generated).next().value
    assert(header, 'missing iOS codegen for ' + spec)
    nonempty(join(generated, header))
    nonempty(join(artifact, 'HelloWorld'))
    nonempty(join(artifact, 'main.jsbundle'))
    const field = (key: string) => output('/usr/libexec/PlistBuddy', '-c', 'Print :' + key, join(artifact, 'Info.plist'))
    assert.equal(field('CFBundleIdentifier'), result.id)
    assert.equal(field('UIApplicationSceneManifest:UISceneConfigurations:UIWindowSceneSessionRoleApplication:0:UISceneDelegateClassName'),
      'HelloWorld.SceneDelegate')
  }
  result.builds[platform] = { artifact, abi, configuration: 'Release', log, spec, pod: android ? undefined : pod }
  write(report, result)
}

const [command, ...args] = process.argv.slice(2)
const string = { type: 'string' } as const
const { values: v } = parseArgs({ args, options: {
  work: string, out: string, tarballs: string, rn: string, profile: string, profiles: string,
  platform: string, abi: string, tailwind: { type: 'boolean' },
} })
assert(['prepare', 'build', 'check'].includes(command), 'expected prepare, build or check')
const rn = v.rn as keyof typeof templates
const profile = v.profile as Profile
const platform = v.platform ?? ''
const abi = v.abi ?? (platform === 'ios' ? 'arm64' : '')
if (command !== 'prepare') {
  assert(platform === 'ios' ? abi === 'arm64' : platform === 'android' && ['arm64-v8a', 'x86_64'].includes(abi), 'unsupported platform or ABI')
}
function outside(work: string) {
  const actual = realpathSync(work)
  assert(!actual.startsWith(root + '/') && actual !== root, '--work must be outside the checkout')
  return actual
}
if (command === 'build') {
  assert(v.work && !v.profile && !v.rn && !v.profiles && !v.tarballs && !v.out && !v.tailwind, 'build needs --work and platform options only')
  build(outside(v.work), platform, abi)
} else {
  assert(Object.hasOwn(templates, rn) && v.tarballs, 'expected --rn matching versions.json and --tarballs')
  const tarballs = resolve(v.tarballs)
  if (command === 'prepare') {
    assert(v.work && Object.hasOwn(profiles, profile) && !v.profiles && !v.platform && !v.abi && !v.out, 'expected --work and --profile full or lite')
    outside(dirname(resolve(v.work)))
    mkdirSync(v.work)
    prepare(outside(v.work), tarballs, rn, profile, !!v.tailwind)
  } else {
    assert(v.out && !v.work && !v.profile && v.profiles === 'full,lite', 'check requires --out and --profiles full,lite')
    mkdirSync(v.out, { recursive: true })
    for (const target of ['full', 'lite'] as const) {
      const out = join(v.out, target)
      mkdirSync(out)
      const work = outside(mkdtempSync(join(tmpdir(), 'rn-compat-')))
      try {
        prepare(work, tarballs, rn, target, !!v.tailwind)
        build(work, platform, abi)
      } finally {
        try {
          for (const file of new Bun.Glob('*.{log,json,lock}').scanSync(work)) copyFileSync(join(work, file), join(out, file))
        } finally {
          rmSync(work, { recursive: true, force: true })
        }
      }
    }
  }
}
