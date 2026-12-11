import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'

const packageRoot = resolve(import.meta.dir, '..')
const manifest = JSON.parse(readFileSync(join(packageRoot, 'package.json'), 'utf8')) as {
  types: string
  exports: Record<string, string | Record<string, string>>
}

let generated = ''
let generatedShared = ''
beforeAll(() => {
  generated = mkdtempSync(join(tmpdir(), 'nucss-rn-types-test-'))
  generatedShared = mkdtempSync(join(tmpdir(), 'nucss-rn-shared-types-test-'))
  const runShared = Bun.spawnSync([
    'bun',
    resolve(packageRoot, '../../scripts/rn-types.ts'),
    '--package',
    'rn-shared',
    '--out',
    join(generatedShared, 'types'),
  ])
  if (runShared.exitCode !== 0) {
    throw new Error(`scripts/rn-types.ts (rn-shared) failed:\n${runShared.stdout.toString()}${runShared.stderr.toString()}`)
  }
  const run = Bun.spawnSync([
    'bun',
    resolve(packageRoot, '../../scripts/rn-types.ts'),
    '--package',
    'rn',
    '--out',
    join(generated, 'types'),
  ])
  if (run.exitCode !== 0) {
    throw new Error(`scripts/rn-types.ts (rn) failed:\n${run.stdout.toString()}${run.stderr.toString()}`)
  }
})
afterAll(() => {
  rmSync(generated, { recursive: true, force: true })
  rmSync(generatedShared, { recursive: true, force: true })
})

function located(path: string): string {
  return path === 'types' || path.startsWith('types/') ? join(generated, path) : join(packageRoot, path)
}

function declarationFiles(dir: string): string[] {
  return readdirSync(located(dir), { withFileTypes: true }).flatMap((entry) => {
    const path = `${dir}/${entry.name}`
    if (entry.isDirectory()) return declarationFiles(path)
    return /\.d\.c?ts$/.test(entry.name) ? [path] : []
  })
}

