// Tailwind as nucss's preprocessor: what it scans, what it writes, what it names as dependencies.
import { afterEach, expect, test } from 'bun:test'
import { realpathSync } from 'node:fs'
import { resolve } from 'node:path'
import type { App } from '../../nitro-ui/bundler/test/app'
import nucssTailwind, { tailwind } from '../bundler'
import { createTailwind } from '../core.mjs'
import { packageRoot, sheetOf, tailwindApp } from './fixture'

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

const context = (fixture: App) => ({ root: fixture.root, platform: 'ios' as const, mode: 'development' as const })
const run = (fixture: App, name: string, css: string, preprocess = tailwind(fixture.root)) =>
  preprocess({ ...context(fixture), file: fixture.path(name), css })

const entry = '@import "@nucss/tailwind";\n'

test('the classes found in the app\'s sources are in the CSS, others are not, and nucss compiles it', async () => {
  made = tailwindApp({
    'src/app.css': entry,
    'src/Card.tsx': `export const Card = () => <View className="flex gap-4 p-4 dark:bg-zinc-900 md:grid-cols-2 w-1/2 p-[10px]" />\n`,
  })
  const { css, dependencies } = await run(made, 'src/app.css', entry)
  for (const rule of ['.flex {', '.gap-4 {', '.p-4 {', '.dark\\:bg-zinc-900 {', '.md\\:grid-cols-2 {', '.w-1\\/2 {', '.p-\\[10px\\] {']) expect(css).toContain(rule)
  expect(css).not.toContain('.grid {')
  expect(css).not.toContain('.underline')
  // The package's entry: Tailwind's layers, its theme, border-box as the base, and no preflight.
  expect(css).toContain('@layer theme, base, components, utilities;')
  expect(css).toContain('--color-zinc-900:')
  expect(css).toContain('box-sizing: border-box')
  expect(css).not.toContain('::file-selector-button')
  // What it was made from: the scanned sources and the CSS files the entry imports. Not the file itself.
  const names = dependencies ?? []
  expect(names).toContain(made.path('src/Card.tsx'))
  expect(names).toContain(resolve(packageRoot, 'index.css'))
  expect(names).toContain(resolve(packageRoot, 'variants.css'))
  expect(names).toContain(realpathSync(resolve(packageRoot, 'node_modules/tailwindcss/theme.css')))
  expect(names).toContain(realpathSync(resolve(packageRoot, '../nitro-ui/base.css')))
  expect(names).not.toContain(made.path('src/app.css'))
  expect(names.some((name) => name.includes('/node_modules/.cache/'))).toBe(false)

  const sheet = sheetOf(made, [['src/app.css', css]])
  expect(sheet.errors.map((error) => error.text)).toEqual([])
  expect(sheet.ok).toBe(true)
})

test('a .css file that uses nothing of Tailwind is passed on as it is', async () => {
  made = tailwindApp({ 'src/plain.css': '.a { color: red }\n', 'src/Card.tsx': `<View className="flex" />\n` })
  const css = '@import "./other.css";\n.a { color: red }\n'
  made.write('src/other.css', '.b { color: blue }\n')
  expect(await run(made, 'src/plain.css', css)).toEqual({ css })
})

test('@import "tailwindcss" means Tailwind\'s own entry, preflight included', async () => {
  made = tailwindApp({ 'src/Card.tsx': `<View className="flex" />\n` })
  const { css } = await run(made, 'src/app.css', '@import "tailwindcss";\n')
  expect(css).toContain('.flex {')
  expect(css).toContain('::file-selector-button')
  // Preflight is a reset of a browser's elements: nucss compiles it, with warnings for what selects or
  // does nothing here, and no mistake.
  const sheet = sheetOf(made, [['src/app.css', css]])
  expect(sheet.errors.map((error) => error.text)).toEqual([])
  expect(sheet.ok).toBe(true)
  expect(sheet.warnings.length).toBeGreaterThan(10)
})

