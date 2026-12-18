// Tailwind version compatibility (D4) and CSS resolution from `@tailwindcss/node`'s own context.
import { afterEach, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import type { App } from '../../nitro-ui/bundler/test/app'
import { checkVersions, createMetroTailwind } from '../metro'
import { packageRoot, sheetOf, tailwindApp } from './fixture'

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

test('works with zero tailwindcss installed in appRoot for both @nucss/tailwind and @import "tailwindcss"', async () => {
  made = tailwindApp(
    {
      'src/app.css': '@import "@nucss/tailwind";\n',
      'src/tw.css': '@import "tailwindcss";\n',
      'src/Card.tsx': `export const Card = () => <View className="flex p-4 pt-safe bg-white" />\n`,
    },
    ['@nucss/nitro-ui', 'tailwindcss'],
  )

  const warnings: string[] = []
  const preprocess = createMetroTailwind(made.root, { warn: (m) => warnings.push(m) })
  expect(warnings).toEqual([])

  const nucssOut = await preprocess({ file: made.path('src/app.css'), css: '@import "@nucss/tailwind";\n' })
  expect(nucssOut.css).toContain('.flex {')
  expect(nucssOut.css).toContain('.pt-safe {')
  expect(nucssOut.dependencies).toContain(realpathSync(resolve(packageRoot, 'node_modules/tailwindcss/theme.css')))

  const twOut = await preprocess({ file: made.path('src/tw.css'), css: '@import "tailwindcss";\n' })
  expect(twOut.css).toContain('.flex {')
  expect(twOut.css).toContain('::file-selector-button')
  expect(twOut.dependencies).toContain(realpathSync(resolve(packageRoot, 'node_modules/tailwindcss/index.css')))

  const sheet = sheetOf(made, [['src/app.css', nucssOut.css]])
  expect(sheet.errors.map((e) => e.text)).toEqual([])
  expect(sheet.ok).toBe(true)
})

test('4.x minor/patch skew in appRoot warns once (deduplicated) and resolves CSS from @tailwindcss/node', async () => {
  made = tailwindApp(
    {
      'src/app.css': '@import "@nucss/tailwind";\n',
      'src/tw.css': '@import "tailwindcss";\n',
      'src/Card.tsx': `export const Card = () => <View className="flex p-4" />\n`,
      // Sentinel fake tailwindcss@4.0.0 in appRoot: must NOT be used for CSS imports!
      'node_modules/tailwindcss/package.json': JSON.stringify({
        name: 'tailwindcss',
        version: '4.0.0',
        style: 'index.css',
        exports: {
          '.': { style: './index.css', require: './index.js' },
          './package.json': './package.json',
          './index.css': './index.css',
          './theme.css': './theme.css',
          './utilities.css': './utilities.css',
        },
      }),
      'node_modules/tailwindcss/index.js': 'module.exports = {}\n',
      'node_modules/tailwindcss/index.css': '/* SENTINEL_APP_INDEX_CSS */\n',
      'node_modules/tailwindcss/theme.css': '/* SENTINEL_APP_THEME_CSS */\n',
      'node_modules/tailwindcss/utilities.css': '/* SENTINEL_APP_UTILITIES_CSS */\n',
    },
    ['@nucss/nitro-ui', 'tailwindcss'],
  )

  const warnings: string[] = []
  checkVersions(made.root, { warn: (m) => warnings.push(m) })
  // Second call on same appRoot + versions must be deduplicated.
  checkVersions(made.root, { warn: (m) => warnings.push(m) })
  expect(warnings).toHaveLength(1)
  expect(warnings[0]).toContain("tailwindcss (the app's) 4.0.0")
  expect(warnings[0]).toContain('@tailwindcss/node 4.3.5')

  const preprocess = createMetroTailwind(made.root, { warn: (m) => warnings.push(m) })
  expect(warnings).toHaveLength(1)

  const out1 = await preprocess({ file: made.path('src/app.css'), css: '@import "@nucss/tailwind";\n' })
  expect(out1.css).toContain('.flex {')
  expect(out1.css).not.toContain('SENTINEL_APP_THEME_CSS')
  expect(out1.css).not.toContain('SENTINEL_APP_UTILITIES_CSS')

  const out2 = await preprocess({ file: made.path('src/tw.css'), css: '@import "tailwindcss";\n' })
  expect(out2.css).toContain('.flex {')
  expect(out2.css).not.toContain('SENTINEL_APP_INDEX_CSS')
})

test('rejects major v3 and major v5 tailwindcss in appRoot with an explicit error', () => {
  for (const version of ['3.4.17', '5.0.0', 'invalid']) {
    made?.remove()
    made = tailwindApp(
      {
        'node_modules/tailwindcss/package.json': JSON.stringify({
          name: 'tailwindcss',
          version,
          main: 'index.js',
        }),
        'node_modules/tailwindcss/index.js': 'module.exports = {}\n',
      },
      ['@nucss/nitro-ui', 'tailwindcss'],
    )
    expect(() => checkVersions(made!.root)).toThrow(new RegExp(`Tailwind CSS 4\\.x is required.*${version.replace(/\./g, '\\.')}`))
  }
})

test('stock Node.js handles missing @tailwindcss/node, oxide skew/major mismatch, and absent app tailwindcss', () => {
  const dir = mkdtempSync(join(tmpdir(), 'nucss-tw-versions-node-'))
  try {
    // 1. Missing @tailwindcss/node fails clearly when loading @nucss/tailwind/metro.
    const missingDir = join(dir, 'missing-node')
    const missingPkg = join(missingDir, 'node_modules/@nucss/tailwind')
    mkdirSync(missingPkg, { recursive: true })
    for (const file of ['package.json', 'core.mjs', 'metro.js']) {
      cpSync(resolve(packageRoot, file), join(missingPkg, file))
    }
    const missingRun = spawnSync('node', ['-e', `require('@nucss/tailwind/metro')`], {
      cwd: missingDir,
      encoding: 'utf8',
    })
    expect(missingRun.status).not.toBe(0)
    expect(missingRun.stderr).toContain('@tailwindcss/node')

    // 2. Fake @tailwindcss/oxide with 4.1.0 warns once; with 5.0.0 throws.
    const skewDir = join(dir, 'oxide-skew')
    const skewPkg = join(skewDir, 'node_modules/@nucss/tailwind')
    mkdirSync(skewPkg, { recursive: true })
    for (const file of ['package.json', 'core.mjs', 'metro.js', 'base.css']) {
      cpSync(resolve(packageRoot, file), join(skewPkg, file))
    }
    mkdirSync(join(skewDir, 'node_modules/@tailwindcss/node'), { recursive: true })
    writeFileSync(
      join(skewDir, 'node_modules/@tailwindcss/node/package.json'),
      JSON.stringify({ name: '@tailwindcss/node', version: '4.3.5', main: 'index.js' }),
    )
    writeFileSync(
      join(skewDir, 'node_modules/@tailwindcss/node/index.js'),
      'exports.compile = async () => ({});\nexports.Features = { AtApply: 1, JsPluginCompat: 4, ThemeFunction: 8, Utilities: 16, Variants: 32 };\n',
    )
    mkdirSync(join(skewDir, 'node_modules/@tailwindcss/oxide'), { recursive: true })
    writeFileSync(
      join(skewDir, 'node_modules/@tailwindcss/oxide/package.json'),
      JSON.stringify({ name: '@tailwindcss/oxide', version: '4.1.0', main: 'index.js' }),
    )
    writeFileSync(
      join(skewDir, 'node_modules/@tailwindcss/oxide/index.js'),
      'exports.Scanner = class Scanner {};\n',
    )
    const skewRun = spawnSync(
      'node',
      [
        '-e',
        `const { checkVersions } = require('@nucss/tailwind/metro');
         const w = [];
         checkVersions(${JSON.stringify(skewDir)}, { warn: (m) => w.push(m) });
         checkVersions(${JSON.stringify(skewDir)}, { warn: (m) => w.push(m) });
         console.log(JSON.stringify(w));`,
      ],
      { cwd: skewDir, encoding: 'utf8' },
    )
    expect(skewRun.status, skewRun.stderr).toBe(0)
    const logged = JSON.parse(skewRun.stdout.trim()) as string[]
    expect(logged).toHaveLength(1)
    expect(logged[0]).toContain('@tailwindcss/oxide 4.1.0')
    expect(logged[0]).toContain('Align @tailwindcss/node and @tailwindcss/oxide')
    expect(logged[0]).not.toContain("Using @tailwindcss/node's own tailwindcss CSS")

    // Upgrade fake oxide to 5.0.0 -> must throw.
    writeFileSync(
      join(skewDir, 'node_modules/@tailwindcss/oxide/package.json'),
      JSON.stringify({ name: '@tailwindcss/oxide', version: '5.0.0', main: 'index.js' }),
    )
    const majorRun = spawnSync(
      'node',
      ['-e', `require('@nucss/tailwind/metro').checkVersions(${JSON.stringify(skewDir)})`],
      { cwd: skewDir, encoding: 'utf8' },
    )
    expect(majorRun.status).not.toBe(0)
    expect(majorRun.stderr).toContain('Tailwind CSS 4.x is required')
    expect(majorRun.stderr).toContain('@tailwindcss/oxide 5.0.0')

    // Missing `Features` export in @tailwindcss/node must fail explicitly rather than falling back to magic bits.
    writeFileSync(
      join(skewDir, 'node_modules/@tailwindcss/node/index.js'),
      'exports.compile = async () => ({});\n',
    )
    const noFeaturesRun = spawnSync('node', ['-e', `require('@nucss/tailwind/metro')`], {
      cwd: skewDir,
      encoding: 'utf8',
    })
    expect(noFeaturesRun.status).not.toBe(0)
    expect(noFeaturesRun.stderr).toContain('does not export the expected `Features` bitmask')

    // 3. Real packages without top-level app tailwindcss (nested inside @tailwindcss/node only, as in pnpm strict).
    const pnpmDir = join(dir, 'pnpm-strict')
    const pnpmPkg = join(pnpmDir, 'node_modules/@nucss/tailwind')
    mkdirSync(pnpmPkg, { recursive: true })
    for (const file of ['package.json', 'index.css', 'base.css', 'variants.css', 'roles.css', 'hairline.css', 'safe-area.css', 'react-native-web.css', 'core.mjs', 'metro.js']) {
      cpSync(resolve(packageRoot, file), join(pnpmPkg, file))
    }
    mkdirSync(join(pnpmDir, 'node_modules/@tailwindcss'), { recursive: true })
    symlinkSync(resolve(packageRoot, 'node_modules/@tailwindcss/node'), join(pnpmDir, 'node_modules/@tailwindcss/node'))
    symlinkSync(resolve(packageRoot, 'node_modules/@tailwindcss/oxide'), join(pnpmDir, 'node_modules/@tailwindcss/oxide'))
    // Intentionally do NOT link `node_modules/tailwindcss` at app root!
    mkdirSync(join(pnpmDir, 'src'), { recursive: true })
    writeFileSync(join(pnpmDir, 'global.css'), '@import "@nucss/tailwind";\n')
    writeFileSync(join(pnpmDir, 'src/App.tsx'), 'export const App = () => <View className="flex p-4 pt-safe" />;\n')

    const pnpmScript = `
      const { createMetroTailwind } = require('@nucss/tailwind/metro');
      (async () => {
        const warnings = [];
        const proc = createMetroTailwind(${JSON.stringify(pnpmDir)}, { warn: (m) => warnings.push(m) });
        const out = await proc({ file: ${JSON.stringify(join(pnpmDir, 'global.css'))}, css: '@import "@nucss/tailwind";\\n' });
        console.log(JSON.stringify({ warnings, hasFlex: out.css.includes('.flex {'), hasSafe: out.css.includes('.pt-safe {') }));
      })().catch((e) => { console.error(e); process.exit(1); });
    `
    const pnpmRun = spawnSync('node', ['-e', pnpmScript], { cwd: pnpmDir, encoding: 'utf8' })
    expect(pnpmRun.status, pnpmRun.stderr).toBe(0)
    expect(JSON.parse(pnpmRun.stdout.trim())).toEqual({ warnings: [], hasFlex: true, hasSafe: true })
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})
