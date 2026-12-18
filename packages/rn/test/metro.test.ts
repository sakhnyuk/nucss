import { afterAll, afterEach, describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import {
  cpSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import {
  closeGlobalCssWatchers,
  compileCss,
  compileGlobalCss,
  compileRnFull,
  compileStylesheets,
  compileStylesheetsAsync,
  generatePlaceholderSheetModuleCode,
  generateSheetModuleCode,
  NUC_RN_METRO_ENV,
  shutdownTailwindWorker,
  withNucss,
} from '../metro/index.js'
import {
  getCacheKey as getRnTransformerCacheKey,
  transform as rnTransform,
} from '../metro/transformer.js'
import {
  getNucssCacheKeySegment,
  resetBlamedClasses,
  resetDiscoveredCssTracking,
  resetShownWarnings,
} from '@nucss/rn-shared/metro/transformer'

const packageRoot = resolve(import.meta.dir, '..')
const sharedRoot = resolve(packageRoot, '../rn-shared')
const tempDirs: string[] = []

function makeTempProject(files: Record<string, string>): string {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'nucss-rn-metro-')))
  tempDirs.push(dir)
  for (const [rel, content] of Object.entries(files)) {
    const abs = join(dir, rel)
    mkdirSync(dirname(abs), { recursive: true })
    writeFileSync(abs, content, 'utf8')
  }
  const rnDir = join(dir, 'node_modules/react-native')
  const coreDir = join(rnDir, 'Libraries/Core')
  mkdirSync(coreDir, { recursive: true })
  writeFileSync(
    join(rnDir, 'package.json'),
    JSON.stringify({
      name: 'react-native',
      version: '0.88.2',
      exports: {
        './react-private-interface': './react-private-interface.js',
        './Libraries/Core/InitializeCore': './Libraries/Core/InitializeCore.js',
      },
    }),
  )
  writeFileSync(join(rnDir, 'react-private-interface.js'), 'module.exports = { fabricUIManager: {} };\n')
  writeFileSync(join(coreDir, 'InitializeCore.js'), '// InitializeCore stub\n')
  return dir
}

function collectSourceFiles(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === 'node_modules' || entry.name === 'test' || entry.name === 'types') continue
    const full = join(dir, entry.name)
    if (entry.isDirectory()) collectSourceFiles(full, out)
    else if (/\.(ts|js|cjs|json)$/.test(entry.name)) out.push(full)
  }
  return out
}

afterEach(() => {
  closeGlobalCssWatchers()
  resetDiscoveredCssTracking()
  resetShownWarnings()
  resetBlamedClasses()
  delete process.env[NUC_RN_METRO_ENV]
  for (const dir of tempDirs.splice(0)) {
    rmSync(dir, { recursive: true, force: true })
  }
})

afterAll(async () => {
  await shutdownTailwindWorker()
})

