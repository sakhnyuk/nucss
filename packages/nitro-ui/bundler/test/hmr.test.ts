// The plugin under the dev server: a `.css` edit replaces the stylesheet in the running app.
import { afterEach, expect, setDefaultTimeout, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { app, expected, type App } from './app'
import { DevServer, WAIT } from './devServer'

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

const files = {
  'src/index.ts': `import './a.css'\nimport { comp } from './comp'\nglobalThis.__runs += 1\nexport const app = comp\n`,
  // It takes its own hot updates, as a module of React components does.
  'src/comp.ts': `import './b.css'\nexport const comp = 'comp'\nimport.meta.hot.accept()\n`,
  'src/a.css': '.a { color: red }\n',
  'src/b.css': '@import "./part.css";\n.b { color: blue }\n',
  'src/part.css': '.part { color: green }\n',
  'src/c.css': '.c { color: black }\n',
}
const read = (file: string) => readFileSync(file, 'utf8')
const sheet = (fixture: App, names: string[]) => Array.from(expected(fixture, names, read).bytes)

async function started(overrides: Record<string, string> = {}): Promise<{ fixture: App; dev: DevServer }> {
  made = app({ ...files, ...overrides })
  server = await DevServer.start(made)
  return { fixture: made, dev: server }
}

/** The app running with its first stylesheet, and the dev server quiet. */
async function running(): Promise<{ fixture: App; dev: DevServer }> {
  const { fixture, dev } = await started()
  await dev.open()
  expect(globalThis.__sheets).toEqual([sheet(fixture, ['src/a.css', 'src/b.css'])])
  await dev.settle()
  // Whatever the dev server sent while starting, the app registered its stylesheet once.
  expect(globalThis.__sheets.length).toBe(1)
  return { fixture, dev }
}

const sheetOnly = ['virtual:nucss/sheet']
/** The app has registered this many stylesheets / has this one as its last. */
const sheets = (count: number) => () => globalThis.__sheets.length === count
const has = (want: number[]) => () => Bun.deepEquals(globalThis.__sheets.at(-1), want)
const patches = (events: Awaited<ReturnType<DevServer['settle']>>) => events.flatMap((event) => (event.type === 'Patch' ? [event.changedIds] : []))

test('an edit of a .css file sends a patch that holds only the sheet module, and the app registers the new stylesheet', async () => {
  const { fixture, dev } = await running()

  // The first edit after the dev server started takes two rounds: the sheet module was loaded before the files of
  // the stylesheet were known, so the edited file's module asks for it to be loaded again.
  fixture.write('src/a.css', '.a { color: purple; padding: 4px }\n')
  const first = await dev.until(sheets(2))
  expect(first.map((event) => (event.type === 'Patch' ? event.changedIds : event.type))).toEqual(['Noop', sheetOnly])
  expect(globalThis.__sheets.length).toBe(2)
  expect(globalThis.__sheets[1]).toEqual(sheet(fixture, ['src/a.css', 'src/b.css']))
  // Nothing of the app ran again.
  expect(globalThis.__runs).toBe(1)

  // From then on an edit, of any file of the stylesheet, is one patch.
  fixture.write('src/b.css', '@import "./part.css";\n.b { color: orange }\n')
  const second = await dev.until(sheets(3))
  expect(second.map((event) => (event.type === 'Patch' ? event.changedIds : event.type))).toEqual([sheetOnly])
  expect(globalThis.__sheets[2]).toEqual(sheet(fixture, ['src/a.css', 'src/b.css']))
  fixture.write('src/part.css', '.part { color: teal }\n')
  expect(patches(await dev.until(sheets(4)))).toEqual([sheetOnly])
  expect(globalThis.__sheets[3]).toEqual(sheet(fixture, ['src/a.css', 'src/b.css']))
  expect(globalThis.__runs).toBe(1)
})

test('an edit of an @imported file replaces the stylesheet', async () => {
  const { fixture, dev } = await running()
  fixture.write('src/part.css', '.part { color: teal }\n')
  expect(patches(await dev.until(sheets(2)))).toEqual([sheetOnly])
  expect(globalThis.__sheets.at(-1)).toEqual(sheet(fixture, ['src/a.css', 'src/b.css']))
  expect(globalThis.__sheets.length).toBe(2)
})

test('a file saved with the same stylesheet changes nothing in the app, and from the second save sends nothing', async () => {
  const { fixture, dev } = await running()
  // The first save after start makes the sheet module load again (see the first test): its patch carries the
  // stylesheet the app already has, which the app does not register again.
  fixture.write('src/a.css', '.a   { color: red }\n/* a comment */\n')
  await dev.until((seen) => seen.some((event) => event.type === 'Patch'))
  expect(globalThis.__sheets.length).toBe(1)
  fixture.write('src/a.css', '.a { color: red } /* another */\n')
  expect((await dev.settle()).filter((event) => event.type !== 'Noop')).toEqual([])
  expect(globalThis.__sheets.length).toBe(1)
})

test('a .css import added to a module, then removed, changes the stylesheet', async () => {
  const { fixture, dev } = await running()

  fixture.write('src/comp.ts', `import './c.css'\nimport './b.css'\nexport const comp = 'comp'\nimport.meta.hot.accept()\n`)
  // c.css is imported before b.css in comp.ts, after a.css of the entry.
  await dev.until(has(sheet(fixture, ['src/a.css', 'src/c.css', 'src/b.css'])))

  // The new file is watched like the others.
  fixture.write('src/c.css', '.c { color: white }\n')
  expect(patches(await dev.until(has(sheet(fixture, ['src/a.css', 'src/c.css', 'src/b.css']))))).toEqual([sheetOnly])

  fixture.write('src/comp.ts', `import './b.css'\nexport const comp = 'comp'\nimport.meta.hot.accept()\n`)
  await dev.until(has(sheet(fixture, ['src/a.css', 'src/b.css'])))
  expect(globalThis.__runs).toBe(1)
})

test('a .css file deleted after its import was removed is no error; deleted while still imported, it is', async () => {
  const { fixture, dev } = await running()
  fixture.write('src/comp.ts', `import './c.css'\nimport './b.css'\nexport const comp = 'comp'\nimport.meta.hot.accept()\n`)
  await dev.until(has(sheet(fixture, ['src/a.css', 'src/c.css', 'src/b.css'])))
  // The import goes and the file with it, as one save of an editor or one run of a sync script does it. The dev
  // engine still loads the module of the deleted file it watched.
  fixture.write('src/comp.ts', `import './b.css'\nexport const comp = 'comp'\nimport.meta.hot.accept()\n`)
  fixture.delete('src/c.css')
  expect((await dev.until(has(sheet(fixture, ['src/a.css', 'src/b.css'])))).filter((event) => event.type === 'Error')).toEqual([])

  fixture.delete('src/part.css')
  const failed = await dev.change()
  expect(failed.type === 'Error' && failed.error.errors?.some((error) => error.message.includes("can't read `src/part.css`"))).toBe(true)
})

test('a mistake is a build error at its place, the app keeps its stylesheet, and the fix is applied without a reload', async () => {
  const { fixture, dev } = await running()

  fixture.write('src/a.css', '.a {\n  colr: red;\n}\n')
  const failed = await dev.change()
  expect(failed.type).toBe('Error')
  if (failed.type !== 'Error') return
  // What NitroUI's build error screen reads: the first diagnostic with a file.
  const located = failed.error.errors?.find((error) => error.loc?.file != null)
  expect(located?.loc).toEqual({ file: fixture.path('src/a.css'), line: 2, column: 2 })
  expect(located?.message).toContain('--> src/a.css:2:3')
  expect(globalThis.__sheets.length).toBe(1)

  // Still wrong: reported again.
  fixture.write('src/a.css', '.a {\n  color: red;\n  displa: flex;\n}\n')
  const again = await dev.change()
  expect(again.type === 'Error' && again.error.errors?.find((error) => error.loc?.file != null)?.loc?.line).toBe(3)
  expect(globalThis.__sheets.length).toBe(1)

  fixture.write('src/a.css', '.a { color: teal }\n')
  expect((await dev.until(has(sheet(fixture, ['src/a.css', 'src/b.css'])))).every((event) => event.type !== 'Error')).toBe(true)
  expect(globalThis.__sheets.length).toBe(2)
  expect(globalThis.__runs).toBe(1)

  // And hot updates go on.
  fixture.write('src/b.css', '@import "./part.css";\n.b { color: orange }\n')
  expect(patches(await dev.until(sheets(3)))).toEqual([sheetOnly])
  expect(globalThis.__sheets.at(-1)).toEqual(sheet(fixture, ['src/a.css', 'src/b.css']))
})

test('a mistake in an @imported file is reported at that file, and its fix is applied', async () => {
  const { fixture, dev } = await running()
  fixture.write('src/part.css', '.part { color: }\n')
  const failed = await dev.change()
  expect(failed.type === 'Error' && failed.error.errors?.find((error) => error.loc?.file != null)?.loc?.file).toBe(fixture.path('src/part.css'))
  fixture.write('src/part.css', '.part { color: teal }\n')
  expect((await dev.until(has(sheet(fixture, ['src/a.css', 'src/b.css'])))).every((event) => event.type !== 'Error')).toBe(true)
  expect(globalThis.__sheets.length).toBe(2)
})

test('a new .css file with a mistake, imported by an edit, is a build error; its fix brings its styles', async () => {
  const { fixture, dev } = await running()
  fixture.write('src/c.css', '.c { colr: black }\n')
  fixture.write('src/comp.ts', `import './b.css'\nimport './c.css'\nexport const comp = 'comp'\nimport.meta.hot.accept()\n`)
  const failed = await dev.change()
  expect(failed.type === 'Error' && failed.error.errors?.find((error) => error.loc?.file != null)?.loc?.file).toBe(fixture.path('src/c.css'))
  fixture.write('src/c.css', '.c { color: black }\n')
  await dev.until(has(sheet(fixture, ['src/a.css', 'src/b.css', 'src/c.css'])))
})

test('the bundle a reload gets after hot updates holds the current stylesheet, once', async () => {
  const { fixture, dev } = await running()
  fixture.write('src/a.css', '.a { color: purple }\n')
  await dev.until(sheets(2))
  // A reload: the app starts again from the bundle the dev server has now.
  await dev.open()
  expect(globalThis.__sheets).toEqual([sheet(fixture, ['src/a.css', 'src/b.css'])])
  await dev.settle()
  expect(globalThis.__sheets.length).toBe(1)
  // And hot updates reach the reloaded app, in one round: the sheet module still watches its files.
  fixture.write('src/a.css', '.a { color: olive }\n')
  expect(patches(await dev.until(sheets(2)))).toEqual([sheetOnly])
  expect(globalThis.__sheets.at(-1)).toEqual(sheet(fixture, ['src/a.css', 'src/b.css']))
})

test('a reload while the CSS is broken gets the build error; the fix builds', async () => {
  const { fixture, dev } = await running()
  fixture.write('src/a.css', '.a { colr: red }\n')
  expect((await dev.change()).type).toBe('Error')
  const failed = await dev.bundle()
  expect(failed).toBeInstanceOf(Error)
  fixture.write('src/a.css', '.a { color: navy }\n')
  await dev.built()
  await dev.settle()
  await dev.open()
  expect(globalThis.__sheets).toEqual([sheet(fixture, ['src/a.css', 'src/b.css'])])
})

test('a dev server started on broken CSS reports it at its place, and builds once it is fixed', async () => {
  const { fixture, dev } = await started({ 'src/a.css': '.a { colr: red }\n' })
  const failed = await dev.bundle()
  expect(failed).toBeInstanceOf(Error)
  const located = (failed as { errors?: { loc?: { file?: string; line: number; column: number } }[] }).errors?.find((error) => error.loc?.file != null)
  expect(located?.loc).toEqual({ file: fixture.path('src/a.css'), line: 1, column: 5 })
  fixture.write('src/a.css', '.a { color: red }\n')
  await dev.built()
  await dev.settle()
  await dev.open()
  expect(globalThis.__sheets).toEqual([sheet(fixture, ['src/a.css', 'src/b.css'])])
  // Hot updates work from there.
  await dev.settle()
  fixture.write('src/a.css', '.a { color: purple }\n')
  expect(patches(await dev.until(sheets(2)))).toEqual([sheetOnly])
  expect(globalThis.__sheets.at(-1)).toEqual(sheet(fixture, ['src/a.css', 'src/b.css']))
})

/** The faces of the last call of the stub's face registry, when it is a `.css` file's. */
function lastFaces(): { family: string; weight: number[] }[] | undefined {
  const last = globalThis.__fonts.at(-1)
  return last !== undefined && 'faces' in last ? (last.faces as { family: string; weight: number[] }[]) : undefined
}

test('fonts under the dev server: the bytes travel in a module, and an edited @font-face or a replaced file reaches the app', async () => {
  const encoded = (text: string) => Buffer.from(text).toString('base64')
  const { fixture, dev } = await started({
    'src/a.css': '@font-face { font-family: "Brand"; src: url("./fonts/Brand.ttf"); }\n.a { font-family: "Brand" }\n',
    'src/fonts/Brand.ttf': 'first bytes',
    'src/fonts/Other.otf': 'other bytes',
  })
  await dev.open()
  await dev.settle()
  // The file's bytes first (the module of the font runs before the `.css` module that imports it), then the faces.
  const data = globalThis.__fonts[0]
  const faces = globalThis.__fonts[1]
  if (data === undefined || !('base64' in data) || faces === undefined || !('faces' in faces)) throw new Error(JSON.stringify(globalThis.__fonts))
  expect(data.base64).toBe(encoded('first bytes'))
  expect(data.name).toMatch(/^nuc_font_[0-9a-f]{64}$/)
  expect(faces).toEqual({ file: 'src/a.css', faces: [{ family: 'Brand', weight: [400, 400], style: 'normal', oblique: [0, 0], stretch: [100, 100], features: [], variations: [], src: [{ asset: data.name }] }] })
  expect(globalThis.__fonts.length).toBe(2)

  // A descriptor edited: the `.css` module's code changed, so it is in the patch and registers its faces again; the
  // font's module is the same and is not sent again.
  fixture.write('src/a.css', '@font-face { font-family: "Brand"; src: url("./fonts/Brand.ttf"); font-weight: 700; }\n.a { font-family: "Brand" }\n')
  await dev.until(() => lastFaces()?.[0]?.weight[0] === 700)
  const edited = globalThis.__fonts.at(-1)
  if (edited === undefined || !('faces' in edited)) throw new Error(JSON.stringify(globalThis.__fonts))
  expect(edited.faces[0]!.weight).toEqual([700, 700])
  expect(globalThis.__fonts.filter((call) => 'base64' in call).length).toBe(1)

  // The file replaced: new bytes under a new name, and the faces name it.
  fixture.write('src/fonts/Brand.ttf', 'second bytes')
  await dev.until(() => globalThis.__fonts.filter((call) => 'base64' in call).length === 2 && lastFaces() !== undefined)
  const sent = globalThis.__fonts.filter((call) => 'base64' in call)
  expect(sent.length).toBe(2)
  const second = sent[1]!
  expect('base64' in second && second.base64).toBe(encoded('second bytes'))
  const renamed = globalThis.__fonts.at(-1)
  if (renamed === undefined || !('faces' in renamed) || !('name' in second)) throw new Error(JSON.stringify(globalThis.__fonts))
  expect(renamed.faces[0]!.src).toEqual([{ asset: second.name }])
  expect(second.name).not.toBe(data.name)

  // A face added with a new file, then every face removed: the file says it has none.
  fixture.write('src/a.css', '@font-face { font-family: "Brand"; src: url("./fonts/Brand.ttf"); }\n@font-face { font-family: "Other"; src: url("./fonts/Other.otf"); }\n.a { font-family: "Brand" }\n')
  await dev.until(() => lastFaces()?.length === 2)
  const added = globalThis.__fonts.at(-1)
  if (added === undefined || !('faces' in added)) throw new Error(JSON.stringify(globalThis.__fonts))
  expect(added.faces.map((face) => face.family)).toEqual(['Brand', 'Other'])
  expect(globalThis.__fonts.filter((call) => 'base64' in call && call.base64 === encoded('other bytes')).length).toBe(1)
  fixture.write('src/a.css', '.a { font-family: "Brand" }\n')
  await dev.until(() => lastFaces()?.length === 0)
  expect(globalThis.__fonts.at(-1)).toEqual({ file: 'src/a.css', faces: [] })
  // Nothing of the app ran again, and no patch lacked a source map (close() throws on that).
  expect(globalThis.__runs).toBe(1)
})
