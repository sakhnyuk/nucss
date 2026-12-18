import { describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join, resolve } from 'node:path'
import { createBootstrap } from '../src/bootstrap.ts'
import { getNucssPackageName, setNucssPackageName } from '../src/nativeRuntime.ts'
import { compileRnFull, compileRnLite } from '../metro/compiler.js'
import { getNucssCacheKeySegment } from '../metro/transformer.js'
import { createNucssExpoPlugin } from '../plugin/createExpoPlugin.js'

const require = createRequire(import.meta.url)
const packageRoot = resolve(import.meta.dir, '..')

function collectSourceFiles(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === 'node_modules' || entry.name === 'test' || entry.name === 'types') continue
    const full = join(dir, entry.name)
    if (entry.isDirectory()) collectSourceFiles(full, out)
    else if (/\.(ts|js|cjs|json)$/.test(entry.name)) out.push(full)
  }
  return out
}

describe('@nucss/rn-shared package invariants', () => {
  test('contains zero native code, zero autolinking files, and no codegenConfig', () => {
    const manifest = JSON.parse(readFileSync(join(packageRoot, 'package.json'), 'utf8')) as Record<
      string,
      unknown
    >
    expect(manifest.name).toBe('@nucss/rn-shared')
    expect(manifest.codegenConfig).toBeUndefined()
    for (const forbidden of [
      'ios',
      'android',
      'cpp',
      'specs',
      'react-native.config.cjs',
      'NucssRnShared.podspec',
    ]) {
      expect(existsSync(join(packageRoot, forbidden))).toBe(false)
    }
    const entries = readdirSync(packageRoot)
    expect(entries.filter((e) => e.endsWith('.podspec'))).toEqual([])
  })

  test('has zero @nucss/nitro-ui imports and zero forbidden identifiers', () => {
    const files = collectSourceFiles(packageRoot)
    expect(files.length).toBeGreaterThan(15)
    for (const file of files) {
      const content = readFileSync(file, 'utf8')
      expect(content).not.toMatch(/['"]@nucss\/(?:core|layout|nitro-ui)/)
      expect(content).not.toMatch(/\bbridge\b/i)
    }
  })

  test('stock Node.js imports pure ESM entrypoints without react-native', () => {
    const script = `
      (async () => {
        const web = await import(${JSON.stringify(resolve(packageRoot, 'web/index.js'))});
        const metro = await import(${JSON.stringify(resolve(packageRoot, 'metro/index.js'))});
        const plugin = await import(${JSON.stringify(resolve(packageRoot, 'plugin/createExpoPlugin.js'))});
        console.log(JSON.stringify({
          webOk: typeof web.documentElement === 'object' && typeof web.withCss === 'function',
          metroOk: typeof metro.createWithNucss === 'function' && typeof metro.compileRnFull === 'function',
          pluginOk: typeof plugin.createNucssExpoPlugin === 'function',
        }));
      })().catch((err) => { console.error(err); process.exit(1); });
    `
    const run = spawnSync('node', ['-e', script], { encoding: 'utf8' })
    expect(run.status, run.stderr).toBe(0)
    expect(JSON.parse(run.stdout.trim())).toEqual({
      webOk: true,
      metroOk: true,
      pluginOk: true,
    })
  })

  test('Lite drops the legacy clamp display and reports its authored name when used alone', () => {
    const css = '.a { display:-webkit-box } .b { overflow:hidden; display:-webkit-box; -webkit-box-orient:vertical; -webkit-line-clamp:2 }'
    const result = compileRnLite([{ name: 'test.css', css }])
    expect(result.ok).toBe(true)
    expect(result.warnings).toHaveLength(1)
    expect(result.warnings[0]!.message).toContain('display: -webkit-box')
    expect(result.rules).toBe(1)
  })

  test('native WASM modes prune only unreachable platform rules and still validate them', () => {
    const css = '@media (platform:web){.w{display:inline-flex;scroll-snap-type:x mandatory;color:red}}' +
      '@media (platform:ios){.apple{color:blue}} @media (platform:android){.droid{color:green}}'
    for (const target of ['rn-lite', 'rn-full'] as const) {
      const sources = [{ name: 't.css', css }]
      const shared = compileRnLite(sources, undefined, target)
      expect(shared.warnings).toEqual([])
      expect(shared.rules).toBe(2)
      for (const platform of ['ios', 'android'] as const) {
        const out = compileRnLite(sources, undefined, target, undefined, platform)
        expect(out.rules).toBe(1)
        expect(Buffer.from(out.bytes).includes('apple')).toBe(platform === 'ios')
        expect(Buffer.from(out.bytes).includes('droid')).toBe(platform === 'android')
      }
      expect(compileRnLite([{ name: 't.css', css: '@media (platform:web){.x{width:12ppx}}' }],
        undefined, target).ok).toBe(false)
    }
  })

  test('compileRnFull (mode 4) compiles grid, @container, linear-gradient, mask-image, inset box-shadow with 0 warnings while compileRnLite (mode 3) warns', () => {
    const css = [
      '.grid-box { display: grid; grid-template-columns: 1fr 2fr; width: calc(50% - 8px); }',
      '.card { container-type: inline-size; background-image: linear-gradient(red, blue); mask-image: linear-gradient(black, transparent); box-shadow: inset 0 2px 4px rgba(0,0,0,0.2); }',
      '@container (min-width: 300px) { .inner { padding: 16px; } }',
    ].join('\n')

    const full = compileRnFull([{ name: 'app.css', css }])
    expect(full.ok).toBe(true)
    expect(full.warnings).toEqual([])
    expect(full.rules).toBeGreaterThanOrEqual(3)
    expect(full.bytes.length).toBeGreaterThan(0)

    const lite = compileRnLite([{ name: 'app.css', css }])
    expect(lite.ok).toBe(true)
    expect(lite.warnings.length).toBeGreaterThan(0)
  })

  test('getNucssCacheKeySegment separates rn-lite and rn-full cache keys', () => {
    const liteKey = getNucssCacheKeySegment({
      packageName: '@nucss/rn-lite',
      target: 'rn-lite',
      projectRoot: '/tmp/app',
    })
    const fullKey = getNucssCacheKeySegment({
      packageName: '@nucss/rn',
      target: 'rn-full',
      projectRoot: '/tmp/app',
    })
    expect(liteKey).not.toBe(fullKey)
  })

  test('createBootstrap sets active package name and invokes native module loader', () => {
    let installedCalls = 0
    const sym = Symbol('test.bootstrap')
    const bootstrap = createBootstrap({
      packageName: '@nucss/rn',
      moduleName: 'NucRnTest',
      bootstrappedSymbol: sym,
      loadNativeModule: () => ({
        install: () => {
          installedCalls += 1
          return true
        },
      }),
    })
    const prevName = getNucssPackageName()
    try {
      const ok = bootstrap({
        privateInterface: {
          fabricUIManager: {
            createNode: () => ({}),
            cloneNodeWithNewProps: () => ({}),
            cloneNodeWithNewChildrenAndProps: () => ({}),
          },
          ReactNativeViewConfigRegistry: { get: () => undefined },
        },
        environmentHost: {},
      })
      expect(ok).toBe(true)
      expect(installedCalls).toBe(1)
      expect(getNucssPackageName()).toBe('@nucss/rn')
      // Second call is idempotent.
      expect(bootstrap()).toBe(true)
      expect(installedCalls).toBe(1)
    } finally {
      delete (globalThis as Record<symbol, unknown>)[sym]
      setNucssPackageName(prevName)
    }
  })

  test('createNucssExpoPlugin respects custom iOS deployment target', () => {
    const rnPlugin = createNucssExpoPlugin({
      packageName: '@nucss/rn',
      warningPrefix: 'nucss-rn',
      defaultIosDeploymentTarget: '16.0',
    })
    expect(rnPlugin.DEFAULT_IOS_DEPLOYMENT_TARGET).toBe('16.0')
    const warnings: string[] = []
    rnPlugin.validateConfig(
      { name: 'demo', ios: { deploymentTarget: '15.1' } },
      { warn: (m: string) => warnings.push(m) },
    )
    expect(warnings.some((w) => w.includes('16.0'))).toBe(true)
  })

  test('createNucssJest builds package-specific moduleNameMapper', () => {
    const { createNucssJest } = require('../jest/index.cjs') as {
      createNucssJest: (opts: { packageName: string; mockModule: string }) => {
        moduleNameMapper: Record<string, string>
      }
    }
    const preset = createNucssJest({ packageName: '@nucss/rn', mockModule: '/fake/mock.cjs' })
    expect(preset.moduleNameMapper['^@nucss/rn$']).toBe('/fake/mock.cjs')
    expect(preset.moduleNameMapper['^@nucss/rn/(bootstrap|sheet)$']).toBe('/fake/mock.cjs')
    expect(preset.moduleNameMapper['^@nucss/rn/jsx-runtime$']).toContain('jsx-runtime')
  })
})
