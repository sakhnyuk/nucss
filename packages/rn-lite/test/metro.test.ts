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
  statSync,
  symlinkSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import {
  bootstrapInsertIndex,
  closeGlobalCssWatchers,
  collectOrderedCssFiles,
  compileGlobalCss,
  compileGlobalCssAsync,
  compileRnLite,
  compileStylesheets,
  compileStylesheetsAsync,
  createGlobalCssWatcher,
  createNucssSerializer,
  generatePlaceholderSheetModuleCode,
  generateSheetModuleCode,
  getActiveGlobalCssWatcher,
  replaceSheetPayloadInCode,
  resolveRnPrivateInterfacePath,
  SHEET_PLACEHOLDER,
  shutdownTailwindWorker,
  withNucss,
} from '../metro/index.js'
import { appFiles, appName, compileCss } from '@nucss/rn-shared/metro/compiler'
import { runTailwindSync } from '@nucss/rn-shared/metro/tailwindWorker'
import {
  classOfRuleAt,
  getCacheKey,
  mayUseTailwindCss,
  NUC_RN_LITE_METRO_ENV,
  reportCompileWarnings,
  resetBlamedClasses,
  resetDiscoveredCssTracking,
  resetForeignCssWarnings,
  resetLockedGlobalCssInput,
  resetShownWarnings,
  transform,
  unescapeCssIdentifier,
} from '../metro/transformer.js'
import {
  getCacheKey as getWorkerCacheKey,
  transform as workerTransform,
} from '../metro/metroWorker.js'
import { decodeBase64 } from '../src/sheet.ts'

const packageRoot = resolve(import.meta.dir, '..')
const tailwindPkgRoot = resolve(packageRoot, '../tailwind')
const tailwindMetroEntry = resolve(tailwindPkgRoot, 'metro.js')
const tailwindCssPkg = resolve(tailwindPkgRoot, 'node_modules/tailwindcss')

const tempDirs: string[] = []

function makeTempProject(files: Record<string, string>, opts?: { rnVersion?: '0.88' | '0.86' | 'none'; withTailwind?: boolean }): string {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'nucss-rn-lite-metro-')))
  tempDirs.push(dir)

  for (const [rel, content] of Object.entries(files)) {
    const abs = join(dir, rel)
    mkdirSync(dirname(abs), { recursive: true })
    writeFileSync(abs, content, 'utf8')
  }

  const rnMode = opts?.rnVersion ?? '0.88'
  if (rnMode === '0.88') {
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
  } else if (rnMode === '0.86') {
    const rnDir = join(dir, 'node_modules/react-native')
    const privDir = join(rnDir, 'Libraries/ReactPrivate')
    const coreDir = join(rnDir, 'Libraries/Core')
    mkdirSync(privDir, { recursive: true })
    mkdirSync(coreDir, { recursive: true })
    writeFileSync(join(rnDir, 'package.json'), JSON.stringify({ name: 'react-native', version: '0.86.3' }))
    writeFileSync(
      join(privDir, 'ReactNativePrivateInterface.js'),
      'module.exports = { fabricUIManager: {} };\n',
    )
    writeFileSync(join(coreDir, 'InitializeCore.js'), '// InitializeCore stub\n')
  }

  if (opts?.withTailwind) {
    mkdirSync(join(dir, 'node_modules/@nucss'), { recursive: true })
    symlinkSync(tailwindPkgRoot, join(dir, 'node_modules/@nucss/tailwind'))
    symlinkSync(tailwindCssPkg, join(dir, 'node_modules/tailwindcss'))
  }

  return dir
}

function collectSourceFiles(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === 'node_modules' || entry.name === 'test') continue
    const full = join(dir, entry.name)
    if (entry.isDirectory()) collectSourceFiles(full, out)
    else if (entry.name.endsWith('.ts') || entry.name.endsWith('.js') || entry.name.endsWith('.json')) out.push(full)
  }
  return out
}

afterEach(() => {
  closeGlobalCssWatchers()
  resetLockedGlobalCssInput()
  resetDiscoveredCssTracking()
  resetShownWarnings()
  resetBlamedClasses()
  delete process.env[NUC_RN_LITE_METRO_ENV]
  for (const dir of tempDirs.splice(0)) {
    rmSync(dir, { recursive: true, force: true })
  }
})

afterAll(async () => {
  await shutdownTailwindWorker()
})

