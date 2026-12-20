// The plugin in full builds, through NitroUI's own `bundle()` (the options of `nitro-ui bundle`, Debug and Release
// builds and `nitro-ui test`).
import { afterEach, beforeEach, expect, test } from 'bun:test'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { bundle, type BundleMode } from 'nitro-ui-bundler'
import { build } from 'rolldown'
import { cssPlugin, SHEET_MARKER } from '../index'
import { app, expected, plugin, run, stub, type App } from './app'
import stubEngine, { chunks } from './stubEngine'

let made: App | undefined
// The record is the stub plugin's, shared with every test file of the run.
beforeEach(() => void (chunks.length = 0))
afterEach(() => {
  made?.remove()
  made = undefined
})

const files = {
  'src/index.ts': `import './a.css'\nimport { comp } from './comp'\nimport { lib } from 'fixture-lib'\nglobalThis.__ran = [comp, lib, globalThis.__sheets.length]\n`,
  'src/comp.ts': `import './b.css'\nimport './a.css'\nexport const comp = 'comp'\n`,
  'src/a.css': '.a { color: red }\n',
  'src/b.css': '@import "./part.css";\n.b { color: blue }\n',
  'src/part.css': '.part { color: green }\n',
  // A package that declares no side effects: its `.css` import must survive tree shaking.
  'node_modules/fixture-lib/package.json': '{ "name": "fixture-lib", "version": "1.0.0", "sideEffects": false, "main": "index.js" }',
  'node_modules/fixture-lib/index.js': `import './lib.css'\nexport const lib = 'lib'\n`,
  'node_modules/fixture-lib/lib.css': '.lib { color: black }\n',
}
const order = ['src/a.css', 'src/b.css', 'node_modules/fixture-lib/lib.css']
const read = (file: string) => readFileSync(file, 'utf8')

async function bundled(fixture: App, mode: BundleMode) {
  const result = await bundle(fixture.entry, undefined, { platform: 'ios', mode, reactCompiler: false, appPlugins: { root: fixture.root, entries: [plugin, stub] } })
  return result.output.map((output) => (output.type === 'chunk' ? output.code : '')).join('\n')
}

for (const mode of ['development', 'production'] as const) {
  test(`${mode}: the imported .css files are one stylesheet, in import order, registered once before the entry runs`, async () => {
    made = app(files)
    const code = await bundled(made, mode)
    const sheet = expected(made, order, read)
    expect(sheet.ok).toBe(true)
    const { sheets, ran } = run(code)
    expect(sheets).toEqual([Array.from(sheet.bytes)])
    // The entry's body ran after the stylesheet was registered.
    expect(ran).toEqual(['comp', 'lib', 1])
    // The stylesheet is in the bundle once, as bytes (a built app does not decode text at start), and nothing of
    // the module system is left for Hermes to trip on.
    expect(code).not.toContain(SHEET_MARKER)
    const start = new RegExp(`new Uint8Array\\(\\[\\s*${Array.from(sheet.bytes.subarray(0, 16)).join('\\s*,\\s*')}`, 'g')
    expect(code.match(start)?.length).toBe(1)
    expect(code).not.toContain('import.meta')
    // The list is the order Rolldown runs the modules in.
    expect(chunks).toEqual([order.map((name) => made!.path(name))])
  })
}

test('a .css file reached only through import() comes after the statically imported ones', async () => {
  made = app({
    'src/index.ts': `import('./later').then(() => {})\nimport './a.css'\n`,
    'src/later.ts': `import './late.css'\nexport const later = 1\n`,
    'src/a.css': '.a { color: red }\n',
    'src/late.css': '.late { color: blue }\n',
  })
  const { sheets } = run(await bundled(made, 'production'))
  expect(sheets).toEqual([Array.from(expected(made, ['src/a.css', 'src/late.css'], read).bytes)])
})

test('an app without .css imports gets no stylesheet module', async () => {
  made = app({ 'src/index.ts': `globalThis.__ran = 'plain'\n` })
  const code = await bundled(made, 'production')
  expect(code).not.toContain(SHEET_MARKER)
  expect(run(code)).toEqual({ sheets: [], ran: 'plain', fonts: [] })
})

