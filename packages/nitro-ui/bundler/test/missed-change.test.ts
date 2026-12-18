// A stylesheet's file written without the bundler saying so. Rolldown's dev engine does not report a file written
// while it is busy with a round, so the plugin may be asked to load in a round that was started for another reason,
// or not be asked at all. The plugin's hooks are called here as the dev engine calls them (hooks.ts).
import { afterEach, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { cssPlugin, type Preprocess } from '../index'
import { app, expected, type App } from './app'
import { aged, drive, SHEET, type Driven } from './hooks'

let made: App | undefined
let driven: Driven | undefined
afterEach(() => {
  driven?.close()
  driven = undefined
  made?.remove()
  made = undefined
})

const read = (file: string) => readFileSync(file, 'utf8')
const encoded = (fixture: App, names: string[]) => Buffer.from(expected(fixture, names, read).bytes).toString('base64')

/** An app whose entry imports `a.css` and `c.css`, running under the dev server. */
async function running(files: Record<string, string>, preprocess?: Preprocess) {
  const fixture = app({ 'src/index.ts': `import './a.css'\nimport './c.css'\n`, ...files })
  made = fixture
  const dev = await drive(fixture, ['src/a.css', 'src/c.css'], cssPlugin({ root: fixture.root, platform: 'ios', mode: 'development' }, preprocess === undefined ? {} : { preprocess }))
  driven = dev
  return { fixture, dev, load: dev.load }
}

const plain = { 'src/a.css': '.a { color: red }\n', 'src/c.css': '.c { color: black }\n' }

/** A round the dev engine runs for an edit of `a.css` it reported: the file's module and the sheet module load. */
async function round(fixture: App, dev: Driven, css: string): Promise<void> {
  fixture.write('src/a.css', css)
  dev.reported(fixture.path('src/a.css'))
  await Promise.all([dev.load(fixture.path('src/a.css')), dev.load(SHEET)])
}

test('a round the dev engine starts without reporting a file that was written compiles the file as it is', async () => {
  const { fixture, dev, load } = await running(plain)
  // A mistake, reported: the hot update fails at the file.
  fixture.write('src/c.css', '.c { colr: black }\n')
  aged(fixture, 'src/c.css')
  dev.reported(fixture.path('src/c.css'))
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
  const { fixture, dev, load } = await running(plain, preprocess)
  runs.length = 0
  // The dev engine reports the file within a few ms of its write (Linux) and loads its module and the sheet
  // module in one round.
  const edited = '.c { color: white; padding: 3px }\n'
  fixture.write('src/c.css', edited)
  dev.reported(fixture.path('src/c.css'))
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

test('a file written while a round runs, not reported, starts a round when that one has ended; once', async () => {
  const { fixture, dev, load } = await running(plain)
  let was = dev.stamp()
  await round(fixture, dev, '.a { color: blue }\n')
  // Saved while the dev engine was busy with that round: no report, and no mistake anywhere.
  fixture.write('src/c.css', '.c { color: black; padding: 1px }\n')
  // The round's end is checked, the dev engine is left a moment to report the file itself, and then the stamp the
  // sheet module watches is rewritten.
  expect(await dev.stamped(was, 3000)).toBe(true)
  // The round that starts: the sheet module loads, with the stylesheet of the files as they are.
  expect((await load(SHEET)).code).toContain(encoded(fixture, ['src/a.css', 'src/c.css']))
  // The dev engine has that stylesheet now: nothing more is asked for, round after round.
  was = dev.stamp()
  expect(await dev.stamped(was, 900)).toBe(false)
  // And with no round there is no check: the plugin watches nothing while the dev engine is idle.
  fixture.write('src/c.css', '.c { color: white }\n')
  expect(await dev.stamped(was, 900)).toBe(false)
}, 15000)

test('an unreported save that leaves the stylesheet as it is starts nothing', async () => {
  const { fixture, dev } = await running(plain)
  await round(fixture, dev, '.a { color: blue }\n')
  const was = dev.stamp()
  // Other text, the same rules: the compiled stylesheet is the one the dev engine has.
  fixture.write('src/c.css', '/* a comment */\n.c   { color: black }\n')
  expect(await dev.stamped(was, 900)).toBe(false)
})

test('a round whose loads come far apart is checked after its last load', async () => {
  const { fixture, dev, load } = await running(plain)
  // The first edit after a start asks for the sheet module by the stamp; from the second on the stamp is the check's.
  await round(fixture, dev, '.a { color: green }\n')
  const was = dev.stamp()
  fixture.write('src/a.css', '.a { color: blue }\n')
  dev.reported(fixture.path('src/a.css'))
  await load(fixture.path('src/a.css'))
  // A slow machine: the round's next load comes after the time a round is taken as ended. The check made meanwhile
  // found the files as read and did nothing.
  await Bun.sleep(350)
  expect(dev.stamp()).toBe(was)
  await load(SHEET)
  // A save during the rest of the round, not reported: the last load's own check finds it.
  fixture.write('src/c.css', '.c { color: black; padding: 1px }\n')
  expect(await dev.stamped(was, 3000)).toBe(true)
  expect((await load(SHEET)).code).toContain(encoded(fixture, ['src/a.css', 'src/c.css']))
}, 15000)

test('a file a preprocessor read (a source it scans), written without a report, starts a round when the round has ended', async () => {
  // A preprocessor that writes a rule from another file, which it names as a dependency.
  const preprocess: Preprocess = ({ file, css }) => {
    if (!file.endsWith('c.css')) return { css }
    const source = file.replace(/c\.css$/, 'classes.txt')
    return { css: `${css}.w { width: ${read(source).trim()}px }\n`, dependencies: [source] }
  }
  const { fixture, dev, load } = await running({ ...plain, 'src/classes.txt': '10\n' }, preprocess)
  const sheetWith = (width: number) => Buffer.from(expected(fixture, ['src/a.css', 'src/c.css'], (file) => (file.endsWith('c.css') ? `${read(file)}.w { width: ${width}px }\n` : read(file))).bytes).toString('base64')
  expect((await load(SHEET)).code).toContain(sheetWith(10))
  const was = dev.stamp()
  await round(fixture, dev, '.a { color: blue }\n')
  fixture.write('src/classes.txt', '25\n')
  expect(await dev.stamped(was, 3000)).toBe(true)
  expect((await load(SHEET)).code).toContain(sheetWith(25))
}, 15000)

test('while a hot update has mistakes, a fix nobody reported wakes the dev engine, whenever it comes; the same mistakes do not', async () => {
  const { fixture, dev, load } = await running(plain)
  fixture.write('src/c.css', '.c { colr: black }\n')
  aged(fixture, 'src/c.css')
  dev.reported(fixture.path('src/c.css'))
  await expect(load(fixture.path('src/c.css'))).rejects.toThrow('colr')

  // The file saved again with the same mistake, not reported: there is nothing new to tell the dev engine.
  let was = dev.stamp()
  fixture.write('src/c.css', '.c { colr: black }\n')
  expect(await dev.stamped(was, 1200)).toBe(false)

  // The fix, more than a second after the round ended, not reported, and the dev engine asks for nothing: the files
  // of a stylesheet with mistakes are looked at again and again, and the stamp is rewritten.
  was = dev.stamp()
  fixture.write('src/c.css', '.c { color: black; padding: 1px }\n')
  expect(await dev.stamped(was, 4000)).toBe(true)
  // That round: the sheet module and the file's module load, with the fixed stylesheet.
  expect((await load(SHEET)).code).toContain(encoded(fixture, ['src/a.css', 'src/c.css']))
  expect((await load(fixture.path('src/c.css'))).code).toContain(SHEET)

  // The stylesheet compiles and the round has ended: the plugin looks at nothing any more.
  await Bun.sleep(400)
  was = dev.stamp()
  fixture.write('src/c.css', '.c { color: white }\n')
  expect(await dev.stamped(was, 1200)).toBe(false)
}, 20000)