describe('@nucss/rn published types', () => {
  test('every `types` entry in package.json is an existing declaration file', () => {
    const entries = [
      manifest.types,
      ...Object.values(manifest.exports).flatMap((entry) => (typeof entry === 'string' ? [] : [entry.types])),
    ].filter((types): types is string => types !== undefined)
    expect(entries.length).toBeGreaterThan(10)
    for (const types of entries) expect([types, /\.d\.c?ts$/.test(types)]).toEqual([types, true])
    for (const types of entries) expect([types, existsSync(located(types.replace(/^\.\//, '')))]).toEqual([types, true])
  })

  test('no declaration file imports a `.ts` source', () => {
    const files = ['types', 'web', 'metro', 'plugin', 'jest'].flatMap(declarationFiles)
    expect(files).toContain('types/src/index.d.ts')
    expect(files).toContain('types/src/CssView.d.ts')
    for (const file of files) {
      const text = readFileSync(located(file), 'utf8')
      for (const [, specifier] of text.matchAll(/(?:from|import)\s+['"](\.{1,2}\/[^'"]+)['"]/g)) {
        if (specifier!.endsWith('.d.ts')) continue
        const target = resolve(packageRoot, dirname(file), specifier!)
        const inTypes = target.startsWith(join(packageRoot, 'types') + '/')
        expect([file, specifier, !specifier!.endsWith('.ts') || inTypes]).toEqual([file, specifier, true])
      }
    }
  })

  test('generated declarations export CssView, bootstrapRn, and delegate RN augmentations to @nucss/rn-shared', () => {
    const indexDts = readFileSync(located('types/src/index.d.ts'), 'utf8')
    expect(indexDts).toContain('CssView')
    expect(indexDts).toContain('bootstrapRn')
    expect(indexDts).toContain('/// <reference path="./types.d.ts" />')
    const typesDts = readFileSync(located('types/src/types.d.ts'), 'utf8')
    expect(typesDts).toContain("import type {} from '@nucss/rn-shared/native/types'")
    expect(typesDts).not.toContain("declare module 'react-native'")
    const cssViewDts = readFileSync(located('types/src/CssView.d.ts'), 'utf8')
    expect(cssViewDts).toContain('export declare const CssView')
    expect(cssViewDts).toContain('export type CssViewProps')
  })

  const tscBin = [
    process.env.NUC_TSC_BIN,
    resolve(packageRoot, '../../third_party/nitro-ui/node_modules/.bin/tsc'),
    resolve(packageRoot, '../../apps/rn-lite-bench/node_modules/.bin/tsc'),
  ].filter((p): p is string => Boolean(p && existsSync(p)))[0]

  test.skipIf(!tscBin && !process.env.CI)(
    'consumer importing @nucss/rn + @nucss/rn-shared passes tsc with skipLibCheck: false (0 TS2374)',
    () => {
      expect(tscBin, 'tsc binary not found in CI').toBeDefined()
      const resolvedTsc = tscBin!

      const dir = mkdtempSync(join(tmpdir(), 'nucss-rn-skiplib-'))
      try {
        const sharedPkg = resolve(packageRoot, '../rn-shared')
        const nm = join(dir, 'node_modules')
        mkdirSync(join(nm, '@nucss/rn-shared'), { recursive: true })
        mkdirSync(join(nm, '@nucss/rn'), { recursive: true })
        mkdirSync(join(nm, 'react-native'), { recursive: true })

        cpSync(join(sharedPkg, 'package.json'), join(nm, '@nucss/rn-shared/package.json'))
        cpSync(join(generatedShared, 'types'), join(nm, '@nucss/rn-shared/types'), { recursive: true })
        cpSync(join(sharedPkg, 'web'), join(nm, '@nucss/rn-shared/web'), { recursive: true })

        cpSync(join(packageRoot, 'package.json'), join(nm, '@nucss/rn/package.json'))
        cpSync(join(generated, 'types'), join(nm, '@nucss/rn/types'), { recursive: true })
        cpSync(join(packageRoot, 'web'), join(nm, '@nucss/rn/web'), { recursive: true })

        symlinkSync(resolve(packageRoot, 'node_modules/@types'), join(nm, '@types'))
        writeFileSync(
          join(nm, 'react-native/package.json'),
          JSON.stringify({ name: 'react-native', version: '0.88.2', types: 'index.d.ts' }),
        )
        writeFileSync(
          join(nm, 'react-native/index.d.ts'),
          `export interface ViewProps { style?: unknown; children?: unknown }
export interface TextProps { style?: unknown; children?: unknown }
export interface ImageProps { style?: unknown }
export interface ImageBackgroundProps { style?: unknown }
export interface TextInputProps { style?: unknown }
export interface ScrollViewProps { style?: unknown }
export interface FlatListProps<ItemT> { data?: readonly ItemT[]; style?: unknown }
export interface SectionListProps<ItemT, SectionT = unknown> { sections?: readonly SectionT[]; style?: unknown }
export interface VirtualizedListProps<ItemT> { data?: readonly ItemT[]; style?: unknown }
export interface PressableProps { style?: unknown }
export interface TouchableOpacityProps { style?: unknown }
export interface TouchableHighlightProps { style?: unknown }
export interface TouchableWithoutFeedbackProps { style?: unknown }
export interface ModalProps { visible?: boolean }
export interface ActivityIndicatorProps { animating?: boolean }
export interface SafeAreaViewProps { style?: unknown }
export interface KeyboardAvoidingViewProps { style?: unknown }
export interface SwitchProps { value?: boolean }
export interface RefreshControlProps { refreshing?: boolean }
export interface ViewStyle { opacity?: number }
export interface TextStyle { color?: string }
export interface ImageStyle { opacity?: number }
export type StyleProp<T> = T | readonly StyleProp<T>[] | null | undefined | false
`,
        )
        writeFileSync(
          join(dir, 'consumer.ts'),
          `import type { ViewProps } from 'react-native'
import type { ColorSchemePreference } from '@nucss/rn-shared'
import type { CssViewProps } from '@nucss/rn'

export const props: ViewProps = { className: 'grid p-4', 'data-state': 'open' }
export const cssProps: CssViewProps = { className: 'grid gap-4', 'data-card': '1' }
export type Check = ColorSchemePreference
`,
        )
        writeFileSync(
          join(dir, 'tsconfig.json'),
          JSON.stringify({
            compilerOptions: {
              target: 'esnext',
              module: 'esnext',
              moduleResolution: 'bundler',
              customConditions: ['react-native'],
              strict: true,
              skipLibCheck: false,
              noEmit: true,
            },
            include: ['./consumer.ts'],
          }),
        )
        const check = Bun.spawnSync([resolvedTsc, '-p', join(dir, 'tsconfig.json')])
        const out = check.stdout.toString() + check.stderr.toString()
        expect(out).not.toContain('TS2374')
        expect(check.exitCode, out).toBe(0)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    },
  )
})