describe('packages/rn-lite/metro compiler, transformer, withNucss, and Hot CSS reload', () => {
  test('package has zero @nucss/nitro-ui imports and zero forbidden bridge identifiers', () => {
    const files = collectSourceFiles(packageRoot)
    expect(files.length).toBeGreaterThan(10)
    for (const file of files) {
      const content = readFileSync(file, 'utf8')
      expect(content).not.toMatch(/['"]@nucss\/(?:core|layout|nitro-ui)/)
      expect(content).not.toMatch(/\bbridge\b/i)
    }
  })

  test('selector help matches the target profile in the Metro compiler', () => {
    for (const target of ['rn-lite', 'rn-full', 'nitro'] as const) {
      const compile = (css: string) => compileCss([{ name: 'app.css', css }], undefined, target)
      const expected = target === 'nitro' ? 'NitroUI' : 'React Native'
      const unknown = compile('button { color: red }')
      expect(unknown.ok).toBe(true)
      expect(unknown.warnings[0]!.help).toContain(expected)
      const wrongCase = compile('text { color: red }')
      expect(wrongCase.ok).toBe(false)
      expect(wrongCase.errors[0]!.help).toContain(expected)
      expect(wrongCase.errors[0]!.help).toContain('case-sensitive: `Text`')
      expect(compile('ScrollVew { color: red }').warnings[0]!.help).toBe('did you mean `ScrollView`?')
      const valid = compile('View, Text, ScrollView, Image, TextInput { opacity: 0.5 }')
      expect(valid.ok).toBe(true)
      expect(valid.warnings).toEqual([])
      const asset = compile('.a { background-image: url("./icon.bmp") }')
      expect(asset.warnings.some(w => w.text.includes('NitroUI'))).toBe(target === 'nitro')
    }
  })

  test('compiler.ts compiles CSS with rn-lite profile, reports warnings/errors, and resolves @import', () => {
    const projectRoot = makeTempProject({
      'tokens.css': ':root { --brand: #0a84ff; }\n',
      'global.css': [
        '@import "./tokens.css";',
        '.card { display: flex; background: #ff0000; padding-inline-start: 12px; outline: 1px solid #0a84ff; mix-blend-mode: multiply; text-overflow: ellipsis; }',
        '.bad-grid { display: grid; }',
        '.bad-mask { mask-image: linear-gradient(red, blue); }',
        '.bad-fit { object-fit: scale-down; }',
      ].join('\n'),
    })

    const file = join(projectRoot, 'global.css')
    const res = compileRnLite(
      [{ name: appName(projectRoot, file), css: readFileSync(file, 'utf8') }],
      appFiles(projectRoot),
    )

    expect(res.ok).toBe(true)
    expect(res.errors).toEqual([])
    expect(res.files).toEqual(['tokens.css', 'global.css'])
    expect(res.bytes.length).toBeGreaterThan(0)
    expect(res.warnings.length).toBe(3)
    expect(res.warnings.some((w) => w.message.includes('display: grid') && w.help?.includes('@nucss/rn'))).toBe(true)
    expect(res.warnings.some((w) => w.message.includes('mask-image') && w.help?.includes('@nucss/rn'))).toBe(true)
    expect(res.warnings.some((w) => w.message.includes('scale-down') && w.help?.includes('@nucss/rn'))).toBe(true)

    // Invalid CSS produces a compilation error.
    const broken = compileRnLite([{ name: 'global.css', css: '.a { colr: red; }' }])
    expect(broken.ok).toBe(false)
    expect(broken.errors.length).toBeGreaterThan(0)
    expect(broken.bytes.length).toBe(0)
  })

  test('compileGlobalCss generates valid HMR module for plain CSS + @import and rejects a second CSS entry', () => {
    const projectRoot = makeTempProject({
      'theme.css': '.title { font-size: 20px; color: #111111; }\n',
      'global.css': '@import "./theme.css";\n.box { display: flex; background: #ffffff; }\n',
      'other.css': '.extra { opacity: 0.5; }\n',
    })

    const warnings: string[] = []
    const out = compileGlobalCss({
      file: 'global.css',
      projectRoot,
      allowedInput: 'global.css',
      tailwind: false,
      warn: (m) => warnings.push(m),
    })

    expect(warnings).toEqual([])
    expect(out.rules).toBe(2)
    expect(out.code).toContain(`import '@nucss/rn-lite/bootstrap';`)
    expect(out.code).toContain(`import { registerEncodedStyles } from '@nucss/rn-lite/sheet';`)
    expect(out.code).toContain(`registerEncodedStyles("${out.base64}", 0);`)
    expect(out.code).toContain('module.hot.accept()')
    expect(decodeBase64(out.base64)).toEqual(out.bytes)

    // Direct compileGlobalCss with explicit allowedInput rejects a mismatched file.
    expect(() =>
      compileGlobalCss({
        file: 'other.css',
        projectRoot,
        allowedInput: 'global.css',
        tailwind: false,
      }),
    ).toThrow(/Expected CSS input/)
  })

  test('compileGlobalCss runs @nucss/tailwind/metro synchronously via worker_threads without @nucss/nitro-ui', () => {
    const projectRoot = makeTempProject(
      {
        'global.css': '@import "@nucss/tailwind";\n',
        'src/Screen.tsx': `export const Screen = () => <View className="flex p-4 gap-2 dark:bg-zinc-900 ios:pt-2" />\n`,
      },
      { withTailwind: true },
    )

    const warnings: string[] = []
    const out = compileGlobalCss({
      file: 'global.css',
      projectRoot,
      allowedInput: 'global.css',
      tailwind: true,
      tailwindModulePath: tailwindMetroEntry,
      warn: (m) => warnings.push(m),
    })

    expect(warnings).toEqual([])
    expect(out.rules).toBeGreaterThan(3)
    expect(out.bytes.length).toBeGreaterThan(0)
    expect(out.dependencies).toContain(join(projectRoot, 'src/Screen.tsx'))
  })

  describe('a scanned class whose CSS is not CSS', () => {
    const files = {
      'global.css': '@import "@nucss/tailwind";\n',
      'src/Screen.tsx': `export const Screen = () => <View className="flex p-4" />\n`,
      // Notes with Tailwind 3 syntax and a typo: the scan finds them as it finds a component's classes.
      'notes/guide.md': '# Notes\n\nUse `w-[12ppx]` for the rule,\nand `bg-[--brand]` for the header.\n',
    }
    const options = (projectRoot: string, warnings: string[]) => ({
      file: 'global.css',
      projectRoot,
      allowedInput: 'global.css',
      tailwind: true as const,
      tailwindModulePath: tailwindMetroEntry,
      warn: (m: string) => warnings.push(m),
    })

    test('is left out with a warning that names it and where it was found', () => {
      const projectRoot = makeTempProject(files, { withTailwind: true })
      const warnings: string[] = []
      const out = compileGlobalCss(options(projectRoot, warnings))
      expect(out.rules).toBeGreaterThan(1)
      const left = out.warnings.filter((w: { message: string }) => w.message.includes('the class is left out'))
      expect(left.map((w: { message: string }) => w.message.split('`')[1]).sort()).toEqual(['bg-[--brand]', 'w-[12ppx]'])
      const typo = left.find((w: { message: string }) => w.message.startsWith('`w-[12ppx]`'))
      expect(typo).toMatchObject({ file: 'notes/guide.md', line: 3, column: 6 })
      expect(typo?.message).toContain('`ppx` is not a length unit')
      expect(warnings.join('\n')).toContain('`w-[12ppx]` is not CSS')
      expect(warnings.join('\n')).toContain('notes/guide.md:3:6')
    })

    test('is left out the same way by the async compile', async () => {
      const projectRoot = makeTempProject(files, { withTailwind: true })
      const out = await compileGlobalCssAsync(options(projectRoot, []))
      const left = out.warnings.filter((w: { message: string }) => w.message.includes('the class is left out'))
      expect(left.length).toBe(2)
    })

    test('is left out with a warning by createGlobalCssWatcher instead of throwing (H2)', async () => {
      const projectRoot = makeTempProject(files, { withTailwind: true })
      const warnings: string[] = []
      const watcher = createGlobalCssWatcher({
        projectRoot,
        input: 'global.css',
        tailwind: true,
        tailwindModulePath: tailwindMetroEntry,
        warn: (m) => warnings.push(m),
      })
      try {
        const built = await watcher.rebuild()
        expect(built.updated).toBe(true)
        const left = built.result!.warnings.filter((w: { message: string }) => w.message.includes('the class is left out'))
        expect(left.map((w: { message: string }) => w.message.split('`')[1]).sort()).toEqual(['bg-[--brand]', 'w-[12ppx]'])
        expect(warnings.join('\n')).toContain('`w-[12ppx]` is not CSS')
      } finally {
        watcher.close()
      }
    })

    test('caches blamed classes across rebuilds to skip extra Tailwind rounds and resets on stylesheet edits (M8)', async () => {
      const projectRoot = makeTempProject(
        {
          ...files,
          'spyTw.mjs': [
            `import { createMetroTailwind as realCreate } from ${JSON.stringify(tailwindMetroEntry)};`,
            'export const calls = [];',
            'export function createMetroTailwind(root, opts) {',
            '  const real = realCreate(root, opts);',
            '  return async (input) => {',
            '    calls.push({ exclude: input.exclude ? [...input.exclude] : undefined });',
            '    return real(input);',
            '  };',
            '}',
          ].join('\n'),
        },
        { withTailwind: true },
      )
      const spyTwPath = join(projectRoot, 'spyTw.mjs')
      const spyMod = (await import(spyTwPath)) as { calls: Array<{ exclude?: string[] }> }

      // First compile: discovers the bad classes (round 0 fails -> round 1 excludes them).
      const first = await compileGlobalCssAsync({
        file: 'global.css',
        projectRoot,
        allowedInput: 'global.css',
        tailwind: true,
        tailwindModulePath: spyTwPath,
        silentWarnings: true,
      })
      expect(spyMod.calls.length).toBe(2)
      expect(spyMod.calls[0]!.exclude).toBeUndefined()
      expect(spyMod.calls[1]!.exclude?.sort()).toEqual(['bg-[--brand]', 'w-[12ppx]'])

      // Second compile with unchanged global.css: passes cached blame on round 0 -> single Tailwind pass!
      spyMod.calls.length = 0
      const second = await compileGlobalCssAsync({
        file: 'global.css',
        projectRoot,
        allowedInput: 'global.css',
        tailwind: true,
        tailwindModulePath: spyTwPath,
        silentWarnings: true,
      })
      expect(spyMod.calls.length).toBe(1)
      expect(spyMod.calls[0]!.exclude?.sort()).toEqual(['bg-[--brand]', 'w-[12ppx]'])
      // Original error diagnostic is preserved in leftOutWarning.
      const typo = second.warnings.find((w: { message: string }) => w.message.startsWith('`w-[12ppx]`'))
      expect(typo?.message).toContain('`ppx` is not a length unit')
      expect(second.hash).toBe(first.hash)

      // Editing global.css clears cached blame so round 0 starts fresh with exclude: undefined.
      spyMod.calls.length = 0
      writeFileSync(join(projectRoot, 'global.css'), '@import "@nucss/tailwind";\n/* changed */\n')
      await compileGlobalCssAsync({
        file: 'global.css',
        projectRoot,
        allowedInput: 'global.css',
        tailwind: true,
        tailwindModulePath: spyTwPath,
        silentWarnings: true,
      })
      expect(spyMod.calls.length).toBe(2)
      expect(spyMod.calls[0]!.exclude).toBeUndefined()
    })

    test('the CSS the app wrote that is not CSS stays an error', () => {
      for (const css of [
        '@import "@nucss/tailwind";\n.card { width: 12ppx; }\n',
        // A utility the app wrote: the class is plain, its CSS is the stylesheet's.
        '@import "@nucss/tailwind";\n@utility hairline { border-width: 1ppx; }\n',
        '@import "@nucss/tailwind";\n.card { @apply w-[12ppx]; }\n',
      ]) {
        const projectRoot = makeTempProject(
          { ...files, 'global.css': css, 'src/Screen.tsx': `export const S = () => <View className="hairline card" />\n` },
          { withTailwind: true },
        )
        expect(() => compileGlobalCss(options(projectRoot, []))).toThrow('`ppx` is not a length unit')
      }
    })
  })

  test('border-hairline and its sides compile for iOS and Android without a warning', () => {
    const projectRoot = makeTempProject(
      {
        'global.css': '@import "@nucss/tailwind";\n',
        'src/Row.tsx': `export const Row = () => <View className="border-hairline border-t-hairline border-x-hairline border-dashed" />\n`,
      },
      { withTailwind: true },
    )
    const tw = runTailwindSync({ appRoot: projectRoot, file: join(projectRoot, 'global.css'), css: '@import "@nucss/tailwind";\n', tailwindModulePath: tailwindMetroEntry })
    for (const rule of ['.border-hairline {', '.border-t-hairline {', '.border-x-hairline {']) expect(tw.css).toContain(rule)
    expect(tw.css).toContain('@media (min-resolution: 3dppx)')
    expect(tw.css).not.toContain('.border-b-hairline')
    const warnings: string[] = []
    const out = compileGlobalCss({
      file: 'global.css',
      projectRoot,
      allowedInput: 'global.css',
      tailwind: true,
      tailwindModulePath: tailwindMetroEntry,
      warn: (m) => warnings.push(m),
    })
    expect(out.warnings).toEqual([])
    expect(warnings).toEqual([])
    expect(out.rules).toBeGreaterThanOrEqual(9)
  })

  test('classOfRuleAt finds the class of the Tailwind rule around a position', () => {
    const css = ':root { --a: 1px; }\n.w-\\[12ppx\\] { width: 12ppx; }\n@media (width >= 40rem) { .md\\:p-4 { &:hover { padding: 1rem } } }\n'
    expect(classOfRuleAt(css, css.indexOf('--a'))).toBeUndefined()
    expect(classOfRuleAt(css, css.indexOf('12ppx;'))).toBe('w-[12ppx]')
    expect(classOfRuleAt(css, css.indexOf('padding'))).toBe('md:p-4')
    expect(unescapeCssIdentifier('\\32 xl\\:flex')).toBe('2xl:flex')

    // Comments before @media / @layer or selectors must not fool classOfRuleAt (M8).
    const commentedMedia = '/* .fake-class */ @media (width >= 40rem) { .real\\:w-\\[12ppx\\] { width: 12ppx; } }\n'
    expect(classOfRuleAt(commentedMedia, commentedMedia.indexOf('12ppx;'))).toBe('real:w-[12ppx]')
    const commentedLayer = '/* .fake-layer */ @layer utilities { :root { --bad: 12ppx; } }\n'
    expect(classOfRuleAt(commentedLayer, commentedLayer.indexOf('12ppx;'))).toBeUndefined()

    // Out-of-range, zero, and surrogate code points return U+FFFD instead of throwing RangeError (M8).
    expect(unescapeCssIdentifier('\\110000')).toBe('\ufffd')
    expect(unescapeCssIdentifier('\\0 ')).toBe('\ufffd')
    expect(unescapeCssIdentifier('\\d800')).toBe('\ufffd')
  })

  test('the bootstrap goes right after React Native setup, or first without it', () => {
    const core = '/p/node_modules/react-native/Libraries/Core/InitializeCore.js'
    expect(bootstrapInsertIndex([core, '/p/node_modules/@expo/metro-runtime/build/index.js'], core)).toBe(1)
    expect(bootstrapInsertIndex(['/p/polyfill.js', 'C:\\p\\node_modules\\react-native\\src\\setup-env.js', '/p/x.js'], undefined)).toBe(2)
    expect(bootstrapInsertIndex(['/p/node_modules/@expo/metro-runtime/build/index.js'], core)).toBe(0)
    expect(bootstrapInsertIndex([], undefined)).toBe(0)
  })

  test('withNucss configures sourceExts/assetExts, getModulesRunBeforeMainModule order, and RN 0.88+ vs 0.86–0.87 private interface resolution', () => {
    // RN 0.88+ project
    const dir88 = makeTempProject({}, { rnVersion: '0.88' })
    const resolved88 = resolveRnPrivateInterfacePath(dir88)
    expect(resolved88).toBe(join(dir88, 'node_modules/react-native/react-private-interface.js'))

    const cfg88 = withNucss(
      {
        projectRoot: dir88,
        resolver: {
          sourceExts: ['js', 'ts', 'tsx'],
          assetExts: ['png', 'css'],
        },
        serializer: {
          // What Expo lists: React Native's setup, then its own modules, which load `ReactFabric` (`expo-asset`).
          getModulesRunBeforeMainModule: () => [
            '/app/node_modules/react-native/src/setup-env.js',
            '/app/node_modules/expo/build/winter/index.js',
            '/app/node_modules/@expo/metro-runtime/build/index.js',
          ],
        },
      },
      { watch: false },
    )

    expect(cfg88.resolver?.sourceExts).toContain('css')
    expect(cfg88.resolver?.assetExts).not.toContain('css')

    const beforeMain = cfg88.serializer!.getModulesRunBeforeMainModule!('/app/index.js')
    // The bootstrap runs right after React Native's setup, before the modules that load the renderer.
    expect(beforeMain).toEqual([
      '/app/node_modules/react-native/src/setup-env.js',
      realpathSync(resolve(packageRoot, 'src/bootstrap.ts')),
      '/app/node_modules/expo/build/winter/index.js',
      '/app/node_modules/@expo/metro-runtime/build/index.js',
    ])

    // Empty metroConfig without upstream getModulesRunBeforeMainModule prepends InitializeCore before src/bootstrap.ts.
    const cfgEmpty = withNucss({ projectRoot: dir88 }, { watch: false })
    const beforeMainEmpty = cfgEmpty.serializer!.getModulesRunBeforeMainModule!('/app/index.js')
    expect(beforeMainEmpty).toEqual([
      realpathSync(join(dir88, 'node_modules/react-native/Libraries/Core/InitializeCore.js')),
      realpathSync(resolve(packageRoot, 'src/bootstrap.ts')),
    ])

    // resolveRequest redirects privateInterfaceTarget.ts from @nucss/rn-shared/src/runtime.ts...
    const sharedRuntimePath = resolve(packageRoot, '../rn-shared/src/runtime.ts')
    const redirected88 = cfg88.resolver!.resolveRequest!(
      {
        originModulePath: sharedRuntimePath,
        resolveRequest: () => ({ type: 'empty' }),
      },
      './privateInterfaceTarget.ts',
      'ios',
    )
    expect(redirected88).toEqual({ type: 'sourceFile', filePath: resolved88 })

    // ...and MUST NOT intercept public `./privateInterface.ts` imports from `src/index.ts`.
    const fallbackSentinel = { type: 'sourceFile' as const, filePath: '/kept-public-privateInterface.ts' }
    const keptPublic = cfg88.resolver!.resolveRequest!(
      {
        originModulePath: resolve(packageRoot, '../rn-shared/src/index.ts'),
        resolveRequest: () => fallbackSentinel,
      },
      './privateInterface.ts',
      'ios',
    )
    expect(keptPublic).toEqual(fallbackSentinel)

    // RN 0.86–0.87 project
    const dir86 = makeTempProject({}, { rnVersion: '0.86' })
    const resolved86 = resolveRnPrivateInterfacePath(dir86)
    expect(resolved86).toBe(
      join(dir86, 'node_modules/react-native/Libraries/ReactPrivate/ReactNativePrivateInterface.js'),
    )

    const cfg86 = withNucss({ projectRoot: dir86 }, { watch: false })
    const redirected86 = cfg86.resolver!.resolveRequest!(
      {
        originModulePath: sharedRuntimePath,
        resolveRequest: () => ({ type: 'empty' }),
      },
      './privateInterfaceTarget',
      'android',
    )
    expect(redirected86).toEqual({ type: 'sourceFile', filePath: resolved86 })

    // Missing react-native private interface gives clear diagnostic
    const dirMissing = makeTempProject({}, { rnVersion: 'none' })
    expect(() => resolveRnPrivateInterfacePath(dirMissing)).toThrow(/React Native >=0\.86\.3 <0\.89\.0/)
  })

  test('Hot CSS reload watcher deduplicates unchanged stylesheet hashes and updates on CSS/class changes', async () => {
    const projectRoot = makeTempProject(
      {
        'global.css': '@import "@nucss/tailwind";\n',
        'src/App.tsx': `export const App = () => <View className="flex p-4" />\n`,
      },
      { withTailwind: true },
    )

    const watcher = createGlobalCssWatcher({
      projectRoot,
      input: 'global.css',
      tailwind: true,
      tailwindModulePath: tailwindMetroEntry,
      silentWarnings: true,
    })

    const first = await watcher.rebuild()
    expect(first.updated).toBe(true)
    const mtime1 = statSync(watcher.cacheFile).mtimeMs
    const content1 = readFileSync(watcher.cacheFile, 'utf8')
    expect(content1).toContain('registerEncodedStyles(')
    expect(content1).toContain('module.hot.accept()')

    // Editing JS logic without changing CSS classes keeps identical hash -> no rewrite!
    await Bun.sleep(25)
    writeFileSync(
      join(projectRoot, 'src/App.tsx'),
      `const x = 1 + 2;\nexport const App = () => <View className="flex p-4" />\n`,
    )
    const unchanged = await watcher.rebuild()
    expect(unchanged.updated).toBe(false)
    expect(unchanged.result!.hash).toBe(first.result!.hash)
    expect(statSync(watcher.cacheFile).mtimeMs).toBe(mtime1)

    // Adding a new utility class updates the compiled stylesheet hash and writes the cache file!
    await Bun.sleep(25)
    writeFileSync(
      join(projectRoot, 'src/App.tsx'),
      `export const App = () => <View className="flex p-4 bg-emerald-500" />\n`,
    )
    const updated = await watcher.rebuild()
    expect(updated.updated).toBe(true)
    expect(updated.result!.hash).not.toBe(first.result!.hash)
    const content2 = readFileSync(watcher.cacheFile, 'utf8')
    expect(content2).not.toBe(content1)

    watcher.close()
  })

  test('babelTransformerPath transforms .css and passes non-.css through to upstream transformer', () => {
    const projectRoot = makeTempProject({
      'global.css': '.card { display: flex; opacity: 0.8; }\n',
      'mockUpstream.cjs': `module.exports = { transform: (args) => ({ transformedByUpstream: true, filename: args.filename, src: args.src }), getCacheKey: () => 'mock-v1' };\n`,
    })

    process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
      projectRoot,
      upstreamTransformerPath: join(projectRoot, 'mockUpstream.cjs'),
      input: join(projectRoot, 'global.css'),
      tailwind: false,
    })

    const jsRes = transform({
      filename: 'App.tsx',
      src: 'export const x = 1;',
      options: { projectRoot, dev: false },
    }) as { transformedByUpstream: boolean; src: string }
    expect(jsRes.transformedByUpstream).toBe(true)
    expect(jsRes.src).toBe('export const x = 1;')

    const cssRes = transform({
      filename: 'global.css',
      src: '.card { display: flex; opacity: 0.8; }\n',
      options: { projectRoot, dev: false },
    }) as { transformedByUpstream: boolean; src: string }
    expect(cssRes.transformedByUpstream).toBe(true)
    expect(cssRes.src).toContain('registerEncodedStyles(')
    expect(cssRes.src).toContain('module.hot.accept()')
  })

  test('babelTransformerPath passes standard CSS (and Tailwind CSS) to upstream on platform: web without registerEncodedStyles', () => {
    const projectRoot = makeTempProject(
      {
        'global.css': '@import "@nucss/tailwind";\n.web-grid { display: grid; grid-template-columns: 1fr 1fr; }\n',
        'plain.css': '.hero { display: grid; mask-image: linear-gradient(black, transparent); }\n',
        'src/Screen.tsx': `export const Screen = () => <View className="p-4 bg-red-500" />\n`,
        'mockUpstream.cjs': `module.exports = { transform: (args) => ({ transformedByUpstream: true, filename: args.filename, platform: args.options.platform, src: args.src }), getCacheKey: () => 'web-mock-v1' };\n`,
      },
      { withTailwind: true },
    )
    const cacheFile = join(projectRoot, 'node_modules/.cache/nucss/global.sheet.js')

    process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
      projectRoot,
      upstreamTransformerPath: join(projectRoot, 'mockUpstream.cjs'),
      input: join(projectRoot, 'global.css'),
      tailwind: true,
      tailwindModulePath: tailwindMetroEntry,
      cacheFile,
    })

    // Tailwind + web-only CSS on platform: 'web' produces real CSS for Metro Web (no registerEncodedStyles, no RN-Lite stripping, no cacheFile redirect).
    const twWebRes = transform({
      filename: 'global.css',
      src: '@import "@nucss/tailwind";\n.web-grid { display: grid; grid-template-columns: 1fr 1fr; }\n',
      options: { projectRoot, dev: true, platform: 'web' },
    }) as { transformedByUpstream: boolean; platform: string; src: string }
    expect(twWebRes.transformedByUpstream).toBe(true)
    expect(twWebRes.platform).toBe('web')
    expect(twWebRes.src).not.toContain('registerEncodedStyles')
    expect(twWebRes.src).not.toContain('global.sheet.js')
    expect(twWebRes.src).toContain('display: grid')
    expect(twWebRes.src).toContain('.p-4')
    expect(twWebRes.src).toContain('.bg-red-500')

    // Plain CSS on platform: 'web' (even a second CSS file) passes straight through untouched.
    const plainWebRes = transform({
      filename: 'plain.css',
      src: '.hero { display: grid; mask-image: linear-gradient(black, transparent); }\n',
      options: { projectRoot, dev: false, platform: 'web' },
    }) as { transformedByUpstream: boolean; src: string }
    expect(plainWebRes.transformedByUpstream).toBe(true)
    expect(plainWebRes.src).not.toContain('registerEncodedStyles')
    expect(plainWebRes.src).toContain('display: grid')
    expect(plainWebRes.src).toContain('mask-image')
  })

  test('Node.js loads metro/index.js directly and from physical node_modules/ (require + import + transformer + tailwindWorker)', () => {
    const projectRoot = makeTempProject(
      {
        'global.css': '@import "@nucss/tailwind";\n',
        'src/Box.tsx': `export const Box = () => <View className="flex p-3" />\n`,
        'mockUpstream.cjs': `module.exports = { transform: (args) => ({ ok: true, src: args.src }), getCacheKey: () => 'u1' };\n`,
      },
      { withTailwind: true },
    )

    // Direct load from repo tree.
    const metroIndex = resolve(packageRoot, 'metro/index.js')
    const script = `
      const metro = require(${JSON.stringify(metroIndex)});
      const out = metro.compileGlobalCss({
        file: 'global.css',
        projectRoot: ${JSON.stringify(projectRoot)},
        tailwind: true,
        tailwindModulePath: ${JSON.stringify(tailwindMetroEntry)},
      });
      Promise.resolve(metro.shutdownTailwindWorker()).then(() => {
        console.log(JSON.stringify({ rules: out.rules, hasRegister: out.code.includes('registerEncodedStyles') }));
      });
    `
    const run = spawnSync('node', ['-e', script], { encoding: 'utf8' })
    expect(run.status, run.stderr).toBe(0)
    const parsed = JSON.parse(run.stdout.trim()) as { rules: number; hasRegister: boolean }
    expect(parsed.rules).toBeGreaterThan(1)
    expect(parsed.hasRegister).toBe(true)

    // Physical copy inside node_modules/ (no symlinks for @nucss/*) proves stock Node.js >=22.18
    // loads @nucss/rn-lite/metro, babelTransformerPath (transformer.js), tailwindWorker.js, and
    // @nucss/tailwind/metro with zero ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING.
    const nmProject = makeTempProject({
      'global.css': '@import "@nucss/tailwind";\n',
      'src/App.tsx': `export const App = () => <View className="flex p-4 gap-2 dark:bg-zinc-900" />\n`,
      'mockUpstream.cjs': `module.exports = { transform: (args) => ({ ok: true, src: args.src }), getCacheKey: () => 'nm-u1' };\n`,
    })
    const sharedRoot = resolve(packageRoot, '../rn-shared')
    const sharedPkgDir = join(nmProject, 'node_modules/@nucss/rn-shared')
    mkdirSync(join(sharedPkgDir, 'metro'), { recursive: true })
    mkdirSync(join(sharedPkgDir, 'src'), { recursive: true })
    cpSync(resolve(sharedRoot, 'package.json'), join(sharedPkgDir, 'package.json'))
    for (const f of ['index.js', 'compiler.js', 'serializer.js', 'transformer.js', 'metroWorker.js', 'tailwindWorker.js', 'diagnostics.js', 'fonts.js', 'webPlatform.js', 'nuc_css.wasm']) {
      cpSync(resolve(sharedRoot, 'metro', f), join(sharedPkgDir, 'metro', f))
    }
    cpSync(resolve(sharedRoot, 'src/privateInterfaceTarget.ts'), join(sharedPkgDir, 'src/privateInterfaceTarget.ts'))

    const rnPkgDir = join(nmProject, 'node_modules/@nucss/rn-lite')
    mkdirSync(join(rnPkgDir, 'metro'), { recursive: true })
    mkdirSync(join(rnPkgDir, 'src'), { recursive: true })
    mkdirSync(join(rnPkgDir, 'web'), { recursive: true })
    cpSync(resolve(packageRoot, 'package.json'), join(rnPkgDir, 'package.json'))
    for (const f of ['index.js', 'transformer.js', 'metroWorker.js']) {
      cpSync(resolve(packageRoot, 'metro', f), join(rnPkgDir, 'metro', f))
    }
    cpSync(resolve(packageRoot, 'src/bootstrap.ts'), join(rnPkgDir, 'src/bootstrap.ts'))
    cpSync(resolve(packageRoot, 'jsx-runtime.ts'), join(rnPkgDir, 'jsx-runtime.ts'))
    cpSync(resolve(packageRoot, 'jsx-dev-runtime.ts'), join(rnPkgDir, 'jsx-dev-runtime.ts'))
    cpSync(resolve(packageRoot, 'web/jsx-runtime.js'), join(rnPkgDir, 'web/jsx-runtime.js'))
    cpSync(resolve(packageRoot, 'web/jsx-dev-runtime.js'), join(rnPkgDir, 'web/jsx-dev-runtime.js'))

    const twPkgDir = join(nmProject, 'node_modules/@nucss/tailwind')
    mkdirSync(twPkgDir, { recursive: true })
    for (const f of ['package.json', 'index.css', 'base.css', 'variants.css', 'roles.css', 'hairline.css', 'safe-area.css', 'react-native-web.css', 'core.mjs', 'metro.js']) {
      cpSync(resolve(tailwindPkgRoot, f), join(twPkgDir, f))
    }
    mkdirSync(join(nmProject, 'node_modules/@tailwindcss'), { recursive: true })
    symlinkSync(resolve(tailwindPkgRoot, 'node_modules/@tailwindcss/node'), join(nmProject, 'node_modules/@tailwindcss/node'))
    symlinkSync(resolve(tailwindPkgRoot, 'node_modules/@tailwindcss/oxide'), join(nmProject, 'node_modules/@tailwindcss/oxide'))
    symlinkSync(tailwindCssPkg, join(nmProject, 'node_modules/tailwindcss'))

    const nmScript = `
      const metro = require('@nucss/rn-lite/metro');
      const tw = require('@nucss/tailwind/metro');
      const run = async () => {
        const metroEsm = await import('@nucss/rn-lite/metro');
        const twEsm = await import('@nucss/tailwind/metro');
        const cfg = metro.withNucss({
          projectRoot: ${JSON.stringify(nmProject)},
          transformer: { babelTransformerPath: ${JSON.stringify(join(nmProject, 'mockUpstream.cjs'))} },
          serializer: {
            customSerializer: (_ep, _pre, graph) => {
              const sheetMod = graph.dependencies.get(sheetFile);
              return sheetMod.output[0].data.code;
            },
          },
        }, { input: './global.css', watch: false });
        const sheetFile = require('node:path').resolve(${JSON.stringify(nmProject)}, 'node_modules/.cache/nucss/global.sheet.js');
        const transformer = require(cfg.transformer.babelTransformerPath);
        const transformed = transformer.transform({
          filename: 'global.css',
          src: '@import "@nucss/tailwind";\\n',
          options: { projectRoot: ${JSON.stringify(nmProject)}, dev: false },
        });
        const entryFile = require('node:path').resolve(${JSON.stringify(nmProject)}, 'index.js');
        const globalCssFile = require('node:path').resolve(${JSON.stringify(nmProject)}, 'global.css');
        const sheetSrc = require('node:fs').readFileSync(sheetFile, 'utf8');
        const graph = {
          entryPoints: new Set([entryFile]),
          transformOptions: { platform: 'ios', dev: false },
          dependencies: new Map([
            [entryFile, { path: entryFile, dependencies: new Map([['g', { absolutePath: globalCssFile, data: { data: { asyncType: null } } }]]), output: [{ type: 'js/module', data: { code: '', lineCount: 1 } }] }],
            [globalCssFile, { path: globalCssFile, dependencies: new Map([['s', { absolutePath: sheetFile, data: { data: { asyncType: null } } }]]), output: [{ type: 'js/module', data: { code: transformed.src, lineCount: 1 } }] }],
            [sheetFile, { path: sheetFile, dependencies: new Map(), output: [{ type: 'js/module', data: { code: sheetSrc, lineCount: 6 } }] }],
          ]),
        };
        const jsxResolved = cfg.resolver.resolveRequest(
          { originModulePath: require('node:path').resolve(${JSON.stringify(nmProject)}, 'src/App.tsx'), resolveRequest: () => ({ type: 'empty' }) },
          'react/jsx-runtime',
          'ios',
        );
        const serializedCode = await cfg.serializer.customSerializer(entryFile, [], graph, {});
        const cacheKey = transformer.getCacheKey();
        await metro.shutdownTailwindWorker();
        console.log(JSON.stringify({
          metroSame: metro.withNucss === metroEsm.withNucss,
          twSame: tw.createMetroTailwind === twEsm.createMetroTailwind,
          isJsTransformer: cfg.transformer.babelTransformerPath.endsWith('transformer.js'),
          jsxRedirectOk: jsxResolved.type === 'sourceFile' && jsxResolved.filePath.endsWith('jsx-runtime.ts'),
          transformedOk: transformed.ok === true && transformed.src.includes('global.sheet.js') && serializedCode.includes('registerEncodedStyles(') && !serializedCode.includes(metro.SHEET_PLACEHOLDER),
          hasCacheKey: typeof cacheKey === 'string' && cacheKey.length === 64,
        }));
      };
      run().catch((err) => { console.error(err); process.exit(1); });
    `
    const nmRun = spawnSync('node', ['-e', nmScript], { cwd: nmProject, encoding: 'utf8' })
    expect(nmRun.status, nmRun.stderr).toBe(0)
    expect(JSON.parse(nmRun.stdout.trim())).toEqual({
      metroSame: true,
      twSame: true,
      isJsTransformer: true,
      jsxRedirectOk: true,
      transformedOk: true,
      hasCacheKey: true,
    })
  })

  test('compileGlobalCssAsync supports custom async preprocess hook', async () => {
    const projectRoot = makeTempProject({
      'global.css': '.placeholder { color: red; }\n',
    })

    const out = await compileGlobalCssAsync({
      file: 'global.css',
      projectRoot,
      preprocess: async () => ({
        css: '.injected { display: flex; opacity: 0.5; }\n',
        dependencies: [join(projectRoot, 'virtual.dep')],
      }),
    })
    expect(out.rules).toBe(1)
    expect(out.dependencies).toContain(join(projectRoot, 'virtual.dep'))
  })

  test('Node.js imports packages/rn-lite/src/index.ts without ERR_MODULE_NOT_FOUND for react-native (B2)', () => {
    const indexPath = resolve(packageRoot, 'src/index.ts')
    const run = spawnSync(
      'node',
      ['-e', `import(${JSON.stringify(indexPath)}).then(m => console.log(JSON.stringify(Object.keys(m).sort())))`],
      { encoding: 'utf8' },
    )
    expect(run.status).toBe(0)
    const keys = JSON.parse(run.stdout.trim()) as string[]
    expect(keys).toContain('transformNucProps')
    expect(keys).toContain('resolveRnPrivateInterface')
    expect(keys).toContain('RN_PRIVATE_INTERFACE_PATHS')
  })

  test('transformer.ts compiles cacheFile synchronously on cold start with relative import and withNucss closes previous watcher (B4)', async () => {
    const projectRoot = makeTempProject({
      'global.css': '.cold { display: flex; opacity: 0.75; }\n',
      'mockUpstream.cjs': `module.exports = { transform: (args) => ({ filename: args.filename, src: args.src }), getCacheKey: () => 'cold-v1' };\n`,
    })
    const cacheFile = join(projectRoot, 'node_modules/.cache/nucss/global.sheet.js')

    process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
      projectRoot,
      upstreamTransformerPath: join(projectRoot, 'mockUpstream.cjs'),
      input: join(projectRoot, 'global.css'),
      tailwind: false,
      cacheFile,
    })

    // Cold start: cacheFile does NOT exist yet.
    expect(() => statSync(cacheFile)).toThrow()
    const transformed = transform({
      filename: 'global.css',
      src: '.cold { display: flex; opacity: 0.75; }\n',
      options: { projectRoot, dev: true },
    }) as { src: string }

    // Forwarder creates the placeholder sheet file and returns a relative import specifier.
    expect(statSync(cacheFile).isFile()).toBe(true)
    expect(readFileSync(cacheFile, 'utf8')).toContain(SHEET_PLACEHOLDER)
    expect(transformed.src).toBe('import "./node_modules/.cache/nucss/global.sheet.js";\n')

    // Repeated withNucss() calls close the previous watcher and do not pollute watchFolders.
    const cfg1 = withNucss({ projectRoot }, { input: 'global.css', tailwind: false, watch: true })
    expect('watchFolders' in cfg1).toBe(false)
    const w1 = getActiveGlobalCssWatcher(cacheFile)
    expect(w1).toBeDefined()
    expect(w1!.closed).toBe(false)

    withNucss({ projectRoot }, { input: 'global.css', tailwind: false, watch: true })
    const w2 = getActiveGlobalCssWatcher(cacheFile)
    expect(w2).toBeDefined()
    expect(w2).not.toBe(w1)
    expect(w1!.closed).toBe(true)
    expect(w2!.closed).toBe(false)
    closeGlobalCssWatchers()
    expect(w2!.closed).toBe(true)
  })

  test('createGlobalCssWatcher caches createMetroTailwind instance across rebuilds (B4)', async () => {
    const projectRoot = makeTempProject({
      'global.css': '@import "@nucss/tailwind";\n',
      'mockTw.mjs': [
        'let factoryCalls = 0;',
        'let callCount = 0;',
        'export function getFactoryCalls() { return factoryCalls; }',
        'export function createMetroTailwind() {',
        '  factoryCalls += 1;',
        '  return async () => {',
        '    callCount += 1;',
        '    return { css: callCount === 1 ? ".a { display: flex; }\\n" : ".a { display: flex; opacity: 0.5; }\\n", dependencies: [] };',
        '  };',
        '}',
      ].join('\n'),
    })
    const mockTwPath = join(projectRoot, 'mockTw.mjs')
    const watcher = createGlobalCssWatcher({
      projectRoot,
      input: 'global.css',
      tailwind: true,
      tailwindModulePath: mockTwPath,
      checkTailwindVersions: false,
    })

    await watcher.rebuild()
    writeFileSync(join(projectRoot, 'global.css'), '@import "@nucss/tailwind";\n/* edited */\n')
    await watcher.rebuild()
    watcher.close()

    const mod = (await import(mockTwPath)) as { getFactoryCalls: () => number }
    expect(mod.getFactoryCalls()).toBe(1)
  })

  test('transformer accepts multiple app CSS files and getCacheKey tracks sheetFile and silentWarnings (M4)', () => {
    const projectRoot = makeTempProject({
      'first.css': '.first { display: flex; }\n',
      'second.css': '.second { opacity: 0.5; }\n',
      'mockUpstream.cjs': `module.exports = { transform: (args) => ({ src: args.src }), getCacheKey: () => 'k1' };\n`,
    })

    process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
      projectRoot,
      upstreamTransformerPath: join(projectRoot, 'mockUpstream.cjs'),
      tailwind: false,
    })

    // Multiple app CSS files are both accepted cleanly.
    const first = transform({
      filename: 'first.css',
      src: '.first { display: flex; }\n',
      options: { projectRoot, dev: false },
    }) as { src: string }
    expect(first.src).toContain('registerEncodedStyles(')

    const second = transform({
      filename: 'second.css',
      src: '.second { opacity: 0.5; }\n',
      options: { projectRoot, dev: false },
    }) as { src: string }
    expect(second.src).toContain('registerEncodedStyles(')

    // getCacheKey changes when sheetFile/cacheFile or silentWarnings change.
    const keyBase = getCacheKey()
    process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
      projectRoot,
      upstreamTransformerPath: join(projectRoot, 'mockUpstream.cjs'),
      tailwind: false,
      sheetFile: join(projectRoot, 'node_modules/.cache/nucss/global.sheet.js'),
    })
    const keyWithCache = getCacheKey()
    expect(keyWithCache).not.toBe(keyBase)

    process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
      projectRoot,
      upstreamTransformerPath: join(projectRoot, 'mockUpstream.cjs'),
      tailwind: false,
      sheetFile: join(projectRoot, 'node_modules/.cache/nucss/global.sheet.js'),
      silentWarnings: true,
    })
    const keySilent = getCacheKey()
    expect(keySilent).not.toBe(keyWithCache)
  })

  test('tailwindWorker terminates timed-out worker, recovers on next call, and package.json requires Node >=22.18.0 (M3)', () => {
    const pkgJson = JSON.parse(readFileSync(resolve(packageRoot, 'package.json'), 'utf8')) as {
      engines?: { node?: string }
    }
    expect(pkgJson.engines?.node).toBe('>=22.18.0')

    const projectRoot = makeTempProject({
      'global.css': '.ok { display: flex; }\n',
      'hang.flag': '1',
      'slowTw.mjs': [
        'import { existsSync } from "node:fs";',
        'import { join } from "node:path";',
        'export function createMetroTailwind(appRoot) {',
        '  return async ({ css }) => {',
        '    if (existsSync(join(appRoot, "hang.flag"))) {',
        '      await new Promise((r) => setTimeout(r, 500));',
        '    }',
        '    return { css, dependencies: [] };',
        '  };',
        '}',
      ].join('\n'),
    })
    const slowTwPath = join(projectRoot, 'slowTw.mjs')

    expect(() =>
      runTailwindSync(
        {
          appRoot: projectRoot,
          file: join(projectRoot, 'global.css'),
          css: '.ok { display: flex; }\n',
          tailwindModulePath: slowTwPath,
          checkVersions: false,
        },
        40,
      ),
    ).toThrow(/timed out/)

    // Removing the hang flag and retrying spawns a fresh worker and succeeds.
    rmSync(join(projectRoot, 'hang.flag'))
    const recovered = runTailwindSync(
      {
        appRoot: projectRoot,
        file: join(projectRoot, 'global.css'),
        css: '.ok { display: flex; }\n',
        tailwindModulePath: slowTwPath,
        checkVersions: false,
      },
      5_000,
    )
    expect(recovered.css).toBe('.ok { display: flex; }\n')
  })

  test('withNucss wraps top-level transformerPath (Expo Metro) via metroWorker.js for native and web CSS (N1)', async () => {
    const projectRoot = makeTempProject(
      {
        'src/global.css': '@import "@nucss/tailwind";\n.hero { background-color: #0a84ff; }\n.web-grid { display: grid; }\n',
        'src/App.tsx': `export const App = () => <View className="hero p-4 bg-red-500" />\n`,
        'mockExpoWorker.cjs': [
          'module.exports = {',
          '  async transform(config, root, filename, data, options) {',
          '    const text = Buffer.isBuffer(data) ? data.toString("utf8") : String(data);',
          '    // Simulate Expo transform-worker: stub out native .css if it ever reaches upstream as .css!',
          '    if (options.type !== "asset" && filename.endsWith(".css") && options.platform !== "web") {',
          '      return { filename, text: "", stubbedByExpo: true };',
          '    }',
          '    if (options.type !== "asset" && filename.endsWith(".css") && options.platform === "web") {',
          '      return { filename, text, output: [{ type: "js/module", data: { css: { code: text, skipCache: false } } }] };',
          '    }',
          '    return { filename, text, stubbedByExpo: false };',
          '  },',
          '  getCacheKey() { return "mock-expo-worker-v1"; },',
          '};',
        ].join('\n'),
      },
      { withTailwind: true },
    )
    const mockWorkerPath = join(projectRoot, 'mockExpoWorker.cjs')
    const cfg = withNucss(
      {
        projectRoot,
        transformerPath: mockWorkerPath,
        transformer: {
          babelTransformerPath: '/expo/babel-transformer.js',
        },
      },
      {
        input: './src/global.css',
        tailwind: true,
        tailwindModulePath: tailwindMetroEntry,
        silentWarnings: true,
        watch: false,
      },
    )

    // Expo transformerPath is wrapped by metroWorker.js; babelTransformerPath is preserved untouched.
    expect(cfg.transformerPath?.endsWith('metroWorker.js')).toBe(true)
    expect(cfg.transformer.babelTransformerPath).toBe('/expo/babel-transformer.js')
    expect(typeof (cfg.transformer as Record<string, unknown>)._nucssCacheKey).toBe('string')

    const cssBuf = Buffer.from(readFileSync(join(projectRoot, 'src/global.css'), 'utf8'), 'utf8')

    // Native (iOS): transforms CSS BEFORE Expo worker into a forwarder to global.sheet.js and
    // passes `${filename}.js` so Expo does not stub it.
    const iosRes = (await workerTransform(
      {},
      projectRoot,
      'src/global.css',
      cssBuf,
      { dev: false, platform: 'ios', type: 'module' },
    )) as { filename: string; text: string; stubbedByExpo: boolean }
    expect(iosRes.stubbedByExpo).toBe(false)
    expect(iosRes.filename).toBe('src/global.css.js')
    expect(iosRes.text).toBe('import "../node_modules/.cache/nucss/global.sheet.js";\n')

    // Serializer compiles the stylesheet and injects real base64 into the sheet module.
    const sheetFile = join(projectRoot, 'node_modules/.cache/nucss/global.sheet.js')
    const entryFile = join(projectRoot, 'index.js')
    const globalCssFile = join(projectRoot, 'src/global.css')
    let serializedSheetCode = ''
    const serializedCfg = withNucss(
      {
        projectRoot,
        transformerPath: mockWorkerPath,
        serializer: {
          customSerializer: (_ep, _pre, graph) => {
            serializedSheetCode = graph.dependencies.get(sheetFile)!.output[0]!.data.code!
            return serializedSheetCode
          },
        },
      },
      {
        input: './src/global.css',
        tailwind: true,
        tailwindModulePath: tailwindMetroEntry,
        silentWarnings: true,
        watch: false,
      },
    )
    await serializedCfg.serializer.customSerializer(
      entryFile,
      [],
      {
        entryPoints: new Set([entryFile]),
        transformOptions: { platform: 'ios', dev: false },
        dependencies: new Map([
          [entryFile, { path: entryFile, dependencies: new Map([['g', { absolutePath: globalCssFile, data: { data: { asyncType: null } } }]]), output: [{ type: 'js/module', data: { code: '', lineCount: 1 } }] }],
          [globalCssFile, { path: globalCssFile, dependencies: new Map([['s', { absolutePath: sheetFile, data: { data: { asyncType: null } } }]]), output: [{ type: 'js/module', data: { code: iosRes.text, lineCount: 1 } }] }],
          [sheetFile, { path: sheetFile, dependencies: new Map(), output: [{ type: 'js/module', data: { code: readFileSync(sheetFile, 'utf8'), lineCount: 6 } }] }],
        ]),
      },
      {},
    )
    expect(serializedSheetCode).toContain('registerEncodedStyles(')
    expect(serializedSheetCode).toContain(`import '@nucss/rn-lite/bootstrap';`)
    expect(serializedSheetCode).not.toContain(SHEET_PLACEHOLDER)

    // Web: runs Tailwind and forwards standard CSS Buffer to Expo worker with original `.css` filename.
    const webRes = (await workerTransform(
      {},
      projectRoot,
      'src/global.css',
      cssBuf,
      { dev: false, platform: 'web', type: 'module' },
    )) as { filename: string; text: string; output: Array<{ data: { css: { code: string; skipCache: boolean } } }> }
    expect(webRes.filename).toBe('src/global.css')
    expect(webRes.text).not.toContain('registerEncodedStyles')
    expect(webRes.text).toContain('.p-4')
    expect(webRes.text).toContain('.bg-red-500')
    expect(webRes.text).toContain('display: grid')
    expect(webRes.output[0]!.data.css.skipCache).toBe(true)

    // Non-CSS and asset files pass through untouched.
    const jsRes = (await workerTransform(
      {},
      projectRoot,
      'src/App.tsx',
      Buffer.from('export const x = 1;', 'utf8'),
      { dev: false, platform: 'ios', type: 'module' },
    )) as { filename: string; text: string }
    expect(jsRes.filename).toBe('src/App.tsx')
    expect(jsRes.text).toBe('export const x = 1;')

    const key = getWorkerCacheKey({})
    expect(typeof key).toBe('string')
    expect(key.length).toBe(64)
  })

  test('withNucss wraps cacheStores to skip caching direct native production CSS modules (R3-2)', async () => {
    const projectRoot = makeTempProject({
      'src/global.css': '.prod { display: flex; padding: 8px; }\n',
      'mockExpoWorker.cjs': [
        'module.exports = {',
        '  async transform(_config, _root, filename, data) {',
        '    return { filename, output: [{ type: "js/module", data: { code: data.toString("utf8") } }] };',
        '  },',
        '  getCacheKey() { return "mock-expo-cache-v1"; },',
        '};',
      ].join('\n'),
    })
    const stored = new Map<string, unknown>()
    const fakeStore = {
      get: (k: string) => stored.get(k),
      set: (k: string, v: unknown) => {
        stored.set(k, v)
      },
    }
    const cfg = withNucss(
      {
        projectRoot,
        transformerPath: join(projectRoot, 'mockExpoWorker.cjs'),
        cacheStores: [fakeStore],
      },
      { input: './src/global.css', tailwind: false, watch: false },
    ) as unknown as { cacheStores: Array<{ get: (k: string) => unknown; set: (k: string, v: unknown) => void }> }

    const cssBuf = Buffer.from(readFileSync(join(projectRoot, 'src/global.css'), 'utf8'), 'utf8')
    // Under `withNucss()`, `.css` transforms to a deterministic forwarder module -> safe to cache.
    const forwarderRes = (await workerTransform(
      {},
      projectRoot,
      'src/global.css',
      cssBuf,
      { dev: false, platform: 'ios', type: 'module' },
    )) as { output: Array<{ data: { __nucssNoCache?: boolean } }> }
    expect(forwarderRes.output[0]!.data.__nucssNoCache).toBeUndefined()
    cfg.cacheStores[0]!.set('forwarder-key', forwarderRes)
    expect(stored.get('forwarder-key')).toBe(forwarderRes)

    // Standalone direct native CSS compile (without sheetFile) sets `__nucssNoCache` and is skipped.
    process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
      projectRoot,
      upstreamMetroWorkerPath: join(projectRoot, 'mockExpoWorker.cjs'),
      tailwind: false,
    })
    const directRes = (await workerTransform(
      {},
      projectRoot,
      'src/global.css',
      cssBuf,
      { dev: false, platform: 'ios', type: 'module' },
    )) as { output: Array<{ data: { __nucssNoCache?: boolean } }> }
    expect(directRes.output[0]!.data.__nucssNoCache).toBe(true)
    cfg.cacheStores[0]!.set('css-key', directRes)
    expect(stored.has('css-key')).toBe(false)

    const jsRes = { output: [{ type: 'js/module', data: { code: 'export const ok = 1;' } }] }
    cfg.cacheStores[0]!.set('js-key', jsRes)
    expect(stored.get('js-key')).toBe(jsRes)
  })
})

