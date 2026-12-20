// nucss's bundler plugin: `import './app.css'` in a NitroUI app.
//
//   app.json:  { "bundler": { "plugins": ["@nucss/nitro-ui/bundler"] } }
//
// Every `.css` file the app imports is compiled, together, into the one stylesheet the engine loads, and that
// stylesheet is registered before the app's first render. In development an edit of a `.css` file replaces the
// stylesheet in the running app: no component runs again and no view is recreated. How it works and why:
// docs/CSS-LOADING.md.
//
// - A `.css` module becomes two lines of JavaScript: an import of the sheet module and its own HMR acceptance; and
//   an import of every image and font file its stylesheet names, which NitroUI's bundler ships with the app.
// - The sheet module is one virtual module. It holds the compiled stylesheet as text and registers it.
// - The stylesheet is every `.css` module reachable from the app's entry, in the order the modules run (each file
//   once, at its first place), compiled in one call: the cascade sees the files in import order, as on the web.
// - In a full build the list of files is complete only when the module graph is, so the sheet module is generated
//   with an empty stylesheet behind a marker and `renderChunk` writes the compiled one in. A hot update never
//   passes through `renderChunk`, so there the sheet module's `load` compiles: by then the graph is known.
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { dirname, isAbsolute, join, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { Plugin, PluginContext } from 'rolldown'
import { appFiles, appName, compile, stylesheetAssets, stylesheetFiles, type Diagnostic, type StyleFontFace, type StyleImage } from './compiler'

/** What NitroUI passes a bundler plugin for each build (`BundlerPluginContext` of `nitro-ui-bundler`). */
export interface BuildContext {
  /** The app folder. */
  root: string
  /** Undefined when the build doesn't target one platform. */
  platform: 'ios' | 'android' | undefined
  mode: 'development' | 'production'
  target?: 'app' | 'widget'
}

/** One `.css` file the app imports, before it is compiled. */
export interface PreprocessInput extends BuildContext {
  /** The file's absolute path. */
  file: string
  /** The file's text. */
  css: string
}

export interface PreprocessOutput {
  /** The CSS to compile in the file's place. An `@import` left in it is resolved against the file's path. */
  css: string
  /**
   * Absolute paths of the other files (or folders) the result was made from. When one changes in development the
   * file is preprocessed again and the stylesheet replaced.
   */
  dependencies?: string[]
}

/**
 * Turns the text of a `.css` file the app imports into the CSS that is compiled: how a tool that generates CSS
 * (Tailwind) joins the build. Called once per build for every imported `.css` file, and again in development
 * whenever that file or one of its `dependencies` changes. A thrown error is reported as a build error at the file.
 */
export type Preprocess = (input: PreprocessInput) => PreprocessOutput | Promise<PreprocessOutput>

export interface CssPluginOptions {
  preprocess?: Preprocess
}

/**
 * The sheet module's name, as `.css` modules import it and as Rolldown knows it. Not the usual `\0` id of a virtual
 * module: Rolldown leaves `\0` modules out of source maps, a patch of a stylesheet edit is this module alone, and
 * NitroUI's dev server ends its process on a patch without a source map ("HMR patch has no source map").
 */
const SHEET_ID = 'virtual:nucss/sheet'
/**
 * Stands before the compiled stylesheet in the sheet module, so a full build finds where to write it. No other
 * module of a bundle has this text: the runtime is told how many characters to skip instead of knowing the marker.
 */
export const SHEET_MARKER = 'nucss-sheet:'
const runtime = fileURLToPath(new URL('../src/sheet.ts', import.meta.url))
const imagesRuntime = fileURLToPath(new URL('../src/images.ts', import.meta.url))
const fontsRuntime = fileURLToPath(new URL('../src/fonts.ts', import.meta.url))
/**
 * The modules that carry a font file's bytes in a development build, by the file's hash. There NitroUI's own module
 * of an imported font may hand the bytes to NitroUI's registry instead of packaging the file (under its dev server
 * and in `nitro-ui test`; a plugin can't tell), and custom labels cannot read that registry. A production
 * build needs none of this: the file is packaged, and the painters read it from the app. No `\0`, as the sheet
 * module's id.
 */
const FONT_ID = 'virtual:nucss/font/'
const PROP_FONT_ID = 'virtual:nucss/prop-font/'
/** The image files NitroUI's bundler ships (its `nativeAssets`: an asset catalog on iOS, resources on Android). */
const SHIPPED = /\.(svg|png|jpe?g|webp)$/i

/** The bytes of a `data:` URL (base64 or percent-encoded). */
function dataBytes(url: string): Buffer | undefined {
  const comma = url.indexOf(',')
  if (!url.startsWith('data:') || comma < 0) return undefined
  const head = url.slice(5, comma)
  const payload = url.slice(comma + 1)
  if (head.split(';').some((part) => part.trim().toLowerCase() === 'base64')) return Buffer.from(payload, 'base64')
  try {
    return Buffer.from(decodeURIComponent(payload), 'latin1')
  } catch {
    return undefined
  }
}

/** `NUCSS_DEBUG=1` prints, for every compile of the stylesheet, what it read and how long it took. */
const debug = process.env.NUCSS_DEBUG === '1'

/** A module that takes its own hot updates: nothing that imports it runs again. Only the dev server has `import.meta.hot`. */
const ACCEPT = 'import.meta.hot.accept()\n'

function isCss(id: string): boolean {
  return id.endsWith('.css') && !id.startsWith('\0')
}

function sameList(a: string[], b: string[]): boolean {
  return a.length === b.length && a.every((item, index) => item === b[index])
}

/**
 * The rules and at-rules around a place in CSS, outermost first, each by its prelude (`@layer utilities`, `.p-4`).
 * A reading of the text for a message, not a parse: braces in strings and comments are not told apart.
 */
function enclosing(css: string, at: number): string[] {
  const preludes: string[] = []
  let closed = 0
  for (let i = at - 1; i >= 0; i--) {
    const char = css[i]
    if (char === '}') closed += 1
    else if (char === '{' && closed > 0) closed -= 1
    else if (char === '{') {
      let start = i - 1
      while (start >= 0 && css[start] !== ';' && css[start] !== '{' && css[start] !== '}') start -= 1
      preludes.unshift(css.slice(start + 1, i).trim().replace(/\s+/g, ' '))
      i = start + 1
    }
  }
  return preludes
}

/**
 * A mistake or a warning in CSS a preprocessor wrote in the file's place (Tailwind's CSS for the app's classes): its
 * line is a line of that CSS, not of the author's file. The message says so and names the rule it is in, which is
 * what tells the author where it came from (the class); its place in the file is the file's start.
 */
function inGenerated(found: Diagnostic, css: string): Diagnostic {
  const rules = enclosing(css, Buffer.from(css).subarray(0, found.offset).toString().length).filter((prelude) => prelude !== '')
  const within = rules.length > 0 ? `, in ${rules.map((rule) => `\`${rule}\``).join(' ')}` : ''
  const where = `${found.file}:${found.line}:${found.column}`
  const generated = `CSS generated from ${found.file} (line ${found.line} of the generated CSS)${within}`
  // A mistake's place is on a line of its own (`--> file:line:column`); a warning starts with it.
  const placed = found.text.startsWith(`${where}: `) ? generated + found.text.slice(where.length) : found.text.replace(`--> ${where}`, `--> ${generated}`)
  // The innermost rule also goes after the message itself: the first line is all NitroUI's error screen shows.
  const rule = rules.at(-1)
  const message = rule === undefined ? found.message : `${found.message}, in \`${rule}\``
  const text = placed.replace(found.message, message)
  return { ...found, message, text, line: 1, column: 1, offset: 0, len: 1 }
}