describe('@nucss/rn/metro (TargetProfile::RnFull, mode 4)', () => {
  test('package has zero @nucss/nitro-ui imports and zero forbidden identifiers', () => {
    const files = collectSourceFiles(packageRoot)
    expect(files.length).toBeGreaterThan(10)
    for (const file of files) {
      const content = readFileSync(file, 'utf8')
      expect(content).not.toMatch(/['"]@nucss\/(?:core|layout|nitro-ui)/)
      expect(content).not.toMatch(/\bbridge\b/i)
    }
  })

  test('compileCss defaults to Full even with a custom loader and accepts explicit targets', async () => {
    const css = '.g { display: grid; grid-template-columns: 1fr 1fr }'
    const sources = [{ name: 'grid.css', css }]
    const full = compileRnFull(sources)
    expect(full.rules).toBe(1)
    expect(compileCss(sources)).toEqual(full)
    expect(compileCss(sources, undefined, 'rn-full')).toEqual(full)
    expect(compileCss(sources, undefined, 'rn-lite').rules).toBe(0)
    const files = { locate: () => 'grid.css', load: () => css }
    const input = [{ name: 'app.css', css: '@import "grid.css";' }]
    expect(compileCss(input, files)).toEqual(compileRnFull(input, files))
    const options = { projectRoot: makeTempProject({ 'grid.css': css }), files: ['grid.css'], target: undefined }
    expect(compileStylesheets(options).bytes).toEqual(full.bytes)
    expect((await compileStylesheetsAsync(options)).bytes).toEqual(full.bytes)
    expect(compileStylesheets({ ...options, target: 'rn-lite', silentWarnings: true }).rules).toBe(0)
    const media = [{ name: 'a.css', css: '@media (resolution: 2x) { .x { color: red } }' }]
    expect(compileCss(media, undefined, 'nitro').warnings[0].message).toContain('resolution')
    expect(compileCss(media).warnings).toEqual([])
  })

  test('reports an unsupported declaration with its location and alternative by default', () => {
    const projectRoot = makeTempProject({ 'app.css': '.x {\n  hyphens: auto; color: red;\n}' })
    const messages: string[] = []
    const options = { projectRoot, files: ['app.css'], warn: (message: string) => messages.push(message) }
    const silent = compileStylesheets({ ...options, silentWarnings: true })
    expect(messages).toEqual([])
    const result = compileStylesheets(options)
    expect(result.warnings).toEqual(silent.warnings)
    expect(result.warnings[0]).toMatchObject({ file: 'app.css', line: 2, column: 3, len: 7 })
    expect(result.warnings[0].help).toBeTruthy()
    expect(messages).toHaveLength(1)
    expect(messages[0]).toContain('@nucss/rn]')
    expect(messages[0]).toContain('app.css:2:3')
    expect(messages[0]).toContain('hyphens')
    expect(messages[0]).toContain(result.warnings[0].help!)
    compileStylesheets(options)
    expect(messages).toHaveLength(1)
    resetShownWarnings()
    compileStylesheets({ ...options, verboseWarnings: true })
    expect(messages[1]).toContain(result.warnings[0].text)
  })

  test('compileRnFull & compileGlobalCss compile grid, @container, linear-gradient, mask-image, inset box-shadow with 0 warnings', () => {
    const css = [
      '.grid-layout { display: grid; grid-template-columns: repeat(2, 1fr); gap: 12px; width: calc(50% - 8px); }',
      '.card { container-type: inline-size; background-image: linear-gradient(135deg, #0a84ff, #30d158); mask-image: linear-gradient(black, transparent); box-shadow: inset 0 2px 6px rgba(0, 0, 0, 0.25); }',
      '@container (min-width: 240px) { .card-body { display: block; padding: 16px; } }',
    ].join('\n')

    const direct = compileRnFull([{ name: 'global.css', css }])
    expect(direct.ok).toBe(true)
    expect(direct.warnings).toEqual([])
    expect(direct.rules).toBeGreaterThanOrEqual(3)

    // Control check: the exact same CSS produces warnings under rn-lite (mode 3).
    const liteControl = compileCss([{ name: 'global.css', css }], undefined, 'rn-lite')
    expect(liteControl.ok).toBe(true)
    expect(liteControl.warnings.length).toBeGreaterThanOrEqual(4)

    const projectRoot = makeTempProject({ 'global.css': css })
    const warnings: string[] = []
    const compiled = compileGlobalCss({
      file: join(projectRoot, 'global.css'),
      projectRoot,
      tailwind: false,
      warn: (m) => warnings.push(m),
    })
    expect(warnings).toEqual([])
    expect(compiled.warnings).toEqual([])
    expect(compiled.code).toContain("import '@nucss/rn/bootstrap';")
    expect(compiled.code).toContain("import { registerEncodedStyles } from '@nucss/rn/sheet';")
    expect(generateSheetModuleCode('AQID')).toContain("import '@nucss/rn/bootstrap';")
    expect(generatePlaceholderSheetModuleCode()).toContain("import { registerEncodedStyles } from '@nucss/rn/sheet';")
  })

  test('withNucss configures @nucss/rn bootstrap, redirects privateInterfaceTarget, guards all @nucss/rn* packages, and compiles with rn-full', async () => {
    const css = '.box { display: grid; background-image: linear-gradient(red, blue); }\n'
    const projectRoot = makeTempProject({
      'global.css': css,
      'src/App.tsx': 'export const App = () => null;\n',
      'node_modules/@nucss/rn-shared/src/scope.ts': '// shared\n',
      'node_modules/@nucss/rn-lite/jsx-runtime.ts': '// rn-lite\n',
      'node_modules/@nucss/rn/jsx-runtime.ts': '// rn\n',
      'mockUpstream.cjs': `module.exports = { transform: (args) => ({ ok: true, src: args.src }), getCacheKey: () => 'rn-u1' };\n`,
    })

    const cfg = withNucss(
      {
        projectRoot,
        transformer: { babelTransformerPath: join(projectRoot, 'mockUpstream.cjs') },
        serializer: {
          customSerializer: (_ep, _pre, graph) => {
            const sheetFile = resolve(projectRoot, 'node_modules/.cache/nucss/global.sheet.js')
            const mod = graph.dependencies.get(sheetFile)
            return mod?.output?.[0]?.data?.code ?? ''
          },
        },
      },
      { input: './global.css', tailwind: false, watch: false, jsxInclude: () => true },
    )

    // Bootstrap module injected right after InitializeCore.
    const preModules = cfg.serializer.getModulesRunBeforeMainModule('/app/index.js')
    expect(preModules).toEqual([
      realpathSync(join(projectRoot, 'node_modules/react-native/Libraries/Core/InitializeCore.js')),
      realpathSync(resolve(packageRoot, 'src/bootstrap.ts')),
    ])

    // Redirects @nucss/rn-shared/src/privateInterfaceTarget.ts -> react-native/react-private-interface.
    const redirectedPrivate = cfg.resolver.resolveRequest(
      {
        originModulePath: resolve(sharedRoot, 'src/runtime.ts'),
        resolveRequest: () => ({ type: 'empty' }),
      },
      './privateInterfaceTarget.ts',
      'ios',
    )
    expect(redirectedPrivate).toEqual({
      type: 'sourceFile',
      filePath: realpathSync(join(projectRoot, 'node_modules/react-native/react-private-interface.js')),
    })

    // App source redirects react/jsx-runtime to @nucss/rn/jsx-runtime.ts (native) and web/jsx-runtime.js (web).
    const fallback = { type: 'sourceFile' as const, filePath: '/real-react/jsx-runtime.js' }
    const appPath = join(projectRoot, 'src/App.tsx')
    expect(
      cfg.resolver.resolveRequest({ originModulePath: appPath, resolveRequest: () => fallback }, 'react/jsx-runtime', 'ios'),
    ).toEqual({ type: 'sourceFile', filePath: realpathSync(resolve(packageRoot, 'jsx-runtime.ts')) })
    expect(
      cfg.resolver.resolveRequest({ originModulePath: appPath, resolveRequest: () => fallback }, 'react/jsx-dev-runtime', 'web'),
    ).toEqual({ type: 'sourceFile', filePath: realpathSync(resolve(packageRoot, 'web/jsx-dev-runtime.js')) })

    // Recursion guard: NEVER redirects inside @nucss/rn-shared, @nucss/rn-lite, or @nucss/rn even with jsxInclude: () => true!
    for (const internalFile of [
      resolve(packageRoot, 'jsx-runtime.ts'),
      resolve(packageRoot, 'src/CssView.ts'),
      resolve(sharedRoot, 'src/scope.ts'),
      join(projectRoot, 'node_modules/@nucss/rn-shared/src/scope.ts'),
      join(projectRoot, 'node_modules/@nucss/rn-lite/jsx-runtime.ts'),
      join(projectRoot, 'node_modules/@nucss/rn/jsx-runtime.ts'),
    ]) {
      expect(
        cfg.resolver.resolveRequest(
          { originModulePath: internalFile, resolveRequest: () => fallback },
          'react/jsx-runtime',
          'ios',
        ),
      ).toEqual(fallback)
    }

    // Serializer compiles with TargetProfile::RnFull (0 warnings) and injects payload into sheet module.
    const sheetFile = resolve(projectRoot, 'node_modules/.cache/nucss/global.sheet.js')
    const cssFile = join(projectRoot, 'global.css')
    const entryFile = join(projectRoot, 'src/App.tsx')
    const graph = {
      transformOptions: { platform: 'ios', dev: false },
      dependencies: new Map([
        [entryFile, { path: entryFile, dependencies: new Map([['css', { absolutePath: cssFile }]]), output: [] }],
        [cssFile, { path: cssFile, dependencies: new Map([['sheet', { absolutePath: sheetFile }]]), output: [] }],
        [
          sheetFile,
          {
            path: sheetFile,
            dependencies: new Map(),
            output: [{ type: 'js/module', data: { code: generatePlaceholderSheetModuleCode() } }],
          },
        ],
      ]),
    }
    const serializedCode = (await cfg.serializer.customSerializer(entryFile, [], graph, {})) as string
    expect(serializedCode).toContain("import '@nucss/rn/bootstrap';")
    expect(serializedCode).toMatch(/registerEncodedStyles\("[A-Za-z0-9+/=]+", 0\)/)

    // Cache key distinguishes rn-full from rn-lite.
    const fullCacheKey = getRnTransformerCacheKey()
    const liteSegment = getNucssCacheKeySegment({ packageName: '@nucss/rn-lite', target: 'rn-lite', projectRoot })
    const fullSegment = getNucssCacheKeySegment({ packageName: '@nucss/rn', target: 'rn-full', projectRoot })
    expect(fullCacheKey.length).toBe(64)
    expect(fullSegment).not.toBe(liteSegment)

    // Standalone transformer forwards CSS to shared sheet module.
    const transformed = rnTransform({
      filename: cssFile,
      src: css,
      options: { projectRoot, dev: false, platform: 'ios' },
    }) as { ok: boolean; src: string }
    expect(transformed.ok).toBe(true)
    expect(transformed.src).toContain('global.sheet.js')
  })

  test('stock Node.js loads @nucss/rn/metro directly from physical node_modules/ without type stripping', () => {
    const nmProject = makeTempProject({
      'global.css': '.grid { display: grid; }\n',
      'mockUpstream.cjs': `module.exports = { transform: (args) => ({ ok: true, src: args.src }), getCacheKey: () => 'nm-rn' };\n`,
    })
    const sharedDst = join(nmProject, 'node_modules/@nucss/rn-shared')
    mkdirSync(join(sharedDst, 'metro'), { recursive: true })
    mkdirSync(join(sharedDst, 'src'), { recursive: true })
    cpSync(resolve(sharedRoot, 'package.json'), join(sharedDst, 'package.json'))
    for (const f of ['index.js', 'compiler.js', 'serializer.js', 'transformer.js', 'metroWorker.js', 'tailwindWorker.js', 'diagnostics.js', 'fonts.js', 'webPlatform.js', 'nuc_css.wasm']) {
      cpSync(resolve(sharedRoot, 'metro', f), join(sharedDst, 'metro', f))
    }
    cpSync(resolve(sharedRoot, 'src/privateInterfaceTarget.ts'), join(sharedDst, 'src/privateInterfaceTarget.ts'))

    const rnDst = join(nmProject, 'node_modules/@nucss/rn')
    mkdirSync(join(rnDst, 'metro'), { recursive: true })
    mkdirSync(join(rnDst, 'src'), { recursive: true })
    mkdirSync(join(rnDst, 'web'), { recursive: true })
    cpSync(resolve(packageRoot, 'package.json'), join(rnDst, 'package.json'))
    for (const f of ['index.js', 'transformer.js', 'metroWorker.js']) {
      cpSync(resolve(packageRoot, 'metro', f), join(rnDst, 'metro', f))
    }
    cpSync(resolve(packageRoot, 'src/bootstrap.ts'), join(rnDst, 'src/bootstrap.ts'))
    cpSync(resolve(packageRoot, 'jsx-runtime.ts'), join(rnDst, 'jsx-runtime.ts'))
    cpSync(resolve(packageRoot, 'jsx-dev-runtime.ts'), join(rnDst, 'jsx-dev-runtime.ts'))
    cpSync(resolve(packageRoot, 'web/jsx-runtime.js'), join(rnDst, 'web/jsx-runtime.js'))
    cpSync(resolve(packageRoot, 'web/jsx-dev-runtime.js'), join(rnDst, 'web/jsx-dev-runtime.js'))

    const script = `
      (async () => {
        const metro = await import('@nucss/rn/metro');
        const res = metro.compileRnFull([{ name: 'a.css', css: '.g { display: grid; background-image: linear-gradient(red, blue); }' }]);
        const cfg = metro.withNucss({
          projectRoot: ${JSON.stringify(nmProject)},
          transformer: { babelTransformerPath: ${JSON.stringify(join(nmProject, 'mockUpstream.cjs'))} },
        }, { input: './global.css', tailwind: false, watch: false });
        console.log(JSON.stringify({ ok: res.ok, warnings: res.warnings.length, hasResolver: typeof cfg.resolver.resolveRequest === 'function' }));
      })().catch((err) => { console.error(err); process.exit(1); });
    `
    const run = spawnSync('node', ['-e', script], { cwd: nmProject, encoding: 'utf8' })
    expect(run.status, run.stderr).toBe(0)
    expect(JSON.parse(run.stdout.trim())).toEqual({ ok: true, warnings: 0, hasResolver: true })
  })

  test('withNucss updates captured Expo serializer.getModulesRunBeforeMainModule in place for static export:embed', () => {
    const projectRoot = makeTempProject({
      'global.css': '.card { display: grid; }\n',
      'mockUpstream.cjs': `module.exports = { transform: (args) => ({ ok: true, src: args.src }), getCacheKey: () => 'expo-static' };\n`,
    })
    const setupEnv = '/app/node_modules/react-native/src/setup-env.js'
    const expoWinter = '/app/node_modules/expo/build/winter/index.js'
    const metroRuntime = '/app/node_modules/@expo/metro-runtime/build/index.js'

    // Mimic `@expo/metro-config`'s `withExpoSerializers(config)` which closes over `config.serializer`
    // inside `getDefaultConfig()` and calls `config.serializer.getModulesRunBeforeMainModule()` during
    // static / production `expo export:embed`.
    const expoConfig: {
      projectRoot: string
      transformer: { babelTransformerPath: string }
      serializer: {
        getModulesRunBeforeMainModule: (entry: string) => string[]
        customSerializer?: () => string
      }
    } = {
      projectRoot,
      transformer: { babelTransformerPath: join(projectRoot, 'mockUpstream.cjs') },
      serializer: {
        getModulesRunBeforeMainModule: () => [setupEnv, expoWinter, metroRuntime],
      },
    }
    const capturedSerializer = expoConfig.serializer
    let serializedPreModules: string[] = []
    capturedSerializer.customSerializer = () => {
      serializedPreModules = capturedSerializer.getModulesRunBeforeMainModule(
        'node_modules/expo-router/entry.js',
      )
      return ''
    }

    withNucss(expoConfig, { input: './global.css', tailwind: false, watch: false })
    capturedSerializer.customSerializer()

    expect(serializedPreModules).toEqual([
      setupEnv,
      realpathSync(resolve(packageRoot, 'src/bootstrap.ts')),
      expoWinter,
      metroRuntime,
    ])
  })
})
