import { afterEach, describe, expect, spyOn, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import withNucssRnLite, {
  validateNucssRnLiteConfig,
  validateNucssRnLiteOptions,
  type ExpoConfigLike,
} from '../app.plugin.js'
import { sixtyFourBitArchitectures } from '../plugin/withNucssRnLite.js'

const packageRoot = resolve(import.meta.dir, '..')
const tempDirs: string[] = []

function makeTempDir(prefix: string): string {
  const dir = mkdtempSync(join(tmpdir(), prefix))
  tempDirs.push(dir)
  return dir
}

afterEach(() => {
  for (const dir of tempDirs.splice(0)) {
    rmSync(dir, { recursive: true, force: true })
  }
})

describe('@nucss/rn-lite Expo Config Plugin', () => {
  test('stock Node.js loads app.plugin.js via require() and import() directly and from node_modules/', () => {
    const directPlugin = resolve(packageRoot, 'app.plugin.js')
    const directScript = `
      const cjs = require(${JSON.stringify(directPlugin)});
      if (typeof cjs !== 'function') throw new Error('expected function from require()');
      const out = cjs({ name: 'demo', slug: 'demo' }, { silent: true });
      let rejected = false;
      try { cjs({ name: 'demo', newArchEnabled: false }); } catch { rejected = true; }
      import(${JSON.stringify(directPlugin)}).then((esm) => {
        if (typeof esm.default !== 'function') throw new Error('expected default function from import()');
        console.log(JSON.stringify({ cjsOk: out.name === 'demo', rejected, esmSame: esm.default === cjs }));
      });
    `
    const directRun = spawnSync('node', ['-e', directScript], { encoding: 'utf8' })
    expect(directRun.status, directRun.stderr).toBe(0)
    expect(JSON.parse(directRun.stdout.trim())).toEqual({
      cjsOk: true,
      rejected: true,
      esmSame: true,
    })

    // Physical copy inside node_modules/@nucss/{rn-lite,rn-shared} (not symlinked) proves zero
    // ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING under stock Node.js >=22.18.
    const projectDir = makeTempDir('nucss-rn-lite-plugin-nm-')
    const sharedRoot = resolve(packageRoot, '../rn-shared')
    const sharedDir = join(projectDir, 'node_modules/@nucss/rn-shared')
    mkdirSync(join(sharedDir, 'plugin'), { recursive: true })
    cpSync(resolve(sharedRoot, 'package.json'), join(sharedDir, 'package.json'))
    cpSync(resolve(sharedRoot, 'plugin/createExpoPlugin.js'), join(sharedDir, 'plugin/createExpoPlugin.js'))

    const pkgDir = join(projectDir, 'node_modules/@nucss/rn-lite')
    mkdirSync(join(pkgDir, 'plugin'), { recursive: true })
    cpSync(resolve(packageRoot, 'app.plugin.js'), join(pkgDir, 'app.plugin.js'))
    cpSync(resolve(packageRoot, 'plugin/withNucssRnLite.js'), join(pkgDir, 'plugin/withNucssRnLite.js'))
    writeFileSync(
      join(pkgDir, 'package.json'),
      JSON.stringify({
        name: '@nucss/rn-lite',
        version: '0.1.0',
        type: 'module',
        exports: {
          './app.plugin.js': './app.plugin.js',
          './plugin': './app.plugin.js',
        },
      }),
    )

    const nmScript = `
      const plugin = require('@nucss/rn-lite/app.plugin.js');
      const viaPlugin = require('@nucss/rn-lite/plugin');
      if (typeof plugin !== 'function' || plugin !== viaPlugin) throw new Error('unexpected export');
      const res = plugin({ name: 'nm-app', slug: 'nm-app' }, { silent: true });
      import('@nucss/rn-lite/app.plugin.js').then((esm) => {
        console.log(JSON.stringify({ ok: res.name === 'nm-app', esmFn: typeof esm.default === 'function' }));
      });
    `
    const nmRun = spawnSync('node', ['-e', nmScript], { cwd: projectDir, encoding: 'utf8' })
    expect(nmRun.status, nmRun.stderr).toBe(0)
    expect(JSON.parse(nmRun.stdout.trim())).toEqual({ ok: true, esmFn: true })
  })

  test('rejects newArchEnabled: false (top-level, ios, android) and accepts undefined/true', () => {
    expect(() => withNucssRnLite({ name: 'a', newArchEnabled: false })).toThrow(/React Native >=0\.86\.3 <0\.89\.0.*New Architecture/)
    expect(() => withNucssRnLite({ name: 'a', ios: { newArchEnabled: false } })).toThrow(/New Architecture/)
    expect(() => withNucssRnLite({ name: 'a', android: { newArchEnabled: false } })).toThrow(/New Architecture/)

    const cfgDefault: ExpoConfigLike = { name: 'a', slug: 'a' }
    const cfgTrue: ExpoConfigLike = { name: 'a', slug: 'a', newArchEnabled: true }
    expect(withNucssRnLite(cfgDefault, { silent: true })).toEqual(cfgDefault)
    expect(withNucssRnLite(cfgTrue, { silent: true })).toEqual(cfgTrue)
  })

  test('validates plugin option types strictly', () => {
    expect(validateNucssRnLiteOptions()).toEqual({
      tailwind: undefined,
      cssInput: undefined,
      iosDeploymentTarget: '15.1',
      androidMinSdkVersion: 24,
      silent: false,
      warn: undefined,
    })
    expect(() => validateNucssRnLiteOptions({ tailwind: 'yes' as unknown as boolean })).toThrow(TypeError)
    expect(() => validateNucssRnLiteOptions({ cssInput: '   ' })).toThrow(TypeError)
    expect(() => validateNucssRnLiteOptions({ iosDeploymentTarget: 'latest' })).toThrow(TypeError)
    expect(() => validateNucssRnLiteOptions({ androidMinSdkVersion: 24.5 })).toThrow(TypeError)
    expect(() => validateNucssRnLiteOptions({ silent: 1 as unknown as boolean })).toThrow(TypeError)
  })

  test('warns on low iOS deploymentTarget, low Android minSdkVersion, and expo-build-properties', () => {
    const warnings: string[] = []
    const warn = (m: string) => warnings.push(m)

    withNucssRnLite(
      {
        name: 'demo',
        ios: { deploymentTarget: '14.0' },
        android: { minSdkVersion: 21 },
      },
      { warn },
    )
    expect(warnings.some((w) => w.includes('iOS deploymentTarget "14.0"'))).toBe(true)
    expect(warnings.some((w) => w.includes('Android minSdkVersion 21'))).toBe(true)

    // Also checks expo-build-properties tuple.
    warnings.length = 0
    withNucssRnLite(
      {
        name: 'demo',
        plugins: [
          ['expo-build-properties', { ios: { deploymentTarget: '13.4' }, android: { minSdkVersion: 23 } }],
        ],
      },
      { warn },
    )
    expect(warnings.some((w) => w.includes('13.4'))).toBe(true)
    expect(warnings.some((w) => w.includes('23'))).toBe(true)

    // silent: true suppresses all non-fatal warnings.
    warnings.length = 0
    withNucssRnLite(
      {
        name: 'demo',
        ios: { deploymentTarget: '13.0' },
        android: { minSdkVersion: 21 },
      },
      { silent: true, warn },
    )
    expect(warnings).toEqual([])
  })

  test('warns when metro.config.* is missing or unwrapped, does not require Babel config, and validates Tailwind hint', () => {
    // Missing metro.config.* warns; missing babel.config.* emits NO warning (zero-Babel via withNucss).
    const emptyProject = makeTempDir('nucss-rn-lite-plugin-empty-')
    const warnings: string[] = []
    withNucssRnLite(
      { name: 'demo', _internal: { projectRoot: emptyProject } },
      { cssInput: './src/app.css', warn: (m) => warnings.push(m) },
    )
    expect(warnings.some((w) => w.includes('No metro.config') && w.includes('./src/app.css'))).toBe(true)
    expect(warnings.some((w) => /babel/i.test(w))).toBe(false)

    // Without cssInput, metro hint suggests plain `withNucss(config)`.
    warnings.length = 0
    validateNucssRnLiteConfig(
      { name: 'demo', _internal: { projectRoot: emptyProject } },
      { warn: (m) => warnings.push(m) },
    )
    expect(warnings.some((w) => w.includes('withNucss(config)'))).toBe(true)

    // Unwrapped metro.config.js and missing @nucss/tailwind warn (without pinning tailwindcss@4.3.5);
    // stock babel.config.js without `@nucss/rn-lite` emits NO warning.
    const projectRoot = makeTempDir('nucss-rn-lite-plugin-proj-')
    writeFileSync(join(projectRoot, 'metro.config.js'), 'module.exports = {};\n')
    writeFileSync(join(projectRoot, 'babel.config.js'), 'module.exports = { presets: ["babel-preset-expo"] };\n')

    warnings.length = 0
    withNucssRnLite(
      { name: 'demo', _internal: { projectRoot } },
      { tailwind: true, cssInput: './src/app.css', warn: (m) => warnings.push(m) },
    )
    expect(warnings.some((w) => w.includes('withNucss') && w.includes('./src/app.css'))).toBe(true)
    expect(warnings.some((w) => /babel/i.test(w))).toBe(false)
    const twWarning = warnings.find((w) => w.includes('@nucss/tailwind'))
    expect(twWarning).toBeDefined()
    expect(twWarning).toContain('`tailwindcss`')
    expect(twWarning).not.toContain('4.3.5')

    // Properly wrapped metro.config.js emits zero warnings even with stock or missing Babel config.
    writeFileSync(
      join(projectRoot, 'metro.config.js'),
      `const { withNucss } = require('@nucss/rn-lite/metro');\nmodule.exports = withNucss({});\n`,
    )
    warnings.length = 0
    validateNucssRnLiteConfig({ name: 'demo', _internal: { projectRoot } }, { warn: (m) => warnings.push(m) })
    expect(warnings).toEqual([])
  })

  test('is strictly idempotent and does not mutate input config or introduce forbidden bridge tokens', () => {
    const original: ExpoConfigLike = Object.freeze({
      name: 'demo',
      slug: 'demo',
      ios: Object.freeze({ deploymentTarget: '15.1' }),
      android: Object.freeze({ minSdkVersion: 24 }),
    })
    const once = withNucssRnLite(original, { silent: true })
    const twice = withNucssRnLite(once, { silent: true })
    expect(once).toEqual(original)
    expect(twice).toEqual(original)

    const pluginSrc =
      readFileSync(resolve(packageRoot, 'app.plugin.js'), 'utf8') +
      readFileSync(resolve(packageRoot, 'plugin/withNucssRnLite.js'), 'utf8')
    expect(pluginSrc).not.toMatch(/\bbridge\b/i)
    expect(pluginSrc).not.toMatch(/['"]@nucss\/(?:core|layout|nitro-ui)/)
  })
})

describe('Android ABIs', () => {
  const prop = (value: string) => ({ type: 'property' as const, key: 'reactNativeArchitectures', value })

  test("cuts reactNativeArchitectures to the ABIs the package ships, or adds it", () => {
    const others = [{ type: 'comment' as const, value: 'x' }, { type: 'property' as const, key: 'newArchEnabled', value: 'true' }]
    const template = sixtyFourBitArchitectures([...others, prop('armeabi-v7a,arm64-v8a,x86,x86_64')])
    expect(template.properties).toEqual([...others, prop('arm64-v8a,x86_64')])
    expect(template.dropped).toEqual(['armeabi-v7a', 'x86'])
    expect(sixtyFourBitArchitectures(others).properties).toEqual([...others, prop('arm64-v8a,x86_64')])
    const fine = [prop('arm64-v8a')]
    expect(sixtyFourBitArchitectures(fine)).toEqual({ properties: fine, kept: ['arm64-v8a'], dropped: [] })
    // Duplicate entries: Gradle honors the last one; deduplicated to a single supported entry.
    const dup = sixtyFourBitArchitectures([prop('arm64-v8a'), prop('armeabi-v7a,arm64-v8a,x86')])
    expect(dup).toEqual({
      properties: [prop('arm64-v8a')],
      kept: ['arm64-v8a'],
      dropped: ['armeabi-v7a', 'x86'],
    })
    expect(() => sixtyFourBitArchitectures([prop('armeabi-v7a, x86')])).toThrow(/None of the Android ABIs/)
  })

  test('resolves expo/config-plugins when @expo/config-plugins is transitive (isolated linkers)', () => {
    const project = makeTempDir('nucss-plugin-expo-reexport-')
    const expoDir = join(project, 'node_modules/expo')
    mkdirSync(expoDir, { recursive: true })
    writeFileSync(
      join(expoDir, 'package.json'),
      JSON.stringify({ name: 'expo', exports: { './config-plugins': './config-plugins.js' } }),
    )
    writeFileSync(
      join(expoDir, 'config-plugins.js'),
      'exports.withGradleProperties = (config, action) => ({ ...config, gradle: action });\n',
    )
    const config = withNucssRnLite(
      { name: 'demo', _internal: { projectRoot: project } },
      { silent: true },
    ) as ExpoConfigLike & { gradle: (c: { modResults: unknown[] }) => { modResults: unknown[] } }
    expect(typeof config.gradle).toBe('function')
    expect(config.gradle({ modResults: [prop('armeabi-v7a,arm64-v8a')] }).modResults).toEqual([prop('arm64-v8a')])
  })

  test('a prebuild writes it through @expo/config-plugins, with a warning', () => {
    const project = makeTempDir('nucss-plugin-abis-')
    const plugins = join(project, 'node_modules/@expo/config-plugins')
    mkdirSync(plugins, { recursive: true })
    writeFileSync(join(plugins, 'package.json'), JSON.stringify({ name: '@expo/config-plugins', main: 'index.js' }))
    writeFileSync(
      join(plugins, 'index.js'),
      'exports.withGradleProperties = (config, action) => ({ ...config, gradle: action });\n' +
        'exports.androidWarnings = [];\n' +
        'exports.WarningAggregator = { addWarningIOS() {}, addWarningAndroid(property, message) { exports.androidWarnings.push([property, message]) } };\n',
    )
    const warnings: string[] = []
    const config = withNucssRnLite(
      { name: 'demo', _internal: { projectRoot: project } },
      { silent: false, warn: (m: string) => warnings.push(m) },
    ) as ExpoConfigLike & { gradle: (c: { modResults: unknown[] }) => { modResults: unknown[] } }
    warnings.length = 0
    const out = config.gradle({ modResults: [prop('armeabi-v7a,arm64-v8a,x86,x86_64')] })
    expect(out.modResults).toEqual([prop('arm64-v8a,x86_64')])
    expect(warnings).toEqual([
      '[@nucss/rn-lite] reactNativeArchitectures in android/gradle.properties is set to arm64-v8a,x86_64: ' +
        '@nucss/rn-lite has no native code for armeabi-v7a, x86.',
    ])

    // Without `warn`, the warning goes to Expo's aggregator alone, once.
    const consoleWarn = spyOn(console, 'warn').mockImplementation(() => {})
    try {
      const aggregated = withNucssRnLite({ name: 'demo', _internal: { projectRoot: project } }, {}) as typeof config
      aggregated.gradle({ modResults: [prop('arm64-v8a,x86')] })
      const { androidWarnings } = createRequire(join(project, 'package.json'))('@expo/config-plugins')
      expect(androidWarnings).toEqual([
        [
          'nucss-rn-lite-abis',
          '[@nucss/rn-lite] reactNativeArchitectures in android/gradle.properties is set to arm64-v8a: ' +
            '@nucss/rn-lite has no native code for x86.',
        ],
      ])
      expect(consoleWarn.mock.calls.flat().filter((m) => String(m).includes('reactNativeArchitectures'))).toEqual([])
    } finally {
      consoleWarn.mockRestore()
    }
  })
})
