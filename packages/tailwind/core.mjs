// Shared Tailwind CSS 4 compiler and source scanner for @nucss/tailwind.
//
// Used by both `@nucss/tailwind/bundler` (NitroUI) and `@nucss/tailwind/metro` (@nucss/rn-lite).
// Keeps zero dependency on `@nucss/nitro-ui` and uses pure ESM JavaScript so stock Node.js >=22.18
// can load it directly from `node_modules/` via `require()` or `import()` without a build step.
import { createHash } from 'node:crypto'
import { readFileSync, realpathSync, statSync } from 'node:fs'
import { createRequire } from 'node:module'
import { basename, dirname, extname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import * as tailwindNode from '@tailwindcss/node'
import * as tailwindOxide from '@tailwindcss/oxide'

/** `NUCSS_DEBUG=1` prints, for every run of Tailwind, what it scanned and how long it took. */
const debug = process.env.NUCSS_DEBUG === '1'

const ownRequire = createRequire(import.meta.url)

const compile = tailwindNode.compile
if (typeof compile !== 'function') {
  throw new Error(
    '@nucss/tailwind: @tailwindcss/node does not export `compile`. Ensure @tailwindcss/node 4.x is installed.',
  )
}

const Scanner = tailwindOxide.Scanner
if (typeof Scanner !== 'function') {
  throw new Error(
    '@nucss/tailwind: @tailwindcss/oxide does not export `Scanner`. Ensure @tailwindcss/oxide 4.x is installed.',
  )
}

let clearRequireCache = (files) => {
  const cache = ownRequire.cache
  if (!cache) return
  for (const file of files) delete cache[file]
}
try {
  const requireCache = ownRequire('@tailwindcss/node/require-cache')
  if (typeof requireCache?.clearRequireCache === 'function') {
    clearRequireCache = requireCache.clearRequireCache
  }
} catch {
  // Fallback above clears CJS require.cache directly if @tailwindcss/node/require-cache is absent.
}

const Features = tailwindNode.Features
if (
  typeof Features !== 'object' ||
  Features === null ||
  typeof Features.AtApply !== 'number' ||
  typeof Features.JsPluginCompat !== 'number' ||
  typeof Features.ThemeFunction !== 'number' ||
  typeof Features.Utilities !== 'number' ||
  typeof Features.Variants !== 'number'
) {
  throw new Error(
    '@nucss/tailwind: @tailwindcss/node does not export the expected `Features` bitmask. Ensure @tailwindcss/node 4.x is installed.',
  )
}
const FEATURE_UTILITIES = Features.Utilities

/** What makes a `.css` file Tailwind's business; a file with none of these is plain CSS. */
const TAILWIND =
  Features.AtApply |
  Features.JsPluginCompat |
  Features.ThemeFunction |
  FEATURE_UTILITIES |
  Features.Variants

/** A file written less than this many ms ago may be written again without its state changing (a file system's clock). */
const YOUNG = 20

const fallbackBaseCss = realpathSync(fileURLToPath(new URL('./base.css', import.meta.url)))

let cachedTailwindNodeRequire

function getTailwindNodeRequire() {
  if (cachedTailwindNodeRequire !== undefined) return cachedTailwindNodeRequire
  try {
    cachedTailwindNodeRequire = createRequire(realpathSync(ownRequire.resolve('@tailwindcss/node')))
  } catch {
    cachedTailwindNodeRequire = null
  }
  return cachedTailwindNodeRequire
}

/**
 * Resolves `tailwindcss` or `tailwindcss/*` CSS entrypoints using `req` so that CSS imports always
 * match the compiler's own `tailwindcss` package (never returning `dist/lib.js` for `'tailwindcss'`).
 */
function resolveTailwindCssFrom(id, req) {
  let pkgJsonPath
  try {
    pkgJsonPath = req.resolve('tailwindcss/package.json')
  } catch {
    return undefined
  }
  const twDir = dirname(pkgJsonPath)
  let manifest
  try {
    manifest = JSON.parse(readFileSync(pkgJsonPath, 'utf8'))
  } catch {
    manifest = undefined
  }
  if (id === 'tailwindcss') {
    const styleEntry =
      typeof manifest?.exports?.['.']?.style === 'string'
        ? manifest.exports['.'].style
        : typeof manifest?.style === 'string'
          ? manifest.style
          : './index.css'
    try {
      return realpathSync(join(twDir, styleEntry))
    } catch {
      return undefined
    }
  }
  try {
    return realpathSync(req.resolve(id))
  } catch {
    const sub = `./${id.slice('tailwindcss/'.length)}`
    const target = manifest?.exports?.[sub]
    const rel =
      typeof target === 'string'
        ? target
        : typeof target?.style === 'string'
          ? target.style
          : typeof target?.default === 'string'
            ? target.default
            : undefined
    if (rel !== undefined) {
      try {
        return realpathSync(join(twDir, rel))
      } catch {
        return undefined
      }
    }
    return undefined
  }
}

function tailwindCssEntry(id, appRoot) {
  const nodeReq = getTailwindNodeRequire()
  return (nodeReq && resolveTailwindCssFrom(id, nodeReq)) ??
    resolveTailwindCssFrom(id, createRequire(join(appRoot, 'noop.js')))
}

function sameFile(path, resolved) {
  if (!resolved) return false
  try {
    return realpathSync(path) === resolved
  } catch {
    return false
  }
}

/**
 * A file as it is when read: its state (modification time, size, inode; `null` when it can't be read), and whether
 * it was written so recently that a second write could leave the same state. What was read from a young file is
 * read again the next time.
 */
function seen(file) {
  try {
    const stats = statSync(file, { bigint: true })
    const age = Date.now() - Number(stats.mtimeMs)
    return { state: `${stats.mtimeNs}:${stats.size}:${stats.ino}`, young: age >= 0 && age < YOUNG }
  } catch {
    return { state: null, young: false }
  }
}

/** A class name as it is written in a selector (CSSOM's `CSS.escape`, which Tailwind's own escaping follows). */
function escaped(name) {
  let out = ''
  for (let i = 0; i < name.length; i++) {
    const code = name.charCodeAt(i)
    const char = name[i]
    if (code === 0) out += '\uFFFD'
    else if (
      (code >= 1 && code <= 31) ||
      code === 127 ||
      (code >= 48 && code <= 57 && (i === 0 || (i === 1 && name[0] === '-')))
    )
      out += `\\${code.toString(16)} `
    else if (i === 0 && name.length === 1 && char === '-') out += '\\-'
    else if (
      code >= 128 ||
      char === '-' ||
      char === '_' ||
      (code >= 48 && code <= 57) ||
      (code >= 65 && code <= 90) ||
      (code >= 97 && code <= 122)
    )
      out += char
    else out += `\\${char}`
  }
  return out
}

const utf8 = new TextDecoder('utf-8', { fatal: true })

/** A glob that matches exactly this file name (Tailwind's patterns are globs: `[id].tsx` is a name, not a class). */
function literalPattern(name) {
  return name.replace(/[\\[\]{}()*?!]/g, '\\$&')
}

// This is a ranking hint, never a filter on what Oxide found. Track quoted
// strings in JSX className values and in cn/cva calls, including multiline
// arguments. Skip comments and balance nested calls and object literals.
function classStrings(text) {
  const ranges = []
  if (!/\b(?:className\s*=|(?:cn|cva)\s*\()/.test(text)) return ranges
  const tokens = /\/\/[^\r\n]*|\/\*[\s\S]*?\*\/|\bclassName\s*=\s*|\b(?:cn|cva)\s*\(|[(){}"'`]/g
  let depth = 0
  let assignment = false
  for (let token; (token = tokens.exec(text));) {
    const part = token[0]
    if (part.startsWith('/')) continue
    if (part.startsWith('className')) {
      assignment = true
      continue
    }
    if (part === '"' || part === "'" || part === '`') {
      const start = tokens.lastIndex
      let i = start
      for (; i < text.length && text[i] !== part; i++) if (text[i] === '\\') i++
      if (depth || assignment) ranges.push([start, i])
      tokens.lastIndex = i + 1
    } else if (part === ')' || part === '}') {
      if (depth) depth--
    } else if (depth || assignment || (part.endsWith('(') && part.length > 1)) {
      depth++
    }
    assignment = false
  }
  return ranges
}

const EXPRESSION_KEYWORDS = new Set(['return', 'default', 'typeof', 'case', 'do', 'else', 'in', 'of', 'new', 'delete', 'void', 'throw', 'yield', 'await'])

// The comments of a JS/TS file, as flat [start, end) pairs. Like `classStrings`,
// this only tells where a scanned word sits; Oxide's candidates and the CSS stay
// as they are. JSX children are literal text until a tag or expression starts.
function commentRanges(text, jsx) {
  if (!/\/[/*]/.test(text)) return []
  const ranges = []
  const n = text.length
  // A closing brace or element resumes the surrounding JS, template, JSX tag or text.
  const parents = []
  let mode = 'js'
  // Exclude TSX type parameters such as <T,>, <T extends U> and <T = U>.
  const tag = /<(?:>|[$_\p{ID_Start}][$\p{ID_Continue}.:-]*(?=[\s/<>])(?!\s+(?:extends\b|=)))/uy
  // In a type body, <T>(...): T is a call or construct signature. A colon
  // alone cannot distinguish it from JSX such as <Text>(hello): world</Text>.
  const members = /\b(?:interface|type)\s+[$_\p{ID_Start}][$\p{ID_Continue}]*\s*(?:<[^<>{};/]*>\s*)?(?:=\s*)?\{/uy
  let prev = -1 // the last character of code that is not whitespace
  const string = (i, quote) => {
    for (let k = i + 1; k < n; k++) {
      if (text[k] === '\\') k++
      else if (text[k] === quote) return k + 1
      else if (text[k] === '\n' && mode !== 'tag') return k
    }
    return n
  }
  // Distinguish <T>(...) => T from JSX text beginning with a parenthesis.
  // Record nested signatures in the same pass so lookaheads never overlap.
  const parameters = /\s*>\s*\(/y
  const arrow = /\s*=>/y
  const arrowStarts = new Set()
  let scanned = 0
  const functionType = (afterName) => {
    parameters.lastIndex = afterName
    if (!parameters.test(text)) return false
    const start = parameters.lastIndex - 1
    if (start < scanned) return arrowStarts.has(start)
    const opens = []
    for (scanned = start; scanned < n;) {
      const k = scanned++
      const c = text[k]
      if (c === '(') opens.push(k)
      else if (c === ')') {
        const open = opens.pop()
        arrow.lastIndex = k + 1
        if (arrow.test(text)) arrowStarts.add(open)
        if (!opens.length) break
      } else if (c === '<' && text[k + 1] === '/') break
      else if (c === '"' || c === "'" || c === '`') scanned = string(k, c)
      else if (c === '/' && text[k + 1] === '/') {
        const end = text.indexOf('\n', k + 2)
        scanned = end < 0 ? n : end
      } else if (c === '/' && text[k + 1] === '*') {
        const end = text.indexOf('*/', k + 2)
        scanned = end < 0 ? n : end + 2
      }
    }
    return arrowStarts.has(start)
  }
  // Template text up to its closing backtick (back to code after it) or `${` (code inside).
  const template = (i) => {
    for (let k = i; k < n; k++) {
      if (text[k] === '\\') k++
      else if (text[k] === '`') return k + 1
      else if (text[k] === '$' && text[k + 1] === '{') {
        parents.push('template')
        return k + 2
      }
    }
    return n
  }
  const canStartExpression = () => {
    if (prev < 0) return true
    const c = text[prev]
    if (/[\w$]/.test(c)) return EXPRESSION_KEYWORDS.has(/[\w$]+$/.exec(text.slice(Math.max(0, prev - 9), prev + 1))[0])
    return /[(,=:[!&|?{};+\-*%<>~^]/.test(c)
  }
  const regex = (i) => {
    let inClass = false
    for (let k = i + 1; k < n; k++) {
      const c = text[k]
      if (c === '\\') k++
      else if (c === '\n') return -1
      else if (c === '[') inClass = true
      else if (c === ']') inClass = false
      else if (c === '/' && !inClass) {
        for (k++; k < n && /[a-z]/i.test(text[k]); k++);
        return k
      }
    }
    return -1
  }
  for (let i = 0; i < n;) {
    const c = text[i]
    let next = -1
    if (c === '<' && mode === 'text' && text[i + 1] === '/') {
      mode = 'closing'
    } else if (c === '<' && jsx && (mode === 'text' || (mode === 'js' && canStartExpression()))) {
      tag.lastIndex = i
      if (tag.test(text) && (mode !== 'js' || !functionType(tag.lastIndex))) {
        parents.push(mode)
        mode = 'tag'
      }
    } else if (c === '<' && (mode === 'tag' || mode === 'type')) {
      // Nested type arguments in <List<Box<T>> ... /> end before the tag does.
      parents.push(mode)
      mode = 'type'
    } else if (c === '>' && mode === 'type' && text[i - 1] !== '=') {
      mode = parents.pop()
    } else if (c === '>' && (mode === 'tag' || mode === 'closing')) {
      mode = mode === 'closing' || text[prev] === '/' ? parents.pop() : 'text'
    } else if (c === '{') {
      parents.push(mode)
      if (mode !== 'members') mode = 'js'
    } else if (jsx && mode === 'js' && (c === 'i' || c === 't')) {
      members.lastIndex = i
      if (members.test(text)) {
        parents.push(mode)
        mode = 'members'
        next = members.lastIndex
      }
    } else if (mode === 'text' || mode === 'closing') {
      i++
      continue
    } else if (c === '/' && text[i + 1] === '/') {
      if (text[i - 1] !== ':' && text[i - 1] !== '\\') {
        const end = text.indexOf('\n', i)
        ranges.push(i, end < 0 ? n : end)
        i = end < 0 ? n : end
        continue
      }
    } else if (c === '/' && text[i + 1] === '*') {
      const end = text.indexOf('*/', i + 2)
      if (end < 0) break
      ranges.push(i, end + 2)
      i = end + 2
      continue
    } else if (c === '"' || c === "'") next = string(i, c)
    else if (c === '`') next = template(i + 1)
    else if (c === '/' && mode === 'js' && canStartExpression()) next = regex(i)
    else if (c === '}') {
      mode = parents.pop() ?? 'js'
      if (mode === 'template') {
        mode = 'js'
        next = template(i + 1)
      }
    }
    if (next > i) {
      prev = next - 1
      i = next
      continue
    }
    if (!/\s/.test(c)) prev = i
    i++
  }
  return ranges
}

/** Whether `position` is inside one of the flat [start, end) `ranges`. */
function within(ranges, position) {
  let lo = 0
  let hi = ranges.length / 2
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    if (ranges[mid * 2 + 1] <= position) lo = mid + 1
    else hi = mid
  }
  return lo * 2 < ranges.length && ranges[lo * 2] <= position
}

// Tier first, then class context, then JSX before other JS/TS prose. A class
// that a source file only mentions in comments ranks after code, before tests.
const SOURCE = 0, GENERATED = 1, COMMENT = 2, TEST = 3, OTHER = 4

function sourceKind(file, text) {
  if (/(?:^|[/\\])__(?:tests|mocks)__[/\\]|\.(?:test|spec)\./i.test(file)) return TEST
  if (!/\.[cm]?[jt]sx?$/i.test(file) || /\.d\.[cm]?ts$/i.test(file)) return OTHER
  if (/(?:^|[/\\.])(?:__generated__|generated)(?:[/\\.]|$)/i.test(file) ||
      /@generated\b|auto[- ]?generated\b|generated by\b/i.test(text.slice(0, 1024))) return GENERATED
  return SOURCE
}

function usageRank(entry, candidate) {
  // A class string in a .ts helper also outranks bare words in .tsx files.
  const rank = entry.commented?.has(candidate) ? COMMENT * 4 + (entry.rank & 1) : entry.rank ?? OTHER * 4
  return rank + (entry.preferred?.has(candidate) ? 0 : 2)
}

/**
 * The candidates of one source file, as Tailwind's own scan (`Scanner.scan()`, which its Vite and PostCSS plugins
 * take their candidates from) reads them: the file's bytes. A text file goes to the scanner as its text; a file that
 * is not UTF-8 — a native project's keystore or jar, which Tailwind's automatic detection lists when its extension
 * isn't one of the binary ones it knows — is scanned by a scanner of that file alone, as `scan()` reads it.
 * (`getCandidatesWithPositions({ file })` reads a file as UTF-8 text and aborts the process on anything else.)
 */
function candidatesOf(scanner, file, diagnostics, appRoot) {
  let bytes
  try {
    bytes = readFileSync(file)
  } catch {
    return { candidates: [], positions: undefined } // gone since the walk listed it
  }
  let text
  try {
    text = utf8.decode(bytes)
  } catch {
    const alone = new Scanner({
      sources: [{ base: dirname(file), pattern: literalPattern(basename(file)), negated: false }],
    })
    return { candidates: alone.scan(), positions: undefined }
  }
  const entries = scanner.getCandidatesWithPositions({ content: text, extension: extname(file).slice(1) })
  const kind = diagnostics ? sourceKind(relative(appRoot, file), text) : SOURCE
  const rank = kind * 4 + (/x$/i.test(file) ? 0 : 1)
  const ranges = diagnostics && kind !== OTHER ? classStrings(text) : []
  const comments = diagnostics && (kind === SOURCE || kind === GENERATED)
    ? commentRanges(text, !/\.[cm]?ts$/i.test(file))
    : []
  // Each class keeps its best place in the file: a class string, then other code, then a comment.
  const positions = new Map()
  const levels = new Map()
  let range = 0
  for (const { candidate, position } of entries) {
    while (range < ranges.length && position >= ranges[range][1]) range++
    const level = within(comments, position) ? 2 : range < ranges.length && position >= ranges[range][0] ? 0 : 1
    const was = levels.get(candidate)
    if (was === undefined || level < was) {
      levels.set(candidate, level)
      positions.set(candidate, position)
    }
  }
  const preferred = new Set()
  const commented = new Set()
  for (const [candidate, level] of levels) {
    if (level === 0) preferred.add(candidate)
    else if (level === 2) commented.add(candidate)
  }
  return {
    candidates: entries.map((entry) => entry.candidate),
    positions,
    rank,
    preferred,
    commented,
    auxiliary: kind === TEST || kind === OTHER,
  }
}

/** `line` and `column` (1-based) of `index` in the text of `file`, or nothing when it cannot be read again. */
function lineAndColumn(file, index) {
  let text
  try {
    text = utf8.decode(readFileSync(file))
  } catch {
    return {}
  }
  const before = text.slice(0, index)
  const lineStart = before.lastIndexOf('\n') + 1
  return { line: before.split('\n').length, column: index - lineStart + 1 }
}

/** JS string offsets for Tailwind's one-based lines and zero-based columns. */
function lineStarts(text) {
  const starts = [0]
  for (let i = text.indexOf('\n'); i !== -1; i = text.indexOf('\n', i + 1)) starts.push(i + 1)
  return starts
}

/**
 * Tailwind emits the start and end of each selector or declaration on one output line.
 * A folded selector list can have several source starts at the same generated column.
 * Keep only closed spans from one source. A preceding mapping says nothing about a gap.
 * The worker sends offsets and file names, never the full source texts.
 */
function diagnosticMap(compiler, css, appRoot) {
  const map = compiler.buildSourceMap?.()
  if (!map?.mappings?.length) return undefined
  const preflight = tailwindCssEntry('tailwindcss/preflight.css', appRoot)
  const lines = lineStarts(css)
  const sources = []
  const indices = new Map()
  const ranges = []
  const selectors = new Set()
  const { mappings } = map
  for (let i = 0; i < mappings.length;) {
    const first = mappings[i++]
    const gen = first.generatedPosition
    const from = first.originalPosition
    let valid = !!from?.source?.url && typeof from.source.content === 'string'
    while (i < mappings.length && mappings[i].generatedPosition.line === gen.line) {
      const next = mappings[i++]
      const to = next.originalPosition
      if (!to || to.source !== from?.source) valid = false
      if (next.generatedPosition.column === gen.column) continue
      if (!valid) break

      let src = indices.get(from.source)
      if (!src) {
        src = { id: sources.length, lines: lineStarts(from.source.content) }
        indices.set(from.source, src)
        // Tailwind may reformat imported CSS while rebasing URLs. Its offsets
        // are safe only if the text on disk still matches this source.
        sources.push({
          file: from.source.url,
          preflight: sameFile(from.source.url, preflight),
          hash: createHash('sha256').update(from.source.content).digest('hex'),
        })
      }
      const start = lines[gen.line - 1] + gen.column
      const end = lines[gen.line - 1] + next.generatedPosition.column
      const original = src.lines[from.line - 1] + from.column
      const limit = src.lines[to.line - 1] + to.column
      if (start < end && original < limit) {
        ranges.push(start, end, src.id, original, limit)
        if (css[end] === '{') {
          // Arbitrary variants can place an ancestor before the utility.
          const classes = /\.((?:\\[\da-fA-F]{1,6}\s?|\\.|[\w\u00a0-\uffff-])+)/g
          for (const name of css.slice(start, end).matchAll(classes)) selectors.add(name[1])
        }
      }
      break
    }
  }
  return { sources, ranges: Uint32Array.from(ranges), selectors }
}

// A class can move between files without changing the generated CSS or its map.
function withUsages(map, found) {
  const sources = [...map.sources]
  // Keep at most three locations, replacing weaker matches even when the
  // useful file sorts last. Equal ranks preserve stable path order.
  const usages = new Map()
  for (const file of [...found.keys()].sort()) {
    const entry = found.get(file)
    if (!entry.positions) continue
    let id
    let commentId // the same file, for the classes it only mentions in comments
    for (const [candidate, index] of entry.positions) {
      if (!map.selectors.has(escaped(candidate))) continue
      let at = usages.get(candidate)
      if (!at) usages.set(candidate, (at = []))
      const rank = usageRank(entry, candidate)
      const before = at.findIndex(([src]) => usageRank(found.get(sources[src].file), candidate) > rank)
      if (before < 0 && at.length === 3) continue
      const source = entry.commented?.has(candidate)
        ? (commentId ??= sources.push({ file, auxiliary: true, comment: true }) - 1)
        : (id ??= sources.push({ file, auxiliary: entry.auxiliary }) - 1)
      at.splice(before < 0 ? at.length : before, 0, [source, index])
      if (at.length > 3) at.pop()
    }
  }
  return { sources, ranges: map.ranges, usages }
}

/** One `.css` file the app imports, as Tailwind sees it. */
export class Root {
  #file
  #appRoot
  #compiler
  #scanner
  #text
  #made = new Map()
  #found = new Map()
  #given = new Set()
  #written = ''
  #running = Promise.resolve()
  #diagnostics
  #platform
  #map
  #mappedOutput

  constructor(file, appRoot, diagnostics = false, platform) {
    this.#platform = platform
    this.#diagnostics = diagnostics
    this.#file = file
    this.#appRoot = resolve(appRoot)
  }

  #stale(css) {
    if (this.#compiler === undefined || this.#scanner === undefined || css !== this.#text) return true
    for (const [file, was] of this.#made) {
      if (was.young || was.state === null || seen(file).state !== was.state) return true
    }
    return false
  }

  async #compile(css) {
    // JS modules Tailwind loaded for this file (`@plugin`, `@config`) are read again.
    clearRequireCache([...this.#made.keys()])
    this.#made.clear()
    this.#compiler = undefined
    this.#map = undefined
    this.#text = css
    this.#given = new Set()
    this.#written = ''
    this.#compiler = await compile(css, {
      base: dirname(this.#file),
      from: this.#diagnostics ? this.#file : undefined,
      // A `url()` in an `@import`ed file is written relative to that file; Tailwind inlines the import, so the URL is
      // rebased onto the importing file, as Tailwind's own Vite and PostCSS plugins have it (their default). Without
      // it `url("../assets/x.svg")` in `src/kit/icons.css` named `assets/x.svg` beside the app folder.
      shouldRewriteUrls: true,
      // Resolve `@nucss/nitro-ui/base.css` (falling back to our identical `base.css` when `@nucss/nitro-ui`
      // is absent) and resolve `tailwindcss` / `tailwindcss/*` from `@tailwindcss/node`'s own context
      // so the CSS entrypoints always match the compiler version regardless of the app's lockfile.
      customCssResolver: async (id) => {
        if (id === '@nucss/nitro-ui/base.css') {
          try {
            return realpathSync(createRequire(join(this.#appRoot, 'noop.js')).resolve(id))
          } catch {
            return fallbackBaseCss
          }
        }
        if (id === 'tailwindcss' || id.startsWith('tailwindcss/')) {
          return tailwindCssEntry(id, this.#appRoot)
        }
        return undefined
      },
      onDependency: (path) => void this.#made.set(path, seen(path)),
    })
    return this.#compiler
  }

  /**
   * The candidates in the sources as they are now. Tailwind's scanner, like its Vite plugin, only ever adds to what
   * it found: there a class taken out of a source stays in the CSS until the dev server restarts, which a browser
   * shrugs off. Here it would not do: a half-typed `w-[12p]` writes a declaration that is not CSS, nucss
   * reports it, and the report would stay after the class was finished. So the scanner only says which files to
   * read (its walk of the sources: `.gitignore`, `@source`), and each file's candidates are kept by file and read
   * again when the file changes.
   */
  #scan(scanner) {
    scanner.scan()
    const found = new Map()
    const all = new Set()
    for (const file of scanner.files) {
      // Oxide enumerates the source tree. Keep platform files out of the
      // candidate set, usage locations and dependencies before building CSS.
      if (this.#platform) {
        const suffix = /\.(web|ios|android)\.[^.]+$/.exec(basename(file))?.[1]
        if (suffix === 'web' || (suffix && this.#platform !== 'native' && suffix !== this.#platform)) continue
      }
      const now = seen(file)
      const known = this.#found.get(file)
      const current =
        known !== undefined && !known.young && now.state !== null && known.state === now.state
          ? known
          : { ...now, ...candidatesOf(scanner, file, this.#diagnostics, this.#appRoot) }
      if (current !== known) this.#mappedOutput = undefined
      found.set(file, current)
      for (const candidate of current.candidates) all.add(candidate)
    }
    if (found.size !== this.#found.size) this.#mappedOutput = undefined
    this.#found = found
    return all
  }

  /**
   * Tailwind's CSS for the file and everything it was made from; `undefined` for a file that is plain CSS. One call
   * at a time: a call made while another runs waits for it. The compiler, the scanner and what they were made from
   * are one state, and a second call that started while the first was making a compiler for new text would find
   * the text already noted and build with the compiler of the old one.
   */
  generate(css, exclude = []) {
    const made = this.#running.then(() => this.#run(css, new Set(exclude)))
    this.#running = made.catch(() => undefined)
    return made
  }

  /**
   * Where the scanned `candidate` was found: up to three `{ file, line, column }` (`line` and `column` are
   * `undefined` for a file that is not text).
   */
  #whereFound(candidate) {
    const files = [...this.#found].filter(([, entry]) => entry.candidates.includes(candidate))
    if (this.#diagnostics) {
      files.sort(([, a], [, b]) => usageRank(a, candidate) - usageRank(b, candidate))
    }
    return files.slice(0, 3).map(([file, entry]) => {
      const position = entry.positions?.get(candidate)
      const place = position !== undefined ? lineAndColumn(file, position) : {}
      const comment = entry.commented?.has(candidate)
      return {
        file: relative(this.#appRoot, file),
        ...place,
        ...(entry.auxiliary || comment ? { auxiliary: true } : {}),
        ...(comment ? { comment: true } : {}),
      }
    })
  }

  async #run(css, exclude) {
    const started = performance.now()
    if (this.#stale(css)) {
      const compiler = await this.#compile(css)
      // What is scanned for classes: Tailwind's automatic detection from the app folder (it leaves out what
      // `.gitignore` names, `node_modules`, binary files and stylesheets), unless the file says otherwise with
      // `source(...)` on its import; plus its `@source` lines. Also always exclude native React Native build
      // and CocoaPods directories so projects without `.gitignore` never scan extensionless binaries in
      // `ios/Pods/` or Gradle intermediates.
      const root = compiler.root
      const nativeExcludes =
        root === null
          ? [
              { base: this.#appRoot, pattern: 'ios/Pods/**', negated: true },
              { base: this.#appRoot, pattern: 'ios/build/**', negated: true },
              { base: this.#appRoot, pattern: 'android/build/**', negated: true },
              { base: this.#appRoot, pattern: 'android/app/build/**', negated: true },
              { base: this.#appRoot, pattern: 'android/.gradle/**', negated: true },
            ]
          : []
      const start =
        root === 'none'
          ? []
          : root === null
            ? [{ base: this.#appRoot, pattern: '**/*', negated: false }, ...nativeExcludes]
            : [{ ...root, negated: false }]
      this.#scanner = new Scanner({ sources: [...start, ...compiler.sources] })
    }
    let compiler = this.#compiler
    const scanner = this.#scanner
    if ((compiler.features & TAILWIND) === 0) return undefined
    const ready = performance.now()
    let candidates = new Set()
    const excluded = []
    if ((compiler.features & FEATURE_UTILITIES) !== 0) {
      candidates = this.#scan(scanner)
      // Classes the caller leaves out (`exclude`): a scanned candidate whose CSS the caller could not compile. Only
      // what the scan found is left out; any other name is not Tailwind's to drop.
      for (const candidate of exclude) {
        if (candidates.delete(candidate)) excluded.push({ candidate, at: this.#whereFound(candidate) })
      }
      // Tailwind's compiler keeps every candidate it was given. When one whose rule is in the CSS is gone from the
      // sources, the compiler is made again, so the CSS is that of the sources as they are (and of a build).
      for (const candidate of this.#given) {
        if (!candidates.has(candidate) && this.#written.includes(`.${escaped(candidate)}`)) {
          compiler = await this.#compile(css)
          break
        }
      }
    }
    const scanned = performance.now()
    const built = compiler.build([...candidates])
    if (this.#diagnostics) {
      if (!this.#map || this.#written !== built) {
        this.#map = diagnosticMap(compiler, built, this.#appRoot)
        this.#mappedOutput = undefined
      }
      if (this.#map) this.#mappedOutput ??= withUsages(this.#map, this.#found)
    }
    this.#given = candidates
    this.#written = built
    // Every file that was scanned: when one changes (a class added in a component), Tailwind runs again.
    const dependencies = new Set([...this.#made.keys(), ...this.#found.keys()])
    dependencies.delete(this.#file)
    if (debug) {
      const ms = (from, to) => (to - from).toFixed(1)
      console.log(
        `@nucss/tailwind: ${this.#file.replace(this.#appRoot + '/', '')}: ${this.#found.size} files scanned, ${candidates.size} candidates, ` +
          `${built.length} bytes of CSS: compiler ${ms(started, ready)} ms, scan ${ms(ready, scanned)} ms, build ${ms(scanned, performance.now())} ms`,
      )
    }
    return {
      css: built,
      dependencies: [...dependencies],
      ...(excluded.length > 0 ? { excluded } : {}),
      ...(this.#mappedOutput ? { diagnostics: this.#mappedOutput } : {}),
    }
  }
}

/** The version of the package `name` that `from` (a folder or a file in it) resolves, or `undefined` when it resolves none. */
function versionOf(name, from) {
  const req = createRequire(join(from, 'noop.js'))
  try {
    const manifest = JSON.parse(readFileSync(req.resolve(`${name}/package.json`), 'utf8'))
    if (manifest.name === name) return manifest.version
  } catch {
    // Package may not export `./package.json` (e.g. `@tailwindcss/node`); fall back to walking up from entry.
  }
  let entry
  try {
    entry = req.resolve(name)
  } catch {
    return undefined
  }
  for (let folder = dirname(entry); folder !== dirname(folder); folder = dirname(folder)) {
    try {
      const manifest = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'))
      if (manifest.name === name) return manifest.version
    } catch {
      // No manifest in this folder: the package's is further up.
    }
  }
  return undefined
}

function parseMajor(version) {
  if (typeof version !== 'string') return undefined
  const match = /^(\d+)\./.exec(version)
  return match ? Number(match[1]) : undefined
}

const warnedVersionMismatches = new Set()

/**
 * Verifies that `@tailwindcss/node` and `@tailwindcss/oxide` are installed at major version 4,
 * and that any optional `tailwindcss` installed in `appRoot` is also major version 4.
 * A minor/patch skew between packages logs a single deduplicated warning rather than failing the build
 * because `customCssResolver` resolves Tailwind CSS files from `@tailwindcss/node`'s own context.
 */
export function checkVersions(appRoot, options) {
  // A symlink and its target are one project for version checks and warning deduplication.
  try {
    appRoot = realpathSync(appRoot)
  } catch {
    appRoot = resolve(appRoot)
  }
  const here = dirname(fileURLToPath(import.meta.url))
  const node = versionOf('@tailwindcss/node', here)
  const oxide = versionOf('@tailwindcss/oxide', here)
  const appTailwind = versionOf('tailwindcss', appRoot)

  const required = [
    ['@tailwindcss/node', node],
    ['@tailwindcss/oxide', oxide],
  ]
  const missing = required.filter(([, version]) => version === undefined).map(([name]) => name)
  if (missing.length > 0) {
    throw new Error(
      `@nucss/tailwind: ${missing.join(' and ')} not found. Reinstall @nucss/tailwind (it depends on @tailwindcss/node and @tailwindcss/oxide ^4.3.5).`,
    )
  }

  const present = [
    ['@tailwindcss/node', node],
    ['@tailwindcss/oxide', oxide],
    ...(appTailwind === undefined ? [] : [["tailwindcss (the app's)", appTailwind]]),
  ]
  const wrongMajor = present.filter(([, version]) => parseMajor(version) !== 4)
  if (wrongMajor.length > 0) {
    const list = wrongMajor.map(([name, version]) => `${name} ${version}`).join(', ')
    throw new Error(
      `@nucss/tailwind: Tailwind CSS 4.x is required, found ${list}. Install Tailwind CSS v4 (major version 4).`,
    )
  }

  if (present.some(([, version]) => version !== node)) {
    const key = `${appRoot}\0${node}\0${oxide}\0${appTailwind ?? ''}`
    if (!warnedVersionMismatches.has(key)) {
      warnedVersionMismatches.add(key)
      const list = present.map(([name, version]) => `${name} ${version}`).join(', ')
      const warn = options?.warn ?? console.warn
      const detail =
        oxide !== node
          ? `Align @tailwindcss/node and @tailwindcss/oxide to the same 4.x version to avoid compiler/scanner mismatches.`
          : `Using @tailwindcss/node's own tailwindcss CSS (${node}) for compilation.`
      warn(`@nucss/tailwind: Tailwind package versions differ (${list}). ${detail}`)
    }
  }
}

/**
 * Creates a reusable Tailwind CSS 4 preprocessor bound to `appRoot` (where automatic source
 * detection starts). Files that do not use Tailwind features are passed through unchanged.
 */
export function createTailwind(appRoot, diagnostics = false, platform) {
  const roots = new Map()
  return async ({ file, css, exclude }) => {
    let root = roots.get(file)
    if (root === undefined) {
      root = new Root(diagnostics ? resolve(appRoot, file) : file, appRoot, diagnostics, platform)
      roots.set(file, root)
    }
    return (await root.generate(css, exclude)) ?? { css }
  }
}