/**
 * A file's state on disk, to tell that it was written since it was read: its modification time, its size and its
 * inode (an editor that saves by renaming a new file into place changes the inode). `gone` when it can't be read.
 */
function stateOf(file: string): string {
  try {
    const stats = statSync(file, { bigint: true })
    return `${stats.mtimeNs}:${stats.size}:${stats.ino}`
  } catch {
    return 'gone'
  }
}

/**
 * A file system stamps a modification time from a clock of a few milliseconds (ext4: the kernel's tick), so a file
 * written again within that time, to the same size, keeps its state. A file read less than `YOUNG` ms after it was
 * written is therefore looked at once more when that time has passed (`fresh`, `freshSources`).
 */
const YOUNG = 20

/** How long the dev engine asks for nothing before its round is taken as ended (`roundEnded`), in ms. */
const ROUND_END = 100

/** How often the check of a round's end is made again while the stylesheet has mistakes, in ms. */
const ERROR_AGAIN = 250

/** How long after a round's end the sheet module may still be asked for before the plugin asks for it itself, in ms. */
const SHEET_LATE = 1000

function young(file: string): boolean {
  try {
    const age = Date.now() - Number(statSync(file, { bigint: true }).mtimeMs)
    return age >= 0 && age < YOUNG
  } catch {
    return false
  }
}

/** A root file read: what was made of it, and the state of every file that went into it when it was read. */
interface Read {
  file: string
  /** The file, what it `@import`s and its fonts' files: compared at every use (`fresh`). */
  seen: Map<string, string>
  /** Its preprocessor's other dependencies (the sources Tailwind scans): compared when a round ends. */
  sources: Map<string, string>
  made: Promise<Prepared>
  /** What was made, once it is. */
  root?: Prepared
  /** A file of `seen` was young when read: the time (ms) from which the read is confirmed, once. */
  confirm?: number
  /** One of the young files is not the root file itself: its text is not kept, so the read is made again. */
  again?: boolean
  /** A file of `sources` was young when read: the time (ms) from which the read is made again, once. */
  later?: number
  /** A file was found changed: the read is not used again. */
  stale?: boolean
}

/**
 * Whether the file, what it imports and its fonts are as they were. Compared at every use. A read of a young file
 * is trusted until the file is `YOUNG` ms old, so one round reads a file once; at the first use after that the
 * file's text is compared with the text that was read, which tells a second write the state could not.
 */
function fresh(read: Read): boolean {
  if (read.stale === true) return false
  for (const [file, state] of read.seen) {
    if (stateOf(file) === state) continue
    read.stale = true
    return false
  }
  if (read.confirm === undefined || Date.now() < read.confirm || read.root === undefined) return true
  read.confirm = undefined
  let same = false
  if (read.again !== true) {
    try {
      same = readFileSync(read.file, 'utf8') === read.root.text
    } catch {
      same = false
    }
  }
  if (!same) read.stale = true
  return same
}

/** Whether the preprocessor's other dependencies are as they were; one that was young when read counts as changed, once. */
function freshSources(read: Read): boolean {
  if (read.stale === true) return false
  for (const [file, state] of read.sources) {
    if (stateOf(file) === state) continue
    read.stale = true
    return false
  }
  if (read.later === undefined || Date.now() < read.later || read.root === undefined) return true
  read.stale = true
  return false
}

