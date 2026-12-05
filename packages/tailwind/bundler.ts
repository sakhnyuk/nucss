// @nucss/tailwind's bundler plugin: Tailwind CSS 4 in a NitroUI app.
//
//   app.json:  { "bundler": { "plugins": ["@nucss/tailwind/bundler"] } }   (in place of "@nucss/core/bundler")
//
// It is nucss's plugin with Tailwind's own compiler in front of it: every `.css` file the app imports goes
// through Tailwind first, which expands `@import "tailwindcss"`, `@theme`, `@apply` and the rest and writes the CSS
// of the classes it finds in the app's sources; nucss then compiles that CSS as it compiles any other. The
// plugin never edits what Tailwind wrote. How it works and what Tailwind's CSS does on a phone: docs/TAILWIND.md.
//
// Tailwind is driven the way its Vite plugin (`@tailwindcss/vite`) drives it: per `.css` file one compiler
// (`@tailwindcss/node`) and one scanner of the sources (`@tailwindcss/oxide`), with one difference: the CSS is
// always that of the classes in the sources as they are now (see `Root.scan`). A file that uses nothing of Tailwind
// is passed on untouched.
import { readFileSync, statSync } from 'node:fs'
import { createRequire } from 'node:module'
import { basename, dirname, extname, join } from 'node:path'
import * as tailwindNode from '@tailwindcss/node'
import { compile } from '@tailwindcss/node'
import { clearRequireCache } from '@tailwindcss/node/require-cache'
import { Scanner } from '@tailwindcss/oxide'
import { cssPlugin, type BuildContext, type Preprocess, type PreprocessOutput } from '@nucss/core/bundler'

type Compiler = Awaited<ReturnType<typeof compile>>

/** `NUCSS_DEBUG=1` prints, for every run of Tailwind, what it scanned and how long it took. */
const debug = process.env.NUCSS_DEBUG === '1'

// Tailwind's feature bits, read from the module: its types declare them a `const enum`, which TypeScript does not
// let a module read under `verbatimModuleSyntax`, and copying the numbers would tie this file to one version.
const Features = (tailwindNode as unknown as { Features: Record<'AtApply' | 'JsPluginCompat' | 'ThemeFunction' | 'Utilities' | 'Variants', number> }).Features

/** What makes a `.css` file Tailwind's business; a file with none of these is plain CSS. */
const TAILWIND = Features.AtApply | Features.JsPluginCompat | Features.ThemeFunction | Features.Utilities | Features.Variants

/** A file written less than this many ms ago may be written again without its state changing (a file system's clock). */
const YOUNG = 20

/**
 * A file as it is when read: its state (modification time, size, inode; `null` when it can't be read), and whether
 * it was written so recently that a second write could leave the same state. What was read from a young file is
 * read again the next time.
 */
function seen(file: string): { state: string | null; young: boolean } {
  try {
    const stats = statSync(file, { bigint: true })
    const age = Date.now() - Number(stats.mtimeMs)
    return { state: `${stats.mtimeNs}:${stats.size}:${stats.ino}`, young: age >= 0 && age < YOUNG }
  } catch {
    return { state: null, young: false }
  }
}

/** A class name as it is written in a selector (CSSOM's `CSS.escape`, which Tailwind's own escaping follows). */
function escaped(name: string): string {
  let out = ''
  for (let i = 0; i < name.length; i++) {
    const code = name.charCodeAt(i)
    const char = name[i]!
    if (code === 0) out += '�'
    else if ((code >= 1 && code <= 31) || code === 127 || (code >= 48 && code <= 57 && (i === 0 || (i === 1 && name[0] === '-')))) out += `\\${code.toString(16)} `
    else if (i === 0 && name.length === 1 && char === '-') out += '\\-'
    else if (code >= 128 || char === '-' || char === '_' || (code >= 48 && code <= 57) || (code >= 65 && code <= 90) || (code >= 97 && code <= 122)) out += char
    else out += `\\${char}`
  }
  return out
}

const utf8 = new TextDecoder('utf-8', { fatal: true })

/** A glob that matches exactly this file name (Tailwind's patterns are globs: `[id].tsx` is a name, not a class). */
function literalPattern(name: string): string {
  return name.replace(/[\\[\]{}()*?!]/g, '\\$&')
}

/**
 * The candidates of one source file, as Tailwind's own scan (`Scanner.scan()`, which its Vite and PostCSS plugins
 * take their candidates from) reads them: the file's bytes. A text file goes to the scanner as its text; a file that
 * is not UTF-8 — a native project's keystore or jar, which Tailwind's automatic detection lists when its extension
 * isn't one of the binary ones it knows — is scanned by a scanner of that file alone, as `scan()` reads it.
 * (`getCandidatesWithPositions({ file })` reads a file as UTF-8 text and aborts the process on anything else.)
 */