test('a mistake in the CSS fails the build with every mistake and the place of the first', async () => {
  made = app({ ...files, 'src/a.css': '.a {\n  colr: red;\n}\n', 'src/part.css': '.part { display: flexx }\n' })
  const failed = await bundled(made, 'production').then(() => undefined, (error: unknown) => error)
  expect(failed).toBeInstanceOf(Error)
  const error = failed as Error & { errors?: { message: string; loc?: { file?: string; line: number; column: number }; id?: string }[] }
  const first = error.errors?.[0]
  expect(first?.loc).toEqual({ file: made.path('src/a.css'), line: 2, column: 2 })
  expect(first?.id).toBe(made.path('src/a.css'))
  // Paths are shown from the app's folder.
  expect(first?.message).toContain('--> src/a.css:2:3')
  expect(first?.message).toContain('--> src/part.css:1:18')
  expect(first?.message).toContain("2 mistakes in the app's CSS")
  expect(first?.message).not.toContain(made.root)
})

test('a file an @import names but nobody can read is a build error at the @import', async () => {
  made = app({ ...files, 'src/b.css': '.b { color: blue }\n@import "./gone.css";\n@import "./missing.css";\n' })
  made.write('src/b.css', '@import "./missing.css";\n.b { color: blue }\n')
  const failed = await bundled(made, 'production').then(() => undefined, (error: unknown) => error)
  const error = failed as Error & { errors?: { message: string; loc?: { file?: string; line: number; column: number } }[] }
  expect(error.errors?.[0]?.loc).toEqual({ file: made.path('src/b.css'), line: 1, column: 0 })
  expect(error.errors?.[0]?.message).toContain("can't read `src/missing.css`: no such file")
})

test('@import of a package file resolves through the package, and base.css of nucss is one', async () => {
  made = app({
    'src/index.ts': `import './app.css'\n`,
    'src/app.css': '@import "fixture-lib/lib.css";\n.a { color: red }\n',
    'node_modules/fixture-lib/package.json': '{ "name": "fixture-lib", "version": "1.0.0", "exports": { "./lib.css": "./styles/lib.css" } }',
    'node_modules/fixture-lib/styles/lib.css': '.lib { color: black }\n',
  })
  const { sheets } = run(await bundled(made, 'production'))
  const flat = expected(made, ['node_modules/fixture-lib/styles/lib.css', 'src/app.css'], (file) => read(file).replace('@import "fixture-lib/lib.css";\n', ''))
  expect(sheets).toEqual([Array.from(flat.bytes)])
})

test('warnings reach the build log, each once, with paths from the app folder', async () => {
  made = app({ 'src/index.ts': `import './a.css'\nimport './b.css'\n`, 'src/a.css': '.a::before { color: red }\n', 'src/b.css': '.b { color: blue }\n' })
  const logs: string[] = []
  await build({
    input: made.entry,
    write: false,
    plugins: [cssPlugin({ root: made.root, platform: 'ios', mode: 'production' }), stubEngine()],
    onLog: (level, log) => void logs.push(`${level}: ${log.message}`),
  })
  expect(logs.length).toBe(1)
  expect(logs[0]).toStartWith('warn: src/a.css:1:3: warning: ')
})

test('preprocess replaces what is compiled for a file, and a thrown error is a build error at the file', async () => {
  made = app({ 'src/index.ts': `import './a.css'\n`, 'src/a.css': '@make-red .a;\n' })
  const fixture = made
  const result = await build({
    input: fixture.entry,
    write: false,
    output: { format: 'iife' },
    plugins: [
      cssPlugin({ root: fixture.root, platform: 'ios', mode: 'production' }, {
        preprocess: ({ file, css, platform }) => {
          expect(file).toBe(fixture.path('src/a.css'))
          expect(platform).toBe('ios')
          return { css: css.replace(/@make-red (\.\w+);/, '$1 { color: red }') }
        },
      }),
      stubEngine(),
    ],
  })
  const { sheets } = run(result.output[0].code)
  expect(sheets).toEqual([Array.from(expected(fixture, ['src/a.css'], () => '.a { color: red }\n').bytes)])

  const failed = await build({
    input: fixture.entry,
    write: false,
    plugins: [cssPlugin({ root: fixture.root, platform: 'ios', mode: 'production' }, { preprocess: () => { throw new Error('the generator failed') } }), stubEngine()],
  }).then(() => undefined, (error: unknown) => error)
  const error = failed as Error & { errors?: { message: string; id?: string }[] }
  expect(error.errors?.[0]?.message).toStartWith('the generator failed')
  expect(error.errors?.[0]?.id).toBe(fixture.path('src/a.css'))
})