describe('CSS that styles DOM elements on native (dependency stylesheets and CSS modules)', () => {
  test('is bundled as an empty module with one warning, and never counts as the global stylesheet', () => {
    const projectRoot = makeTempProject({
      'src/global.css': '.card { opacity: 0.5; }\n',
      'node_modules/@expo/log-box/build/overlay/Overlay.module.css': '.overlay { color: red; }\n',
      'node_modules/some-lib/styles.css': '.lib { color: red; }\n',
      'src/dom/Panel.module.css': '.panel { color: red; }\n',
      'mockUpstream.cjs': `module.exports = { transform: (args) => ({ src: args.src }), getCacheKey: () => 'k1' };\n`,
    })
    const warnings: string[] = []
    const originalWarn = console.warn
    console.warn = (msg: string) => warnings.push(msg)
    try {
      process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
        projectRoot,
        upstreamTransformerPath: join(projectRoot, 'mockUpstream.cjs'),
        input: 'src/global.css',
        tailwind: false,
        silentWarnings: false,
      })
      const run = (filename: string, platform = 'ios') =>
        transform({
          filename,
          src: readFileSync(join(projectRoot, filename), 'utf8'),
          options: { projectRoot, dev: false, platform },
        }) as { src: string }

      const logBox = 'node_modules/@expo/log-box/build/overlay/Overlay.module.css'
      expect(run(logBox).src).toBe('module.exports = { unstable_styles: {} };\n')
      expect(run(logBox, 'android').src).toBe('module.exports = { unstable_styles: {} };\n')
      expect(run('node_modules/some-lib/styles.css').src).toBe('\n')
      expect(run('src/dom/Panel.module.css').src).toBe('module.exports = { unstable_styles: {} };\n')
      // One warning per file, however often it is transformed.
      expect(warnings.length).toBe(3)
      expect(warnings[0]).toContain('Overlay.module.css is foreign CSS')

      // App CSS files (including a second component stylesheet) both compile cleanly.
      expect(run('src/global.css').src).toContain('registerEncodedStyles(')
      writeFileSync(join(projectRoot, 'src/other.css'), '.other { opacity: 1; }\n')
      expect(run('src/other.css').src).toContain('registerEncodedStyles(')

      // Without a configured input, dependency CSS still stays foreign while app CSS compiles.
      resetLockedGlobalCssInput()
      process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
        projectRoot,
        upstreamTransformerPath: join(projectRoot, 'mockUpstream.cjs'),
        tailwind: false,
        silentWarnings: true,
      })
      expect(run(logBox).src).toBe('module.exports = { unstable_styles: {} };\n')
      expect(run('src/global.css').src).toContain('registerEncodedStyles(')
    } finally {
      console.warn = originalWarn
      resetForeignCssWarnings()
    }
  })
})