function candidatesOf(scanner: Scanner, file: string): string[] {
  let bytes: Buffer
  try {
    bytes = readFileSync(file)
  } catch {
    return [] // gone since the walk listed it
  }
  let text: string
  try {
    text = utf8.decode(bytes)
  } catch {
    const alone = new Scanner({ sources: [{ base: dirname(file), pattern: literalPattern(basename(file)), negated: false }] })
    return alone.scan()
  }
  return scanner.getCandidatesWithPositions({ content: text, extension: extname(file).slice(1) }).map((entry) => entry.candidate)
}

/** One `.css` file the app imports, as Tailwind sees it. */
class Root {
  private compiler: Compiler | undefined
  private scanner: Scanner | undefined
  /** The file's text the compiler was made from. */
  private text: string | undefined
  /** The other files the compiler was made from (what the file `@import`s, `@config` and `@plugin` modules), as they were. */
  private made = new Map<string, { state: string | null; young: boolean }>()
  /** The class candidates of every scanned file, as they were when the file had this state. */
  private found = new Map<string, { state: string | null; young: boolean; candidates: string[] }>()
  /** What the compiler was last given, and the CSS it wrote for it. */
  private given = new Set<string>()
  private written = ''
  /** The call of `generate` that runs, or the last one. */
  private running: Promise<unknown> = Promise.resolve()

  constructor(
    private readonly file: string,
    private readonly appRoot: string,
  ) {}

  private stale(css: string): boolean {
    if (this.compiler === undefined || this.scanner === undefined || css !== this.text) return true
    for (const [file, was] of this.made) {
      if (was.young || was.state === null || seen(file).state !== was.state) return true
    }
    return false
  }

  private async compile(css: string): Promise<Compiler> {
    // JS modules Tailwind loaded for this file (`@plugin`, `@config`) are read again.
    clearRequireCache([...this.made.keys()])
    this.made.clear()
    this.text = css
    this.given = new Set()
    this.written = ''
    this.compiler = await compile(css, {
      base: dirname(this.file),
      // A `url()` in an `@import`ed file is written relative to that file; Tailwind inlines the import, so the URL is
      // rebased onto the importing file, as Tailwind's own Vite and PostCSS plugins have it (their default). Without
      // it `url("../assets/x.svg")` in `src/kit/icons.css` named `assets/x.svg` beside the app folder.
      shouldRewriteUrls: true,
      onDependency: (path) => void this.made.set(path, seen(path)),
    })
    return this.compiler
  }

  /**
   * The candidates in the sources as they are now. Tailwind's scanner, like its Vite plugin, only ever adds to what
   * it found: there a class taken out of a source stays in the CSS until the dev server restarts, which a browser
   * shrugs off. Here it would not do: a half-typed `w-[12p]` writes a declaration that is not CSS, nucss
   * reports it, and the report would stay after the class was finished. So the scanner only says which files to
   * read (its walk of the sources: `.gitignore`, `@source`), and each file's candidates are kept by file and read
   * again when the file changes.
   */
  private scan(scanner: Scanner): Set<string> {
    scanner.scan()
    const found = new Map<string, { state: string | null; young: boolean; candidates: string[] }>()
    const all = new Set<string>()
    for (const file of scanner.files) {
      const now = seen(file)
      const known = this.found.get(file)
      const current =
        known !== undefined && !known.young && now.state !== null && known.state === now.state ? known : { ...now, candidates: candidatesOf(scanner, file) }
      found.set(file, current)
      for (const candidate of current.candidates) all.add(candidate)
    }
    this.found = found
    return all
  }

  /**
   * Tailwind's CSS for the file and everything it was made from; `undefined` for a file that is plain CSS. One call
   * at a time: a call made while another runs waits for it. The compiler, the scanner and what they were made from
   * are one state, and a second call that started while the first was making a compiler for new text would find
   * the text already noted and build with the compiler of the old one.
   */
  generate(css: string): Promise<PreprocessOutput | undefined> {
    const made = this.running.then(() => this.run(css))
    this.running = made.catch(() => undefined)
    return made
  }