test('options in app.json are refused: the plugin takes none', async () => {
  const { default: factory } = await import('../index')
  expect(() => factory({ root: '/app', platform: 'ios', mode: 'development' }, { verbose: true })).toThrow('takes no options')
  expect(factory({ root: '/app', platform: 'ios', mode: 'development' }, undefined).name).toBe('@nucss/nitro-ui')
})

test('the runtime decodes base64 of every length, and refuses what is not base64', async () => {
  const sheetRuntime = new URL('../../src/sheet.ts', import.meta.url).pathname
  made = app({
    'src/index.ts': `import { decodeBase64 } from ${JSON.stringify(sheetRuntime)}\n` +
      `globalThis.__ran = globalThis.__inputs.map((text) => { try { return Array.from(decodeBase64(text)) } catch (error) { return String(error.message) } })\n`,
  })
  const result = await build({ input: made.entry, write: false, output: { format: 'iife' }, plugins: [stubEngine()] })
  const bytes = Array.from({ length: 300 }, (_, index) => (index * 37 + 11) % 256)
  const inputs = [0, 1, 2, 3, 4, 5, 255, 256, 257, 300].map((length) => bytes.slice(0, length))
  const vm = await import('node:vm')
  const sandbox: { __inputs: string[]; __sheets: number[][]; __ran?: unknown } = {
    __inputs: [...inputs.map((input) => Buffer.from(input).toString('base64')), 'abc', 'ab!d'],
    __sheets: [],
  }
  vm.runInNewContext(result.output[0].code, sandbox)
  expect(sandbox.__ran).toEqual([...inputs, 'nucss: the stylesheet is cut short.', 'nucss: the stylesheet is not base64.'])
})

test("the gallery's plain .css imports give the stylesheet of the wire guard", async () => {
  const repo = resolve(import.meta.dir, '../../../..')
  // The gallery's files are bundled from where they are, under bench/, whose tsconfig.json extends nitro-ui-cli's:
  // Rolldown reads it for those files, so the bench app must be set up (its node_modules) for them to resolve.
  if (!existsSync(resolve(repo, 'bench/node_modules/nitro-ui-cli/tsconfig.json'))) {
    throw new Error('this test bundles the bench app\'s gallery files: run scripts/bench-setup.sh first (bench/tsconfig.json extends nitro-ui-cli/tsconfig.json from bench/node_modules)')
  }
  // The `.css` imports of bench/src/gallery/CssDemoScreen.tsx, in its order, from where they are.
  const screen = readFileSync(resolve(repo, 'bench/src/gallery/CssDemoScreen.tsx'), 'utf8')
  // `./tailwind.css` is the Tailwind page's entry: Tailwind's compiler writes its CSS at build time, so it is not
  // part of the guard's sheet (packages/tailwind/test/gallery.test.ts builds that page).
  const imports = [...screen.matchAll(/^import '([^']+\.css)'$/gm)].map((match) => match[1]!).filter((name) => name !== './tailwind.css')
  // Every file of bench/src/gallery/css is imported, after base.css.
  const all = readdirSync(resolve(repo, 'bench/src/gallery/css')).filter((name) => name.endsWith('.css')).sort()
  expect(imports).toEqual(['@nucss/nitro-ui/base.css', ...all.map((name) => `./css/${name}`)])
  const paths = imports.map((name) => (name.startsWith('@nucss/nitro-ui/') ? resolve(repo, 'packages/nitro-ui', name.slice('@nucss/nitro-ui/'.length)) : resolve(repo, 'bench/src/gallery', name)))
  made = app({ 'src/index.ts': paths.map((path) => `import ${JSON.stringify(path)}\n`).join('') })
  // The repository as the app's folder: the stylesheet names its images from there, as the guard does.
  const result = await bundle(made.entry, undefined, {
    platform: 'ios',
    mode: 'production',
    reactCompiler: false,
    assetCatalog: made.path('build/Assets.xcassets'),
    appPlugins: { root: repo, entries: [plugin, stub] },
  })
  const { sheets } = run(result.output.map((output) => (output.type === 'chunk' ? output.code : '')).join('\n'))
  expect(sheets.length).toBe(1)
  const bytes = Uint8Array.from(sheets[0]!)
  let hash = 0xcbf29ce484222325n
  for (const byte of bytes) hash = ((hash ^ BigInt(byte)) * 0x100000001b3n) & 0xffffffffffffffffn
  const golden = readFileSync(resolve(repo, 'crates/nucss-engine/tests/wire/golden.txt'), 'utf8').split('\n')[0]!
  expect(golden).toMatch(/^sheet example: \d+ rules, \d+ bytes, fnv [0-9a-f]{16}$/)
  expect(`${bytes.length} bytes, fnv ${hash.toString(16).padStart(16, '0')}`).toBe(golden.replace(/^sheet example: \d+ rules, /, ''))
})