describe('native Tailwind diagnostics', () => {
  const compiler = [compileStylesheets, compileStylesheetsAsync]
  const entry = '@import "@nucss/tailwind";\n'

  test('authored and imported CSS point to original sources', async () => {
    const rule = '.🐈 {display:block;}'
    const css = entry + '@import "./kit/card.css";\r\n@layer base { button { color: red } }\r\n' +
      rule + '\r\n@utility my-display { display: block; }'
    const projectRoot = makeTempProject({
      'global.css': css,
      'kit/card.css': '/* café */\n\n' + rule,
      'other.css': entry + '\n\n\n\n' + rule,
      'App.tsx': '<View className="my-display" />',
    }, { withTailwind: true })
    for (const compile of compiler) {
      resetShownWarnings()
      const printed: string[] = []
      const options = { projectRoot, files: ['global.css', 'other.css'], warn: (m: string) => printed.push(m) }
      const result = await compile(options)
      const displays = result.warnings.filter(w => w.message.includes('display: block'))
      for (const [file, line, column] of [
        ['global.css', 4, 13], ['global.css', 5, 32], ['kit/card.css', 3, 13], ['other.css', 6, 13],
      ] as const) {
        const warning = displays.find(w => w.file === file && w.line === line)!
        expect(warning).toMatchObject({ file, line, column, len: 5 })
        expect(warning.text).toContain(`${file}:${line}:${column}: warning:`)
        expect(warning.text).toContain(line === 5 ? '@utility my-display' : rule)
        expect(readFileSync(join(projectRoot, file)).subarray(warning.offset, warning.offset + 5).toString()).toBe('block')
      }
      expect(printed.join('\n')).toContain('global.css:3:15')
      expect(printed.join('\n')).toContain('kit/card.css:3:13')
      resetShownWarnings()
      printed.length = 0
      const repeat = await compile({ ...options, verboseWarnings: true })
      expect(repeat.hash).toEqual(result.hash)
      expect(repeat.warnings).toEqual(result.warnings)
      for (const w of displays) expect(printed.join('\n')).toContain(w.text)
      const broken = { ...options, files: [{ file: 'global.css', css: entry + '.bad { width: 12ppx; }' }] }
      await expect(Promise.resolve().then(() => compile(broken))).rejects.toThrow(/global.css:2:.*\n[^]*\.bad \{ width: 12ppx;/)
    }
  })

  test('generated utilities name their scanned usages', async () => {
    const src = '/* 🐈 */\r\n<View className="md:block w-[12ppx]" />'
    for (const compile of compiler) {
      resetShownWarnings()
      resetBlamedClasses()
      const projectRoot = makeTempProject({
        'global.css': entry, 'A.tsx': src, 'B.tsx': '\n\n' + src,
      }, { withTailwind: true })
      const printed: string[] = []
      const options = { projectRoot, files: ['global.css'], warn: (m: string) => printed.push(m) }
      const out = await compile(options)
      expect(out.warnings.some(w => w.message.includes('class is left out'))).toBe(true)
      const warning = out.warnings.find(w => w.message.includes('display: block'))!
      expect(warning.text).toContain('md:block')
      for (const place of ['A.tsx:2:18', 'B.tsx:4:18']) {
        expect(warning.text).toContain(place)
        expect(printed.join('\n')).toContain(place)
      }
      expect(warning.text).not.toContain('utilities.css:1')
      expect((await compile(options)).warnings).toEqual(out.warnings)
      writeFileSync(join(projectRoot, 'A.tsx'), '<View />')
      writeFileSync(join(projectRoot, 'B.tsx'), '\n' + src)
      resetBlamedClasses()
      const moved = (await compile(options)).warnings.find(w => w.message.includes('display: block'))!
      expect(moved).toMatchObject({ file: 'B.tsx', line: 3, column: 18 })
      expect(moved.text).not.toContain('A.tsx')
      writeFileSync(join(projectRoot, 'B.tsx'), '<View />')
      expect((await compile(options)).warnings).toEqual([])
    }
  })

  test('only tests and non-source matches stay available in verbose mode and the result', async () => {
    const projectRoot = makeTempProject({
      'global.css': entry,
      'a.test.tsx': '// fixed block',
      'b.spec.js': 'cn("fixed")',
      '__tests__/c.tsx': 'cva("block")',
      '__mocks__/d.ts': 'cn("inline-flex")',
      'design.pen': '"list-item"',
      'readme.md': 'inline-flex',
      'api/client.ts': '/* auto-generated */ const note = "sticky"',
      'card.tsx': '// sticky\n<View className={active && "sticky"}/>',
    }, { withTailwind: true })
    for (const compile of compiler) {
      resetShownWarnings()
      const printed: string[] = []
      const options = { projectRoot, files: ['global.css'], warn: (m: string) => printed.push(m) }
      const normal = await compile(options)
      expect(normal.warnings).toHaveLength(5)
      expect(printed).toHaveLength(1)
      expect(printed[0]).toContain('global.css: 1 warning:')
      expect(printed[0]).toContain('`sticky` found in card.tsx:2:')
      expect(printed[0]).not.toMatch(/fixed|block|inline-flex|list-item/)
      printed.length = 0
      const verbose = await compile({ ...options, verboseWarnings: true })
      expect(verbose.hash).toBe(normal.hash)
      expect(verbose.warnings).toEqual(normal.warnings)
      expect(printed).toHaveLength(4)
      for (const file of ['a.test.tsx', 'b.spec.js', '__tests__/c.tsx', '__mocks__/d.ts', 'design.pen', 'readme.md']) {
        expect(printed.join('\n')).toContain(file)
      }
    }
  })

  test('classes only mentioned in comments stay available in verbose mode and the result', async () => {
    const projectRoot = makeTempProject({
      'global.css': entry,
      'note.tsx': '// a fixed amount\n<View>{/* block */}</View>',
      'mixed.tsx': '// inline-flex is the web layout',
      'mixed.test.tsx': 'cn("inline-flex")',
      'card.tsx': '// sticky header\n<View className="sticky" />',
    }, { withTailwind: true })
    for (const compile of compiler) {
      resetShownWarnings()
      const printed: string[] = []
      const options = { projectRoot, files: ['global.css'], warn: (m: string) => printed.push(m) }
      const normal = await compile(options)
      expect(normal.warnings).toHaveLength(4)
      expect(printed).toHaveLength(1)
      expect(printed[0]).toContain('global.css: 1 warning:')
      expect(printed[0]).toContain('`sticky` found in card.tsx:2:')
      expect(printed[0]).not.toMatch(/fixed|block|inline-flex/)
      printed.length = 0
      const verbose = await compile({ ...options, verboseWarnings: true })
      expect(verbose.hash).toBe(normal.hash)
      expect(verbose.warnings).toEqual(normal.warnings)
      expect(printed).toHaveLength(3)
      const all = printed.join('\n')
      expect(all).toContain('`fixed` found in note.tsx:1:6 (only found in comments)')
      expect(all).toContain('`block` found in note.tsx:2:11 (only found in comments)')
      expect(all).toMatch(/`inline-flex` found in mixed\.tsx:1:4, mixed\.test\.tsx:1:5 \(only found in comments, tests or non-source files\)/)
    }
  })

  test('JSX text cannot hide a real class or expose a comment after the element', async () => {
    const projectRoot = makeTempProject({
      'global.css': entry,
      'icon.tsx': 'const Icon = () => <View /> // block',
      'title.tsx': 'const Title = () => <Text>Hi</Text>; // inline-flex',
      'card.tsx': 'const Title = () => <Text>Hello // world</Text>; const card = "fixed"; export const Card = () => <View className={card} />',
      'label.tsx': 'const Label = () => <Text>Hello /*</Text>; const row = "sticky"; export const Row = () => <View className={row} />',
    }, { withTailwind: true })
    for (const compile of compiler) {
      resetShownWarnings()
      const printed: string[] = []
      const options = { projectRoot, files: ['global.css'], warn: (m: string) => printed.push(m) }
      const normal = await compile(options)
      expect(normal.warnings).toHaveLength(4)
      const summary = printed.join('\n')
      expect(summary).toContain('`fixed` found in card.tsx:')
      expect(summary).toContain('`sticky` found in label.tsx:')
      expect(summary).not.toMatch(/`block`|`inline-flex`/)
      printed.length = 0
      const verbose = await compile({ ...options, verboseWarnings: true })
      expect(verbose.hash).toBe(normal.hash)
      expect(verbose.warnings).toEqual(normal.warnings)
      expect(printed.join('\n')).toMatch(/`block` found in icon\.tsx:1:\d+ \(only found in comments\)/)
      expect(printed.join('\n')).toMatch(/`inline-flex` found in title\.tsx:1:\d+ \(only found in comments\)/)
    }
  })

  test('generic JSX and comments in opening tags preserve warning locations in TSX', async () => {
    const projectRoot = makeTempProject({
      'global.css': entry,
      'list.tsx': 'const a = <List<Item>>Hello // fixed </List>',
      'label.tsx': 'const b = <Text /* note */>// sticky </Text>',
      'types.tsx': 'type Fn = <T>(x: T) => T; // block',
      'callback.tsx': 'type Callback = <T>(f: (v: T) => T) => T; // inline-flex',
      'record.tsx': 'type Example = <T>(arg: { name: T; a: T }) => T; // inline-block',
    }, { withTailwind: true })
    for (const compile of compiler) {
      resetShownWarnings()
      const printed: string[] = []
      const options = { projectRoot, files: ['global.css'], warn: (m: string) => printed.push(m) }
      const normal = await compile(options)
      expect(normal.warnings).toHaveLength(5)
      const summary = printed.join('\n')
      expect(summary).toContain('`fixed` found in list.tsx:1:32')
      expect(summary).toContain('`sticky` found in label.tsx:1:31')
      expect(summary).not.toMatch(/`block`|`inline-flex`|`inline-block`/)
      printed.length = 0
      const verbose = await compile({ ...options, verboseWarnings: true })
      expect(verbose.hash).toBe(normal.hash)
      expect(verbose.warnings).toEqual(normal.warnings)
      expect(printed.join('\n')).toContain('`block` found in types.tsx:1:30 (only found in comments)')
    }
  })

  test('TSX call and construct signatures keep following comments separate from JSX text', async () => {
    const projectRoot = makeTempProject({
      'global.css': entry,
      'call.tsx': 'interface Foo { <T>(x: T): T; } // sticky',
      'construct.tsx': 'type C = { new <T>(x: T): T } // fixed',
      'text.tsx': 'const a = <Text>(hello): world // block </Text>',
    }, { withTailwind: true })
    for (const compile of compiler) {
      resetShownWarnings()
      const printed: string[] = []
      const options = { projectRoot, files: ['global.css'], warn: (m: string) => printed.push(m) }
      const normal = await compile(options)
      expect(normal.warnings).toHaveLength(3)
      expect(printed.join('\n')).toContain('`block` found in text.tsx:1:35')
      expect(printed.join('\n')).not.toMatch(/`sticky`|`fixed`/)
      printed.length = 0
      const verbose = await compile({ ...options, verboseWarnings: true })
      expect(verbose.hash).toBe(normal.hash)
      expect(verbose.warnings).toEqual(normal.warnings)
      expect(printed.join('\n')).toContain('`sticky` found in call.tsx:1:36 (only found in comments)')
      expect(printed.join('\n')).toContain('`fixed` found in construct.tsx:1:34 (only found in comments)')
    }
  })

  test('unmapped output never borrows a source line', async () => {
    const projectRoot = makeTempProject({
      'global.css': entry,
      'legacy.mjs': `export const createMetroTailwind = () => async () => ({
        css: '.before {color:red}\\n.after {display:block}',
      })`,
      'fake.mjs': `export const createMetroTailwind = () => async () => ({
        css: '.before {color:red}\\n.after {display:block}',
        diagnostics: {
          sources: [{file: ${JSON.stringify(join(tailwindPkgRoot, 'base.css'))}}],
          ranges: Uint32Array.from([0, 7, 0, 0, 7]),
        },
      })`,
    })
    for (const compile of compiler) {
      for (const module of ['fake.mjs', 'legacy.mjs']) {
        const options = { projectRoot, files: ['global.css'], tailwindModulePath: join(projectRoot, module), silentWarnings: true }
        const w = (await compile(options)).warnings[0]!
        expect(w.file).toContain('generated')
        expect(w.text).toContain('generated')
        expect(w.text).not.toContain('global.css:2:')
      }
    }
    const custom = await compileStylesheetsAsync({
      projectRoot, files: ['global.css'], preprocess: () => ({ css: '\n.custom { display:block }' }), silentWarnings: true,
    })
    expect(custom.warnings[0]).toMatchObject({ file: 'global.css', line: 2 })
  })

  const web = '@import "@nucss/tailwind/react-native-web.css";\n'

  test('sync and async caches isolate platform-only utilities, diagnostics and exclusion retries', async () => {
    const projectRoot = makeTempProject({
      'global.css': entry,
      'app.ios.tsx': 'cn("inline-flex w-[12ppx] p-4")',
      'app.android.tsx': 'cn("fixed m-3")',
      'app.web.tsx': 'cn("block w-[42ppx]")',
    }, { withTailwind: true })
    for (const compile of compiler) {
      const build = (platform: 'ios' | 'android') => compile({
        projectRoot, files: ['global.css'], platform, silentWarnings: true,
      })
      const ios = await build('ios')
      const android = await build('android')
      expect(ios.warnings.map(w => w.file)).toEqual(['app.ios.tsx', 'app.ios.tsx'])
      expect(android.warnings.map(w => w.file)).toEqual(['app.android.tsx'])
      expect((await build('ios')).hash).toBe(ios.hash)
      expect(ios.hash).not.toBe(android.hash)
    }
  })

  test('Metro transforms the same project for iOS and web with one actionable native warning', () => {
    const css = '@import "@nucss/tailwind/react-native-web.css" source(".");'
    const projectRoot = makeTempProject({
      'src/global.css': css,
      'src/app.tsx': '<View className="line-clamp-2 web:inline-flex" />',
      'src/tooltip.web.tsx': '<View className="will-change-[transform,opacity] [&>span]:line-clamp-1" />',
      'src/input.tsx': '<View className="file:border-0" />',
      'src/foo.test.tsx': '// fixed block',
      'src/design.pen': '"list-item"',
      'upstream.cjs': 'exports.transform = ({ src }) => ({ src })',
    }, { withTailwind: true })
    const filename = join(projectRoot, 'src/global.css')
    process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
      projectRoot, input: filename, upstreamTransformerPath: join(projectRoot, 'upstream.cjs'), tailwind: true,
    })
    const run = (platform: string) => (transform({
      filename, src: css, options: { projectRoot, dev: false, platform },
    }) as { src: string }).src
    const printed: string[] = []
    const warn = console.warn
    try {
      console.warn = message => printed.push(message)
      const ios = run('ios')
      const bytes = Buffer.from(/registerEncodedStyles\("([^"]+)"/.exec(ios)![1]!, 'base64')
      expect(bytes.includes('line-clamp-2')).toBe(true)
      for (const name of ['web:inline-flex', 'file:border-0', '[&>span]:line-clamp-1', 'will-change-']) {
        expect(bytes.includes(name)).toBe(false)
      }
      expect(printed).toEqual([[
        '[@nucss/rn-lite] src/global.css: 1 warning: CSS that iOS and Android cannot apply is dropped.',
        '    1× `file:` variant has no effect on iOS and Android (`file:border-0` found in src/input.tsx:1:18)',
        '  Each warning with its source: withNucss(config, { verboseWarnings: true }).',
      ].join('\n')])
      printed.length = 0
      const web = run('web')
      expect(printed).toEqual([])
      expect(web).toContain('.web\\:inline-flex {')
      expect(web).toContain('will-change: transform,opacity')
      expect(web).toContain('line-clamp-1 > span')
      expect(web).toContain('.file\\:border-0::file-selector-button')
      expect(web).toContain('.list-item {')
      expect(web).not.toContain('registerEncodedStyles')
      expect(run('ios')).toBe(ios)
      expect(printed).toEqual([])
    } finally {
      console.warn = warn
    }
  })

  test('generated selector warnings name the variant and source and group file utilities once', async () => {
    const variants = ['file:border-0', 'file:text-sm', 'file:bg-transparent', 'md:file:p-2',
      '[&>span]:line-clamp-1', 'md:[&>span]:block', '[&[type=text]]:p-4', '[[type=text]_&]:p-2',
      '[.card_&>span]:p-3']
    const projectRoot = makeTempProject({
      'global.css': entry,
      'input.tsx': '/* 🐈 */\n<View className="' + variants.join(' ') + '" />',
    }, { withTailwind: true })
    for (const compile of compiler) {
      resetShownWarnings()
      const printed: string[] = []
      const options = { projectRoot, files: ['global.css'], warn: (m: string) => printed.push(m) }
      const out = await compile(options)
      for (const name of variants) {
        const w = out.warnings.find(w => w.usage?.startsWith('`' + name + '` found in input.tsx:2:'))
        expect(w, name).toBeDefined()
        expect(w!.file).toBe('input.tsx')
      }
      const report = printed.join('\n')
      expect(report).not.toContain('generated Tailwind CSS')
      expect(report.match(/`file:` variant/g)).toHaveLength(1)
      expect(report).toContain('4× `file:` variant')
      resetShownWarnings()
      printed.length = 0
      await compile({ ...options, verboseWarnings: true })
      expect(printed.filter(m => m.includes('::file-selector-button'))).toHaveLength(4)
    }
  })

  test('web-gated Preflight and web utilities never reach native Metro', async () => {
    const projectRoot = makeTempProject({
      'global.css': web,
      'App.tsx': '<View className="web:inline-flex web:snap-x web:snap-start web:select-none web:p-12" />',
    }, { withTailwind: true })
    for (const compile of compiler) {
      const printed: string[] = []
      const out = await compile({ projectRoot, files: ['global.css'], warn: (m: string) => printed.push(m) })
      expect(out.warnings).toEqual([])
      expect(printed).toEqual([])
      expect(Buffer.from(out.bytes).includes('web:p-12')).toBe(false)
    }
  })

  const ungated = '@import "tailwindcss/preflight.css"; @import "@nucss/tailwind";\n'
  test('native Metro summarizes only ungated Tailwind Preflight', async () => {
    for (const target of ['rn-lite', 'rn-full'] as const) {
      for (const compile of compiler) {
        resetShownWarnings()
        const projectRoot = makeTempProject({ 'global.css': ungated }, { withTailwind: true })
        const printed: string[] = []
        const options = { projectRoot, target, files: ['global.css'], warn: (m: string) => printed.push(m) }
        const base = await compile(options)
        expect(base.warnings.length).toBeGreaterThan(0)
        const summary = `${base.warnings.length} Tailwind Preflight warnings`
        expect(printed).toHaveLength(1)
        expect(printed[0]).toContain(summary)
        expect(printed[0]).toContain('verboseWarnings: true')
        expect(printed[0]!.split('\n')).toHaveLength(1)
        expect(base.warnings.every(w => w.file.endsWith('/tailwindcss/preflight.css'))).toBe(true)
        await compile(options)
        expect(printed).toHaveLength(1)
        resetShownWarnings()
        printed.length = 0

        const mixed = ungated + '@import "./preflight.css";\n' +
          '@layer base { button { color: red } }\n' +
          '@utility mine-cursor { cursor: wait }\n' +
          '@media (platform: web) { button { color: blue } }'
        writeFileSync(join(projectRoot, 'preflight.css'), 'button { color: green }')
        writeFileSync(join(projectRoot, 'App.tsx'), '<View className="mine-cursor w-[12ppx]" />')
        const result = await compile({ ...options, files: [{ file: 'global.css', css: mixed }] })
        const report = printed.join('\n')
        expect(report).toContain(summary)
        expect(report).toContain('preflight.css:1:1')
        expect(report).toContain('global.css:3:15')
        expect(report).toContain('global.css:4:')
        expect(report).not.toContain('global.css:5:')
        expect(report).toContain('w-[12ppx]')
        expect(report).not.toContain('tailwindcss/preflight.css:')
        expect(result.warnings.length).toBeGreaterThan(base.warnings.length)
        expect(result.warnings.filter(w => w.file.endsWith('/tailwindcss/preflight.css'))).toEqual(base.warnings)
        await expect(Promise.resolve().then(() => compile({
          ...options, files: [{ file: 'global.css', css: web + '.bad { width: 12ppx }' }], silentWarnings: true,
        }))).rejects.toThrow('12ppx')
      }
    }
  })

  test('Preflight is identified by its physical file, even through an alias', async () => {
    const alias = '@import "./reset.css";\n@tailwind utilities source(none);'
    const projectRoot = makeTempProject({ 'global.css': alias }, { withTailwind: true })
    symlinkSync(join(tailwindCssPkg, 'preflight.css'), join(projectRoot, 'reset.css'))
    const printed: string[] = []
    const options = { projectRoot, files: ['global.css'], warn: (m: string) => printed.push(m) }
    const result = await compileStylesheetsAsync(options)
    expect(printed[0]).toContain(`${result.warnings.length} Tailwind Preflight warnings`)
    resetShownWarnings()
    printed.length = 0
    await compileStylesheetsAsync({ ...options, target: 'nitro' })
    expect(printed.join('\n')).not.toContain('Tailwind Preflight')
    expect(printed.join('\n')).toContain('NitroUI')
  })

  test('verbose and silent options preserve warning semantics', async () => {
    for (const target of ['rn-lite', 'rn-full'] as const) {
      for (const compile of compiler) {
        resetShownWarnings()
        const projectRoot = makeTempProject({ 'global.css': ungated }, { withTailwind: true })
        const printed: string[] = []
        const options = { projectRoot, target, files: ['global.css'], warn: (m: string) => printed.push(m) }
        const silent = await compile({ ...options, silentWarnings: true })
        expect(printed).toEqual([])
        const verbose = await compile({ ...options, verboseWarnings: true })
        expect(verbose.warnings).toEqual(silent.warnings)
        expect(verbose.hash).toBe(silent.hash)
        expect(printed).toHaveLength(verbose.warnings.length)
        for (const w of verbose.warnings) expect(printed.join('\n')).toContain(w.text)
        await compile(options)
        expect(printed).toHaveLength(verbose.warnings.length)
        resetShownWarnings()
        printed.length = 0
        const legacy = join(projectRoot, 'legacy.mjs')
        writeFileSync(legacy, `export const createMetroTailwind = () => async () => ({
          css: '@layer base { button { color: red } }',
        })`)
        await compile({ ...options, tailwindModulePath: legacy })
        expect(printed.join('\n')).toContain('button')
        expect(printed.join('\n')).not.toContain('Tailwind Preflight')
      }
    }
  })
})

