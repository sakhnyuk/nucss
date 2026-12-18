// The plugin in full builds, through NitroUI's own `bundle()`: Tailwind's CSS for the classes in the sources is in
// the app's one stylesheet, beside the app's plain `.css` files.
import { afterEach, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { bundle, type BundleMode } from 'nitro-ui-bundler'
import { run, type App } from '../../nitro-ui/bundler/test/app'
import { entries, generated, sheetOf, tailwindApp } from './fixture'

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

const files = {
  'src/index.ts': `import './app.css'\nimport './plain.css'\nimport { comp } from './comp'\nglobalThis.__ran = [comp, globalThis.__sheets.length]\n`,
  'src/comp.ts': `export const comp = 'flex gap-4 p-4 dark:bg-zinc-900 ios:pt-2 rounded-xl'\n`,
  'src/app.css': '@import "@nucss/tailwind";\n',
  'src/plain.css': '.plain { color: red }\n',
}
const read = (fixture: App, name: string) => readFileSync(fixture.path(name), 'utf8')

async function bundled(fixture: App, mode: BundleMode) {
  const result = await bundle(fixture.entry, undefined, { platform: 'ios', mode, reactCompiler: false, appPlugins: { root: fixture.root, entries } })
  return result.output.map((output) => (output.type === 'chunk' ? output.code : '')).join('\n')
}

for (const mode of ['development', 'production'] as const) {
  test(`${mode}: the stylesheet is nucss's compile of Tailwind's CSS and the app's plain files, registered before the entry runs`, async () => {
    made = tailwindApp(files)
    const code = await bundled(made, mode)
    const css = await generated(made, 'src/app.css', read(made, 'src/app.css'))
    expect(css).toContain('.rounded-xl {')
    const sheet = sheetOf(made, [['src/app.css', css], ['src/plain.css', read(made, 'src/plain.css')]])
    expect(sheet.errors.map((error) => error.text)).toEqual([])
    const { sheets, ran } = run(code)
    expect(sheets).toEqual([Array.from(sheet.bytes)])
    expect(ran).toEqual(['flex gap-4 p-4 dark:bg-zinc-900 ios:pt-2 rounded-xl', 1])
  })
}

test('an app with no Tailwind in its CSS builds as with nucss\'s own plugin', async () => {
  made = tailwindApp({ ...files, 'src/app.css': '.app { color: blue }\n' })
  const { sheets } = run(await bundled(made, 'production'))
  expect(sheets).toEqual([Array.from(sheetOf(made, [['src/app.css', '.app { color: blue }\n'], ['src/plain.css', read(made, 'src/plain.css')]]).bytes)])
})

test('CSS that Tailwind wrote and nucss refuses fails the build, with the generated rule shown', async () => {
  made = tailwindApp({ ...files, 'src/comp.ts': `export const comp = 'flex [colr:red]'\n` })
  const failure = await bundled(made, 'production').then(() => undefined, (error: unknown) => error)
  expect(failure).toBeInstanceOf(Error)
  const message = String((failure as Error).message)
  expect(message).toContain('unknown property `colr`')
  // The excerpt is of Tailwind's CSS, said to be generated: its line is not a line of the author's file.
  expect(message).toContain('colr: red;')
  expect(message).toContain('.\\[colr\\:red\\]')
  expect(message).toContain('CSS generated from src/app.css')
})

test('a mistake Tailwind finds is a build error at the file', async () => {
  made = tailwindApp({ ...files, 'src/app.css': '@import "@nucss/tailwind";\n.card { @apply no-such-utility; }\n' })
  const failure = await bundled(made, 'production').then(() => undefined, (error: unknown) => error)
  expect(String((failure as Error).message)).toContain('no-such-utility')
  expect(String((failure as Error).message)).toContain('src/app.css')
})