/** A root file read (and preprocessed): what is compiled in its place and what else it was made from. */
interface Prepared {
  file: string
  css: string
  /** A preprocessor wrote `css`: it is not the file's text. */
  generated: boolean
  /** The files it `@import`s and its preprocessor's dependencies. */
  watch: string[]
  /** The files whose text it was made from, beside itself: what it `@import`s and its fonts' files. */
  read: string[]
  /** The file's own text, as read. */
  text: string
  /** The images its stylesheet names (keys of the stylesheet's image table). */
  images: StyleImage[]
  /** Its `@font-face` rules (with those of the files it `@import`s). */
  fonts: StyleFontFace[]
  failure?: Diagnostic
}

/** One compile of the whole stylesheet. */
interface Sheet {
  order: string[]
  ok: boolean
  /** The stylesheet in base64; empty unless `ok`. */
  encoded: string
  errors: Diagnostic[]
  warnings: Diagnostic[]
  /** Every file read that is not one of `order`. */
  watch: string[]
}

/**
 * Stops the build when the app's layout engine is not this package's: the components call the engine's own
 * functions, and without them the native build ends in a linker error (iOS) or a missing header (Android) that
 * names neither `app.json` nor the fix. Read from the app as NitroUI's CLI reads it: `layoutEngine` in `app.json`,
 * resolved from the app's folder. The provider must be bundled with the module at the same version.
 * Its parent package may be installed under another name. A folder without `app.json` is not an app of NitroUI's CLI and is not checked.
 */
export function checkLayoutEngine(root: string): void {
  const config = join(root, 'app.json')
  if (!existsSync(config)) return
  const named = (JSON.parse(readFileSync(config, 'utf8')) as { layoutEngine?: unknown }).layoutEngine
  const own = (JSON.parse(readFileSync(fileURLToPath(new URL('../package.json', import.meta.url)), 'utf8')) as { version: string }).version
  const then = 'then run `nitro-ui prepare` and build the app again'
  const set = `Set "layoutEngine": "@nucss/nitro-ui/layout", ${then}.`
  if (typeof named !== 'string' || named === '') {
    throw new Error(`nucss: app.json has no "layoutEngine", so the app is built with NitroUI's default layout engine, which is not the bundled CSS provider. ${set}`)
  }
  let manifest: string
  try {
    manifest = createRequire(join(root, 'package.json')).resolve(`${named}/package.json`)
  } catch {
    throw new Error(`nucss: app.json's "layoutEngine" is "${named}", and the app cannot resolve this provider. Install @nucss/nitro-ui@${own} in the app. ${set}`)
  }
  const provider = JSON.parse(readFileSync(manifest, 'utf8')) as { name: string; version: string }
  if (provider.name !== 'nucss-layout-provider' || !existsSync(join(dirname(manifest), 'include/NitroLayoutCss.h'))) {
    throw new Error(`nucss: app.json's "layoutEngine" is "${named}", which is not the bundled CSS provider. ${set}`)
  }
  const engine = provider.version
  if (engine !== own) {
    throw new Error(`nucss: the layout engine "${named}" is ${engine} and @nucss/nitro-ui is ${own}. They are one build: reinstall @nucss/nitro-ui@${own}, ${then}.`)
  }
}

/**
 * The plugin, for use from code: a package that generates CSS wraps it with its `preprocess`
 * (`export default (context) => cssPlugin(context, { preprocess })`) and the app lists that package in
 * `bundler.plugins` instead of this one.
 */