describe('compiler warnings in a Metro session', () => {
  const warning = (line: number, message: string, snippet: string) => ({
    file: 'src/global.css',
    line,
    column: 3,
    offset: 0,
    len: 1,
    message,
    help: null,
    text: `src/global.css:${line}:3: warning: ${message}\n${line} |   ${snippet}`,
  })

  test('are grouped by message and printed once, however often the stylesheet is compiled', () => {
    const out: string[] = []
    const warn = (m: string) => out.push(m)
    const first = [
      warning(10, '`cursor` is dropped', 'cursor: pointer;'),
      warning(20, '`cursor` is dropped', 'cursor: default;'),
      warning(30, 'element `button` does not exist here', 'button {'),
    ]
    reportCompileWarnings('src/global.css', first, { warn })
    expect(out.length).toBe(1)
    expect(out[0]).toContain('src/global.css: 3 warnings')
    expect(out[0]).toContain('  2× `cursor` is dropped (src/global.css:10:3, src/global.css:20:3)')
    expect(out[0]).toContain('  1× element `button` does not exist here (src/global.css:30:3)')
    expect(out[0]).toContain('verboseWarnings: true')

    // The same warnings again (another platform, or a rebuild after an edit moved them): nothing printed.
    reportCompileWarnings('src/global.css', first.map((w) => ({ ...w, line: w.line + 5, text: w.text.replace(/\d+/g, (d) => String(Number(d) + 5)) })), { warn })
    expect(out.length).toBe(1)

    // A new warning among the old ones: only it is printed.
    reportCompileWarnings('src/global.css', [...first, warning(40, '`scroll-snap-align` is dropped', 'scroll-snap-align: start;')], { warn })
    expect(out.length).toBe(2)
    expect(out[1]).toContain('1 warning (3 shown before)')
    expect(out[1]).toContain('`scroll-snap-align` is dropped')
    expect(out[1]).not.toContain('`cursor`')
  })

  test('a shared message retains distinct image hints in either order and across rebuilds', () => {
    for (const prop of ['mask', 'mask-image', 'background-image']) {
      for (const reverse of [false, true]) {
        const rules = [`.a { ${prop}:linear-gradient(red,blue) }`, `.b { ${prop}:var(--i,url(a.png)) }`]
        const css = (reverse ? rules.reverse() : rules).join('\n')
        const { warnings } = compileRnLite([{ name: 'global.css', css }])
        expect(warnings).toHaveLength(2)
        expect(warnings[0].message).toBe(warnings[1].message)
        expect(warnings[0].help).not.toBe(warnings[1].help)
        for (const verboseWarnings of [false, true]) {
          resetShownWarnings()
          const out: string[] = []
          const options = { verboseWarnings, warn: (m: string) => out.push(m) }
          reportCompileWarnings('global.css', warnings, options)
          for (const w of warnings) expect(out.join('\n')).toContain(w.help!)
          reportCompileWarnings('global.css', warnings, options)
          expect(out).toHaveLength(verboseWarnings ? 2 : 1)
        }
      }
    }
  })

  test('verboseWarnings prints each new warning with its source', () => {
    const out: string[] = []
    const list = [warning(10, '`cursor` is dropped', 'cursor: pointer;')]
    reportCompileWarnings('src/global.css', list, { warn: (m: string) => out.push(m), verboseWarnings: true })
    reportCompileWarnings('src/global.css', list, { warn: (m: string) => out.push(m), verboseWarnings: true })
    expect(out).toEqual(['[@nucss/rn-lite] src/global.css:10:3: warning: `cursor` is dropped\n10 |   cursor: pointer;'])
  })

  test('warningKey keeps distinct numbered classes like .grid-cols-2 and .grid-cols-3 separate (M8)', () => {
    const out: string[] = []
    const list = [
      warning(10, '`grid-template-columns` is dropped', '.grid-cols-2 { grid-template-columns: repeat(2, minmax(0, 1fr)); }'),
      warning(14, '`grid-template-columns` is dropped', '.grid-cols-3 { grid-template-columns: repeat(3, minmax(0, 1fr)); }'),
    ]
    reportCompileWarnings('src/global.css', list, { warn: (m: string) => out.push(m) })
    expect(out.length).toBe(1)
    expect(out[0]).toContain('src/global.css: 2 warnings')
    expect(out[0]).toContain('  2× `grid-template-columns` is dropped')
  })
})

