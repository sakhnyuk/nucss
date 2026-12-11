import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'

// What an app's TypeScript reads must be declarations: a `.ts` source of the package imports its neighbours with
// their extension, which the app's `tsc` rejects (TS5097) unless it sets `allowImportingTsExtensions`.
const packageRoot = resolve(import.meta.dir, '..')
const manifest = JSON.parse(readFileSync(join(packageRoot, 'package.json'), 'utf8')) as {
  types: string
  exports: Record<string, string | Record<string, string>>
}

// `types/` is generated when the package is packed (scripts/rn-lite-types.ts), so the test generates its own copy.
let generated = ''
let generatedShared = ''
beforeAll(() => {
  generated = mkdtempSync(join(tmpdir(), 'nucss-rn-lite-types-test-'))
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
  const run = Bun.spawnSync(['bun', resolve(packageRoot, '../../scripts/rn-lite-types.ts'), '--out', join(generated, 'types')])
  if (run.exitCode !== 0) throw new Error(`scripts/rn-lite-types.ts failed:\n${run.stdout.toString()}${run.stderr.toString()}`)
})
afterAll(() => {
  rmSync(generated, { recursive: true, force: true })
  rmSync(generatedShared, { recursive: true, force: true })
})

/** Where a package path is read from: `types/...` from the generated copy, the rest from the package. */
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

