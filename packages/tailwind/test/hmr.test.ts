// The plugin under the dev server: a class added in a source file reaches the running app as a new stylesheet.
import { afterEach, expect, setDefaultTimeout, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import type { App } from '../../nitro-ui/bundler/test/app'
import { DevServer, WAIT } from '../../nitro-ui/bundler/test/devServer'
import { tailwind } from '../bundler'
import { entries, sheetOf, tailwindApp } from './fixture'

// A test waits for what it knows must come (`DevServer.until`), for as long as a slow machine may take.
setDefaultTimeout(3 * WAIT)

let made: App | undefined
let server: DevServer | undefined
afterEach(async () => {
  await server?.close()
  server = undefined
  made?.remove()
  made = undefined
})

const entry = '@import "@nucss/tailwind";\n'
const files = {
  'src/index.ts': `import './app.css'\nimport { comp } from './comp'\nglobalThis.__runs += 1\nexport const app = comp\n`,
  // It takes its own hot updates, as a module of React components does.
  'src/comp.ts': `export const comp = 'flex gap-4'\nimport.meta.hot.accept()\n`,
  'src/app.css': entry,
}

/** The stylesheet of an app whose sources hold `classes`: Tailwind's CSS for them, compiled by nucss. */
async function sheet(fixture: App, classes: string, css = entry): Promise<number[]> {
  const scratch = tailwindApp({ 'src/all.ts': classes })
  try {
    const output = await tailwind(scratch.root)({ root: scratch.root, platform: 'ios', mode: 'development', file: scratch.path('src/app.css'), css })
    const compiled = sheetOf(fixture, [['src/app.css', output.css]])
    expect(compiled.errors.map((error) => error.text)).toEqual([])
    return Array.from(compiled.bytes)
  } finally {
    scratch.remove()
  }
}

async function running(): Promise<{ fixture: App; dev: DevServer }> {
  made = tailwindApp(files)
  server = await DevServer.start(made, 'test-client', entries)
  await server.open()
  expect(globalThis.__sheets).toEqual([await sheet(made, 'flex gap-4')])
  await server.settle()
  expect(globalThis.__sheets.length).toBe(1)
  return { fixture: made, dev: server }
}

const errors = (events: Awaited<ReturnType<DevServer['settle']>>) => events.filter((event) => event.type === 'Error')
/** The app's last stylesheet is this one. What a test waits for is made before the edit: Tailwind takes a while. */
const has = (want: number[]) => () => Bun.deepEquals(globalThis.__sheets.at(-1), want)
const patched = (seen: Awaited<ReturnType<DevServer['settle']>>) => seen.some((event) => event.type === 'Patch')

test('a class added in a source file is in the app\'s stylesheet after the hot update; an edit with no new class sends no stylesheet', async () => {
  const { fixture, dev } = await running()

  const added = await sheet(fixture, 'flex gap-4 p-4 dark:bg-zinc-900')
  fixture.write('src/comp.ts', `export const comp = 'flex gap-4 p-4 dark:bg-zinc-900'\nimport.meta.hot.accept()\n`)
  expect(errors(await dev.until(has(added)))).toEqual([])
  // The component's module took its own update: the app's entry did not run again.
  expect(globalThis.__runs).toBe(1)
  const before = globalThis.__sheets.length

  // Later edits are one round each.
  const rounded = await sheet(fixture, 'flex gap-4 p-4 dark:bg-zinc-900 rounded-xl')
  fixture.write('src/comp.ts', `export const comp = 'flex gap-4 p-4 dark:bg-zinc-900 rounded-xl'\nimport.meta.hot.accept()\n`)
  expect(errors(await dev.until(has(rounded)))).toEqual([])
  expect(globalThis.__sheets.length).toBe(before + 1)

  // No new class: Tailwind's CSS is the same, so is the stylesheet, and the app registers nothing.
  fixture.write('src/comp.ts', `export const comp = 'flex gap-4 p-4 dark:bg-zinc-900 rounded-xl'\nexport const other = 1\nimport.meta.hot.accept()\n`)
  // The component's own patch says the edit was taken.
  expect(errors(await dev.until(patched))).toEqual([])
  expect(globalThis.__sheets.length).toBe(before + 1)

  // A class taken out leaves the stylesheet: it is always that of the sources as they are.
  const flex = await sheet(fixture, 'flex')
  fixture.write('src/comp.ts', `export const comp = 'flex'\nimport.meta.hot.accept()\n`)
  expect(errors(await dev.until(has(flex)))).toEqual([])
  expect(globalThis.__sheets.length).toBe(before + 2)
  expect(globalThis.__runs).toBe(1)
})

test('a new source file is scanned when an edit imports it, and watched from then on', async () => {
  const { fixture, dev } = await running()
  const underline = await sheet(fixture, 'flex gap-4 underline')
  const italic = await sheet(fixture, 'flex gap-4 underline italic')
  fixture.write('src/extra.ts', `export const extra = 'underline'\nimport.meta.hot.accept()\n`)
  fixture.write('src/comp.ts', `import { extra } from './extra'\nexport const comp = 'flex gap-4 ' + extra\nimport.meta.hot.accept()\n`)
  expect(errors(await dev.until(has(underline)))).toEqual([])

  fixture.write('src/extra.ts', `export const extra = 'underline italic'\nimport.meta.hot.accept()\n`)
  expect(errors(await dev.until(has(italic)))).toEqual([])
})

test('a source file the app does not import (a class list in JSON) is watched too', async () => {
  made = tailwindApp({ ...files, 'src/classes.json': '{ "badge": "uppercase" }\n' })
  server = await DevServer.start(made, 'test-client', entries)
  await server.open()
  await server.settle()
  // Two edits: the first one after the dev server starts takes two rounds (docs/CSS-LOADING.md).
  const wide = await sheet(made, 'flex gap-4 uppercase tracking-wide')
  const through = await sheet(made, 'flex gap-4 uppercase tracking-wide line-through')
  made.write('src/classes.json', '{ "badge": "uppercase tracking-wide" }\n')
  expect(errors(await server.until(has(wide)))).toEqual([])
  made.write('src/classes.json', '{ "badge": "uppercase tracking-wide line-through" }\n')
  expect(errors(await server.until(has(through)))).toEqual([])
})

test('an edit of the CSS file (@theme) makes Tailwind\'s compiler again and replaces the stylesheet', async () => {
  const { fixture, dev } = await running()
  const themed = `${entry}@theme { --color-brand: #123456; }\n`
  const want = await sheet(fixture, 'flex gap-4 bg-brand', themed)
  // A class with no rule yet: the stylesheet is the same, and the component's own patch says the edit was taken.
  fixture.write('src/comp.ts', `export const comp = 'flex gap-4 bg-brand'\nimport.meta.hot.accept()\n`)
  await dev.until(patched)
  fixture.write('src/app.css', themed)
  expect(errors(await dev.until(has(want)))).toEqual([])
  expect(readFileSync(fixture.path('src/app.css'), 'utf8')).toBe(themed)
})

test('a half-typed class whose CSS is not CSS is a build error naming its rule, and finishing the class clears it', async () => {
  const { fixture, dev } = await running()
  fixture.write('src/comp.ts', `export const comp = 'flex gap-4 w-[12p]'\nimport.meta.hot.accept()\n`)
  const failed = errors(await dev.until((seen) => errors(seen).length > 0))[0]
  expect(failed?.type).toBe('Error')
  if (failed?.type !== 'Error') return
  const located = failed.error.errors?.find((error) => error.loc?.file != null)
  expect(located?.loc?.file).toBe(fixture.path('src/app.css'))
  expect(located?.message).toContain('`.w-\\[12p\\]`')
  // The app keeps its stylesheet.
  expect(globalThis.__sheets.length).toBe(1)

  const finished = await sheet(fixture, 'flex gap-4 w-[12px]')
  fixture.write('src/comp.ts', `export const comp = 'flex gap-4 w-[12px]'\nimport.meta.hot.accept()\n`)
  expect(errors(await dev.until(has(finished)))).toEqual([])
})