test('@import "@nucss/tailwind/react-native-web.css": theme and preflight layered, utilities unlayered', async () => {
  made = tailwindApp({
    'src/Card.tsx': `<View className="p-4 bg-white text-label web:flex" />\n`,
    'lib/Other.tsx': `<View className="grid" />\n`,
  })
  const { css, dependencies } = await run(made, 'src/app.css', '@import "@nucss/tailwind/react-native-web.css";\n')
  // react-native-web's resets are unlayered: utilities in a layer would lose to them in a browser.
  expect(css).toContain('@layer theme, base, components;')
  expect(css).not.toContain('@layer utilities')
  expect(css).toMatch(/@layer theme \{/)
  expect(css).toMatch(/@media \(platform: web\) \{\s*@layer base \{[^]*::file-selector-button/)
  expect(css).toMatch(/@layer base \{\s*\*,\s*::before,\s*::after \{\s*box-sizing: border-box;\s*\}\s*\}/)
  for (const rule of ['.p-4 {', '.bg-white {', '.text-label {', '.web\\:flex']) expect(css).toContain(rule)
  expect(css).toContain('color: var(--label)')
  expect(dependencies).toContain(resolve(packageRoot, 'react-native-web.css'))
  const sheet = sheetOf(made, [['src/app.css', css]])
  expect(sheet.errors.map((error) => error.text)).toEqual([])
  expect(sheet.ok).toBe(true)

  // source() on the import scopes the scan, as on Tailwind's own entry.
  const scoped = await run(made, 'src/app.css', '@import "@nucss/tailwind/react-native-web.css" source(none);\n@source "../lib";\n')
  expect(scoped.css).toContain('.grid {')
  expect(scoped.css).not.toContain('.p-4 {')
})

test('ios: and android: are variants over the platform media feature', async () => {
  made = tailwindApp({ 'src/Card.tsx': `<View className="ios:pt-4 android:pt-2 android:dark:bg-black" />\n` })
  const { css } = await run(made, 'src/app.css', entry)
  expect(css).toMatch(/@media \(platform: ios\) \{\s*\.ios\\:pt-4 \{\s*padding-top: calc\(var\(--spacing\) \* 4\);/)
  expect(css).toMatch(/@media \(platform: android\) \{\s*\.android\\:pt-2 \{/)
  expect(css).toMatch(/@media \(platform: android\) \{[^@]*@media \(prefers-color-scheme: dark\) \{\s*\.android\\:dark\\:bg-black \{/)
  const sheet = sheetOf(made, [['src/app.css', css]])
  expect(sheet.errors.map((error) => error.text)).toEqual([])
  // With Tailwind's own entry the variants come from the package's variants.css.
  const own = '@import "tailwindcss/theme.css" layer(theme);\n@import "tailwindcss/utilities.css" layer(utilities);\n@import "@nucss/tailwind/variants.css";\n'
  expect((await run(made, 'src/own.css', own)).css).toContain('@media (platform: ios)')
})

test('source() and @source say what is scanned, as in Tailwind', async () => {
  made = tailwindApp({
    'src/Card.tsx': `<View className="flex" />\n`,
    'lib/Other.tsx': `<View className="grid" />\n`,
    'elsewhere/Third.tsx': `<View className="underline" />\n`,
  })
  const none = '@import "@nucss/tailwind" source(none);\n@source "../lib";\n'
  const narrowed = await run(made, 'src/app.css', none)
  expect(narrowed.css).toContain('.grid {')
  expect(narrowed.css).not.toContain('.flex {')
  expect(narrowed.css).not.toContain('.underline {')
  expect(narrowed.dependencies).toContain(made.path('lib/Other.tsx'))
  expect(narrowed.dependencies).not.toContain(made.path('src/Card.tsx'))

  const folder = await run(made, 'src/app.css', '@import "@nucss/tailwind" source("../elsewhere");\n')
  expect(folder.css).toContain('.underline {')
  expect(folder.css).not.toContain('.flex {')
  await expect(run(made, 'src/app.css', '@import "@nucss/tailwind" source("../missing");\n')).rejects.toThrow('does not exist or is not a directory')
})

test('@theme, @apply and a JS @plugin work; a changed text or plugin makes Tailwind\'s compiler again', async () => {
  made = tailwindApp({
    'src/Card.tsx': `<View className="bg-brand probe" />\n`,
    'src/plugin.js': `module.exports = function ({ addUtilities }) { addUtilities({ '.probe': { 'flex-grow': '3' } }) }\n`,
  })
  const preprocess = tailwind(made.root)
  const first = `${entry}@plugin "./plugin.js";\n@theme { --color-brand: #123456; }\n.card { @apply p-4 flex; }\n`
  const one = await run(made, 'src/app.css', first, preprocess)
  expect(one.css).toContain('--color-brand: #123456;')
  expect(one.css).toContain('.bg-brand {')
  expect(one.css).toMatch(/\.card \{\s*display: flex;\s*padding: calc\(var\(--spacing\) \* 4\);/)
  expect(one.css).toMatch(/\.probe \{\s*flex-grow: 3;/)
  expect(one.dependencies).toContain(made.path('src/plugin.js'))

  const two = await run(made, 'src/app.css', first.replace('#123456', '#abcdef'), preprocess)
  expect(two.css).toContain('--color-brand: #abcdef;')

  // The plugin's file is newer: its module is loaded again. The clock of a file system can be coarse.
  await Bun.sleep(20)
  made.write('src/plugin.js', `module.exports = function ({ addUtilities }) { addUtilities({ '.probe': { 'flex-grow': '7' } }) }\n`)
  const three = await run(made, 'src/app.css', first.replace('#123456', '#abcdef'), preprocess)
  expect(three.css).toMatch(/\.probe \{\s*flex-grow: 7;/)
})

test('the CSS follows the sources: a class added is in the next run\'s CSS, a class taken out or a deleted file\'s is not', async () => {
  made = tailwindApp({ 'src/Card.tsx': `<View className="flex" />\n`, 'src/Old.tsx': `<View className="grid" />\n` })
  const preprocess = tailwind(made.root)
  const first = await run(made, 'src/app.css', entry, preprocess)
  expect(first.css).toContain('.flex {')
  expect(first.css).toContain('.grid {')
  await Bun.sleep(20)
  made.write('src/Card.tsx', `<View className="underline w-[12p]" />\n`)
  made.write('src/New.tsx', `<View className="italic" />\n`)
  made.delete('src/Old.tsx')
  const next = await run(made, 'src/app.css', entry, preprocess)
  for (const rule of ['.underline {', '.italic {', '.w-\\[12p\\] {']) expect(next.css).toContain(rule)
  expect(next.css).not.toContain('.flex {')
  expect(next.css).not.toContain('.grid {')
  expect(next.dependencies).toContain(made.path('src/New.tsx'))
  expect(next.dependencies).not.toContain(made.path('src/Old.tsx'))
  // A half-typed class leaves with the next save, and the CSS is what a build of these sources gives.
  await Bun.sleep(20)
  made.write('src/Card.tsx', `<View className="underline w-[12px]" />\n`)
  const last = await run(made, 'src/app.css', entry, preprocess)
  expect(last.css).not.toContain('12p]')
  expect(last.css).toBe((await run(made, 'src/app.css', entry)).css)
})

test('two calls for one file at once, as two modules of one round make them, both give the CSS of the new text', async () => {
  made = tailwindApp({ 'src/app.css': entry, 'src/Card.tsx': `export const card = 'flex bg-brand'\n` })
  const preprocess = tailwind(made.root)
  expect((await run(made, 'src/app.css', entry, preprocess)).css).not.toContain('--color-brand')
  // The second call starts while the first is making Tailwind's compiler for the new text.
  const themed = `${entry}@theme { --color-brand: #123456; }\n`
  const [first, second] = await Promise.all([run(made, 'src/app.css', themed, preprocess), run(made, 'src/app.css', themed, preprocess)])
  for (const output of [first, second]) {
    expect(output.css).toContain('--color-brand: #123456')
    expect(output.css).toContain('.bg-brand {')
  }
})

test('Tailwind version check allows optional app tailwindcss, warns on 4.x skew, and rejects non-v4 majors', () => {
  const bare = tailwindApp({}, ['tailwindcss'])
  try {
    expect(() => nucssTailwind(context(bare))).not.toThrow()
  } finally {
    bare.remove()
  }
  made = tailwindApp({}, ['tailwindcss'])
  made.write('node_modules/tailwindcss/package.json', '{ "name": "tailwindcss", "version": "4.0.0", "main": "index.js" }')
  made.write('node_modules/tailwindcss/index.js', 'module.exports = {}\n')
  const origWarn = console.warn
  const warnings: string[] = []
  console.warn = (...args: unknown[]) => warnings.push(args.join(' '))
  try {
    expect(() => nucssTailwind(context(made!))).not.toThrow()
    expect(warnings).toHaveLength(1)
    expect(warnings[0]).toMatch(/Tailwind package versions differ.*tailwindcss \(the app's\) 4\.0\.0/)
  } finally {
    console.warn = origWarn
  }
  made.write('node_modules/tailwindcss/package.json', '{ "name": "tailwindcss", "version": "5.0.0", "main": "index.js" }')
  expect(() => nucssTailwind(context(made!))).toThrow(/Tailwind CSS 4\.x is required.*5\.0\.0/)
  expect(() => nucssTailwind(context(made!), { content: [] })).toThrow('takes no options')
})

test('a class the caller excludes is left out, with where the scan found it', async () => {
  made = tailwindApp({
    'src/app.css': entry,
    'src/Card.tsx': `export const Card = () => <View className="flex w-[12ppx]" />\n`,
    // Text before the class that is not ASCII: the column counts characters.
    'notes/guide.md': '# Grüße\n\nÜber `bg-[--brand]` and `w-[12ppx]`.\n',
  })
  const preprocess = createTailwind(made.root)
  const first = await preprocess({ file: made.path('src/app.css'), css: entry })
  expect(first.css).toContain('.w-\\[12ppx\\] {')
  expect(first.excluded).toBeUndefined()

  const next = await preprocess({ file: made.path('src/app.css'), css: entry, exclude: ['w-[12ppx]', 'bg-[--brand]', 'not-scanned'] })
  expect(next.css).toContain('.flex {')
  expect(next.css).not.toContain('12ppx')
  expect(next.css).not.toContain('--brand')
  const byName = Object.fromEntries((next.excluded ?? []).map(({ candidate, at }) => [candidate, at]))
  expect(Object.keys(byName).sort()).toEqual(['bg-[--brand]', 'w-[12ppx]'])
  expect(byName['bg-[--brand]']).toEqual([{ file: 'notes/guide.md', line: 3, column: 7 }])
  expect(byName['w-[12ppx]']).toContainEqual({ file: 'notes/guide.md', line: 3, column: 26 })
  expect(byName['w-[12ppx]']).toContainEqual({ file: 'src/Card.tsx', line: 1, column: 49 })
})