describe('published types', () => {
  test('every `types` entry is a declaration file', () => {
    const entries = [
      manifest.types,
      ...Object.values(manifest.exports).flatMap((entry) => (typeof entry === 'string' ? [] : [entry.types])),
    ].filter((types): types is string => types !== undefined)
    expect(entries.length).toBeGreaterThan(10)
    for (const types of entries) expect([types, /\.d\.c?ts$/.test(types)]).toEqual([types, true])
    // and the declarations it names are there once they are generated
    for (const types of entries) expect([types, existsSync(located(types.replace(/^\.\//, '')))]).toEqual([types, true])
  })

  test('no declaration imports a `.ts` source', () => {
    const files = ['types', 'web', 'metro', 'plugin', 'jest'].flatMap(declarationFiles)
    expect(files).toContain('types/src/index.d.ts')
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

  test('generated declarations delegate RN augmentations to @nucss/rn-shared without duplication and keep useCSSVariable single-value', () => {
    const pkgTypesDts = readFileSync(located('types/src/types.d.ts'), 'utf8')
    expect(pkgTypesDts).toContain("import type {} from '@nucss/rn-shared/native/types'")
    expect(pkgTypesDts).not.toContain("declare module 'react-native'")

    const typesDts = readFileSync(join(generatedShared, 'types/src/types.d.ts'), 'utf8')
    for (const iface of [
      'interface ImageBackgroundProps',
      'imageClassName?: string',
      'interface SafeAreaViewProps',
      'interface KeyboardAvoidingViewProps',
      'interface TouchableHighlightProps',
      'interface TouchableWithoutFeedbackProps',
      'interface RefreshControlProps',
      'interface VirtualizedListProps<ItemT>',
      'ListHeaderComponentClassName?: string',
      'ListFooterComponentClassName?: string',
    ]) {
      expect(typesDts).toContain(iface)
    }
    // TouchableNativeFeedbackProps inherits from TouchableWithoutFeedbackProps in RN (both
    // types_DEPRECATED and types_generated); avoid a duplicate interface that conflicts with RN 0.88+'s type alias.
    expect(typesDts).not.toContain('interface TouchableNativeFeedbackProps')
    const valuesDts = readFileSync(join(generatedShared, 'types/src/values.d.ts'), 'utf8')
    expect(valuesDts).toContain('export declare function useCSSVariable(name: string, target?: CSSVariableRef): CSSVariableValue;')
    expect(valuesDts).not.toContain('useCSSVariable(names:')

    const envDts = readFileSync(join(generatedShared, 'types/src/environment.d.ts'), 'utf8')
    expect(envDts).toContain("export type ColorSchemePreference = 'light' | 'dark' | 'system'")
    expect(envDts).toContain('export declare function setColorScheme(preference: ColorSchemePreference): void')
    expect(envDts).toContain('export declare function getColorSchemePreference(): ColorSchemePreference')

    const webIndexDts = readFileSync(located('web/index.d.ts'), 'utf8')
    expect(webIndexDts).toContain('ColorSchemePreference')
    expect(webIndexDts).toContain('setColorScheme')
    expect(webIndexDts).toContain('getColorSchemePreference')
  })

  const tscBin = [
    process.env.NUC_TSC_BIN,
    resolve(packageRoot, '../../third_party/nitro-ui/node_modules/.bin/tsc'),
    resolve(packageRoot, '../../apps/rn-lite-bench/node_modules/.bin/tsc'),
  ].filter((p): p is string => Boolean(p && existsSync(p)))[0]

  test.skipIf(!tscBin && !process.env.CI)(
    'consumer importing @nucss/rn-lite + @nucss/rn-shared passes tsc with skipLibCheck: false (0 TS2374)',
    () => {
      expect(tscBin, 'tsc binary not found in CI').toBeDefined()
      const resolvedTsc = tscBin!

      const dir = mkdtempSync(join(tmpdir(), 'nucss-rn-lite-skiplib-'))
      try {
        const sharedPkg = resolve(packageRoot, '../rn-shared')
        const nm = join(dir, 'node_modules')
        mkdirSync(join(nm, '@nucss/rn-shared'), { recursive: true })
        mkdirSync(join(nm, '@nucss/rn-lite'), { recursive: true })
        mkdirSync(join(nm, 'react-native'), { recursive: true })

        cpSync(join(sharedPkg, 'package.json'), join(nm, '@nucss/rn-shared/package.json'))
        cpSync(join(generatedShared, 'types'), join(nm, '@nucss/rn-shared/types'), { recursive: true })
        cpSync(join(sharedPkg, 'web'), join(nm, '@nucss/rn-shared/web'), { recursive: true })

        cpSync(join(packageRoot, 'package.json'), join(nm, '@nucss/rn-lite/package.json'))
        cpSync(join(generated, 'types'), join(nm, '@nucss/rn-lite/types'), { recursive: true })
        cpSync(join(packageRoot, 'web'), join(nm, '@nucss/rn-lite/web'), { recursive: true })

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
import type { ColorSchemePreference as LiteColorScheme } from '@nucss/rn-lite'

export const props: ViewProps = { className: 'p-4', 'data-state': 'open' }
export type Check = ColorSchemePreference & LiteColorScheme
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

  const benchNm = resolve(packageRoot, '../../apps/rn-lite-bench/node_modules')
  const benchTsc = join(benchNm, '.bin/tsc')
  const hasBenchRn = existsSync(join(benchNm, 'react-native')) && existsSync(benchTsc)

  test.skipIf(!hasBenchRn)(
    'augmentations typecheck cleanly against real react-native declarations when bench node_modules is present',
    () => {
      const dir = mkdtempSync(join(tmpdir(), 'nucss-rn-real-types-'))
      try {
        symlinkSync(benchNm, join(dir, 'node_modules'))
        cpSync(join(generatedShared, 'types/src/types.d.ts'), join(dir, 'rn-lite-types.d.ts'))
        writeFileSync(
          join(dir, 'check.tsx'),
          `import React from 'react'
import {
  ImageBackground,
  SafeAreaView,
  KeyboardAvoidingView,
  TouchableHighlight,
  TouchableWithoutFeedback,
  TouchableNativeFeedback,
  RefreshControl,
  VirtualizedList,
  FlatList,
  SectionList,
} from 'react-native'

export function Check() {
  return (
    <>
      <ImageBackground source={{ uri: 'x' }} className="w-full" imageClassName="rounded-lg" />
      <SafeAreaView className="flex-1" />
      <KeyboardAvoidingView className="flex-1" contentContainerClassName="p-4" />
      <TouchableHighlight className="p-2" />
      <TouchableWithoutFeedback className="p-2" />
      <TouchableNativeFeedback className="p-2" />
      <RefreshControl refreshing={false} className="text-blue-500" />
      <VirtualizedList data={[]} renderItem={() => null} getItemCount={() => 0} getItem={() => null} className="flex-1" contentContainerClassName="p-4" />
      <FlatList data={['a']} renderItem={() => null} className="flex-1" contentContainerClassName="p-4" columnWrapperClassName="gap-2" ListHeaderComponentClassName="mb-2" ListFooterComponentClassName="mt-2" />
      <SectionList sections={[{ title: 'A', data: ['x'] }]} renderItem={() => null} className="flex-1" contentContainerClassName="p-4" ListHeaderComponentClassName="mb-2" ListFooterComponentClassName="mt-2" />
    </>
  )
}
`,
        )
        writeFileSync(
          join(dir, 'tsconfig.json'),
          JSON.stringify({
            compilerOptions: {
              target: 'esnext',
              module: 'esnext',
              moduleResolution: 'bundler',
              jsx: 'react-jsx',
              strict: true,
              skipLibCheck: true,
              noEmit: true,
            },
            include: ['./rn-lite-types.d.ts', './check.tsx'],
          }),
        )
        const gen = Bun.spawnSync([benchTsc, '-p', join(dir, 'tsconfig.json')])
        expect(gen.exitCode, gen.stdout.toString() + gen.stderr.toString()).toBe(0)
        const legacy = Bun.spawnSync([
          benchTsc,
          '-p',
          join(dir, 'tsconfig.json'),
          '--customConditions',
          'react-native-legacy-deep-imports',
        ])
        expect(legacy.exitCode, legacy.stdout.toString() + legacy.stderr.toString()).toBe(0)

        // Under `skipLibCheck: false` on RN 0.88+ `types_generated`, only the three known RN
        // `export type` aliases (kept as interfaces for RN 0.82-0.87 compatibility) may emit TS2300.
        const strictLib = Bun.spawnSync([
          benchTsc,
          '-p',
          join(dir, 'tsconfig.json'),
          '--skipLibCheck',
          'false',
        ])
        const knownRn88TypeAliases = new Set([
          'TouchableOpacityProps',
          'ModalProps',
          'VirtualizedListProps',
        ])
        const unexpectedOwnErrors = (strictLib.stdout.toString() + strictLib.stderr.toString())
          .split('\n')
          .filter((line) => line.includes('rn-lite-types.d.ts'))
          .filter((line) => {
            const match = /error TS2300: Duplicate identifier '([^']+)'/.exec(line)
            return !(match !== null && knownRn88TypeAliases.has(match[1]!))
          })
        expect(unexpectedOwnErrors).toEqual([])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    },
    15_000,
  )
})
