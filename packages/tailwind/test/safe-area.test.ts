// Safe-area inset utilities (`packages/tailwind/safe-area.css`):
// static `p/m/inset-*-safe`, logical RTL (`ps/pe/ms/me/start/end-safe`),
// functional `*-safe-offset-*` (`calc(env(...) + ...)`) and `*-safe-or-*` (`max(env(...), ...)`),
// compiled through nuc_css.wasm in both Nitro and RnLite profiles, plus react-native-web.css.
import { afterEach, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import type { App } from '../../nitro-ui/bundler/test/app'
import { compileRnLite } from '../../rn-shared/metro/compiler.js'
import { generated, packageRoot, sheetOf, tailwindApp } from './fixture'

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

const staticClasses = [
  'p-safe', 'pt-safe', 'pr-safe', 'pb-safe', 'pl-safe', 'px-safe', 'py-safe', 'ps-safe', 'pe-safe',
  'm-safe', 'mt-safe', 'mr-safe', 'mb-safe', 'ml-safe', 'mx-safe', 'my-safe', 'ms-safe', 'me-safe',
  'inset-safe', 'inset-x-safe', 'inset-y-safe', 'top-safe', 'right-safe', 'bottom-safe', 'left-safe', 'start-safe', 'end-safe',
]

const offsetClasses = [
  'p-safe-offset-4', 'pt-safe-offset-0', 'pr-safe-offset-1', 'pb-safe-offset-2.5', 'pl-safe-offset-[12px]',
  'px-safe-offset-4', 'py-safe-offset-[1rem]', 'ps-safe-offset-4', 'pe-safe-offset-[10px]',
  'm-safe-offset-2', 'mt-safe-offset-4', 'mr-safe-offset-[8px]', 'mb-safe-offset-4', 'ml-safe-offset-2',
  'mx-safe-offset-4', 'my-safe-offset-2', 'ms-safe-offset-4', 'me-safe-offset-[6px]',
  'inset-safe-offset-4', 'inset-x-safe-offset-2', 'inset-y-safe-offset-4',
  'top-safe-offset-4', 'right-safe-offset-[16px]', 'bottom-safe-offset-4', 'left-safe-offset-2',
  'start-safe-offset-4', 'end-safe-offset-[14px]',
  'pt-safe-offset-(length:--header-gap)', 'pb-safe-offset-gutter',
]

const orClasses = [
  'p-safe-or-4', 'pt-safe-or-6', 'pr-safe-or-4', 'pb-safe-or-[20px]', 'pl-safe-or-4',
  'px-safe-or-4', 'py-safe-or-[16px]', 'ps-safe-or-4', 'pe-safe-or-[12px]',
  'm-safe-or-4', 'mt-safe-or-4', 'mr-safe-or-2', 'mb-safe-or-[16px]', 'ml-safe-or-2',
  'mx-safe-or-4', 'my-safe-or-4', 'ms-safe-or-4', 'me-safe-or-[8px]',
  'inset-safe-or-4', 'inset-x-safe-or-2', 'inset-y-safe-or-4',
  'top-safe-or-4', 'right-safe-or-2', 'bottom-safe-or-[24px]', 'left-safe-or-2',
  'start-safe-or-4', 'end-safe-or-[10px]',
]

test('all static, logical RTL, offset, and or safe-area utilities compile with 0 errors and 0 warnings in Nitro and RnLite', async () => {
  const all = [...staticClasses, ...offsetClasses, ...orClasses, 'md:ps-safe', 'ios:pt-safe-offset-4'].join(' ')
  const appCss = '@import "@nucss/tailwind";\n@theme { --spacing-gutter: 20px; }\n:root { --header-gap: 12px; }\n'
  made = tailwindApp({
    'src/app.css': appCss,
    'src/Screen.tsx': `export const Screen = () => <View className="${all}" />\n`,
  })

  const css = await generated(made, 'src/app.css', readFileSync(made.path('src/app.css'), 'utf8'))

  // Every static utility emits its class rule.
  for (const name of staticClasses) {
    expect(css).toContain(`.${name} {`)
  }
  // Safe-area env() uses 0px fallback and RTL swaps left/right via :where(:dir(rtl)).
  expect(css).toContain('env(safe-area-inset-top, 0px)')
  expect(css).toContain('env(safe-area-inset-right, 0px)')
  expect(css).toContain('env(safe-area-inset-bottom, 0px)')
  expect(css).toContain('env(safe-area-inset-left, 0px)')
  expect(css).toMatch(/\.ps-safe \{\s*padding-inline-start: env\(safe-area-inset-left, 0px\);\s*&:where\(:dir\(rtl\)\) \{\s*padding-inline-start: env\(safe-area-inset-right, 0px\);/)
  expect(css).toMatch(/\.pe-safe \{\s*padding-inline-end: env\(safe-area-inset-right, 0px\);\s*&:where\(:dir\(rtl\)\) \{\s*padding-inline-end: env\(safe-area-inset-left, 0px\);/)
  expect(css).toMatch(/\.ms-safe \{\s*margin-inline-start: env\(safe-area-inset-left, 0px\);\s*&:where\(:dir\(rtl\)\) \{\s*margin-inline-start: env\(safe-area-inset-right, 0px\);/)
  expect(css).toMatch(/\.start-safe \{\s*inset-inline-start: env\(safe-area-inset-left, 0px\);\s*&:where\(:dir\(rtl\)\) \{\s*inset-inline-start: env\(safe-area-inset-right, 0px\);/)
  expect(css).toMatch(/\.end-safe \{\s*inset-inline-end: env\(safe-area-inset-right, 0px\);\s*&:where\(:dir\(rtl\)\) \{\s*inset-inline-end: env\(safe-area-inset-left, 0px\);/)

  // Functional offset & or utilities emit calc() and max() with spacing scale, arbitrary lengths, theme tokens, and CSS vars.
  expect(css).toContain('padding-top: calc(env(safe-area-inset-top, 0px) + calc(var(--spacing) * 4));')
  expect(css).toContain('padding-top: calc(env(safe-area-inset-top, 0px) + calc(var(--spacing) * 0));')
  expect(css).toContain('padding-left: calc(env(safe-area-inset-left, 0px) + 12px);')
  expect(css).toContain('padding-top: calc(env(safe-area-inset-top, 0px) + var(--header-gap));')
  expect(css).toContain('padding-bottom: calc(env(safe-area-inset-bottom, 0px) + var(--spacing-gutter));')
  expect(css).toContain('padding-bottom: max(env(safe-area-inset-bottom, 0px), 20px);')
  expect(css).toContain('padding-top: max(env(safe-area-inset-top, 0px), calc(var(--spacing) * 6));')

  // Nitro profile: 0 errors, 0 warnings.
  const nitro = sheetOf(made, [['src/app.css', css]])
  expect(nitro.errors.map((e) => e.text)).toEqual([])
  expect(nitro.warnings.map((w) => w.text)).toEqual([])
  expect(nitro.ok).toBe(true)

  // RnLite profile: 0 errors, 0 warnings.
  const rnLite = compileRnLite([{ name: made.path('src/app.css'), css }])
  expect(rnLite.errors.map((e) => e.text)).toEqual([])
  expect(rnLite.warnings.map((w) => w.text)).toEqual([])
  expect(rnLite.ok).toBe(true)
  expect(rnLite.bytes.length).toBeGreaterThan(0)
})

test('react-native-web.css includes safe-area utilities unlayered and compiles cleanly', async () => {
  const entry = '@import "@nucss/tailwind/react-native-web.css";\n'
  made = tailwindApp({
    'src/app.css': entry,
    'src/Screen.tsx': `export const Screen = () => <View className="p-safe ps-safe pt-safe-offset-4 pb-safe-or-[16px]" />\n`,
  })

  const css = await generated(made, 'src/app.css', entry)
  expect(css).not.toContain('@layer utilities')
  expect(css).toContain('.p-safe {')
  expect(css).toContain('.ps-safe {')
  expect(css).toContain('.pt-safe-offset-4 {')
  expect(css).toContain('.pb-safe-or-\\[16px\\] {')

  const rnLite = compileRnLite([{ name: made.path('src/app.css'), css }])
  expect(rnLite.errors.map((e) => e.text)).toEqual([])
  expect(rnLite.ok).toBe(true)
})

test('standalone @import "@nucss/tailwind/safe-area.css" works beside tailwindcss', async () => {
  const entry =
    '@import "tailwindcss/theme.css" layer(theme);\n' +
    '@import "tailwindcss/utilities.css" layer(utilities);\n' +
    '@import "@nucss/tailwind/safe-area.css";\n'
  made = tailwindApp({
    'src/app.css': entry,
    'src/Screen.tsx': `export const Screen = () => <View className="pt-safe pb-safe-offset-2 start-safe-or-4" />\n`,
  })

  const css = await generated(made, 'src/app.css', entry)
  expect(css).toContain('.pt-safe {')
  expect(css).toContain('.pb-safe-offset-2 {')
  expect(css).toContain('.start-safe-or-4 {')
  expect(readFileSync(resolve(packageRoot, 'safe-area.css'), 'utf8')).toContain('@utility pt-safe')
})

test('checked: and invalid: Tailwind variants (including not/peer/group/has) compile cleanly in RnLite and warn in Nitro', async () => {
  const classes = [
    'checked:bg-blue-500',
    'invalid:border-red-500',
    'not-checked:opacity-50',
    'peer-checked:flex',
    'group-checked:text-white',
    'has-checked:ps-safe',
  ].join(' ')
  const entry = '@import "@nucss/tailwind";\n'
  made = tailwindApp({
    'src/app.css': entry,
    'src/Form.tsx': `export const Form = () => <View className="${classes}" />\n`,
  })

  const css = await generated(made, 'src/app.css', entry)
  expect(css).toContain(':checked')
  expect(css).toContain(':invalid')

  const rnLite = compileRnLite([{ name: made.path('src/app.css'), css }])
  expect(rnLite.errors.map((e) => e.text)).toEqual([])
  expect(rnLite.warnings.map((w) => w.text)).toEqual([])
  expect(rnLite.ok).toBe(true)

  const nitro = sheetOf(made, [['src/app.css', css]])
  expect(nitro.errors.map((e) => e.text)).toEqual([])
  expect(nitro.warnings.some((w) => w.message.includes('`:checked` selects nothing here'))).toBe(true)
  expect(nitro.warnings.some((w) => w.message.includes('`:invalid` selects nothing here'))).toBe(true)
})