export function cssPlugin(context: BuildContext, options: CssPluginOptions = {}): Plugin {
  checkLayoutEngine(context.root)
  const stamp = resolve(context.root, 'node_modules/.cache/nucss', `${context.platform ?? 'any'}-${context.mode}.stamp`)
  /**
   * The module graph as the plugin last saw it whole: each module's static and dynamic imports, taken from
   * `moduleParsed` and, at the end of a full build, from Rolldown's own graph. Not read from Rolldown during a hot
   * update: there a module that is being parsed again has no imports for a moment, and the walk would lose the
   * `.css` files under it.
   */
  const graph = new Map<string, { imports: string[]; dynamic: string[] }>()
  /** The app's entry modules: where the walk for `.css` modules starts. */
  const entries = new Set<string>()
  /** A full build runs from `buildStart` to a `renderChunk` that succeeds; between full builds, hot updates. */
  let phase: 'building' | 'live' = 'building'
  /** The sheet module's last `load` was a hot one: it watches every file of the stylesheet. */
  let armed = false
  /** The sheet module's code with the last stylesheet that compiled. */
  let lastGood: string | undefined
  /** The list of the last compile the sheet module or `renderChunk` asked for. */
  let lastOrder: string[] | undefined
  /** The list the sheet module was last asked to load again for: asked once, whatever comes of it. */
  let requested: string | undefined
  let stamps = 0
  /** A request to load the sheet module again that its `load` has not answered yet. */
  let reload: ReturnType<typeof setTimeout> | undefined
  let checking = false
  /** How many loads the dev engine has asked for. */
  let loads = 0
  /** The check a round ends with (`roundEnded`): one timer, none while the dev engine is idle. */
  let roundTimer: ReturnType<typeof setTimeout> | undefined
  /** The stylesheet of the files as last compiled, and the one the dev engine was last given (`keyOf`). */
  let current: string | undefined
  let told: string | undefined
  /** The files each root file was last made from: their states are taken before the next read of it. */
  const known = new Map<string, { read: string[]; sources: string[] }>()
  const warned = new Set<string>()
  /** The build is the dev server's: modules are replaced in the running app. */
  let hot = false

  const named = (file: string): string => appName(context.root, file)
  const onDisk = (name: string): string => (isAbsolute(name) ? name : resolve(context.root, name))
  const filesOfApp = appFiles(context.root)
  /** Where a `data:` image is written for NitroUI's bundler to ship: a file named by its key. */
  const dataFolder = resolve(context.root, 'node_modules/.cache/nucss/images')
  function imageFile(image: StyleImage): string | undefined {
    if (image.data === null) return onDisk(image.key)
    const file = resolve(dataFolder, image.key.slice('data:'.length))
    if (!existsSync(file)) {
      const bytes = dataBytes(image.data)
      if (bytes === undefined) return undefined
      mkdirSync(dataFolder, { recursive: true })
      writeFileSync(file, bytes)
    }
    return file
  }
  /** The font files a development build carries, by the id of the module that carries each: the file's hash. */
  const fontModules = new Map<string, string>()
  const hashes = new Map<string, { stamp: string; hash: string }>()
  /** The `.css` modules that have registered faces: one that has no face any more says so. */
  const hadFonts = new Set<string>()
  /** A font file's content hash, read again only when the file changed. */
  function fontHash(file: string): string {
    const stat = statSync(file)
    const stamp = `${stat.mtimeMs}:${stat.size}`
    const known = hashes.get(file)
    if (known !== undefined && known.stamp === stamp) return known.hash
    const hash = createHash('sha256').update(readFileSync(file)).digest('hex')
    hashes.set(file, { stamp, hash })
    return hash
  }
  /**
   * What a `.css` module imports for a font file: in a production build the file itself (NitroUI packages it, and
   * the import's value is the asset's name); in a development build the module that carries its bytes.
   */
  function fontImport(file: string): string {
    if (context.mode !== 'development') return file
    const id = `${FONT_ID}${fontHash(file)}`
    fontModules.set(id, file)
    return id
  }
  /** The module of a font file in a development build: it hands the bytes to the painters and is the font's name. */
  function fontModule(id: string): string {
    const file = fontModules.get(id)
    if (file === undefined) throw new Error(`nucss: no font file is known for ${id}`)
    const name = `nuc_font_${id.slice(FONT_ID.length)}`
    return (
      `import { registerFontData } from ${JSON.stringify(fontsRuntime)}\n` +
      `registerFontData(${JSON.stringify(name)}, ${JSON.stringify(readFileSync(file).toString('base64'))})\n` +
      `export default ${JSON.stringify(name)}\n`
    )
  }
  /**
   * A `.css` module: the sheet module; every image its stylesheet names as an import, so NitroUI's bundler ships
   * the file with the app (its `ImageLoader`, registered under the image's key for the painters); and its
   * `@font-face` rules, each font file an import too (`key`: the `.css` file's name, what its faces are kept under).
   */
  const cssModule = (key: string, images: StyleImage[] = [], fonts: StyleFontFace[] = []): string => {
    const lines = [`import ${JSON.stringify(SHEET_ID)}`]
    const shipped = images.flatMap((image) => {
      const file = imageFile(image)
      return file !== undefined && SHIPPED.test(file) ? [{ key: image.key, file }] : []
    })
    if (shipped.length > 0) {
      lines.push(`import { registerImage } from ${JSON.stringify(imagesRuntime)}`)
      shipped.forEach(({ file }, i) => lines.push(`import image${i} from ${JSON.stringify(file)}`))
      shipped.forEach(({ key }, i) => lines.push(`registerImage(${JSON.stringify(key)}, image${i})`))
    }
    if (fonts.length > 0 || hadFonts.has(key)) {
      hadFonts.add(key)
      // Each file once, whatever number of faces name it.
      const files = [...new Set(fonts.flatMap((face) => face.src.flatMap((source) => ('file' in source ? [onDisk(source.file)] : []))))]
      lines.push(`import { registerFontFaces } from ${JSON.stringify(fontsRuntime)}`)
      files.forEach((file, i) => lines.push(`import font${i} from ${JSON.stringify(fontImport(file))}`))
      const faces = fonts.map((face) => {
        const src = face.src.map((source) => ('file' in source ? `{asset:font${files.indexOf(onDisk(source.file))}}` : `{local:${JSON.stringify(source.local)}}`))
        const { family, weight, style, oblique, stretch, features, variations } = face
        return `${JSON.stringify({ family, weight, style, oblique, stretch, features, variations }).slice(0, -1)},"src":[${src.join(',')}]}`
      })
      lines.push(`registerFontFaces(${JSON.stringify(key)}, [${faces.join(',')}])`)
    }
    return `${lines.join('\n')}\n${hot ? ACCEPT : ''}`
  }
  const sheetModule = (encoded: string): string =>
    `import { registerEncodedStyles } from ${JSON.stringify(runtime)}\n` +
    `registerEncodedStyles(${JSON.stringify(SHEET_MARKER + encoded)}, ${SHEET_MARKER.length})\n${hot ? ACCEPT : ''}`
  // What was read and compiled, kept until a file the stylesheet is made from changes (or a full build starts):
  // files are read and compiled once for all the modules that ask in a round. A change is known in two ways: the
  // bundler says so (`watchChange`), and each use compares the files with what they were when read (`fresh`). The
  // second is what holds when the dev engine runs a round without having reported a file that was written.
  const prepared = new Map<string, Read>()
  let compiled: { key: string; roots: Read[]; sheet: Promise<Sheet> } | undefined

  /** Every file the stylesheet was last made from: the `.css` modules, what they import, what was preprocessed. */
  const inputs = new Set<string>()

  /** `file` is one of them, or is inside a folder that is (a preprocessor may name folders). */
  function isInput(file: string): boolean {
    if (inputs.has(file)) return true
    for (const input of inputs) if (file.startsWith(input + sep)) return true
    return false
  }

  function newRound(): void {
    prepared.clear()
    compiled = undefined
  }

  const shown = (text: string): string => text.replaceAll(context.root + sep, '')

  function failure(file: string, message: string): Diagnostic {
    return { file, line: 1, column: 1, offset: 0, len: 1, message, help: null, text: `${message}\n --> ${file}\n` }
  }

  async function prepare(file: string): Promise<Prepared> {
    let css: string
    try {
      css = readFileSync(file, 'utf8')
    } catch (error) {
      return { file, css: '', generated: false, watch: [], read: [], text: '', images: [], fonts: [], failure: failure(file, `can't read the file: ${error instanceof Error ? error.message : String(error)}`) }
    }
    const written = css
    let dependencies: string[] = []
    if (options.preprocess !== undefined) {
      try {
        const output = await options.preprocess({ ...context, file, css })
        css = output.css
        dependencies = output.dependencies ?? []
      } catch (error) {
        return { file, css: '', generated: false, watch: [], read: [], text: written, images: [], fonts: [], failure: failure(file, error instanceof Error ? error.message : String(error)) }
      }
    }
    const generated = css !== written
    try {
      const imported = stylesheetFiles([{ name: file, css }]).filter((name) => name !== file)
      const { images, fonts } = stylesheetAssets([{ name: named(file), css }], filesOfApp)
      // A font file is watched: under the dev server a replaced file reaches the running app.
      const fontFiles = [...new Set(fonts.flatMap((face) => face.src.flatMap((source) => ('file' in source ? [onDisk(source.file)] : []))))]
      const watch = [...imported, ...dependencies, ...fontFiles]
      const read = [...imported, ...fontFiles]
      for (const face of fonts) {
        const missing = face.src.find((source) => 'file' in source && !existsSync(onDisk(source.file)))
        if (missing === undefined || !('file' in missing)) continue
        const where = onDisk(face.file)
        const message = `can't read the font file \`${missing.file}\` of \`@font-face { font-family: "${face.family}" }\``
        const text = `${message}\n --> ${where}:${face.line}:${face.column}\n`
        return { file, css, generated, watch, read, text: written, images, fonts: [], failure: { file: where, line: face.line, column: face.column, offset: 0, len: 1, message, help: null, text } }
      }
      return { file, css, generated, watch, read, text: written, images, fonts }
    } catch (error) {
      return { file, css, generated, watch: dependencies, read: [], text: written, images: [], fonts: [], failure: failure(file, error instanceof Error ? error.message : String(error)) }
    }
  }

  /** The file as it is now: what the cache holds of it if it is as it was when read, else read again. */
  function readOnce(file: string): Read {
    const kept = prepared.get(file)
    if (kept !== undefined && fresh(kept)) return kept
    // The states are taken before the read: a file written in between is read again at the next check. The files
    // other than the root are known from the last read of it; one seen for the first time gets its state after.
    const seen = new Map([[file, stateOf(file)]])
    const sources = new Map<string, string>()
    const read: Read = { file, seen, sources, made: prepare(file) }
    const note = (other: string, states: Map<string, string>, confirm: () => void): void => {
      if (states.has(other)) return
      states.set(other, stateOf(other))
      if (young(other)) confirm()
    }
    const imported = (): void => {
      read.again = true
      read.confirm = Date.now() + YOUNG
    }
    const scanned = (): void => void (read.later = Date.now() + YOUNG)
    if (young(file)) read.confirm = Date.now() + YOUNG
    const before = known.get(file)
    for (const other of before?.read ?? []) note(other, seen, imported)
    for (const other of before?.sources ?? []) note(other, sources, scanned)
    void read.made.then((root) => {
      read.root = root
      const others = new Set(root.read)
      for (const other of seen.keys()) if (other !== file && !others.has(other)) seen.delete(other)
      for (const other of others) note(other, seen, imported)
      const dependencies = new Set(root.watch.filter((other) => !seen.has(other)))
      for (const other of sources.keys()) if (!dependencies.has(other)) sources.delete(other)
      for (const other of dependencies) note(other, sources, scanned)
      known.set(file, { read: [...others], sources: [...dependencies] })
    })
    prepared.set(file, read)
    return read
  }

  async function compileOrder(order: string[], reads: Read[]): Promise<Sheet> {
    const started = performance.now()
    const roots = await Promise.all(reads.map((read) => read.made))
    const failures = roots.flatMap((root) => (root.failure === undefined ? [] : [root.failure]))
    const watch = new Set(roots.flatMap((root) => root.watch))
    if (failures.length > 0) return { order, ok: false, encoded: '', errors: failures, warnings: [], watch: [...watch] }
    try {
      const read = performance.now()
      const result = compile(roots.map((root) => ({ name: named(root.file), css: root.css })), filesOfApp)
      const done = performance.now()
      for (const file of result.files.map(onDisk)) if (!order.includes(file)) watch.add(file)
      const encoded = result.ok ? Buffer.from(result.bytes).toString('base64') : ''
      if (debug) {
        const outcome = result.ok ? `${result.rules} rules, ${result.bytes.length} bytes` : `${result.errors.length} mistake(s)`
        console.log(`nucss: ${result.files.length} files → ${outcome}: read ${(read - started).toFixed(1)} ms, compile ${(done - read).toFixed(1)} ms`)
      }
      const generated = new Map(roots.flatMap((root) => (root.generated ? [[named(root.file), root.css] as const] : [])))
      // Messages name files as the compiler got them (from the app folder); the build reports them at the files.
      const placed = (found: Diagnostic): Diagnostic => {
        const css = generated.get(found.file)
        return { ...(css === undefined ? found : inGenerated(found, css)), file: onDisk(found.file) }
      }
      return { order, ok: result.ok, encoded, errors: result.errors.map(placed), warnings: result.warnings.map(placed), watch: [...watch] }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      return { order, ok: false, encoded: '', errors: [failure(order[0] ?? context.root, message)], warnings: [], watch: [...watch] }
    }
  }

  function compileOnce(order: string[]): Promise<Sheet> {
    const key = order.join('\n')
    // Each file as it is now; the compiled sheet is kept only if it was made from exactly these reads.
    const roots = order.map(readOnce)
    if (compiled === undefined || compiled.key !== key || compiled.roots.some((read, index) => read !== roots[index])) {
      const sheet = compileOrder(order, roots)
      compiled = { key, roots, sheet }
      void sheet.then((made) => {
        for (const file of [...made.order, ...made.watch]) inputs.add(file)
        if (compiled?.sheet === sheet) current = keyOf(made)
      })
    }
    return compiled.sheet
  }

  /**
   * The `.css` modules reachable from the entries, in the order their modules run: depth-first over static imports,
   * a module after what it imports, each once. What is reached only through `import()` comes after.
   */
  function cssOrder(): string[] {
    const seen = new Set<string>()
    const order: string[] = []
    const dynamic: string[] = []
    const walk = (start: string): void => {
      const stack: { id: string; imports: string[]; next: number }[] = []
      const enter = (id: string): void => {
        if (seen.has(id)) return
        seen.add(id)
        const node = graph.get(id)
        if (node !== undefined) dynamic.push(...node.dynamic)
        stack.push({ id, imports: node?.imports ?? [], next: 0 })
      }
      enter(start)
      for (let top = stack.at(-1); top !== undefined; top = stack.at(-1)) {
        const next = top.imports[top.next]
        if (next !== undefined) {
          top.next += 1
          enter(next)
        } else {
          stack.pop()
          if (isCss(top.id)) order.push(top.id)
        }
      }
    }
    for (const entry of entries) walk(entry)
    for (let i = 0; i < dynamic.length; i++) walk(dynamic[i]!)
    return order
  }

  /** The whole graph from Rolldown, when a full build has finished loading it. */
  function readGraph(ctx: PluginContext): void {
    graph.clear()
    entries.clear()
    for (const id of ctx.getModuleIds()) {
      const info = ctx.getModuleInfo(id)
      if (info === null) continue
      graph.set(id, { imports: info.importedIds, dynamic: info.dynamicallyImportedIds })
      if (info.isEntry) entries.add(id)
    }
  }

  function touchStamp(): void {
    mkdirSync(dirname(stamp), { recursive: true })
    stamps += 1
    writeFileSync(stamp, `${Date.now()} ${stamps}\n`)
  }

  /**
   * Makes the dev engine load the sheet module again: the module watches the stamp file. Rolldown's dev engine can
   * miss a change made while it is busy with another (ran: about one in six when the stamp was written during the
   * round that asked for it), so the stamp is rewritten until the sheet module's `load` has run, a few times at most.
   */
  function reloadSheet(): void {
    if (reload !== undefined) return
    let tries = 0
    const attempt = (): void => {
      tries += 1
      touchStamp()
      reload = tries < 6 ? setTimeout(attempt, 150 * tries) : undefined
      reload?.unref()
    }
    attempt()
  }

  const mistakesOf = (errors: Diagnostic[]): string => errors.map((error) => error.text).join('\n')

  /** A stylesheet as one value: its bytes, or its mistakes. */
  const keyOf = (sheet: Sheet): string => (sheet.ok ? `ok ${sheet.encoded}` : `bad ${mistakesOf(sheet.errors)}`)

  /**
   * A workaround for a gap of Rolldown's dev engine (docs/internals/NITRO-UI.md): it does not report a file written
   * while it is busy with a round, so an edit saved at that moment would wait for the next one. Only under the dev
   * server: a build that is not hot never comes here.
   *
   * A round has ended when the dev engine has asked this plugin for nothing for `ROUND_END` ms: every load arms one
   * timer again, so the last load of a round always gets its check, and a check that falls between two loads of a
   * slow round is only made once more after the later one. The check is one pass of `stat` over what the stylesheet
   * was made from: each `.css` file, what it imports, its fonts, and its preprocessor's dependencies (`checkRound`).
   * While the stylesheet has mistakes the check is made again every `ERROR_AGAIN` ms, since a fix may come at any
   * time; with no mistake and no load there is no timer.
   */
  function roundEnded(after = ROUND_END): void {
    if (!hot || phase !== 'live') return
    clearTimeout(roundTimer)
    roundTimer = setTimeout(() => void checkRound(false), after)
    roundTimer.unref()
  }

  function roundForgotten(): void {
    clearTimeout(roundTimer)
    roundTimer = undefined
  }

  async function checkRound(confirmed: boolean): Promise<void> {
    roundTimer = undefined
    // The app's folder is gone when a build is closed without a word (a test's): nothing to check.
    if (!hot || phase !== 'live' || !existsSync(context.root)) return
    const at = loads
    const started = performance.now()
    const order = cssOrder().filter((file) => existsSync(file))
    const changed = order.filter((file) => {
      const read = prepared.get(file)
      return read === undefined || !fresh(read) || !freshSources(read)
    })
    if (debug) {
      const files = order.reduce((count, file) => count + (prepared.get(file)?.seen.size ?? 0) + (prepared.get(file)?.sources.size ?? 0), 0)
      console.log(`nucss: a round's end: ${files} files compared in ${(performance.now() - started).toFixed(2)} ms, ${changed.length} of ${order.length} stylesheet files to read again`)
    }
    // The files are as they were read, and the dev engine has the stylesheet they give (or their mistakes).
    const given = current === undefined || current === told || reload !== undefined
    if (changed.length === 0 && given) return again()
    // The dev engine reports a change it saw within a few tens of ms: it is left that long before anything is done.
    // With no file changed, the stylesheet is one the sheet module has not been asked for yet: its load may be the
    // rest of a slow round, and gets `SHEET_LATE` ms.
    if (!confirmed) {
      roundTimer = setTimeout(() => void (loads === at ? checkRound(true) : again()), changed.length > 0 ? ROUND_END : SHEET_LATE)
      roundTimer.unref()
      return
    }
    for (const file of changed) prepared.delete(file)
    const sheet = await compileOnce(order)
    // A load came meanwhile: its round ends with a check of its own.
    if (loads !== at || roundTimer !== undefined) return
    // Something to tell only when the files compile and give another stylesheet than the dev engine has. Mistakes
    // can't be told from here: they are thrown from a `.css` module's load, which only the dev engine starts.
    if (sheet.ok && keyOf(sheet) !== told && reload === undefined) reloadSheet()
    again()
  }

  /** While the stylesheet has mistakes, the check is made again. */
  function again(): void {
    if (told !== undefined && told.startsWith('bad ') && roundTimer === undefined) roundEnded(ERROR_AGAIN)
  }

  /** The sheet module's `load` ran: what was asked for has happened. */
  function sheetLoaded(): void {
    clearTimeout(reload)
    reload = undefined
  }

  /** Fails the build (or the hot update) with every mistake; NitroUI shows the first, at its place. */
  function fail(ctx: PluginContext, errors: Diagnostic[], prefer?: string): never {
    const first = errors.find((error) => error.file === prefer) ?? errors[0]!
    // The first line is what NitroUI's error screen shows as the message: the first mistake's own.
    const list = [first, ...errors.filter((error) => error !== first)].map((error) => shown(error.text)).join('\n')
    const count = errors.length === 1 ? '1 mistake' : `${errors.length} mistakes`
    return ctx.error({
      message: `${list}\n${count} in the app's CSS`,
      id: first.file,
      loc: { file: first.file, line: first.line, column: first.column - 1 },
    })
  }

  /** Each distinct warning once for the life of this build (a dev server's: until it is restarted). */
  function warn(ctx: PluginContext, sheet: Sheet): void {
    for (const warning of sheet.warnings) {
      const text = shown(warning.text)
      if (warned.has(text)) continue
      warned.add(text)
      ctx.warn(text)
    }
  }

  async function loadCss(ctx: PluginContext, id: string) {
    if (debug) console.log(`nucss: load ${shown(id)} (${phase})`)
    loads += 1
    // Rolldown's dev engine watches a file a plugin loads only when told to.
    ctx.addWatchFile(id)
    const read = readOnce(id)
    const root = await read.made
    for (const file of root.watch) ctx.addWatchFile(file)
    if (root.failure !== undefined) {
      told = `bad ${mistakesOf([root.failure])}`
      roundEnded()
      fail(ctx, [root.failure])
    }
    if (phase === 'live') {
      // A hot update: the error is thrown here, from a real file's module, because an error thrown from the sheet
      // module's `load` makes Rolldown's dev engine (1.3.4) stop watching (docs/CSS-LOADING.md).
      // When a module changes, the dev engine loads the `.css` modules it imports again, and does so before it
      // reports the module's new imports (ran). A file deleted together with its import is still in the list then:
      // it is left out here. A file that is gone but still imported fails on its own, in its module's load.
      const listed = cssOrder()
      const order = listed.filter((file) => file === id || existsSync(file))
      const sheet = await compileOnce(order.includes(id) ? order : [...order, id])
      if (!sheet.ok) {
        // Until the mistake is fixed every change runs this failing round again: nothing more to ask for.
        sheetLoaded()
        requested = undefined
        told = keyOf(sheet)
        roundEnded()
        fail(ctx, sheet.errors, id)
      }
      // The sheet module is not loaded again by this change when it does not watch this file: after a full build
      // that loaded it anew (it was loaded before the stylesheet's files were known), or when this file is new to
      // the stylesheet. Its stamp makes the dev engine load it, in a second round.
      if (!armed || lastOrder === undefined || !sameList(listed, lastOrder)) reloadSheet()
      roundEnded()
    }
    return { code: cssModule(named(id), root.images, root.fonts), moduleType: 'js' as const, moduleSideEffects: 'no-treeshake' as const }
  }

  async function loadSheet(ctx: PluginContext) {
    if (debug) console.log(`nucss: load the sheet module (${phase})`)
    loads += 1
    sheetLoaded()
    if (hot) ctx.addWatchFile(stamp)
    if (phase === 'live') {
      const order = cssOrder()
      lastOrder = order
      requested = undefined
      const sheet = await compileOnce(order)
      for (const file of [...order, ...sheet.watch]) ctx.addWatchFile(file)
      armed = true
      if (sheet.ok) {
        warn(ctx, sheet)
        lastGood = sheetModule(sheet.encoded)
        told = keyOf(sheet)
      }
      roundEnded()
      // With mistakes in the CSS the app keeps the last stylesheet that compiled; a `.css` module reports them.
    } else {
      armed = false
    }
    const code = lastGood ?? sheetModule('')
    return { code, moduleType: 'js' as const, moduleSideEffects: 'no-treeshake' as const }
  }

  return {
    name: '@nucss/nitro-ui',
    options(input) {
      const devMode = input.experimental?.devMode
      hot = devMode !== undefined && devMode !== false
      // The stamp exists before the dev engine starts watching it.
      if (hot && stamps === 0) touchStamp()
      return null
    },
    buildStart() {
      phase = 'building'
      newRound()
      roundForgotten()
    },
    closeWatcher() {
      roundForgotten()
      sheetLoaded()
    },
    watchChange(id) {
      // An edit of a module that imports `.css` files makes the dev engine load their modules again: what was read
      // and compiled stays good unless a file the stylesheet is made from changed.
      if (isCss(id) || isInput(id)) newRound()
    },
    resolveId: {
      filter: { id: /^virtual:nucss\/(sheet$|font\/)|\.(ttf|otf)$/i },
      async handler(source, importer) {
        if (source === SHEET_ID || source.startsWith(FONT_ID)) return source
        // Keep NitroUI's import for plain Text. A nested Text has its own label and needs
        // the same asset's bytes before its first measure, even on the dev server.
        if (context.mode !== 'development' || context.target === 'widget' || importer?.startsWith(PROP_FONT_ID)) return null
        const file = await this.resolve(source, importer, { skipSelf: true })
        if (!file || file.external || !isAbsolute(file.id) || !/\.(ttf|otf)$/i.test(file.id)) return null
        const id = PROP_FONT_ID + file.id
        fontModules.set(id, file.id)
        return id
      },
    },
    load: {
      filter: { id: /\.css$|^virtual:nucss\/(sheet$|font\/|prop-font\/)/ },
      handler(id) {
        if (id.startsWith(PROP_FONT_ID)) {
          const file = fontModules.get(id)
          if (!file) return null
          this.addWatchFile(file)
          const code =
            `import name from ${JSON.stringify(file)}\n` +
            `import { registerFontData } from ${JSON.stringify(fontsRuntime)}\n` +
            `registerFontData(name, ${JSON.stringify(readFileSync(file).toString('base64'))})\n` +
            'export default name\n'
          return { code, moduleType: 'js' as const, moduleSideEffects: false }
        }
        if (id === SHEET_ID) return loadSheet(this)
        if (id.startsWith(FONT_ID)) return { code: fontModule(id), moduleType: 'js' as const, moduleSideEffects: 'no-treeshake' as const }
        if (isCss(id)) return loadCss(this, id)
        return null
      },
    },
    moduleParsed(info) {
      graph.set(info.id, { imports: info.importedIds, dynamic: info.dynamicallyImportedIds })
      if (info.isEntry) entries.add(info.id)
      if (phase !== 'live' || checking) return
      // A hot update that changes which `.css` files are imported: the sheet module has no file of its own that
      // changed, so its stamp is rewritten and the dev engine loads it again. Once for a list: a round that fails
      // is run again by every later change, the stamp's included.
      checking = true
      setTimeout(() => {
        checking = false
        if (phase !== 'live' || lastOrder === undefined) return
        const order = cssOrder()
        const key = order.join('\n')
        if (sameList(order, lastOrder) || key === requested) return
        requested = key
        reloadSheet()
      }, 0)
    },
    async renderChunk(code) {
      if (!code.includes(SHEET_MARKER)) return null
      readGraph(this)
      const order = cssOrder()
      lastOrder = order
      requested = undefined
      const sheet = await compileOnce(order)
      if (!sheet.ok) fail(this, sheet.errors)
      warn(this, sheet)
      lastGood = sheetModule(sheet.encoded)
      told = keyOf(sheet)
      phase = 'live'
      // Under the dev server the stylesheet stays text, as hot updates carry it. A built app gets the bytes as an
      // array literal in the marked string's place: measured in a Release build (docs/CSS-LOADING.md), Hermes makes
      // the array of the gallery's stylesheet in 0.35 ms and decodes its base64 in 4.6 ms, at every start.
      const text = (): string => SHEET_MARKER + sheet.encoded
      const bytes = (): string => `new Uint8Array([${Buffer.from(sheet.encoded, 'base64').join(',')}])`
      const marked = `${SHEET_MARKER}[A-Za-z0-9+/=]*`
      const written = hot
        ? code.replaceAll(new RegExp(marked, 'g'), text)
        : code.replaceAll(new RegExp(`(["'\`])${marked}\\1`, 'g'), bytes).replaceAll(new RegExp(marked, 'g'), text)
      // The stylesheet is written on the line the marker is on: no line of the chunk moves.
      return { code: written, map: null }
    },
  }
}

/** The plugin as `app.json` lists it: `"bundler": { "plugins": ["@nucss/nitro-ui/bundler"] }`. It takes no options. */
export default function nucss(context: BuildContext, options?: unknown): Plugin {
  if (options !== undefined && options !== null && (typeof options !== 'object' || Object.keys(options).length > 0)) {
    throw new Error(`@nucss/nitro-ui/bundler takes no options in app.json; got ${JSON.stringify(options)}.`)
  }
  return cssPlugin(context)
}
