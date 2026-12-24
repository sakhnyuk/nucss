// Internal entry point run by registry.sh with a temporary scope-only npm configuration.
import assert from 'node:assert/strict'
import { copyFileSync, mkdirSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { write } from '../rn-compat/project'
import { installed, json, profiles, read, type Archives } from '../rn-compat/verify'
import templates from '../rn-compat/versions.json'
import { hash, here, output, platforms, run, subset, tailwind, type Project } from './io'
import { expoVersions, startUpgrade } from './expo'
import { checkConsumer, checkErrors, checkLinks } from './verify'

const [work, origin] = process.argv.slice(2)
const app = realpathSync(process.cwd())
assert.equal(app, join(work, 'app'))
assert(/^http:\/\/localhost:\d+$/.test(origin))
const { inputs, rn, kind, profile, id, sdk, manager, upgradeFrom }: Project = json(join(work, 'project.json'))
const { name } = profiles[profile]
const bin = (cmd: string) => join(app, 'node_modules/.bin', cmd)
const npm = ['install', '--save-exact', '--strict-peer-deps', '--no-legacy-peer-deps', '--no-force', '--no-fund', '--no-audit']
const spec = (pkg: string) => pkg + '@' + inputs.all[pkg].version
const report: Record<string, string> = {}
function record(key: string, file: string) {
  assert(!Object.hasOwn(report, key))
  report[key] = hash(file)
  write(join(work, 'steps.json'), report)
}

function types(dir: string, phase: string) {
  const config = json('tsconfig.json')
  const ts = ['--noEmit', '--pretty', 'false', '--strict']
  const log = join(dir, 'types.log')
  run(app, log, bin('tsc'), [...ts, '--listFiles'])
  assert(read(log).includes(join(app, 'App.tsx')), 'tsc skipped App.tsx')
  record(phase + '/types', log)
  if (phase !== 'plain') return
  for (const test of ['consumer', 'forwarding', 'invalid', 'required'] as const) {
    const file = test + '.tsx'
    const path = join(dir, test + '.log')
    writeFileSync(file, read(join(here, 'ref', file)).replaceAll('@PROFILE@', name))
    write('ref.json', { ...config, include: [file] })
    const negative = test === 'invalid' || test === 'required'
    try {
      run(app, path, bin('tsc'), [...ts, '-p', 'ref.json', ...(!negative ? ['--listFiles'] : [])], negative)
      if (negative) checkErrors(test, read(path))
      else assert(read(path).includes(join(app, file)), 'tsc skipped ' + file)
      record(phase + '/' + test, path)
    } finally {
      rmSync(file)
      rmSync('ref.json')
    }
  }
}

function bundles(dir: string, phase: string) {
  for (const platform of platforms) {
    const path = join(dir, platform + '.bundle')
    const log = join(dir, platform + '.log')
    const args = ['--platform', platform, '--dev', 'false', '--entry-file', 'index.js', '--max-workers', '2',
      '--bundle-output', path, '--sourcemap-output', path + '.map']
    if (kind === 'expo') run(app, log, bin('expo'), ['export:embed', ...args])
    else run(app, log, bin('react-native'), ['bundle', ...args])
    const proof = join(dir, platform + '.json')
    run(app, proof, 'node', [join(here, 'bundle.cjs'), name, phase, path])
    const sheet = json(proof)
    assert(sheet.rules > 0 && sheet.name === name && sheet.phase === phase)
    const grid = read(log).split('\n').filter(line => line.includes('display: grid') && line.includes('Yoga'))
    assert.equal(grid.length, profile === 'lite' ? 1 : 0, 'unexpected Metro Grid warning count')
    record(phase + '/' + platform, proof)
    rmSync(path)
    rmSync(path + '.map')
  }
}

function phase(tw: boolean) {
  const label = tw ? 'tailwind' : 'plain'
  const dir = join(work, label)
  mkdirSync(dir)
  const selected: Archives = subset(inputs.all, [name, '@nucss/rn-shared', ...(tw ? [tailwind] : [])])
  const deps = tw ? [spec(tailwind), 'tailwindcss@4.3.5'] : [spec(name)]
  run(app, join(dir, 'npm.log'), 'npm', [...npm, ...deps])
  if (tw) {
    if (kind === 'expo') {
      const config = json('app.json')
      config.expo.plugins = [[name, { tailwind: true }]]
      write('app.json', config)
    }
    writeFileSync('App.tsx', read('App.tsx').replace("import './styles.css'", "import './styles.css'\nimport './utilities.css'"))
    copyFileSync(join(here, 'fixtures/utilities.css'), 'utilities.css')
  }
  checkConsumer(app, selected, origin, profile, rn)
  const versions = kind === 'expo' ? expoVersions(app, sdk!) : installed(app, rn, profile, selected)
  run(app, join(dir, 'ls.log'), 'npm', ['ls', '--all', '--omit=dev'])
  for (const file of ['package-lock.json', 'package.json', 'tsconfig.json', 'metro.config.js', 'App.tsx']) {
    copyFileSync(file, join(dir, file))
  }
  record(label + '/install', join(dir, 'package-lock.json'))
  types(dir, label)
  const config = join(dir, 'link.json')
  if (kind === 'expo') {
    run(app, config, bin('expo-modules-autolinking'), ['react-native-config', '--platform', 'ios', '--json'])
    const android = join(dir, 'link-android.json')
    run(app, android, bin('expo-modules-autolinking'), ['react-native-config', '--platform', 'android', '--json'])
    const combined = json(config)
    combined.dependencies[name].platforms.android = json(android).dependencies[name].platforms.android
    checkLinks(combined, app, profile)
    record(label + '/link-android', android)
  } else {
    run(app, config, bin('react-native'), ['config'])
    checkLinks(json(config), app, profile)
  }
  record(label + '/link', config)
  bundles(dir, label)
  if (tw) {
    copyFileSync('package-lock.json', join(work, 'package-lock.json'))
    write(join(work, 'result.json'), { commit: inputs.publisher.commit, rn, profile, id, sdk, manager, upgradeFrom, selected, versions,
      template: kind === 'bare' ? templates[rn] : undefined, origin, builds: {}, node: output('node', '-v'),
      npm: output('npm', '-v'), typescript: json('node_modules/typescript/package.json').version })
  }
}

if (kind === 'missing') {
  const log = join(work, 'missing.log')
  run(app, log, 'npm', [...npm, '--package-lock-only', '--ignore-scripts', spec(name)], true)
  const failure = read(log)
  assert(failure.includes('E404') && failure.toLowerCase().includes(origin + '/@nucss%2frn-shared'),
    'expected missing Shared from local registry')
  record('missing', log)
} else {
  if (upgradeFrom) startUpgrade(work, app, spec(name), npm)
  phase(false)
  phase(true)
}
