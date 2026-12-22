// Tailwind's map uses UTF-16 indices. WASM diagnostics use UTF-8 byte offsets and
// one-based Unicode scalar columns. Index each file once per compile.
import { createHash } from 'node:crypto'
import { readFileSync, realpathSync } from 'node:fs'
import { appName } from './compiler.js'

// Origin is only relevant to printing. Keep it out of the public diagnostic object.
const preflightWarnings = new WeakSet()
const auxiliaryWarnings = new WeakSet()
const fileVariants = new WeakSet()

export function summaryMessage(warning) {
  return fileVariants.has(warning) ? '`file:` variant has no effect on iOS and Android' : warning.message
}

export function isAuxiliary(warning) {
  return auxiliaryWarnings.has(warning)
}

export function isPreflight(warning) {
  return preflightWarnings.has(warning)
}

/**
 * Why every place a class was found is auxiliary: it is only mentioned in comments, or only in tests, mocks and
 * files outside JS/TS. Empty when a place is in app code.
 */
export function onlyFoundNote(places) {
  if (!places.length || !places.every(p => p.auxiliary)) return ''
  const comments = places.filter(p => p.comment).length
  if (comments === places.length) return ' (only found in comments)'
  return comments ? ' (only found in comments, tests or non-source files)' : ' (only found in tests or non-source files)'
}

function indexText(text) {
  const lines = [0]
  const bytes = [0]
  for (let i = text.indexOf('\n'); i !== -1; i = text.indexOf('\n', i + 1)) {
    bytes.push(bytes.at(-1) + Buffer.byteLength(text.slice(lines.at(-1), i + 1)))
    lines.push(i + 1)
  }
  return { text, lines, bytes }
}

// Index of the last record whose first field is <= position.
function floorIndex(records, position, stride = 1) {
  let lo = 0
  let hi = records.length / stride
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    if (records[mid * stride] <= position) lo = mid + 1
    else hi = mid
  }
  return (lo - 1) * stride
}

function location(file, source, start, end) {
  const { text, lines, bytes } = source
  const row = floorIndex(lines, start)
  const prefix = text.slice(lines[row], start)
  const fragment = text.slice(start, end)
  const snippet = text.slice(lines[row], lines[row + 1]).replace(/\r?\n$/, '')
  const column = [...prefix].length + 1
  const width = Math.max(1, [...fragment.split('\n', 1)[0]].length)
  const line = row + 1
  const pad = ' '.repeat(String(line).length)
  return {
    file, line, column, offset: bytes[row] + Buffer.byteLength(prefix), len: Buffer.byteLength(fragment),
    snippet: `${line} | ${snippet}\n${pad} | ${' '.repeat(column - 1)}${'^'.repeat(width)}`,
  }
}

function address(place) {
  return `${place.file}:${place.line}:${place.column}`
}

function atSource(diagnostic, { snippet, ...place }, error, usage) {
  const header = error ? `${diagnostic.message}\n --> ${address(place)}` : `${address(place)}: warning: ${diagnostic.message}`
  const help = diagnostic.help ? `\n  = help: ${diagnostic.help}` : ''
  const text = `${header}\n${snippet}${usage ? '\n  ' + usage : ''}${help}\n`
  return { ...diagnostic, ...place, text, ...(usage ? { usage } : {}) }
}

function generated(diagnostic, candidate) {
  const suffix = candidate ? ` for \`${candidate}\`` : ''
  const file = `${diagnostic.file} (generated Tailwind CSS${suffix})`
  const text = diagnostic.text.replace(address(diagnostic), () => address({ ...diagnostic, file }))
  return { ...diagnostic, file, text }
}