describe('multi-file per-component CSS, DFS serializer, and multi-file Hot CSS reload', () => {
  type DepSpec = string | { path: string; async?: boolean; asyncType?: string | null } | { unresolved: true }

  function makeGraph(
    entryPoint: string,
    nodes: Record<string, { deps?: DepSpec[]; code?: string }>,
    platform: string | null = 'ios',
  ) {
    const dependencies = new Map<
      string,
      {
        path: string
        dependencies: Map<string, { absolutePath?: string; data: { name: string; data: { asyncType: string | null } } }>
        output: Array<{ type: string; data: { code: string; lineCount: number } }>
      }
    >()
    for (const [modPath, spec] of Object.entries(nodes)) {
      const depMap = new Map<string, { absolutePath?: string; data: { name: string; data: { asyncType: string | null } } }>()
      ;(spec.deps ?? []).forEach((dep, idx) => {
        if (typeof dep === 'string') {
          depMap.set(`d${idx}`, { absolutePath: dep, data: { name: dep, data: { asyncType: null } } })
        } else if ('unresolved' in dep) {
          depMap.set(`d${idx}`, { data: { name: 'optional-missing', data: { asyncType: null } } })
        } else {
          const asyncType = dep.asyncType !== undefined ? dep.asyncType : dep.async ? 'async' : null
          depMap.set(`d${idx}`, {
            absolutePath: dep.path,
            data: { name: dep.path, data: { asyncType } },
          })
        }
      })
      const code = spec.code ?? `// ${modPath}`
      dependencies.set(modPath, {
        path: modPath,
        dependencies: depMap,
        output: [{ type: 'js/module', data: { code, lineCount: code.split('\n').length } }],
      })
    }
    return {
      entryPoints: new Set([entryPoint]),
      transformOptions: { platform, dev: false },
      dependencies,
    }
  }

  test('Hot CSS keeps platform graphs, scans and updates independent in one Metro process', async () => {
    const css = '@import "@nucss/tailwind/react-native-web.css" source(".");'
    const projectRoot = makeTempProject({
      'src/global.css': css,
      'src/app.tsx': '<View className="ios:p-2 android:p-3 native:p-4 web:p-5"/>',
      'src/card.web.tsx': 'cn("fill-(--bg) will-change-[transform,opacity] [&>span]:line-clamp-1")',
      'src/card.ios.tsx': 'cn("m-6")',
      'src/card.android.tsx': 'cn("m-7")',
      'upstream.cjs': 'exports.transform = ({ src }) => ({ src })',
    }, { withTailwind: true })
    const file = join(projectRoot, 'src/global.css')
    const app = join(projectRoot, 'src/app.tsx')
    const printed: string[] = []
    const cfg = withNucss({
      projectRoot,
      transformer: { babelTransformerPath: join(projectRoot, 'upstream.cjs') },
      serializer: { customSerializer: (_ep, _pre, graph) =>
        [...graph.dependencies.values()].at(-1)!.output[0]!.data.code! },
    }, { input: file, watch: true, warn: m => printed.push(m) })
    async function bundle(platform: 'ios' | 'android') {
      const { src } = transform({ filename: file, src: css, options: { projectRoot, platform, dev: true } }) as { src: string }
      const sheet = resolve(dirname(file), JSON.parse(src.slice('import '.length, src.indexOf(';'))))
      const graph = makeGraph(app, {
        [app]: { deps: [file] }, [file]: { deps: [sheet] }, [sheet]: { code: readFileSync(sheet, 'utf8') },
      }, platform)
      const code = await cfg.serializer.customSerializer(app, [], graph, {})
      const watcher = getActiveGlobalCssWatcher(sheet)!
      const { result } = await watcher.rebuild()
      expect(code).toContain(result!.base64)
      const bytes = Buffer.from(result!.bytes)
      for (const name of ['ios:p-2', 'm-6']) expect(bytes.includes(name)).toBe(platform === 'ios')
      for (const name of ['android:p-3', 'm-7']) expect(bytes.includes(name)).toBe(platform === 'android')
      expect(bytes.includes('native:p-4')).toBe(true)
      expect(bytes.includes('web:p-5')).toBe(false)
      return watcher
    }
    const [ios, android] = await Promise.all([bundle('ios'), bundle('android')])
    expect(ios.cacheFile).not.toBe(android.cacheFile)
    const before = readFileSync(ios.cacheFile, 'utf8')
    writeFileSync(join(projectRoot, 'src/card.android.tsx'), 'cn("m-8")')
    const [a, b] = await Promise.all([ios.rebuild(), android.rebuild()])
    expect(a.updated).toBe(false)
    expect(readFileSync(ios.cacheFile, 'utf8')).toBe(before)
    expect(Buffer.from(b.result!.bytes).includes('m-8')).toBe(true)
    expect(Buffer.from(b.result!.bytes).includes('m-7')).toBe(false)
    expect(printed).toEqual([])
  })

  test('collectOrderedCssFiles walks static imports in exact post-order DFS, handles cycles/diamonds, puts import() last, and excludes foreign CSS', () => {
    const projectRoot = makeTempProject({
      'src/global.css': '.global { opacity: 1; }\n',
      'src/shared.css': '.shared { opacity: 0.9; }\n',
      'src/Button.css': '.btn { opacity: 0.8; }\n',
      'src/Card.css': '.card { opacity: 0.7; }\n',
      'src/Lazy.css': '.lazy { opacity: 0.6; }\n',
      'src/NestedLazy.css': '.nested { opacity: 0.5; }\n',
      'src/Weak.css': '.weak { opacity: 0.2; }\n',
      'src/Prefetch.css': '.prefetch { opacity: 0.1; }\n',
      'src/Panel.module.css': '.panel { opacity: 0.4; }\n',
      'node_modules/ui-lib/lib.css': '.lib { opacity: 0.3; }\n',
    })
    const p = (rel: string) => join(projectRoot, rel)

    const graph = makeGraph(p('index.js'), {
      [p('index.js')]: {
        deps: [
          p('src/global.css'),
          { path: p('src/Lazy.tsx'), async: true },
          { path: p('src/Weak.tsx'), asyncType: 'weak' },
          { path: p('src/Prefetch.tsx'), asyncType: 'prefetch' },
          p('src/Button.tsx'),
          p('src/Card.tsx'),
          p('src/Panel.module.css'),
          p('node_modules/ui-lib/lib.css'),
          { unresolved: true },
        ],
      },
      [p('src/global.css')]: {},
      [p('src/Button.tsx')]: { deps: [p('src/shared.css'), p('src/Button.css'), p('src/Card.tsx')] },
      [p('src/Card.tsx')]: { deps: [p('src/shared.css'), p('src/Card.css'), p('src/Button.tsx')] },
      [p('src/shared.css')]: {},
      [p('src/Button.css')]: {},
      [p('src/Card.css')]: {},
      [p('src/Panel.module.css')]: {},
      [p('node_modules/ui-lib/lib.css')]: {},
      [p('src/Lazy.tsx')]: { deps: [p('src/Lazy.css'), { path: p('src/NestedLazy.tsx'), async: true }] },
      [p('src/Lazy.css')]: {},
      [p('src/NestedLazy.tsx')]: { deps: [p('src/NestedLazy.css')] },
      [p('src/NestedLazy.css')]: {},
      [p('src/Weak.tsx')]: { deps: [p('src/Weak.css')] },
      [p('src/Weak.css')]: {},
      [p('src/Prefetch.tsx')]: { deps: [p('src/Prefetch.css')] },
      [p('src/Prefetch.css')]: {},
    })

    const ordered = collectOrderedCssFiles(p('index.js'), graph, { projectRoot })
    expect(ordered).toEqual([
      p('src/global.css'),
      p('src/shared.css'),
      p('src/Button.css'),
      p('src/Card.css'),
      p('src/Lazy.css'),
      p('src/NestedLazy.css'),
    ])
  })

  test('compileStylesheets compiles multiple CSS files in one call preserving @layer order across files', () => {
    const projectRoot = makeTempProject({
      'src/layers.css': '@layer base, components;\n',
      'src/Button.css': '@layer components { .btn { opacity: 0.25; } }\n',
      'src/Base.css': '@layer base { .btn { opacity: 0.9; } }\n',
    })

    const multi = compileStylesheets({
      files: ['src/layers.css', 'src/Button.css', 'src/Base.css'],
      projectRoot,
      tailwind: false,
      silentWarnings: true,
    })
    const combined = compileRnLite(
      [
        { name: 'src/layers.css', css: readFileSync(join(projectRoot, 'src/layers.css'), 'utf8') },
        { name: 'src/Button.css', css: readFileSync(join(projectRoot, 'src/Button.css'), 'utf8') },
        { name: 'src/Base.css', css: readFileSync(join(projectRoot, 'src/Base.css'), 'utf8') },
      ],
      appFiles(projectRoot),
    )

    expect(multi.rules).toBe(2)
    expect(multi.bytes).toEqual(combined.bytes)
    expect(multi.files).toEqual(['src/layers.css', 'src/Button.css', 'src/Base.css'])

    // Reversing file order changes cascade bytes when unlayered rules collide.
    writeFileSync(join(projectRoot, 'src/a.css'), '.box { opacity: 0.2; }\n')
    writeFileSync(join(projectRoot, 'src/b.css'), '.box { opacity: 0.8; }\n')
    const ab = compileStylesheets({ files: ['src/a.css', 'src/b.css'], projectRoot, tailwind: false })
    const ba = compileStylesheets({ files: ['src/b.css', 'src/a.css'], projectRoot, tailwind: false })
    expect(ab.hash).not.toBe(ba.hash)
  })

  test('Tailwind runs only on files with Tailwind features while plain component CSS bypasses scanning', async () => {
    const projectRoot = makeTempProject(
      {
        'src/global.css': '@import "@nucss/tailwind";\n',
        'src/Button.css': '.btn { display: flex; background-color: #0a84ff; opacity: 0.9; }\n',
        'src/Screen.tsx': `export const Screen = () => <View className="flex p-4 btn" />\n`,
        'spyTw.mjs': [
          `import { createMetroTailwind as realCreate } from ${JSON.stringify(tailwindMetroEntry)};`,
          'export const processedFiles = [];',
          'export function createMetroTailwind(root, opts) {',
          '  const real = realCreate(root, opts);',
          '  return async (input) => {',
          '    processedFiles.push(input.file);',
          '    return real(input);',
          '  };',
          '}',
        ].join('\n'),
      },
      { withTailwind: true },
    )

    expect(mayUseTailwindCss('.btn { display: flex; }')).toBe(false)
    expect(mayUseTailwindCss('@import "@nucss/tailwind";')).toBe(true)
    expect(mayUseTailwindCss('.btn { @apply p-4; }')).toBe(true)
    expect(mayUseTailwindCss('@tailwind utilities;')).toBe(true)
    expect(mayUseTailwindCss('@tailwind utilities source("../src");')).toBe(true)

    // Pure `@tailwind utilities;` (no `@import`) triggers Tailwind preprocessing (M2).
    writeFileSync(join(projectRoot, 'src/tw-directive.css'), '@tailwind utilities;\n')
    const twDirectiveOut = await compileStylesheetsAsync({
      files: ['src/tw-directive.css'],
      projectRoot,
      tailwind: true,
      tailwindModulePath: tailwindMetroEntry,
      silentWarnings: true,
    })
    expect(twDirectiveOut.rules).toBeGreaterThanOrEqual(1)

    const spyPath = join(projectRoot, 'spyTw.mjs')
    const compiled = await compileStylesheetsAsync({
      files: ['src/global.css', 'src/Button.css'],
      projectRoot,
      tailwind: true,
      tailwindModulePath: spyPath,
      silentWarnings: true,
    })

    const spy = (await import(spyPath)) as { processedFiles: string[] }
    expect(spy.processedFiles).toEqual([join(projectRoot, 'src/global.css')])
    expect(compiled.rules).toBeGreaterThan(2)
    expect(compiled.files).toContain('src/Button.css')
    expect(compiled.dependencies).toContain(join(projectRoot, 'src/Screen.tsx'))

    // Multi-file M8 blame: bad arbitrary Tailwind class in global.css is left out with a warning
    // while valid plain Button.css compiles; a syntax error in plain Button.css still fails the build.
    writeFileSync(join(projectRoot, 'notes.md'), 'Use `w-[12ppx]` here\n')
    const blameWarnings: string[] = []
    const blamed = await compileStylesheetsAsync({
      files: ['src/global.css', 'src/Button.css'],
      projectRoot,
      tailwind: true,
      tailwindModulePath: tailwindMetroEntry,
      warn: (m) => blameWarnings.push(m),
    })
    expect(blamed.rules).toBeGreaterThan(2)
    expect(blameWarnings.join('\n')).toContain('`w-[12ppx]` is not CSS')

    writeFileSync(join(projectRoot, 'src/Button.css'), '.btn { colr: red; }\n')
    await expect(
      compileStylesheetsAsync({
        files: ['src/global.css', 'src/Button.css'],
        projectRoot,
        tailwind: true,
        tailwindModulePath: tailwindMetroEntry,
        silentWarnings: true,
      }),
    ).rejects.toThrow(/colr/)
  })

  test('withNucss customSerializer injects DFS-compiled base64 without mutating graph, supports optional input, dev reloads, and web pass-through', async () => {
    const projectRoot = makeTempProject({
      'src/global.css': '.root { opacity: 0.9; }\n',
      'src/Button.css': '.btn { opacity: 0.5; }\n',
    })
    const p = (rel: string) => join(projectRoot, rel)
    const sheetFile = p('node_modules/.cache/nucss/global.sheet.js')

    let seenCode = ''
    let upstreamCalls = 0
    // Omit `options.input` completely!
    const cfg = withNucss(
      {
        projectRoot,
        serializer: {
          customSerializer: (_ep, _pre, graph) => {
            upstreamCalls += 1
            seenCode = graph.dependencies.get(sheetFile)!.output[0]!.data.code!
            return seenCode
          },
        },
      },
      { tailwind: false, watch: false },
    )

    // Placeholder sheet file exists immediately after withNucss().
    const placeholderSrc = readFileSync(sheetFile, 'utf8')
    expect(placeholderSrc).toContain(SHEET_PLACEHOLDER)

    const graph = makeGraph(p('index.js'), {
      [p('index.js')]: { deps: [p('src/global.css'), p('src/Button.tsx')] },
      [p('src/Button.tsx')]: { deps: [p('src/Button.css')] },
      [p('src/global.css')]: { deps: [sheetFile] },
      [p('src/Button.css')]: { deps: [sheetFile] },
      [sheetFile]: { code: placeholderSrc },
    })

    const expected = await compileStylesheetsAsync({
      files: [p('src/global.css'), p('src/Button.css')],
      projectRoot,
      tailwind: false,
    })

    const bundle1 = await cfg.serializer.customSerializer(p('index.js'), [], graph, {})
    expect(upstreamCalls).toBe(1)
    expect(bundle1).toContain(`registerEncodedStyles(${JSON.stringify(expected.base64)}, 0)`)
    expect(bundle1).not.toContain(SHEET_PLACEHOLDER)
    // Original graph is NEVER mutated!
    expect(graph.dependencies.get(sheetFile)!.output[0]!.data.code).toContain(SHEET_PLACEHOLDER)

    // Dev reload case: sheetModule on disk already contains a previous base64 payload instead of placeholder.
    const staleBase64 = Buffer.from([1, 2, 3]).toString('base64')
    const reloadGraph = makeGraph(p('index.js'), {
      [p('index.js')]: { deps: [p('src/global.css'), p('src/Button.tsx')] },
      [p('src/Button.tsx')]: { deps: [p('src/Button.css')] },
      [p('src/global.css')]: { deps: [sheetFile] },
      [p('src/Button.css')]: { deps: [sheetFile] },
      [sheetFile]: { code: `(0,_sheet.registerEncodedStyles)("${staleBase64}",0);` },
    })
    const reloaded = await cfg.serializer.customSerializer(p('index.js'), [], reloadGraph, {})
    expect(reloaded).toBe(`(0,_sheet.registerEncodedStyles)("${expected.base64}",0);`)

    // Web platform: delegates untouched without compiling native stylesheet.
    const webGraph = makeGraph(
      p('index.js'),
      {
        [p('index.js')]: { deps: [p('src/global.css')] },
        [p('src/global.css')]: { deps: [sheetFile] },
        [sheetFile]: { code: placeholderSrc },
      },
      'web',
    )
    const webOut = await cfg.serializer.customSerializer(p('index.js'), [], webGraph, {})
    expect(webOut).toBe(placeholderSrc)

    // Explicit `options.input` absent from graph is prepended; present in graph stays at its DFS place.
    const withUnimportedInput = withNucss(
      {
        projectRoot,
        serializer: {
          customSerializer: (_ep, _pre, g) => g.dependencies.get(sheetFile)!.output[0]!.data.code!,
        },
      },
      { input: './src/global.css', tailwind: false, watch: false },
    )
    const onlyButtonGraph = makeGraph(p('index.js'), {
      [p('index.js')]: { deps: [p('src/Button.css')] },
      [p('src/Button.css')]: { deps: [sheetFile] },
      [sheetFile]: { code: placeholderSrc },
    })
    const withInputOut = await withUnimportedInput.serializer.customSerializer(p('index.js'), [], onlyButtonGraph, {})
    expect(withInputOut).toContain(`registerEncodedStyles(${JSON.stringify(expected.base64)}, 0)`)
  })

  test('dev watcher handles empty file list cleanly without options.input, updates on component CSS edit, and picks up newly added HMR CSS via discoveredFile', async () => {
    const projectRoot = makeTempProject({
      'src/global.css': '.global { opacity: 0.9; }\n',
      'src/Button.css': '.btn { opacity: 0.5; }\n',
      'mockUpstream.cjs': `module.exports = { transform: (args) => ({ src: args.src }), getCacheKey: () => 'dev-u1' };\n`,
    })
    const p = (rel: string) => join(projectRoot, rel)
    const sheetFile = p('node_modules/.cache/nucss/global.sheet.js')

    const cfg = withNucss(
      {
        projectRoot,
        transformer: { babelTransformerPath: p('mockUpstream.cjs') },
        serializer: {
          customSerializer: (_ep, _pre, g) => g.dependencies.get(sheetFile)!.output[0]!.data.code!,
        },
      },
      { tailwind: false, watch: true },
    )

    const watcher = getActiveGlobalCssWatcher(sheetFile)!
    expect(watcher).toBeDefined()

    // Before any serializer pass or discovered CSS: rebuild() is a clean no-op and leaves placeholder intact!
    const beforeAny = await watcher.rebuild()
    expect(beforeAny).toEqual({ updated: false, result: undefined })
    expect(readFileSync(sheetFile, 'utf8')).toContain(SHEET_PLACEHOLDER)

    // Initial bundle syncs DFS order to watcher; sheetFile on disk still holds the empty placeholder.
    const graph = makeGraph(p('index.js'), {
      [p('index.js')]: { deps: [p('src/global.css'), p('src/Button.css')] },
      [p('src/global.css')]: { deps: [sheetFile] },
      [p('src/Button.css')]: { deps: [sheetFile] },
      [sheetFile]: { code: readFileSync(sheetFile, 'utf8') },
    })
    await cfg.serializer.customSerializer(p('index.js'), [], graph, {})
    expect(watcher.getFiles()).toEqual([p('src/global.css'), p('src/Button.css')])

    // First rebuild writes disk because sheetFile still holds the empty placeholder (m3),
    // ensuring HMR re-adding CSS never serves an empty sheet; a second identical rebuild skips.
    const firstDiskSync = await watcher.rebuild()
    expect(firstDiskSync.updated).toBe(true)
    expect(readFileSync(sheetFile, 'utf8')).toContain(firstDiskSync.result!.base64)
    const unchanged = await watcher.rebuild()
    expect(unchanged.updated).toBe(false)

    // Edit component CSS -> watcher rebuilds single sheet in DFS order and writes sheetFile!
    writeFileSync(p('src/Button.css'), '.btn { opacity: 0.25; }\n')
    const afterEdit = await watcher.rebuild()
    expect(afterEdit.updated).toBe(true)
    expect(readFileSync(sheetFile, 'utf8')).toContain(afterEdit.result!.base64)

    // Hot-add a brand-new `src/Card.css` during HMR without full reload:
    // worker transforms `src/Card.css` and appends to discoveredFile; watcher picks it up!
    writeFileSync(p('src/Card.css'), '.card { display: flex; opacity: 0.75; }\n')
    const cardTransformed = transform({
      filename: 'src/Card.css',
      src: '.card { display: flex; opacity: 0.75; }\n',
      options: { projectRoot, dev: true, platform: 'ios' },
    }) as { src: string }
    expect(cardTransformed.src).toBe('import "../node_modules/.cache/nucss/global.sheet.js";\n')

    expect(watcher.getFiles()).toEqual([p('src/global.css'), p('src/Button.css'), p('src/Card.css')])
    const afterAdd = await watcher.rebuild()
    expect(afterAdd.updated).toBe(true)
    expect(afterAdd.result!.rules).toBe(3)
    expect(readFileSync(sheetFile, 'utf8')).toContain(afterAdd.result!.base64)

    // syncFromSerializer clears non-empty discoveredFile and skips writing when already empty (m1).
    const discoveredFile = p('node_modules/.cache/nucss/discovered-css.txt')
    expect(readFileSync(discoveredFile, 'utf8').length).toBeGreaterThan(0)
    watcher.syncFromSerializer([p('src/global.css'), p('src/Button.css'), p('src/Card.css')], afterAdd.result!.hash)
    expect(readFileSync(discoveredFile, 'utf8')).toBe('')
    const mtimeAfterClear = statSync(discoveredFile).mtimeMs
    await Bun.sleep(20)
    watcher.syncFromSerializer([p('src/global.css'), p('src/Button.css'), p('src/Card.css')], afterAdd.result!.hash)
    expect(statSync(discoveredFile).mtimeMs).toBe(mtimeAfterClear)
  })

  test('replaceSheetPayloadInCode handles runtime-safe placeholder, minified empty string, and existing base64 while preserving line count (M1, M2)', async () => {
    // Placeholder uses empty string `""` which decodes safely to Uint8Array(0) if ever executed directly.
    const placeholder = generatePlaceholderSheetModuleCode()
    expect(placeholder).toContain('registerEncodedStyles("", 0);')
    expect(decodeBase64('')).toEqual(new Uint8Array(0))

    const replaced = replaceSheetPayloadInCode(placeholder, 'AAAA')
    expect(replaced).toContain('registerEncodedStyles("AAAA", 0);')
    expect(replaced).not.toContain(SHEET_PLACEHOLDER)
    expect(replaced.split('\n').length).toBe(placeholder.split('\n').length)

    // Minified output where comments are stripped still replaces `""` cleanly.
    const minified = '(0,e.registerEncodedStyles)("",0);'
    expect(replaceSheetPayloadInCode(minified, 'CCCC==')).toBe('(0,e.registerEncodedStyles)("CCCC==",0);')

    const again = replaceSheetPayloadInCode(replaced, 'BBBB==')
    expect(again).toContain('registerEncodedStyles("BBBB==", 0);')
    expect(again.split('\n').length).toBe(placeholder.split('\n').length)

    // Repeated withNucss({ watch: true }) never clobbers an existing dev sheetFile on disk (M1),
    // while non-watch/production withNucss({ watch: false }) resets stale dev bytes back to the
    // safe empty placeholder (M2), and relative cacheFile resolves against projectRoot (m5).
    const projectRoot = makeTempProject({
      'src/global.css': '.ok { opacity: 0.8; }\n',
    })
    const customRelCache = '.cache/custom.sheet.js'
    const expectedCache = join(projectRoot, customRelCache)
    withNucss({ projectRoot }, { tailwind: false, watch: true, cacheFile: customRelCache })
    expect(statSync(expectedCache).isFile()).toBe(true)
    const populated = generateSheetModuleCode('AAAA', 0)
    writeFileSync(expectedCache, populated, 'utf8')
    withNucss({ projectRoot }, { tailwind: false, watch: true, cacheFile: customRelCache })
    expect(readFileSync(expectedCache, 'utf8')).toBe(populated)
    closeGlobalCssWatchers()

    // Production / non-watch config resets stale dev sheet back to the runtime-safe placeholder (M2).
    withNucss({ projectRoot }, { tailwind: false, watch: false, cacheFile: customRelCache })
    expect(readFileSync(expectedCache, 'utf8')).toBe(generatePlaceholderSheetModuleCode())

    const watcher = createGlobalCssWatcher({ projectRoot, cacheFile: customRelCache, tailwind: false })
    expect(watcher.cacheFile).toBe(expectedCache)
    watcher.close()

    // Serializer throws loudly if sheet module JS output has no injectable placeholder/call (M2).
    const badCfg = withNucss(
      {
        projectRoot,
        serializer: {
          customSerializer: (_ep, _pre, g) => g.dependencies.get(expectedCache)!.output[0]!.data.code!,
        },
      },
      { tailwind: false, watch: false, cacheFile: customRelCache },
    )
    const badGraph = makeGraph(join(projectRoot, 'index.js'), {
      [join(projectRoot, 'index.js')]: { deps: [join(projectRoot, 'src/global.css')] },
      [join(projectRoot, 'src/global.css')]: { deps: [expectedCache] },
      [expectedCache]: { code: '/* unexpected transform with no register call */' },
    })
    await expect(
      badCfg.serializer.customSerializer(join(projectRoot, 'index.js'), [], badGraph, {}),
    ).rejects.toThrow(/Failed to inject compiled stylesheet payload/)
  })

  test('lazy chunks (modulesOnly: true) report DFS CSS additively across reloads, while runModule: false full bundles still inject (B1, M1, m2, m4)', async () => {
    const projectRoot = makeTempProject({
      'src/global.css': '.global { opacity: 0.9; }\n',
      'src/Button.css': '.btn { opacity: 0.5; }\n',
      'src/Lazy.tsx': 'export const Lazy = () => null;\n',
      'src/LazyA.css': '.lazy-a { opacity: 0.4; }\n',
      'src/LazyB.css': '.lazy-b { opacity: 0.3; }\n',
    })
    const workspacePkg = mkdtempSync(join(tmpdir(), 'nucss-watchfolder-'))
    tempDirs.push(workspacePkg)
    const p = (rel: string) => join(projectRoot, rel)
    const sheetFile = p('node_modules/.cache/nucss/global.sheet.js')

    const cfg = withNucss(
      {
        projectRoot,
        watchFolders: [workspacePkg],
        serializer: {
          customSerializer: (_ep, _pre, g) => g.dependencies.get(sheetFile)?.output[0]?.data.code ?? '',
        },
      },
      { tailwind: false, watch: true },
    )
    const watcher = getActiveGlobalCssWatcher(sheetFile)!

    const placeholderSrc = readFileSync(sheetFile, 'utf8')
    const mainGraph = makeGraph(p('index.js'), {
      [p('index.js')]: { deps: [p('src/global.css'), p('src/Button.css')] },
      [p('src/global.css')]: { deps: [sheetFile] },
      [p('src/Button.css')]: { deps: [sheetFile] },
      [sheetFile]: { code: placeholderSrc },
    })
    // 1. Initial main bundle serializes [global.css, Button.css].
    const mainOut = await cfg.serializer.customSerializer(p('index.js'), [], mainGraph, {
      modulesOnly: false,
      runModule: true,
    })
    expect(mainOut).not.toContain('registerEncodedStyles("", 0)')
    expect(watcher.getFiles()).toEqual([p('src/global.css'), p('src/Button.css')])

    // 2. Lazy split chunk (`modulesOnly: true`) delegates chunk output untouched AND records its
    //    DFS-ordered CSS files additively on the watcher without clobbering `graphFiles`.
    const chunkGraph = makeGraph(p('src/Lazy.tsx'), {
      [p('src/Lazy.tsx')]: { deps: [p('src/LazyA.css'), p('src/LazyB.css')] },
      [p('src/LazyA.css')]: { deps: [sheetFile] },
      [p('src/LazyB.css')]: { deps: [sheetFile] },
      [sheetFile]: { code: placeholderSrc },
    })
    const chunkModulesOnly = await cfg.serializer.customSerializer(p('src/Lazy.tsx'), [], chunkGraph, {
      modulesOnly: true,
      runModule: false,
    })
    expect(chunkModulesOnly).toBe(placeholderSrc)
    expect(watcher.getFiles()).toEqual([
      p('src/global.css'),
      p('src/Button.css'),
      p('src/LazyA.css'),
      p('src/LazyB.css'),
    ])

    // Watcher compiles all 4 stylesheets and writes global.sheet.js.
    const withChunk = await watcher.rebuild()
    expect(withChunk.updated).toBe(true)
    expect(withChunk.result!.rules).toBe(4)
    const diskBytesAfterChunk = readFileSync(sheetFile, 'utf8')

    // 3. Full app reload (`r`): main bundle re-serializes with main graph `[global.css, Button.css]`.
    //    Dev serializer appends recorded chunk CSS (`LazyA.css`, `LazyB.css`) directly into the
    //    reloaded bundle so lazy components are already styled on reload (M1), and `watcher.getFiles()`
    //    retains all 4 files.
    const reloadedMainOut = await cfg.serializer.customSerializer(p('index.js'), [], mainGraph, {
      modulesOnly: false,
      runModule: true,
    })
    expect(reloadedMainOut).toContain(`registerEncodedStyles(${JSON.stringify(withChunk.result!.base64)}, 0)`)
    expect(watcher.getFiles()).toEqual([
      p('src/global.css'),
      p('src/Button.css'),
      p('src/LazyA.css'),
      p('src/LazyB.css'),
    ])
    // Because the reloaded bundle already delivered the 4-file hash and disk has it too, no-op rebuild skips.
    expect((await watcher.rebuild()).updated).toBe(false)

    // 4. If runtime ever served a different hash than what is already on disk (`lastServedHash !== lastDiskHash`),
    //    `rebuild()` writes strictly DIFFERENT bytes (monotonic revision comment) so Metro's SHA-1 delta check
    //    emits an HMR update instead of dropping it as unchanged (M1).
    watcher.syncFromSerializer([p('src/global.css'), p('src/Button.css')], 'stale-main-only-hash')
    const redelivered = await watcher.rebuild()
    expect(redelivered.updated).toBe(true)
    const diskBytesAfterRedeliver = readFileSync(sheetFile, 'utf8')
    expect(diskBytesAfterRedeliver).not.toBe(diskBytesAfterChunk)
    expect(diskBytesAfterRedeliver).toContain('// nucss-hmr-rev: 1')
    expect(diskBytesAfterRedeliver).toContain(withChunk.result!.base64)
    expect((await watcher.rebuild()).updated).toBe(false)

    // A second diverged rewrite increments to `rev: 2` so consecutive same-hash rewrites never repeat bytes.
    watcher.syncFromSerializer([p('src/global.css'), p('src/Button.css')], 'stale-main-only-hash-2')
    const redelivered2 = await watcher.rebuild()
    expect(redelivered2.updated).toBe(true)
    const diskBytesAfterRedeliver2 = readFileSync(sheetFile, 'utf8')
    expect(diskBytesAfterRedeliver2).not.toBe(diskBytesAfterRedeliver)
    expect(diskBytesAfterRedeliver2).toContain('// nucss-hmr-rev: 2')

    // 5. If the lazy chunk later drops all its CSS imports, reporting an empty list clears the stale entry.
    const emptyChunkGraph = makeGraph(p('src/Lazy.tsx'), {
      [p('src/Lazy.tsx')]: { deps: [] },
    })
    await cfg.serializer.customSerializer(p('src/Lazy.tsx'), [], emptyChunkGraph, {
      modulesOnly: true,
      runModule: false,
    })
    expect(watcher.getFiles()).toEqual([p('src/global.css'), p('src/Button.css')])

    // Full bundle with `modulesOnly: false, runModule: false` MUST still get injected CSS (m2).
    const fullNoRun = await cfg.serializer.customSerializer(p('index.js'), [], mainGraph, {
      modulesOnly: false,
      runModule: false,
    })
    expect(fullNoRun).not.toContain('registerEncodedStyles("", 0)')
  })

  test('createNucssSerializer delegates to real installed Metro default serializer (baseJSBundle + bundleToString) when no upstream customSerializer is set', async () => {
    const benchMetroDir = resolve(packageRoot, '../../apps/rn-lite-bench/node_modules/metro')
    let hasMetro = false
    try {
      hasMetro = statSync(benchMetroDir).isDirectory()
    } catch {
      hasMetro = false
    }
    const projectRoot = makeTempProject({
      'src/global.css': '.a { opacity: 0.9; }\n',
      'src/Button.css': '.b { opacity: 0.4; }\n',
    })
    if (hasMetro) {
      symlinkSync(benchMetroDir, join(projectRoot, 'node_modules/metro'))
    } else {
      // Minimal stub implementing Metro >=0.83 `exports: { "./private/*": "./src/*.js" }` contract
      // when `apps/rn-lite-bench/node_modules/metro` is not installed (e.g. fresh CI worktree).
      const metroStub = join(projectRoot, 'node_modules/metro')
      mkdirSync(join(metroStub, 'src/DeltaBundler/Serializers'), { recursive: true })
      mkdirSync(join(metroStub, 'src/lib'), { recursive: true })
      writeFileSync(
        join(metroStub, 'package.json'),
        JSON.stringify({ name: 'metro', version: '0.87.3', exports: { './private/*': './src/*.js' } }),
      )
      writeFileSync(
        join(metroStub, 'src/DeltaBundler/Serializers/baseJSBundle.js'),
        `exports.default = function baseJSBundle(_entry, _pre, graph, opts) {
          return { pre: '', post: '', modules: [...graph.dependencies.values()].map((m) => [opts.createModuleId(m.path), m.output[0].data.code]) };
        };\n`,
      )
      writeFileSync(
        join(metroStub, 'src/lib/bundleToString.js'),
        `exports.default = function bundleToString(b) { return { code: b.modules.map(([, c]) => c).join('\\n') }; };\n`,
      )
    }
    const p = (rel: string) => join(projectRoot, rel)
    const sheetFile = p('node_modules/.cache/nucss/global.sheet.js')
    mkdirSync(dirname(sheetFile), { recursive: true })
    const sheetCode = `__d(function(g,r,i,a,m,e,d){(0,r(d[0]).registerEncodedStyles)("${SHEET_PLACEHOLDER}",0);});`
    writeFileSync(sheetFile, sheetCode)

    const serializer = createNucssSerializer({
      projectRoot,
      sheetFile,
      tailwind: false,
    })

    const graph = makeGraph(p('index.js'), {
      [p('index.js')]: {
        deps: [p('src/global.css'), p('src/Button.css')],
        code: '__d(function(g,r,i,a,m,e,d){r(d[0]);r(d[1]);});',
      },
      [p('src/global.css')]: {
        deps: [sheetFile],
        code: '__d(function(g,r,i,a,m,e,d){r(d[0]);});',
      },
      [p('src/Button.css')]: {
        deps: [sheetFile],
        code: '__d(function(g,r,i,a,m,e,d){r(d[0]);});',
      },
      [sheetFile]: { code: sheetCode },
    })

    const ids = new Map<string, number>()
    const createModuleId = (abs: string) => {
      let id = ids.get(abs)
      if (id === undefined) {
        id = ids.size
        ids.set(abs, id)
      }
      return id
    }
    const bundleCode = await serializer(p('index.js'), [], graph, {
      asyncRequireModulePath: 'metro-runtime/src/modules/asyncRequire',
      createModuleId,
      dev: false,
      getRunModuleStatement: (id: number) => `__r(${id});`,
      globalPrefix: '',
      includeAsyncPaths: false,
      modulesOnly: false,
      processModuleFilter: () => true,
      projectRoot,
      runBeforeMainModule: [],
      runModule: true,
      serverRoot: projectRoot,
      shouldAddToIgnoreList: () => false,
    })

    const expected = await compileStylesheetsAsync({
      files: [p('src/global.css'), p('src/Button.css')],
      projectRoot,
      tailwind: false,
    })
    expect(typeof bundleCode).toBe('string')
    expect(bundleCode as string).toContain(expected.base64)
    expect(bundleCode as string).not.toContain(SHEET_PLACEHOLDER)
  })
})

