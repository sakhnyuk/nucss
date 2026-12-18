// A source Tailwind scans, or a CSS file it imports, written without the dev engine saying so (it does not report a
// file written while it is busy with a round). The plugin's hooks are called as the dev engine calls them
// (the NitroUI bundler's test/hooks.ts), so what is reported and what is not is exact.
import { afterEach, expect, test } from 'bun:test'
import type { App } from '../../nitro-ui/bundler/test/app'
import { drive, SHEET, type Driven } from '../../nitro-ui/bundler/test/hooks'
import nucssTailwind, { tailwind } from '../bundler'
import { sheetOf, tailwindApp } from './fixture'

let made: App | undefined
let driven: Driven | undefined
afterEach(() => {
  driven?.close()
  driven = undefined
  made?.remove()
  made = undefined
})

const entry = '@import "@nucss/tailwind";\n@import "./theme.css";\n'
const files = {
  'src/index.ts': `import './app.css'\n`,
  'src/comp.ts': `export const comp = 'flex gap-4'\n`,
  'src/app.css': entry,
  'src/theme.css': '@theme { --color-brand: #123456; }\n',
}

/** The stylesheet of an app with these sources and this theme file, as base64: Tailwind's CSS, compiled by nucss. */
async function sheet(classes: string, theme: string): Promise<string> {
  const scratch = tailwindApp({ 'src/all.ts': classes, 'src/app.css': entry, 'src/theme.css': theme })
  try {
    const output = await tailwind(scratch.root)({ root: scratch.root, platform: 'ios', mode: 'development', file: scratch.path('src/app.css'), css: entry })
    const compiled = sheetOf(made!, [['src/app.css', output.css]])
    expect(compiled.errors.map((error) => error.text)).toEqual([])
    return Buffer.from(compiled.bytes).toString('base64')
  } finally {
    scratch.remove()
  }
}

async function running() {
  const fixture = tailwindApp(files)
  made = fixture
  const dev = await drive(fixture, ['src/app.css'], nucssTailwind({ root: fixture.root, platform: 'ios', mode: 'development' }))
  driven = dev
  return { fixture, dev }
}

/** A round the dev engine runs for an edit of the entry it reported. */
async function round(fixture: App, dev: Driven): Promise<void> {
  fixture.write('src/app.css', `${entry}/* edited */\n`)
  dev.reported(fixture.path('src/app.css'))
  await Promise.all([dev.load(fixture.path('src/app.css')), dev.load(SHEET)])
}

test('a source written while a round runs, not reported, is scanned when the round has ended', async () => {
  const { fixture, dev } = await running()
  const want = await sheet('flex gap-4 bg-brand', files['src/theme.css'])
  await round(fixture, dev)
  await dev.load(SHEET)
  const was = dev.stamp()
  await round(fixture, dev)
  // A class added in a component, saved while the dev engine was busy: no report.
  fixture.write('src/comp.ts', `export const comp = 'flex gap-4 bg-brand'\n`)
  expect(await dev.stamped(was, 4000)).toBe(true)
  expect((await dev.load(SHEET)).code).toContain(want)
}, 20000)

test('a CSS file Tailwind imports, written while a round runs, not reported, is read when the round has ended', async () => {
  const { fixture, dev } = await running()
  const theme = '@theme { --color-brand: #abcdef; --color-other: #010203; }\n'
  fixture.write('src/comp.ts', `export const comp = 'flex gap-4 bg-brand'\n`)
  const want = await sheet('flex gap-4 bg-brand', theme)
  await round(fixture, dev)
  await dev.load(SHEET)
  const was = dev.stamp()
  await round(fixture, dev)
  fixture.write('src/theme.css', theme)
  expect(await dev.stamped(was, 4000)).toBe(true)
  expect((await dev.load(SHEET)).code).toContain(want)
}, 20000)
