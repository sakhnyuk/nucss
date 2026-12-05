// A stylesheet's file written without the bundler saying so. Rolldown's dev engine does not report a file written
// while it is busy with a round, so the plugin may be asked to load in a round that was started for another reason,
// or not be asked at all. The plugin's hooks are called here as the dev engine calls them, without the engine: what
// the engine reports and what it leaves out is then exact.
import { afterEach, expect, test } from 'bun:test'
import { readFileSync, utimesSync } from 'node:fs'
import { join } from 'node:path'
import { cssPlugin, type Preprocess } from '../index'
import { app, expected, type App } from './app'

const SHEET = 'virtual:nucss/sheet'

interface Loaded { code: string }
interface Info { id: string; importedIds: string[]; dynamicallyImportedIds: string[]; isEntry: boolean }
/** The hooks of the plugin the dev engine calls, as this test calls them. */
interface Hooks {
  options(input: { experimental: { devMode: object } }): null
  buildStart(this: unknown): void
  watchChange(this: unknown, id: string): void
  closeWatcher(this: unknown): void
  load: { handler(this: unknown, id: string): Promise<Loaded | null> | Loaded | null }
  moduleParsed(this: unknown, info: Info): void
  renderChunk(this: unknown, code: string): Promise<{ code: string } | null>
}

let made: App | undefined
let hooks: Hooks | undefined
afterEach(() => {
  hooks?.closeWatcher()
  hooks = undefined
  made?.remove()
  made = undefined
})

const read = (file: string) => readFileSync(file, 'utf8')
const encoded = (fixture: App, names: string[]) => Buffer.from(expected(fixture, names, read).bytes).toString('base64')

/** The app built once under the dev server and running: the plugin is where a hot update finds it. */
async function running(files: Record<string, string>, preprocess?: Preprocess) {
  const fixture = app({ 'src/index.ts': `import './a.css'\nimport './c.css'\n`, ...files })
  made = fixture
  const entry = fixture.path('src/index.ts')
  const css = ['src/a.css', 'src/c.css'].map((name) => fixture.path(name))
  const modules = new Map<string, Info>([
    [entry, { id: entry, importedIds: css, dynamicallyImportedIds: [], isEntry: true }],
    ...css.map((id): [string, Info] => [id, { id, importedIds: [SHEET], dynamicallyImportedIds: [], isEntry: false }]),
    [SHEET, { id: SHEET, importedIds: [], dynamicallyImportedIds: [], isEntry: false }],
  ])
  // What a plugin's hook has as `this`.
  const context = {
    addWatchFile() {},
    warn() {},
    error(problem: string | { message: string }): never {
      throw new Error(typeof problem === 'string' ? problem : problem.message)
    },
    getModuleIds: () => modules.keys(),
    getModuleInfo: (id: string) => modules.get(id) ?? null,
  }
  const plugin = cssPlugin({ root: fixture.root, platform: 'ios', mode: 'development' }, preprocess === undefined ? {} : { preprocess }) as unknown as Hooks
  hooks = plugin
  const load = async (id: string): Promise<Loaded> => (await plugin.load.handler.call(context, id))!
  plugin.options({ experimental: { devMode: {} } })
  plugin.buildStart.call(context)
  for (const id of css) await load(id)
  const sheet = await load(SHEET)
  for (const info of modules.values()) plugin.moduleParsed.call(context, info)
  await plugin.renderChunk.call(context, sheet.code)
  const stamp = join(fixture.root, 'node_modules/.cache/nucss/ios-development.stamp')
  return { fixture, plugin, context, load, stamp }
}

/** A file as one written a while ago: its state is then its own, not a young file's (the plugin reads those again). */
function aged(fixture: App, name: string): void {
  const then = new Date(Date.now() - 5000)
  utimesSync(fixture.path(name), then, then)
}

test('a round the dev engine starts without reporting a file that was written compiles the file as it is', async () => {
  const { fixture, plugin, context, load } = await running({ 'src/a.css': '.a { color: red }\n', 'src/c.css': '.c { color: black }\n' })
  // A mistake, reported: the hot update fails at the file.
  fixture.write('src/c.css', '.c { colr: black }\n')
  aged(fixture, 'src/c.css')
  plugin.watchChange.call(context, fixture.path('src/c.css'))
  await expect(load(fixture.path('src/c.css'))).rejects.toThrow('colr')
  // The fix, which the dev engine does not report; a round it runs for another reason loads the modules again.
  fixture.write('src/c.css', '.c { color: black; padding: 1px }\n')
  const sheet = await load(SHEET)
  expect(sheet.code).toContain(encoded(fixture, ['src/a.css', 'src/c.css']))
  expect((await load(fixture.path('src/c.css'))).code).toContain(SHEET)
})