describe('zero-Babel JSX runtime redirect in resolver.resolveRequest', () => {
  test('redirects react/jsx-runtime and react/jsx-dev-runtime for app files (native vs web) and respects jsxRuntime: false', () => {
    const projectRoot = makeTempProject({
      'src/App.tsx': 'export const App = () => null;\n',
      'src/my_node_modules_helper.tsx': 'export const Helper = () => null;\n',
      'node_modules/third-party/Button.js': 'export const Button = () => null;\n',
    })
    const fallback = { type: 'sourceFile' as const, filePath: '/react/jsx-runtime.js' }
    const callResolve = (
      cfg: ReturnType<typeof withNucss>,
      originModulePath: string | undefined,
      moduleName: string,
      platform: string | null,
    ) =>
      cfg.resolver.resolveRequest(
        {
          originModulePath,
          resolveRequest: () => fallback,
        },
        moduleName,
        platform,
      )

    const cfg = withNucss({ projectRoot }, { tailwind: false, watch: false })
    const appPath = join(projectRoot, 'src/App.tsx')

    // Native (ios / android) -> jsx-runtime.ts / jsx-dev-runtime.ts
    expect(callResolve(cfg, appPath, 'react/jsx-runtime', 'ios')).toEqual({
      type: 'sourceFile',
      filePath: realpathSync(resolve(packageRoot, 'jsx-runtime.ts')),
    })
    expect(callResolve(cfg, appPath, 'react/jsx-dev-runtime', 'android')).toEqual({
      type: 'sourceFile',
      filePath: realpathSync(resolve(packageRoot, 'jsx-dev-runtime.ts')),
    })

    // Web -> web/jsx-runtime.js / web/jsx-dev-runtime.js
    expect(callResolve(cfg, appPath, 'react/jsx-runtime', 'web')).toEqual({
      type: 'sourceFile',
      filePath: realpathSync(resolve(packageRoot, 'web/jsx-runtime.js')),
    })
    expect(callResolve(cfg, appPath, 'react/jsx-dev-runtime', 'web')).toEqual({
      type: 'sourceFile',
      filePath: realpathSync(resolve(packageRoot, 'web/jsx-dev-runtime.js')),
    })

    // Path segment boundary: `my_node_modules_helper.tsx` is app code, NOT node_modules.
    expect(callResolve(cfg, join(projectRoot, 'src/my_node_modules_helper.tsx'), 'react/jsx-runtime', 'ios')).toEqual({
      type: 'sourceFile',
      filePath: realpathSync(resolve(packageRoot, 'jsx-runtime.ts')),
    })

    // node_modules/ third-party library passes through untouched.
    expect(callResolve(cfg, join(projectRoot, 'node_modules/third-party/Button.js'), 'react/jsx-runtime', 'ios')).toEqual(
      fallback,
    )

    // Missing originModulePath passes through untouched.
    expect(callResolve(cfg, undefined, 'react/jsx-runtime', 'ios')).toEqual(fallback)

    // Unrelated module specifier passes through untouched.
    expect(callResolve(cfg, appPath, 'react', 'ios')).toEqual(fallback)

    // Opt-out via `jsxRuntime: false` (e.g. for `withCss()`-only projects).
    const cfgOptOut = withNucss({ projectRoot }, { tailwind: false, watch: false, jsxRuntime: false })
    expect(callResolve(cfgOptOut, appPath, 'react/jsx-runtime', 'ios')).toEqual(fallback)
    expect(callResolve(cfgOptOut, appPath, 'react/jsx-dev-runtime', 'web')).toEqual(fallback)
  })

  test('never recurses on @nucss/rn-lite internal files (even with jsxInclude: () => true), supports jsxInclude and symlinked workspace packages', () => {
    const projectRoot = makeTempProject({
      'node_modules/@acme/ui/Button.js': 'export const Button = () => null;\n',
      'node_modules/other-lib/Card.js': 'export const Card = () => null;\n',
      'node_modules/@nucss/rn-lite/jsx-runtime.ts': '// duplicate copy\n',
    })
    // Workspace package outside node_modules, symlinked into node_modules/@workspace/kit
    const workspacePkg = mkdtempSync(join(tmpdir(), 'nucss-workspace-kit-'))
    tempDirs.push(workspacePkg)
    writeFileSync(join(workspacePkg, 'Chip.tsx'), 'export const Chip = () => null;\n')
    mkdirSync(join(projectRoot, 'node_modules/@workspace'), { recursive: true })
    symlinkSync(workspacePkg, join(projectRoot, 'node_modules/@workspace/kit'))

    const fallback = { type: 'sourceFile' as const, filePath: '/real-react/jsx-runtime.js' }
    const callResolve = (
      cfg: ReturnType<typeof withNucss>,
      originModulePath: string,
      moduleName: string,
      platform: string | null = 'ios',
    ) =>
      cfg.resolver.resolveRequest(
        { originModulePath, resolveRequest: () => fallback },
        moduleName,
        platform,
      )

    // Recursion guard: own jsx-runtime files (native & web) and duplicate node_modules/@nucss/rn-lite
    // MUST ALWAYS delegate to real React, even with `jsxInclude: () => true`!
    const cfgBroad = withNucss({ projectRoot }, { tailwind: false, watch: false, jsxInclude: () => true })
    for (const selfFile of [
      resolve(packageRoot, 'jsx-runtime.ts'),
      resolve(packageRoot, 'jsx-dev-runtime.ts'),
      resolve(packageRoot, 'web/jsx-runtime.js'),
      resolve(packageRoot, 'web/jsx-dev-runtime.js'),
      join(projectRoot, 'node_modules/@nucss/rn-lite/jsx-runtime.ts'),
    ]) {
      expect(callResolve(cfgBroad, selfFile, 'react/jsx-runtime', 'ios')).toEqual(fallback)
      expect(callResolve(cfgBroad, selfFile, 'react/jsx-dev-runtime', 'web')).toEqual(fallback)
    }

    // Selective `jsxInclude` opts in `node_modules/@acme/ui` while skipping `other-lib`.
    const cfgSelective = withNucss(
      { projectRoot },
      {
        tailwind: false,
        watch: false,
        jsxInclude: (filePath) => filePath.includes('@acme/ui'),
      },
    )
    expect(callResolve(cfgSelective, join(projectRoot, 'node_modules/@acme/ui/Button.js'), 'react/jsx-runtime', 'ios')).toEqual({
      type: 'sourceFile',
      filePath: realpathSync(resolve(packageRoot, 'jsx-runtime.ts')),
    })
    expect(callResolve(cfgSelective, join(projectRoot, 'node_modules/other-lib/Card.js'), 'react/jsx-runtime', 'ios')).toEqual(
      fallback,
    )

    // Symlinked workspace package whose realpath is outside node_modules is automatically included
    // even WITHOUT `jsxInclude`!
    const cfgDefault = withNucss({ projectRoot }, { tailwind: false, watch: false })
    expect(
      callResolve(cfgDefault, join(projectRoot, 'node_modules/@workspace/kit/Chip.tsx'), 'react/jsx-runtime', 'ios'),
    ).toEqual({
      type: 'sourceFile',
      filePath: realpathSync(resolve(packageRoot, 'jsx-runtime.ts')),
    })
  })
})
