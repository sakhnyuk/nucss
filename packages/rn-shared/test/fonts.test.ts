import { afterEach, expect, mock, test } from 'bun:test'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { compileStylesheets, compileStylesheetsAsync } from '../metro/transformer.js'
import { createGlobalCssWatcher } from '../metro/index.js'
import { replaceSheetPayloadInCode } from '../metro/serializer.js'
import { registerEncodedStyles, resetRegisteredStyles } from '../src/sheet.ts'
import type { NucRnRuntime } from '../src/nativeRuntime.ts'

function setFontModule(mod: { registerFont?: (data: string, family: string, embedded: string, alias: string, style: number) => string }) {
  mock.module('react-native', () => ({ TurboModuleRegistry: { get: () => mod } }))
}

const fonts = resolve(import.meta.dir, '../../../bench/harness/fonts')
const regular = join(fonts, 'NucTest-Regular.ttf')
const bold = join(fonts, 'NucTest-Bold.ttf')
const regular64 = readFileSync(regular).toString('base64')
let temp: string

function fixture() {
  temp = mkdtempSync(join(tmpdir(), 'nucss-font-'))
  const projectRoot = join(temp, 'app')
  mkdirSync(join(projectRoot, 'styles'), { recursive: true })
  copyFileSync(regular, join(projectRoot, 'a.ttf'))
  copyFileSync(bold, join(projectRoot, 'b.ttf'))
  writeFileSync(join(projectRoot, 'app.css'), '@import "./styles/type.css"; .title { font-family: Brand }')
  writeFileSync(join(projectRoot, 'styles/type.css'), `
    @font-face { font-family: Brand; src: url(../a.ttf) }
    @font-face { font-family: Brand; src: url(../b.ttf); font-weight: bold }
    @font-face { font-family: "Other"; src: url(../a.ttf) }`)
  return { projectRoot, files: ['app.css'], tailwind: false as const, silentWarnings: true }
}

afterEach(() => {
  if (temp) rmSync(temp, { recursive: true, force: true })
  delete globalThis.__nucRn
  setFontModule({})
  resetRegisteredStyles()
})

