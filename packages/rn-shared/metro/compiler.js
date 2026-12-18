// Standalone CSS compiler loader for `@nucss/rn-shared` (`@nucss/rn-lite/metro` & `@nucss/rn/metro`).
// Loads `nuc_css.wasm` located beside this module (built by `scripts/build-compiler-wasm.sh`)
// and compiles stylesheets with `TargetProfile::RnLite` (mode 3) or `TargetProfile::RnFull` (mode 4)
// with zero dependency on `@nucss/nitro-ui`.
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { existsSync, readFileSync, statSync } from 'node:fs'
import { createRequire } from 'node:module'
import { dirname, isAbsolute, relative, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

/** Must match `crates/nuc-css-wasm/src/abi.rs::ABI_VERSION`. */
const ABI_VERSION = 3

const MODE_NITRO = 0
const MODE_FILES = 1
const MODE_RN_LITE = 3
const MODE_RN_FULL = 4
const NATIVE_MODES = {
  ios: { 'rn-lite': 5, 'rn-full': 7 },
  android: { 'rn-lite': 6, 'rn-full': 8 },
}

export const wasmPath = fileURLToPath(new URL('./nuc_css.wasm', import.meta.url))
const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true })

let compiledModule
let instance
let currentFiles

function getExports(packageName = '@nucss/rn-shared') {
  if (instance !== undefined) return instance
  if (compiledModule === undefined) {
    if (!existsSync(wasmPath)) {
      throw new Error(
        `[${packageName}] CSS compiler WASM module is missing (${wasmPath}). ` +
          `In the nucss repository run scripts/build-compiler-wasm.sh; an installed package should ship it.`,
      )
    }
    compiledModule = new WebAssembly.Module(readFileSync(wasmPath))
  }
  const created = new WebAssembly.Instance(compiledModule, {
    nuc: {
      locate: hostLocate,
      load: hostLoad,
      load_bytes: hostLoadBytes,
    },
  })
  const made = created.exports
  if (made.nuc_abi_version() !== ABI_VERSION) {
    throw new Error(
      `[${packageName}] ${wasmPath} has ABI version ${made.nuc_abi_version()}, expected ${ABI_VERSION}. ` +
        `Rebuild it with scripts/build-compiler-wasm.sh.`,
    )
  }
  instance = made
  return made
}

function readText(ptr, len) {
  return decoder.decode(new Uint8Array(getExports().memory.buffer, ptr, len))
}

function writeSized(bytes) {
  const wasm = getExports()
  const ptr = wasm.nuc_alloc(4 + bytes.length)
  const view = new DataView(wasm.memory.buffer)
  view.setUint32(ptr, bytes.length, true)
  new Uint8Array(wasm.memory.buffer, ptr + 4, bytes.length).set(bytes)
  return ptr
}

function hostLocate(importer, importerLen, url, urlLen) {
  const found = currentFiles?.locate(readText(importer, importerLen), readText(url, urlLen))
  return found === undefined ? 0 : writeSized(encoder.encode(found))
}

function hostLoad(name, nameLen) {
  let status = 0
  let body
  try {
    if (currentFiles === undefined) throw new Error('no compilation is reading files')
    body = currentFiles.load(readText(name, nameLen))
  } catch (error) {
    status = 1
    body = error instanceof Error ? error.message : String(error)
  }
  const encoded = encoder.encode(body)
  const answer = new Uint8Array(1 + encoded.length)
  answer[0] = status
  answer.set(encoded, 1)
  return writeSized(answer)
}

function hostLoadBytes(name, nameLen) {
  try {
    const bytes = currentFiles?.loadBytes?.(readText(name, nameLen))
    return bytes === undefined ? 0 : writeSized(bytes)
  } catch {
    return 0
  }
}

