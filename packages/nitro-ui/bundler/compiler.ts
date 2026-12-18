// The CSS compiler for the bundler plugin: crates/nuc-css-wasm as a WebAssembly module (`nuc_css.wasm` beside this
// file, built by scripts/build-compiler-wasm.sh), so an app author needs no Rust. The stylesheet it returns is the
// `nuc-css` CLI's, byte for byte.
import { existsSync, readFileSync, statSync } from 'node:fs'
import { createRequire } from 'node:module'
import { dirname, isAbsolute, relative, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

/** A warning or an error of the compiler, with its place. */
export interface Diagnostic {
  /** The file, as it was named to the compiler. */
  file: string
  /** 1-based line, and 1-based column in characters. */
  line: number
  column: number
  /** Byte offset and length in the file's text. */
  offset: number
  len: number
  message: string
  help: string | null
  /** The message as the `nuc-css` CLI prints it: the place, the source line with a caret, the help. */
  text: string
}

/**
 * An image the stylesheet names (`url()` in `background-image`, `mask-image`, …): its key in the stylesheet's image
 * table — the file resolved against the stylesheet's name, or `data:<hash>.<ext>` for a `data:` URL — and that URL.
 */
export interface StyleImage {
  key: string
  /** The `data:` URL as written; `null` for a file. */
  data: string | null
  /** The `x` of its `image-set()` candidate; 1 for a plain `url()`. */
  scale: number
}

/** One entry of a face's `src` that can be tried when the app runs: a font file (its name as the compiler has it) or `local()`. */
export type StyleFontSource = { file: string } | { local: string }

/** An `@font-face` rule of the stylesheet. */
export interface StyleFontFace {
  family: string
  /** The weights it covers, 1–1000: one weight twice, or a variable font's range. */
  weight: [number, number]
  style: 'normal' | 'italic' | 'oblique'
  /** An oblique face's angles in degrees, lowest first. */
  oblique: [number, number]
  /** The widths it covers, percentages. */
  stretch: [number, number]
  /** `font-feature-settings` and `font-variation-settings` of the face: OpenType tags and their values. */
  features: [string, number][]
  variations: [string, number][]
  /** The sources to try, in order. */
  src: StyleFontSource[]
  /** The stylesheet that declares it and where its first file's `url()` is (1-based). */
  file: string
  line: number
  column: number
}

export interface Compiled {
  ok: boolean
  rules: number
  /** The stylesheet's image table, in table order. */
  images: StyleImage[]
  /** Every file the stylesheet is made of, in cascade order: the listed ones and what they `@import`. */
  files: string[]
  warnings: Diagnostic[]
  errors: Diagnostic[]
  /** The compiled stylesheet, for `registerStyles`; empty unless `ok`. */
  bytes: Uint8Array
}

/** A listed file: its name (a path; `@import` resolves against it) and its text. */
export interface Source {
  name: string
  css: string
}

/** How the compiler finds and reads the files `@import` names. */
export interface Files {
  /** The name of the file `url` names in `importer`, or `undefined` when there is no such place. */
  locate(importer: string, url: string): string | undefined
  /** The file's text; throws with the reason when it can't be read. */
  load(name: string): string
  /** An image file's bytes, for its size; `undefined` when it can't be read (the image is drawn at its box's size). */
  loadBytes?(name: string): Uint8Array | undefined
}

/** Changes with crates/nuc-css-wasm/src/abi.rs's `ABI_VERSION`. */
const ABI_VERSION = 3

interface Exports {
  memory: WebAssembly.Memory
  nuc_abi_version(): number
  nuc_alloc(len: number): number
  nuc_free(ptr: number, len: number): void
  nuc_answer(ptr: number, len: number): number
}

const wasmPath = fileURLToPath(new URL('./nuc_css.wasm', import.meta.url))
const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true })
let compiledModule: WebAssembly.Module | undefined
let instance: Exports | undefined
/** The files of the call in progress: the module's two imports read them. */
let current: Files | undefined