for (const target of ['rn-full', 'rn-lite'] as const) {
  test(`${target} Hot CSS replaces and removes aliases without changing the compiled style bytes`, async () => {
    const { projectRoot } = fixture()
    const css = join(projectRoot, 'styles/type.css')
    writeFileSync(css, '@font-face {font-family: Brand; src: url(../a.ttf)}')
    const watcher = createGlobalCssWatcher({ projectRoot, input: 'app.css', target, tailwind: false })
    const calls: string[] = []
    setFontModule({ registerFont(data, family, _embedded, alias, style) {
      expect(family).toBe('Brand')
      expect(style).toBe(0)
      calls.push(data === regular64 ? 'regular' : 'replacement')
      return alias
    } })
    const sheets: { bytes: Uint8Array; alias: string | undefined }[] = []
    globalThis.__nucRn = {
      registerStyles(bytes, aliases) {
        if (typeof bytes === 'string') throw new Error('Expected decoded stylesheet bytes')
        sheets.push({ bytes, alias: aliases?.brand?.[0] })
        calls.push('sheet')
        return true
      },
    } as NucRnRuntime

    async function update() {
      const { updated, result } = await watcher.rebuild()
      expect(updated).toBe(true)
      const code = readFileSync(watcher.cacheFile, 'utf8')
      const encoded = result!.payload ?? result!.base64
      expect(code).toContain(encoded)
      expect(registerEncodedStyles(encoded)).toBe(true)
      expect((await watcher.rebuild()).updated).toBe(false)
      expect(registerEncodedStyles(encoded)).toBe(false)
    }

    try {
      await update()
      copyFileSync(bold, join(projectRoot, 'a.ttf'))
      await update()
      writeFileSync(css, '/* Restore the app font. */')
      setFontModule({})
      await update()
      expect(calls).toEqual(['regular', 'sheet', 'replacement', 'sheet', 'sheet'])
      expect(sheets[0]!.alias).toStartWith('nucss-')
      expect(sheets[1]!.alias).toStartWith('nucss-')
      expect(sheets[1]!.alias).not.toEqual(sheets[0]!.alias)
      expect(sheets[2]!.alias).toBeUndefined()
      expect(sheets[1]!.bytes).toEqual(sheets[0]!.bytes)
      expect(sheets[2]!.bytes).toEqual(sheets[0]!.bytes)
    } finally {
      watcher.close()
    }
  })

  test(`${target} adding bold to the mounted family changes its native face without a style change`, () => {
    const opts = fixture()
    const regular = '@font-face {font-family: Brand; src: url(a.ttf)}'
    const bold = '@font-face {font-family: Brand; src: url(b.ttf); font-weight: 700}'
    const compile = (css: string) => compileStylesheets({
      ...opts, target, files: [{ file: 'app.css', css: css + '.title {font-family: Brand; font-weight: 700}' }],
    })
    const first = compile(regular)
    const next = compile(regular + bold)
    expect(first.bytes).toEqual(next.bytes)
    setFontModule({ registerFont(_data, _family, _embedded, _alias, style) {
      return style === 1 ? 'NucTest-Bold' : 'NucTest-Regular'
    } })
    const names: string[][] = []
    globalThis.__nucRn = {
      registerStyles(_bytes, aliases) {
        names.push(aliases!.brand!)
        return true
      },
    } as NucRnRuntime
    expect(registerEncodedStyles(first.payload!)).toBe(true)
    expect(registerEncodedStyles(next.payload!)).toBe(true)
    expect(names).toEqual([
      ['NucTest-Regular', '', '', ''],
      ['NucTest-Regular', 'NucTest-Bold', '', ''],
    ])
  })

  test(`${target} registers imported faces before the sheet, once per payload, and tracks file changes`, async () => {
    const options = { ...fixture(), target }
    const r = compileStylesheets(options)
    expect(r.warnings).toEqual([])
    expect(r.dependencies.map(d => d.split('/').pop()).sort()).toEqual(['a.ttf', 'b.ttf', 'type.css'])
    expect(r.payload!.split(regular64)).toHaveLength(2)
    expect(r.payload).not.toContain(options.projectRoot)
    expect((await compileStylesheetsAsync(options)).payload).toEqual(r.payload)
    const calls: string[] = []
    setFontModule({
      registerFont(data, family, embedded, alias, style) {
        expect(embedded).toBe('NucTest')
        expect(alias).toStartWith('nucss-')
        expect(data).toBe(style === 1 ? readFileSync(bold).toString('base64') : regular64)
        calls.push(family + style)
        return style === 1 ? 'NucTest-Bold' : 'NucTest-Regular'
      },
    })
    globalThis.__nucRn = {
      registerStyles(bytes, aliases) {
        expect(bytes).toEqual(r.bytes)
        expect(aliases).toEqual({
          brand: ['NucTest-Regular', 'NucTest-Bold', '', ''],
          other: ['NucTest-Regular', '', '', ''],
        })
        calls.push('sheet')
        return true
      },
    } as NucRnRuntime
    expect(registerEncodedStyles(r.payload!)).toBe(true)
    expect(registerEncodedStyles(r.payload!)).toBe(false)
    expect(calls).toEqual(['Brand0', 'Brand1', 'Other0', 'sheet'])
    copyFileSync(bold, join(options.projectRoot, 'a.ttf'))
    const updated = compileStylesheets(options)
    expect(updated.hash).not.toBe(r.hash)
    expect(updated.bytes).toEqual(r.bytes)
    expect(replaceSheetPayloadInCode(r.code, updated.payload!)).toBe(updated.code)
    expect(replaceSheetPayloadInCode(updated.code, r.base64)).not.toContain(':F1:')
  })
}