function mapEntry(entry, name, read, lookupClass) {
  const map = entry.diagnostics
  if (!map?.ranges?.length) return diagnostic => generated(diagnostic)
  const output = Buffer.from(entry.css)
  const { lines, bytes } = indexText(entry.css)
  const classAt = lookupClass(entry.css)
  return (diagnostic, error) => {
    const { line, offset, len } = diagnostic
    const index = lines[line - 1] + output.toString('utf8', bytes[line - 1], offset).length
    const { ranges, sources, usages } = map
    const i = floorIndex(ranges, index, 5)
    if (i < 0 || index >= ranges[i + 1]) return generated(diagnostic)
    const { file, hash, preflight } = sources[ranges[i + 2]]
    const source = read(file)
    const start = ranges[i + 3]
    const end = ranges[i + 4]
    if (!source || end > source.text.length) return generated(diagnostic)
    source.hash ??= createHash('sha256').update(source.text).digest('hex')
    if (source.hash !== hash) return generated(diagnostic)
    const original = source.text.slice(start, end)

    // The directive generated the rule, but the useful location is the scanned class.
    if (/^@tailwind\s+utilities\b/.test(original)) {
      // A selector diagnostic precedes its opening brace. Tailwind maps the
      // entire selector up to that brace, including any ancestor or variant.
      // Advance over it so the same rule lookup handles both kinds of warning.
      const end = ranges[i + 1]
      const candidate = classAt(entry.css[end] === '{' ? end + 1 : index, usages)
      const places = []
      const matches = usages?.get(candidate) ?? []
      for (const [id, pos] of matches) {
        const path = sources[id].file
        const scanned = read(path)
        if (scanned?.text.startsWith(candidate, pos)) {
          places.push(location(name(path), scanned, pos, pos + candidate.length))
        }
      }
      if (!places.length) return generated(diagnostic, candidate)
      const auxiliary = !error && matches.every(([id]) => sources[id].auxiliary)
      const note = auxiliary ? onlyFoundNote(matches.map(([id]) => sources[id])) : ''
      const usage = `\`${candidate}\` found in ${places.map(address).join(', ')}${note}`
      const mapped = atSource(diagnostic, places[0], error, usage)
      if (/(?:^|:)file:/.test(candidate) && output.toString('utf8', offset, offset + len) === '::file-selector-button') {
        fileVariants.add(mapped)
      }
      if (auxiliary) auxiliaryWarnings.add(mapped)
      return mapped
    }

    // Tailwind may change spacing, or fold a multiline selector list. Refine the
    // mapped span only when the token is unambiguous inside this exact span.
    const token = output.toString('utf8', offset, offset + len)
    const at = original.indexOf(token)
    const exact = token && at >= 0 && at === original.lastIndexOf(token)
    const place = exact
      ? location(name(file), source, start + at, start + at + token.length)
      : location(name(file), source, start, end)
    const mapped = atSource(diagnostic, place, error)
    if (preflight && !error) preflightWarnings.add(mapped)
    return mapped
  }
}

/** Only final diagnostics are mapped. Exclusion retries use the original WASM offsets. */
export function mapDiagnostics(entries, root, compiled, lookupClass) {
  const files = new Map()
  const byName = new Map()
  for (const entry of entries) {
    if (!entry.usesTailwind || entry.css === entry.rawCss) continue
    byName.set(entry.relName, entry)
    files.set(entry.absFile, entry.rawCss)
  }
  if (!byName.size) return compiled
  function read(path) {
    if (!files.has(path)) {
      try {
        files.set(path, readFileSync(path, 'utf8'))
      } catch {
        files.set(path, undefined)
      }
    }
    const value = files.get(path)
    if (typeof value === 'string') files.set(path, indexText(value))
    return files.get(path)
  }
  // Scanners and import resolvers may canonicalize a symlinked project root.
  let physicalRoot
  function name(path) {
    const local = appName(root, path)
    if (!local.startsWith('../')) return local
    try {
      physicalRoot ??= realpathSync(root)
      return appName(physicalRoot, path)
    } catch {
      return local
    }
  }
  const mappers = new Map()
  function map(diagnostic, error) {
    const entry = byName.get(diagnostic.file)
    if (!entry) return diagnostic
    if (!mappers.has(entry)) mappers.set(entry, mapEntry(entry, name, read, lookupClass))
    return mappers.get(entry)(diagnostic, error)
  }
  return {
    ...compiled,
    warnings: compiled.warnings.map(w => map(w, false)),
    errors: compiled.errors.map(e => map(e, true)),
  }
}