function exports(): Exports {
  if (instance !== undefined) return instance
  if (compiledModule === undefined) {
    if (!existsSync(wasmPath)) {
      throw new Error(`nucss: the CSS compiler is missing (${wasmPath}). In the nucss repository run scripts/build-compiler-wasm.sh; an installed package should contain it.`)
    }
    compiledModule = new WebAssembly.Module(readFileSync(wasmPath))
  }
  const created = new WebAssembly.Instance(compiledModule, { nuc: { locate: hostLocate, load: hostLoad, load_bytes: hostLoadBytes } })
  // The exports are checked by the version below; WebAssembly's own type is a bag of unknown values.
  const made = created.exports as unknown as Exports
  if (made.nuc_abi_version() !== ABI_VERSION) {
    throw new Error(`nucss: ${wasmPath} is built for another version of the plugin (ABI ${made.nuc_abi_version()}, expected ${ABI_VERSION}). Rebuild it with scripts/build-compiler-wasm.sh.`)
  }
  instance = made
  return made
}

function text(ptr: number, len: number): string {
  return decoder.decode(new Uint8Array(exports().memory.buffer, ptr, len))
}

/** A buffer of the module's memory holding `u32` length + `bytes`: what the module's imports return. */
function sized(bytes: Uint8Array): number {
  const wasm = exports()
  const ptr = wasm.nuc_alloc(4 + bytes.length)
  // After the allocation: growing the memory replaces its buffer.
  const view = new DataView(wasm.memory.buffer)
  view.setUint32(ptr, bytes.length, true)
  new Uint8Array(wasm.memory.buffer, ptr + 4, bytes.length).set(bytes)
  return ptr
}

function hostLocate(importer: number, importerLen: number, url: number, urlLen: number): number {
  const found = current?.locate(text(importer, importerLen), text(url, urlLen))
  return found === undefined ? 0 : sized(encoder.encode(found))
}

function hostLoad(name: number, nameLen: number): number {
  let status = 0
  let body: string
  try {
    if (current === undefined) throw new Error('no build is reading files')
    body = current.load(text(name, nameLen))
  } catch (error) {
    status = 1
    body = error instanceof Error ? error.message : String(error)
  }
  const encoded = encoder.encode(body)
  const answer = new Uint8Array(1 + encoded.length)
  answer[0] = status
  answer.set(encoded, 1)
  return sized(answer)
}

function hostLoadBytes(name: number, nameLen: number): number {
  try {
    const bytes = current?.loadBytes?.(text(name, nameLen))
    return bytes === undefined ? 0 : sized(bytes)
  } catch {
    return 0
  }
}

function request(mode: 0 | 1 | 2, sources: Source[]): Uint8Array {
  const parts = sources.flatMap((source) => [encoder.encode(source.name), encoder.encode(source.css)])
  const out = new Uint8Array(5 + parts.reduce((sum, part) => sum + 4 + part.length, 0))
  const view = new DataView(out.buffer)
  out[0] = mode
  view.setUint32(1, sources.length, true)
  let at = 5
  for (const part of parts) {
    view.setUint32(at, part.length, true)
    out.set(part, at + 4)
    at += 4 + part.length
  }
  return out
}

interface Header {
  ok: boolean
  rules: number
  files: string[]
  images?: StyleImage[]
  fonts?: StyleFontFace[]
  warnings: Diagnostic[]
  errors: Diagnostic[]
  failure?: string
}