test('a mistake in CSS a preprocessor wrote names the rule it is in and is placed at the start of the author\'s file', async () => {
  made = app({ 'src/index.ts': `import './a.css'\nimport './b.css'\n`, 'src/a.css': '/* generated below */\n', 'src/b.css': '.b {\n  colr: red;\n}\n' })
  const fixture = made
  const written = '@layer utilities {\n  @media (hover: hover) {\n    .gen:hover {\n      colr: red;\n    }\n  }\n}\n'
  const failed = await build({
    input: fixture.entry,
    write: false,
    plugins: [
      cssPlugin({ root: fixture.root, platform: 'ios', mode: 'production' }, {
        // b.css is passed on as it is: its mistake keeps its own line.
        preprocess: ({ file, css }) => ({ css: file.endsWith('a.css') ? written : css }),
      }),
      stubEngine(),
    ],
  }).then(() => undefined, (error: unknown) => error)
  const error = failed as Error & { errors?: { message: string; loc?: { file?: string; line: number; column: number } }[] }
  const message = error.errors?.[0]?.message ?? ''
  expect(error.errors?.[0]?.loc).toEqual({ file: fixture.path('src/a.css'), line: 1, column: 0 })
  // The first line is what NitroUI's error screen shows: it names the rule too.
  expect(message.split('\n')[0]).toBe('unknown property `colr`, in `.gen:hover`')
  expect(message).toContain('--> CSS generated from src/a.css (line 4 of the generated CSS), in `@layer utilities` `@media (hover: hover)` `.gen:hover`')
  expect(message).toContain('4 |       colr: red;')
  expect(message).toContain('--> src/b.css:2:3')
  expect(message).toContain('2 mistakes in the app\'s CSS')
})

test('a warning in CSS a preprocessor wrote names the rule it is in', async () => {
  made = app({ 'src/index.ts': `import './a.css'\nimport './b.css'\n`, 'src/a.css': '/* generated below */\n', 'src/b.css': '.b {\n  float: left;\n}\n' })
  const fixture = made
  const written = '@layer utilities {\n  .float-left {\n    float: left;\n  }\n}\n'
  const warnings: string[] = []
  await build({
    input: fixture.entry,
    write: false,
    output: { format: 'iife' },
    onLog: (_level, log) => void warnings.push(log.message),
    plugins: [cssPlugin({ root: fixture.root, platform: 'ios', mode: 'production' }, { preprocess: ({ file, css }) => ({ css: file.endsWith('a.css') ? written : css }) }), stubEngine()],
  })
  const generated = warnings.find((warning) => warning.includes('CSS generated from'))
  expect(generated).toStartWith('CSS generated from src/a.css (line 3 of the generated CSS), in `@layer utilities` `.float-left`: warning: `float` has no effect')
  expect(generated).toContain('3 |     float: left;')
  // A file passed on as it is keeps its own place.
  expect(warnings.some((warning) => warning.startsWith('src/b.css:2:3: warning: `float` has no effect'))).toBe(true)
})