function encodeRequest(mode, sources) {
  const parts = sources.flatMap((source) => [encoder.encode(source.name), encoder.encode(source.css)])
  const totalLen = 5 + parts.reduce((sum, part) => sum + 4 + part.length, 0)
  const out = new Uint8Array(totalLen)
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

function callCompiler(mode, sources, files, packageName = '@nucss/rn-shared') {
  if (currentFiles !== undefined) {
    throw new Error(`[${packageName}] CSS compiler was called re-entrantly.`)
  }
  const wasm = getExports(packageName)
  const bytes = encodeRequest(mode, sources)
  currentFiles = files
  try {
    const input = wasm.nuc_alloc(bytes.length)
    new Uint8Array(wasm.memory.buffer, input, bytes.length).set(bytes)
    const output = wasm.nuc_answer(input, bytes.length)
    wasm.nuc_free(input, bytes.length)
    const length = new DataView(wasm.memory.buffer).getUint32(output, true)
    const response = new Uint8Array(wasm.memory.buffer, output + 4, length).slice()
    wasm.nuc_free(output, 4 + length)
    const headerLength = new DataView(response.buffer).getUint32(0, true)
    const header = JSON.parse(decoder.decode(response.subarray(4, 4 + headerLength)))
    if (header.failure !== undefined) {
      if (
        mode >= MODE_RN_LITE && header.failure.includes('unknown request mode')
      ) {
        throw new Error(
          `[${packageName}] ${wasmPath} is outdated and does not support RN target profiles (${header.failure}). ` +
            `Rebuild it with scripts/build-compiler-wasm.sh.`,
        )
      }
      throw new Error(`[${packageName}] CSS compiler refused the request: ${header.failure}`)
    }
    return {
      ok: header.ok,
      rules: header.rules,
      files: header.files,
      ...(header.fonts ? { fonts: header.fonts } : {}),
      warnings: header.warnings,
      errors: header.errors,
      bytes: response.subarray(4 + headerLength),
    }
  } catch (error) {
    if (error instanceof WebAssembly.RuntimeError) {
      instance = undefined
      const names = sources.map((source) => source.name).join(', ')
      throw new Error(`[${packageName}] CSS compiler crashed on ${names} (${error.message}).`, {
        cause: error,
      })
    }
    throw error
  } finally {
    currentFiles = undefined
  }
}

/** Compiles CSS sources using the given target profile (`'rn-lite'` mode 3, `'rn-full'` mode 4, `'nitro'` mode 0). */
export function compileCss(sources, files = diskFiles, target = 'rn-lite', packageName, platform) {
  const shared = target === 'rn-lite' ? MODE_RN_LITE : target === 'rn-full' ? MODE_RN_FULL : MODE_NITRO
  const resolvedPkg = packageName ?? (target === 'rn-full' ? '@nucss/rn' : '@nucss/rn-lite')
  return callCompiler(NATIVE_MODES[platform]?.[target] ?? shared, sources, files, resolvedPkg)
}

/** Compiles CSS sources using the `@nucss/rn-lite` target profile (mode 3) by default. */
export function compileRnLite(sources, files = diskFiles, target = 'rn-lite', packageName, platform) {
  return compileCss(sources, files, target, packageName, platform)
}

/** Compiles CSS sources using the `@nucss/rn` full target profile (mode 4: Taffy + CssPaint). */
export function compileRnFull(sources, files = diskFiles, packageName = '@nucss/rn', platform) {
  return compileCss(sources, files, 'rn-full', packageName, platform)
}

/** Lists all files contributing to the stylesheet (listed files + `@import`s) in cascade order. */
export function stylesheetFiles(sources, files = diskFiles, packageName = '@nucss/rn-shared') {
  return callCompiler(MODE_FILES, sources, files, packageName).files
}

function isFile(path) {
  try {
    return statSync(path).isFile()
  } catch {
    return false
  }
}

/** Disk file loader matching web/Metro `@import` resolution (relative paths + package exports). */
export const diskFiles = {
  locate(importer, url) {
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
    if (/^[a-z][a-z0-9+.-]*:/i.test(name) || name.startsWith('//')) {
      throw new Error('only files can be imported, not URLs')
    }
    if (!isFile(name)) throw new Error('no such file')
    return readFileSync(name, 'utf8')
  },
  loadBytes(name) {
    return isFile(name) ? new Uint8Array(readFileSync(name)) : undefined
  },
}

/** Normalizes a file path relative to `root` using forward slashes. */
export function appName(root, file) {
  return relative(root, file).split(sep).join('/')
}

/** Disk file loader using project-relative names. */
export function appFiles(root) {
  const onDisk = (name) => (isAbsolute(name) ? name : resolve(root, name))
  return {
    locate(importer, url) {
      const found = diskFiles.locate(onDisk(importer), url)
      return found === undefined || /^[a-z][a-z0-9+.-]*:/i.test(found) || found.startsWith('//')
        ? found
        : appName(root, found)
    },
    load: (name) => diskFiles.load(onDisk(name)),
    loadBytes: (name) => diskFiles.loadBytes?.(onDisk(name)),
  }
}

/** Formats compiler diagnostics into a single readable string. */
export function formatDiagnostics(diagnostics) {
  return diagnostics.map((d) => d.text || `${d.file}:${d.line}:${d.column}: ${d.message}`).join('\n\n')
}