function answer(mode: 0 | 1 | 2, sources: Source[], files: Files): Compiled & { fonts: StyleFontFace[] } {
  if (current !== undefined) throw new Error('nucss: the CSS compiler was called while it was compiling.')
  const wasm = exports()
  const bytes = request(mode, sources)
  current = files
  try {
    const input = wasm.nuc_alloc(bytes.length)
    new Uint8Array(wasm.memory.buffer, input, bytes.length).set(bytes)
    const output = wasm.nuc_answer(input, bytes.length)
    wasm.nuc_free(input, bytes.length)
    const length = new DataView(wasm.memory.buffer).getUint32(output, true)
    // A copy: the module's memory is reused by the next call.
    const response = new Uint8Array(wasm.memory.buffer, output + 4, length).slice()
    wasm.nuc_free(output, 4 + length)
    const headerLength = new DataView(response.buffer).getUint32(0, true)
    const header: Header = JSON.parse(decoder.decode(response.subarray(4, 4 + headerLength)))
    if (header.failure !== undefined) throw new Error(`nucss: the CSS compiler refused the build's request: ${header.failure}`)
    return { ok: header.ok, rules: header.rules, files: header.files, images: header.images ?? [], fonts: header.fonts ?? [], warnings: header.warnings, errors: header.errors, bytes: response.subarray(4 + headerLength) }
  } catch (error) {
    if (error instanceof WebAssembly.RuntimeError) {
      // A panic in the compiler aborts the module: its memory is in an unknown state, so the next call gets a new one.
      instance = undefined
      const names = sources.map((source) => source.name).join(', ')
      throw new Error(`nucss: the CSS compiler crashed on ${names} (${error.message}). This is a bug in nucss.`, { cause: error })
    }
    throw error
  } finally {
    current = undefined
  }
}

/** Compiles the listed files, in cascade order, into one stylesheet. */
export function compile(sources: Source[], files: Files = diskFiles): Compiled {
  return answer(0, sources, files)
}

/** The images the stylesheet of `sources` names, without compiling: what a build ships with the app. */
export function stylesheetImages(sources: Source[], files: Files = diskFiles): StyleImage[] {
  return answer(2, sources, files).images
}

/**
 * The images the stylesheet of `sources` names and its `@font-face` rules, without compiling: the files a build ships
 * with the app, and the faces it registers.
 */
export function stylesheetAssets(sources: Source[], files: Files = diskFiles): { images: StyleImage[]; fonts: StyleFontFace[] } {
  const { images, fonts } = answer(2, sources, files)
  return { images, fonts }
}

/** The files the stylesheet of `sources` is made of, in cascade order, without compiling: what a build watches. */
export function stylesheetFiles(sources: Source[], files: Files = diskFiles): string[] {
  return answer(1, sources, files).files
}

function isFile(path: string): boolean {
  try {
    return statSync(path).isFile()
  } catch {
    return false
  }
}

/**
 * Files from disk, as web bundlers find them: `@import "x.css"` is a path against the importing file's; when no
 * such file exists and the URL is not relative, it is a file of a package (`@import "@nucss/nitro-ui/base.css"`),
 * resolved from the importing file's folder through the package's `exports`.
 */
export const diskFiles: Files = {
  locate(importer, url) {
    // A URL with a scheme is not a file: `load` says so at the `@import`.
    if (/^[a-z][a-z0-9+.-]*:/i.test(url) || url.startsWith('//')) return url
    const beside = resolve(dirname(importer), url)
    if (url.startsWith('.') || url.startsWith('/') || isFile(beside)) return beside
    try {
      return createRequire(importer).resolve(url)
    } catch {
      return beside
    }
  },
  load(name) {
    if (/^[a-z][a-z0-9+.-]*:/i.test(name) || name.startsWith('//')) throw new Error('only files can be imported, not URLs')
    if (!isFile(name)) throw new Error('no such file')
    return readFileSync(name, 'utf8')
  },
  loadBytes(name) {
    return isFile(name) ? new Uint8Array(readFileSync(name)) : undefined
  },
}

/**
 * The name the compiler gets for a file of an app: its path from the app folder (`src/app.css`), so the stylesheet (its
 * image table) holds no path of the machine that built it. `@import`, `url()` and the messages resolve against these
 * names.
 */
export function appName(root: string, file: string): string {
  return relative(root, file).split(sep).join('/')
}

/** [`diskFiles`] for names from the app folder `root` ([`appName`]). */
export function appFiles(root: string): Files {
  const onDisk = (name: string): string => (isAbsolute(name) ? name : resolve(root, name))
  return {
    locate(importer, url) {
      const found = diskFiles.locate(onDisk(importer), url)
      return found === undefined || /^[a-z][a-z0-9+.-]*:/i.test(found) || found.startsWith('//') ? found : appName(root, found)
    },
    load: (name) => diskFiles.load(onDisk(name)),
    loadBytes: (name) => diskFiles.loadBytes?.(onDisk(name)),
  }
}
