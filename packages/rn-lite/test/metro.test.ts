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
  compileGlobalCss,
  compileGlobalCssAsync,
  compileRnLite,
  createGlobalCssWatcher,
  getActiveGlobalCssWatcher,
  resolveRnPrivateInterfacePath,
  shutdownTailwindWorker,
  withNucss,
} from '../metro/index.js'
import { appFiles, appName } from '../metro/compiler.js'
import { runTailwindSync } from '../metro/tailwindWorker.js'
import {
  classOfRuleAt,
  getCacheKey,
  NUC_RN_LITE_METRO_ENV,
  reportCompileWarnings,
  resetBlamedClasses,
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

function makeTempProject(files: Record<string, string>, opts?: { rnVersion?: '0.88' | '0.82' | 'none'; withTailwind?: boolean }): string {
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
  } else if (rnMode === '0.82') {
    const rnDir = join(dir, 'node_modules/react-native')
    const privDir = join(rnDir, 'Libraries/ReactPrivate')
    const coreDir = join(rnDir, 'Libraries/Core')
    mkdirSync(privDir, { recursive: true })
    mkdirSync(coreDir, { recursive: true })
    writeFileSync(join(rnDir, 'package.json'), JSON.stringify({ name: 'react-native', version: '0.82.0' }))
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
  test('package has zero @nucss/core imports and zero forbidden bridge identifiers', () => {
    const files = collectSourceFiles(packageRoot)
    expect(files.length).toBeGreaterThan(10)
    for (const file of files) {
      const content = readFileSync(file, 'utf8')
      expect(content).not.toMatch(/['"]@nucss\/core/)
      expect(content).not.toMatch(/\bbridge\b/i)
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

    // Second independent CSS file is rejected.
    expect(() =>
      compileGlobalCss({
        file: 'other.css',
        projectRoot,
        allowedInput: 'global.css',
        tailwind: false,
      }),
    ).toThrow(/Only one global CSS file is supported/)
  })

  test('compileGlobalCss runs @nucss/tailwind/metro synchronously via worker_threads without @nucss/core', () => {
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
        const left = built.result.warnings.filter((w: { message: string }) => w.message.includes('the class is left out'))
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

  test('withNucss configures sourceExts/assetExts, getModulesRunBeforeMainModule order, and RN 0.88+ vs 0.82–0.87 private interface resolution', () => {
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

    // resolveRequest redirects privateInterfaceTarget.ts from src/runtime.ts...
    const redirected88 = cfg88.resolver!.resolveRequest!(
      {
        originModulePath: resolve(packageRoot, 'src/runtime.ts'),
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
        originModulePath: resolve(packageRoot, 'src/index.ts'),
        resolveRequest: () => fallbackSentinel,
      },
      './privateInterface.ts',
      'ios',
    )
    expect(keptPublic).toEqual(fallbackSentinel)

    // RN 0.82–0.87 project
    const dir82 = makeTempProject({}, { rnVersion: '0.82' })
    const resolved82 = resolveRnPrivateInterfacePath(dir82)
    expect(resolved82).toBe(
      join(dir82, 'node_modules/react-native/Libraries/ReactPrivate/ReactNativePrivateInterface.js'),
    )

    const cfg82 = withNucss({ projectRoot: dir82 }, { watch: false })
    const redirected82 = cfg82.resolver!.resolveRequest!(
      {
        originModulePath: resolve(packageRoot, 'src/runtime.ts'),
        resolveRequest: () => ({ type: 'empty' }),
      },
      './privateInterfaceTarget',
      'android',
    )
    expect(redirected82).toEqual({ type: 'sourceFile', filePath: resolved82 })

    // Missing react-native private interface gives clear diagnostic
    const dirMissing = makeTempProject({}, { rnVersion: 'none' })
    expect(() => resolveRnPrivateInterfacePath(dirMissing)).toThrow(/React Native >=0\.82\.0/)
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
    expect(unchanged.result.hash).toBe(first.result.hash)
    expect(statSync(watcher.cacheFile).mtimeMs).toBe(mtime1)

    // Adding a new utility class updates the compiled stylesheet hash and writes the cache file!
    await Bun.sleep(25)
    writeFileSync(
      join(projectRoot, 'src/App.tsx'),
      `export const App = () => <View className="flex p-4 bg-emerald-500" />\n`,
    )
    const updated = await watcher.rebuild()
    expect(updated.updated).toBe(true)
    expect(updated.result.hash).not.toBe(first.result.hash)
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
    const rnPkgDir = join(nmProject, 'node_modules/@nucss/rn-lite')
    mkdirSync(join(rnPkgDir, 'metro'), { recursive: true })
    mkdirSync(join(rnPkgDir, 'src'), { recursive: true })
    cpSync(resolve(packageRoot, 'package.json'), join(rnPkgDir, 'package.json'))
    for (const f of ['index.js', 'compiler.js', 'transformer.js', 'metroWorker.js', 'tailwindWorker.js', 'webPlatform.js', 'nuc_css.wasm']) {
      cpSync(resolve(packageRoot, 'metro', f), join(rnPkgDir, 'metro', f))
    }
    cpSync(resolve(packageRoot, 'src/bootstrap.ts'), join(rnPkgDir, 'src/bootstrap.ts'))
    cpSync(resolve(packageRoot, 'src/privateInterfaceTarget.ts'), join(rnPkgDir, 'src/privateInterfaceTarget.ts'))

    const twPkgDir = join(nmProject, 'node_modules/@nucss/tailwind')
    mkdirSync(twPkgDir, { recursive: true })
    for (const f of ['package.json', 'index.css', 'base.css', 'variants.css', 'roles.css', 'hairline.css', 'react-native-web.css', 'core.mjs', 'metro.js']) {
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
        }, { input: './global.css', watch: false });
        const transformer = require(cfg.transformer.babelTransformerPath);
        const transformed = transformer.transform({
          filename: 'global.css',
          src: '@import "@nucss/tailwind";\\n',
          options: { projectRoot: ${JSON.stringify(nmProject)}, dev: false },
        });
        const cacheKey = transformer.getCacheKey();
        await metro.shutdownTailwindWorker();
        console.log(JSON.stringify({
          metroSame: metro.withNucss === metroEsm.withNucss,
          twSame: tw.createMetroTailwind === twEsm.createMetroTailwind,
          isJsTransformer: cfg.transformer.babelTransformerPath.endsWith('transformer.js'),
          transformedOk: transformed.ok === true && transformed.src.includes('registerEncodedStyles('),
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

    // Synchronous compile wrote cacheFile and returned a relative import specifier.
    expect(statSync(cacheFile).isFile()).toBe(true)
    expect(readFileSync(cacheFile, 'utf8')).toContain('registerEncodedStyles(')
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
      'global.css': '.a { display: flex; }\n',
      'mockTw.mjs': [
        'let factoryCalls = 0;',
        'export function getFactoryCalls() { return factoryCalls; }',
        'export function createMetroTailwind() {',
        '  factoryCalls += 1;',
        '  return async ({ css }) => ({ css, dependencies: [] });',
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
    writeFileSync(join(projectRoot, 'global.css'), '.a { display: flex; opacity: 0.5; }\n')
    await watcher.rebuild()
    watcher.close()

    const mod = (await import(mockTwPath)) as { getFactoryCalls: () => number }
    expect(mod.getFactoryCalls()).toBe(1)
  })

  test('transformer locks first CSS entry when input is omitted and getCacheKey tracks cacheFile and silentWarnings (M4)', () => {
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

    // First CSS file is accepted and locked.
    transform({
      filename: 'first.css',
      src: '.first { display: flex; }\n',
      options: { projectRoot, dev: false },
    })
    // Re-transforming the same first CSS file succeeds.
    transform({
      filename: 'first.css',
      src: '.first { display: flex; opacity: 0.9; }\n',
      options: { projectRoot, dev: false },
    })
    // A second independent CSS file is rejected even when options.input was omitted.
    expect(() =>
      transform({
        filename: 'second.css',
        src: '.second { opacity: 0.5; }\n',
        options: { projectRoot, dev: false },
      }),
    ).toThrow(/Only one global CSS file is supported/)

    // getCacheKey changes when cacheFile or silentWarnings change.
    const keyBase = getCacheKey()
    process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
      projectRoot,
      upstreamTransformerPath: join(projectRoot, 'mockUpstream.cjs'),
      tailwind: false,
      cacheFile: join(projectRoot, 'node_modules/.cache/nucss/global.sheet.js'),
    })
    const keyWithCache = getCacheKey()
    expect(keyWithCache).not.toBe(keyBase)

    process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify({
      projectRoot,
      upstreamTransformerPath: join(projectRoot, 'mockUpstream.cjs'),
      tailwind: false,
      cacheFile: join(projectRoot, 'node_modules/.cache/nucss/global.sheet.js'),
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

    // Native (iOS): compiles CSS BEFORE Expo worker and passes `${filename}.js` so Expo does not stub it.
    const iosRes = (await workerTransform(
      {},
      projectRoot,
      'src/global.css',
      cssBuf,
      { dev: false, platform: 'ios', type: 'module' },
    )) as { filename: string; text: string; stubbedByExpo: boolean }
    expect(iosRes.stubbedByExpo).toBe(false)
    expect(iosRes.filename).toBe('src/global.css.js')
    expect(iosRes.text).toContain('registerEncodedStyles(')
    expect(iosRes.text).toContain(`import '@nucss/rn-lite/bootstrap';`)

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
    const nativeCssRes = (await workerTransform(
      {},
      projectRoot,
      'src/global.css',
      cssBuf,
      { dev: false, platform: 'ios', type: 'module' },
    )) as { output: Array<{ data: { __nucssNoCache?: boolean } }> }
    expect(nativeCssRes.output[0]!.data.__nucssNoCache).toBe(true)

    // Production native CSS output is NOT persisted to the cache store; ordinary JS modules ARE cached.
    cfg.cacheStores[0]!.set('css-key', nativeCssRes)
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
      expect(warnings[0]).toContain('Overlay.module.css is not the global stylesheet')
      expect(warnings[0]).toContain("withNucss(config, { input: '...' })")

      // The configured input still compiles, and another project stylesheet is still an error.
      expect(run('src/global.css').src).toContain('registerEncodedStyles(')
      writeFileSync(join(projectRoot, 'src/other.css'), '.other { opacity: 1; }\n')
      expect(() => run('src/other.css')).toThrow(/Only one global CSS file is supported/)

      // Without a configured input, dependency CSS seen first does not become the global stylesheet.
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