test('images a stylesheet names are shipped through NitroUI, registered under their keys, and the sheet holds no machine path', async () => {
  const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M20 6 9 17l-5-5"/></svg>'
  const data = "data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='8'%20height='4'/%3E"
  made = app({
    'src/index.ts': `import './app.css'\nglobalThis.__ran = true\n`,
    'src/app.css': `.icon { mask: url("./icons/check.svg") center / contain no-repeat; background-color: currentColor; }\n.dot { background-image: url("${data}"); }\n.gif { background-image: url("./x.gif"); }\n`,
    'src/icons/check.svg': svg,
  })
  const catalog = made.path('build/Assets.xcassets')
  const result = await bundle(made.entry, undefined, {
    platform: 'ios',
    mode: 'production',
    reactCompiler: false,
    assetCatalog: catalog,
    appPlugins: { root: made.root, entries: [plugin, stub] },
  })
  const code = result.output.map((output) => (output.type === 'chunk' ? output.code : '')).join('\n')
  // Registered under the keys the stylesheet's image table has.
  expect(code).toContain('registerImage("src/icons/check.svg"')
  const sheet = expected(made, ['src/app.css'], read)
  expect(sheet.images.map((image) => image.key)).toEqual(['src/icons/check.svg', sheet.images[1]!.key, 'src/x.gif'])
  expect(sheet.images[1]!.key).toMatch(/^data:[0-9a-f]{16}\.svg$/)
  expect(code).toContain(`registerImage(${JSON.stringify(sheet.images[1]!.key)}`)
  // A type NitroUI doesn't ship is left out (the painter reports it).
  expect(code).not.toContain('src/x.gif"')
  // NitroUI's bundler packaged both SVGs (the data: URL written to a file first) as vector image sets.
  const sets = readdirSync(catalog).filter((name) => name.endsWith('.imageset'))
  expect(sets.length).toBe(2)
  for (const set of sets) expect(readdirSync(resolve(catalog, set))).toContain('image.svg')
  // The stylesheet: no path of this machine, the files' sizes.
  const bytes = Buffer.from(sheet.bytes).toString('latin1')
  expect(bytes).not.toContain(made.root)
  expect(bytes).not.toContain('%3Csvg')
})

const fontCss = `@font-face { font-family: "Brand"; src: url("./fonts/Brand-Regular.ttf"); }
@font-face { font-family: "Brand"; src: url("b.woff2") format("woff2"), local("Brand Bold"), url("./fonts/Brand-Bold.otf") format("opentype"); font-weight: 700; }
@font-face { font-family: "Brand"; src: url("./fonts/Brand-Regular.ttf"); font-style: italic; font-feature-settings: "ss01"; }
.title { font-family: "Brand", system-ui; font-weight: 700; }
`

test('the font files of @font-face are shipped through NitroUI and the faces registered before the entry runs', async () => {
  made = app({
    'src/index.ts': `import './app.css'\nglobalThis.__ran = globalThis.__fonts.length\n`,
    'src/app.css': `@import "./type.css";\n.a { color: red }\n`,
    'src/type.css': fontCss,
    'src/fonts/Brand-Regular.ttf': 'regular bytes',
    'src/fonts/Brand-Bold.otf': 'bold bytes',
  })
  const catalog = made.path('build/Assets.xcassets')
  const result = await bundle(made.entry, undefined, { platform: 'ios', mode: 'production', reactCompiler: false, assetCatalog: catalog, appPlugins: { root: made.root, entries: [plugin, stub] } })
  const code = result.output.map((output) => (output.type === 'chunk' ? output.code : '')).join('\n')
  const { fonts, ran, sheets } = run(code)
  // One call for the `.css` file the app imports (the faces of what it `@import`s are its own), made before the
  // entry's body ran and after the stylesheet was registered.
  expect(ran).toBe(1)
  expect(sheets.length).toBe(1)
  // NitroUI's bundler packaged each file once as a data set of the asset catalog, under the name its module gives.
  const sets = readdirSync(catalog).filter((name) => name.endsWith('.dataset')).map((name) => name.slice(0, -'.dataset'.length))
  expect(sets.length).toBe(2)
  for (const set of sets) expect(set).toMatch(/^nitro_font_[0-9a-f]{64}$/)
  const call = fonts[0]
  if (call === undefined || !('faces' in call)) throw new Error('no faces were registered')
  expect(call.file).toBe('src/app.css')
  const sources = call.faces.map((face) => face.src as Record<string, string>[])
  const regular = sources[0]![0]!.asset!
  const bold = sources[1]![1]!.asset!
  expect(sets.sort()).toEqual([regular, bold].sort())
  // The faces as the stylesheet declares them, each with its sources in order: what no platform loads is left out.
  expect(call.faces).toEqual([
    { family: 'Brand', weight: [400, 400], style: 'normal', oblique: [0, 0], stretch: [100, 100], features: [], variations: [], src: [{ asset: regular }] },
    { family: 'Brand', weight: [700, 700], style: 'normal', oblique: [0, 0], stretch: [100, 100], features: [], variations: [], src: [{ local: 'Brand Bold' }, { asset: bold }] },
    { family: 'Brand', weight: [400, 400], style: 'italic', oblique: [0, 0], stretch: [100, 100], features: [['ss01', 1]], variations: [], src: [{ asset: regular }] },
  ])
  // No path of this machine in what the app registers.
  expect(JSON.stringify(fonts)).not.toContain(made.root)
})