  private async run(css: string): Promise<PreprocessOutput | undefined> {
    const started = performance.now()
    if (this.stale(css)) {
      const compiler = await this.compile(css)
      // What is scanned for classes: Tailwind's automatic detection from the app folder (it leaves out what
      // `.gitignore` names, `node_modules`, binary files and stylesheets), unless the file says otherwise with
      // `source(...)` on its import; plus its `@source` lines.
      const root = compiler.root
      const start = root === 'none' ? [] : root === null ? [{ base: this.appRoot, pattern: '**/*', negated: false }] : [{ ...root, negated: false }]
      this.scanner = new Scanner({ sources: [...start, ...compiler.sources] })
    }
    let compiler = this.compiler!
    const scanner = this.scanner!
    if ((compiler.features & TAILWIND) === 0) return undefined
    const ready = performance.now()
    let candidates = new Set<string>()
    if ((compiler.features & Features.Utilities) !== 0) {
      candidates = this.scan(scanner)
      // Tailwind's compiler keeps every candidate it was given. When one whose rule is in the CSS is gone from the
      // sources, the compiler is made again, so the CSS is that of the sources as they are (and of a build).
      for (const candidate of this.given) {
        if (!candidates.has(candidate) && this.written.includes(`.${escaped(candidate)}`)) {
          compiler = await this.compile(css)
          break
        }
      }
    }
    const scanned = performance.now()
    const built = compiler.build([...candidates])
    this.given = candidates
    this.written = built
    // Every file that was scanned: when one changes (a class added in a component), Tailwind runs again.
    const dependencies = new Set([...this.made.keys(), ...this.found.keys()])
    dependencies.delete(this.file)
    if (debug) {
      const ms = (from: number, to: number): string => (to - from).toFixed(1)
      console.log(
        `@nucss/tailwind: ${this.file.replace(this.appRoot + '/', '')}: ${this.found.size} files scanned, ${candidates.size} candidates, ` +
          `${built.length} bytes of CSS: compiler ${ms(started, ready)} ms, scan ${ms(ready, scanned)} ms, build ${ms(scanned, performance.now())} ms`,
      )
    }
    return { css: built, dependencies: [...dependencies] }
  }
}

/** The version of the package `name` that `from` (a folder or a file in it) resolves, or `undefined` when it resolves none. */
function versionOf(name: string, from: string): string | undefined {
  let entry: string
  try {
    entry = createRequire(join(from, 'noop.js')).resolve(name)
  } catch {
    return undefined
  }
  for (let folder = dirname(entry); folder !== dirname(folder); folder = dirname(folder)) {
    try {
      const manifest = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8')) as { name?: string; version?: string }
      if (manifest.name === name) return manifest.version
    } catch {
      // No manifest in this folder: the package's is further up.
    }
  }
  return undefined
}

/**
 * Tailwind's packages are released together and work only as one version: the compiler (`tailwindcss`, which
 * `@tailwindcss/node` runs), the scanner, and the `tailwindcss` whose CSS files the app's `@import "tailwindcss"`
 * names. Two versions in one install would compile one version's CSS with another's code.
 */
function checkVersions(appRoot: string): void {
  const here = dirname(new URL(import.meta.url).pathname)
  const node = versionOf('@tailwindcss/node', here)
  const found: [string, string | undefined][] = [
    ['@tailwindcss/node', node],
    ['@tailwindcss/oxide', versionOf('@tailwindcss/oxide', here)],
    ['tailwindcss (the app\'s)', versionOf('tailwindcss', appRoot)],
  ]
  const missing = found.filter(([, version]) => version === undefined).map(([name]) => name)
  if (missing.length > 0) {
    throw new Error(`@nucss/tailwind: ${missing.join(' and ')} not found. Install tailwindcss${node === undefined ? '' : `@${node}`} in the app (this package brings @tailwindcss/node and @tailwindcss/oxide itself).`)
  }
  if (found.some(([, version]) => version !== node)) {
    const list = found.map(([name, version]) => `${name} ${version}`).join(', ')
    throw new Error(`@nucss/tailwind: Tailwind's packages must be one version, found ${list}. Install tailwindcss@${node} in the app: this package is built for that version.`)
  }
}

/**
 * Tailwind as a `preprocess` of nucss's plugin, for a package that wraps both. `appRoot` is the app folder:
 * where Tailwind's automatic source detection starts.
 */
export function tailwind(appRoot: string): Preprocess {
  const roots = new Map<string, Root>()
  return async ({ file, css }) => {
    let root = roots.get(file)
    if (root === undefined) {
      root = new Root(file, appRoot)
      roots.set(file, root)
    }
    return (await root.generate(css)) ?? { css }
  }
}

/** The plugin as `app.json` lists it: `"bundler": { "plugins": ["@nucss/tailwind/bundler"] }`. It takes no options. */
export default function nucssTailwind(context: BuildContext, options?: unknown): ReturnType<typeof cssPlugin> {
  if (options !== undefined && options !== null && (typeof options !== 'object' || Object.keys(options).length > 0)) {
    throw new Error(`@nucss/tailwind/bundler takes no options in app.json; got ${JSON.stringify(options)}. Tailwind is configured in CSS (@theme, @source, @plugin).`)
  }
  checkVersions(context.root)
  return cssPlugin(context, { preprocess: tailwind(context.root) })
}
