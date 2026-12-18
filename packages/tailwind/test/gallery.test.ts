// The gallery's Tailwind page (bench/src/gallery/pages/TailwindPage.tsx with its tailwind.css) through the pipeline:
// what the bench app builds, without the app.
import { afterEach, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import type { App } from '../../nitro-ui/bundler/test/app'
import { generated, sheetOf, tailwindApp } from './fixture'

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

const example = resolve(import.meta.dir, '../../../bench/src/gallery')

test('the gallery\'s Tailwind page compiles: every class of the page has its rule, with no mistake and no warning', async () => {
  const entry = readFileSync(resolve(example, 'tailwind.css'), 'utf8')
  const page = readFileSync(resolve(example, 'pages/TailwindPage.tsx'), 'utf8')
  made = tailwindApp({
    'src/tailwind.css': entry,
    'src/pages/TailwindPage.tsx': page,
    // Another page of the gallery, whose class names are its own: `source(none)` keeps it out.
    'src/pages/GridPage.tsx': `<View className="grid hidden underline" />\n`,
  })
  const css = await generated(made, 'src/tailwind.css', entry)
  // A class with a variant may be written with its condition in the selector or nested under it.
  for (const rule of ['.flex {', '.md\\:grid-cols-2', '.w-\\[calc\\(100\\%-40px\\)\\] {', '.has-\\[\\.tw-badge\\]\\:py-5', '.group-active\\:w-full', '.bg-linear-to-br {', '.dark\\:ring-zinc-800']) {
    expect(css).toContain(rule)
  }
  expect(css).not.toContain('.underline {')
  const sheet = sheetOf(made, [['src/tailwind.css', css]])
  expect(sheet.errors.map((error) => error.text)).toEqual([])
  expect(sheet.warnings.map((warning) => warning.text)).toEqual([])
  expect(sheet.rules).toBeGreaterThan(90)
})