test('a development build carries the font files\' bytes in the bundle: nothing has to be packaged for it', async () => {
  made = app({
    'src/index.ts': `import './app.css'\nglobalThis.__ran = globalThis.__fonts.length\n`,
    'src/app.css': fontCss,
    'src/fonts/Brand-Regular.ttf': 'regular bytes',
    'src/fonts/Brand-Bold.otf': 'bold bytes',
  })
  // No asset catalog is given: NitroUI's bundler would refuse a font import it has to package.
  const { fonts, ran } = run(await bundled(made, 'development'))
  const sent = fonts.flatMap((call) => ('base64' in call ? [call] : []))
  expect(sent.map((call) => Buffer.from(call.base64, 'base64').toString())).toEqual(['regular bytes', 'bold bytes'])
  const faces = fonts.at(-1)
  if (faces === undefined || !('faces' in faces)) throw new Error('no faces were registered')
  // The bytes are handed over before the faces that name them, and both before the entry's body.
  expect(ran).toBe(3)
  expect(faces.faces.map((face) => face.src)).toEqual([[{ asset: sent[0]!.name }], [{ local: 'Brand Bold' }, { asset: sent[1]!.name }], [{ asset: sent[0]!.name }]])
  for (const call of sent) expect(call.name).toMatch(/^nuc_font_[0-9a-f]{64}$/)
})

test('a .css file without @font-face registers no faces and imports no font runtime', async () => {
  made = app(files)
  const code = await bundled(made, 'production')
  expect(code).not.toContain('registerFontFaces')
  expect(run(code).fonts).toEqual([])
})

test('a font file that is missing fails the build at its url()', async () => {
  made = app({
    'src/index.ts': `import './app.css'\n`,
    'src/app.css': `.a { color: red }\n@font-face { font-family: "Brand"; src: url("./fonts/Missing.ttf"); }\n`,
  })
  const failed = await bundled(made, 'production').then(() => undefined, (error: unknown) => error)
  expect(failed).toBeInstanceOf(Error)
  const message = String((failed as Error).message)
  expect(message).toContain("can't read the font file `src/fonts/Missing.ttf`")
  expect(message).toContain('src/app.css:2:41')
})

for (const mode of ['development', 'production'] as const) {
  test(`${mode}: an imported font keeps its NitroUI asset name and is available to nested Text`, async () => {
    made = app({
      'src/index.ts': "import face from './Brand.otf'\nglobalThis.__ran = face\n",
      'src/Brand.otf': 'brand bytes',
    })
    const catalog = made.path('build/Assets.xcassets')
    const result = await bundle(made.entry, undefined, {
      platform: 'ios', mode, reactCompiler: false, assetCatalog: catalog, appPlugins: { root: made.root, entries: [plugin, stub] },
    })
    const { fonts, ran } = run(result.output.map(output => output.type === 'chunk' ? output.code : '').join('\n'))
    if (typeof ran !== 'string') throw new Error('Expected a font asset name')
    expect(ran).toMatch(/^nitro_font_[0-9a-f]{64}$/)
    expect(readdirSync(catalog)).toContain(`${ran}.dataset`)
    expect(fonts).toEqual(mode === 'development' ? [{ name: ran, base64: Buffer.from('brand bytes').toString('base64') }] : [])
  })
}