test('a file the stylesheet imports, written without a report, is compiled as it is', async () => {
  const { fixture, load } = await running({ 'src/a.css': '@import "./part.css";\n.a { color: red }\n', 'src/part.css': '.part { color: green }\n', 'src/c.css': '.c { color: black }\n' })
  aged(fixture, 'src/part.css')
  // A hot round compiles and keeps what it read.
  expect((await load(SHEET)).code).toContain(encoded(fixture, ['src/a.css', 'src/c.css']))
  fixture.write('src/part.css', '.part { color: teal; margin: 2px }\n')
  expect((await load(SHEET)).code).toContain(encoded(fixture, ['src/a.css', 'src/c.css']))
})

test('a round reads and preprocesses a file once, a file written a moment ago too', async () => {
  // A preprocessor as a tool that generates CSS is one: it takes a while, and counts its runs per text.
  const runs: string[] = []
  const preprocess: Preprocess = async ({ file, css }) => {
    if (file.endsWith('c.css')) runs.push(css)
    await Bun.sleep(30)
    return { css }
  }
  const { fixture, plugin, context, load } = await running({ 'src/a.css': '.a { color: red }\n', 'src/c.css': '.c { color: black }\n' }, preprocess)
  runs.length = 0
  // The dev engine reports the file within a few ms of its write (Linux) and loads its module and the sheet
  // module in one round.
  const edited = '.c { color: white; padding: 3px }\n'
  fixture.write('src/c.css', edited)
  plugin.watchChange.call(context, fixture.path('src/c.css'))
  const [module, sheet] = await Promise.all([load(fixture.path('src/c.css')), load(SHEET)])
  expect(runs).toEqual([edited])
  expect(module.code).toContain(SHEET)
  expect(sheet.code).toContain(encoded(fixture, ['src/a.css', 'src/c.css']))

  // The file written again at once, to the same size, with no report: its state may be the same (a file system
  // stamps times from a clock of a few ms), and the next round still compiles the file as it is.
  const again = '.c { color: black; padding: 3px }\n'
  expect(again.length).toBe(edited.length)
  fixture.write('src/c.css', again)
  await Bun.sleep(40)
  expect((await load(SHEET)).code).toContain(encoded(fixture, ['src/a.css', 'src/c.css']))
  expect(runs.at(-1)).toBe(again)
})

/** Waits until the stamp file is written again, at most `budget` ms; whether it was. */
async function stamped(stamp: string, was: string, budget: number): Promise<boolean> {
  const end = Date.now() + budget
  while (Date.now() < end) {
    if (read(stamp) !== was) return true
    await Bun.sleep(25)
  }
  return false
}

test('while a hot update has mistakes, a fix nobody reported wakes the dev engine; the same mistakes do not', async () => {
  const { fixture, plugin, context, load, stamp } = await running({ 'src/a.css': '.a { color: red }\n', 'src/c.css': '.c { color: black }\n' })
  fixture.write('src/c.css', '.c { colr: black }\n')
  aged(fixture, 'src/c.css')
  plugin.watchChange.call(context, fixture.path('src/c.css'))
  await expect(load(fixture.path('src/c.css'))).rejects.toThrow('colr')

  // The file saved again with the same mistake, not reported: there is nothing new to tell the dev engine.
  let was = read(stamp)
  fixture.write('src/c.css', '.c { colr: black }\n')
  expect(await stamped(stamp, was, 1200)).toBe(false)

  // The fix, not reported, and the dev engine asks for nothing: the plugin sees it and rewrites the stamp the sheet
  // module watches, which starts a round.
  was = read(stamp)
  fixture.write('src/c.css', '.c { color: black; padding: 1px }\n')
  expect(await stamped(stamp, was, 4000)).toBe(true)
  // That round: the sheet module and the file's module load, with the fixed stylesheet.
  expect((await load(SHEET)).code).toContain(encoded(fixture, ['src/a.css', 'src/c.css']))
  expect((await load(fixture.path('src/c.css'))).code).toContain(SHEET)

  // The stylesheet compiles: the plugin watches nothing any more.
  was = read(stamp)
  fixture.write('src/c.css', '.c { color: white }\n')
  expect(await stamped(stamp, was, 1200)).toBe(false)
}, 15000)