test('missing, variable, invalid, and out-of-project sources warn without losing a usable fallback', () => {
  const options = fixture()
  const { projectRoot } = options
  const outside = join(temp, 'outside.ttf')
  copyFileSync(bold, outside)
  symlinkSync(outside, join(projectRoot, 'symlink.ttf'))
  copyFileSync(join(fonts, 'NucTest-Variable.ttf'), join(projectRoot, 'variable.ttf'))
  writeFileSync(join(projectRoot, 'invalid.ttf'), 'not a font')
  for (const source of ['missing.ttf', 'symlink.ttf', outside, '../outside.ttf', 'invalid.ttf', 'variable.ttf']) {
    const css = `@font-face {font-family: A; src:url("${source}"),url(a.ttf)}`
    const result = compileStylesheets({ ...options, files: [{ file: 'app.css', css }] })
    expect(result.warnings).toHaveLength(1)
    expect(result.payload).toContain(regular64)
    expect(result.payload).not.toContain(readFileSync(bold).toString('base64'))
  }
})

test('an imported OTF stays inside the project even after resolving parent paths', () => {
  const options = fixture()
  const otf = join(fonts, 'NucTest-Features.otf')
  copyFileSync(otf, join(options.projectRoot, 'face.otf'))
  copyFileSync(regular, join(temp, 'outside.ttf'))
  writeFileSync(join(options.projectRoot, 'styles/type.css'), `
    @font-face { font-family: Brand; src: url(../../outside.ttf), url(../face.otf) format(opentype) }`)
  const result = compileStylesheets(options)
  expect(result.warnings).toHaveLength(1)
  expect(result.warnings[0]!.file).toBe('styles/type.css')
  expect(result.payload).toContain(readFileSync(otf).toString('base64'))
  expect(result.payload).not.toContain(regular64)
})

test('unsupported files alone leave the sheet payload unchanged', () => {
  const opts = fixture()
  for (const src of ['missing.ttf', 'missing.woff2']) {
    const css = `@font-face{font-family:A;src:url(${src})}`
    const result = compileStylesheets({ ...opts, files: [{ file: 'app.css', css }] })
    expect(result.payload).toBeUndefined()
    expect(result.warnings).toHaveLength(1)
    expect(result.code).not.toContain(':F1:')
  }
})

test('a native failure tries the next file, and an old native app gets an actionable error', () => {
  const opts = fixture()
  const css = '@font-face{font-family:"O\'Brien";src:url(b.ttf),url(a.ttf)}'
  const r = compileStylesheets({ ...opts, files: [{ file: 'app.css', css }] })
  expect(r.payload).not.toContain("'")
  setFontModule({})
  expect(() => registerEncodedStyles(r.payload!)).toThrow('Rebuild the native app')
  setFontModule({ registerFont: data => data === regular64 ? 'Good' : '' })
  let actual: Record<string, string[]> = {}
  globalThis.__nucRn = { registerStyles(_bytes, aliases) { actual = aliases ?? {}; return true } } as NucRnRuntime
  expect(registerEncodedStyles(r.payload!)).toBe(true)
  expect(actual).toEqual({ "o'brien": ['Good', '', '', ''] })
})

test('later declarations replace a face regardless of ASCII case, keeping other styles', () => {
  const opts = fixture()
  const css = `
    @font-face { font-family: BRAND; src: url(a.ttf) }
    @font-face { font-family: brand; src: url(b.ttf) }
    @font-face { font-family: Brand; src: url(b.ttf); font-style: italic; font-weight: 700 }`
  const r = compileStylesheets({ ...opts, files: [{ file: 'app.css', css }] })
  expect(r.warnings).toEqual([])
  expect(r.payload!.includes(regular64)).toBe(false)
  const styles: number[] = []
  setFontModule({ registerFont(_data, _family, _embedded, alias, style) {
    styles.push(style)
    return alias
  } })
  globalThis.__nucRn = {
    registerStyles(_bytes, aliases) {
      expect(Object.keys(aliases!)).toEqual(['brand'])
      return true
    },
  } as NucRnRuntime
  expect(registerEncodedStyles(r.payload!)).toBe(true)
  expect(styles).toEqual([0, 3])
})
