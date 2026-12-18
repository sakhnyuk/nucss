// Metro `babelTransformerPath` for `@nucss/rn-lite`: transforms native app `.css` files into
// imports of the shared stylesheet module (`node_modules/.cache/nucss/global.sheet.js`) whose
// payload is compiled in deterministic DFS module-graph order by `serializer.js` (with optional
// `@nucss/tailwind/metro` and hash-deduplicated Hot CSS reload in dev).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`
// (including via Metro's `require(babelTransformerPath)`).
import { createHash } from 'node:crypto'
import {
  appendFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  realpathSync,
  renameSync,
  statSync,
  unlinkSync,
  writeFileSync,
} from 'node:fs'
import { createRequire } from 'node:module'
import { dirname, isAbsolute, join, relative, resolve, sep } from 'node:path'
import { pathToFileURL } from 'node:url'
import {
  appFiles,
  appName,
  compileRnLite,
  formatDiagnostics,
  wasmPath,
} from './compiler.js'
import { packFonts } from './fonts.js'
import { isAuxiliary, isPreflight, mapDiagnostics, summaryMessage } from './diagnostics.js'
import { runTailwindSync } from './tailwindWorker.js'
import { resolvePlatformMediaForWeb } from './webPlatform.js'

export const NUC_RN_LITE_METRO_ENV = 'NUC_RN_LITE_METRO_CONFIG'
export const NUC_RN_METRO_ENV = 'NUC_RN_METRO_CONFIG'

/** Placeholder base64 token replaced at serialization time with the compiled stylesheet payload. */
export const SHEET_PLACEHOLDER = '__NUCSS_SHEET_PLACEHOLDER__'

const MAY_USE_TAILWIND_RE =
  /@(?:import|tailwind|apply|theme|utility|variant|custom-variant|reference|source|plugin|config)\b|\btheme\s*\(|--(?:spacing|alpha)\s*\(/i

/**
 * Fast conservative check for whether a CSS file may invoke Tailwind CSS 4 features.
 * Plain component CSS without `@import` or Tailwind directives skips `@tailwindcss/node` entirely;
 * files with `@import` still go through Tailwind whose `Features` bitmask checks transitive imports
 * without scanning when no Tailwind features are present.
 */
export function mayUseTailwindCss(css) {
  return MAY_USE_TAILWIND_RE.test(css)
}

/** Resolves symlinks safely, falling back to `path.resolve` if the path does not yet exist. */
export function safeRealpath(filePath) {
  try {
    return realpathSync(filePath)
  } catch {
    return resolve(filePath)
  }
}

/** Atomically writes `content` to `filePath` via a sibling temp file + rename. */
export function writeFileAtomic(filePath, content) {
  const dir = dirname(filePath)
  mkdirSync(dir, { recursive: true })
  const tmp = join(dir, `.nucss-${process.pid}-${Math.random().toString(36).slice(2, 10)}.tmp`)
  try {
    writeFileSync(tmp, content, 'utf8')
    renameSync(tmp, filePath)
  } catch (error) {
    try {
      unlinkSync(tmp)
    } catch {
      // Ignore cleanup error.
    }
    throw error
  }
}

const reportedDiscoveredCss = new Set()

/** Resets per-worker discovered CSS tracking (for tests). */
export function resetDiscoveredCssTracking() {
  reportedDiscoveredCss.clear()
}

/** Clears per-worker discovered CSS tracking (compatibility no-op for external callers/tests). */
export function resetLockedGlobalCssInput() {
  reportedDiscoveredCss.clear()
}

/** Attempts to resolve `@nucss/tailwind/metro` from `projectRoot`. */
export function resolveTailwindMetroModule(projectRoot) {
  try {
    return createRequire(join(projectRoot, 'noop.js')).resolve('@nucss/tailwind/metro')
  } catch {
    return undefined
  }
}

function normalizePath(projectRoot, file) {
  return isAbsolute(file) ? resolve(file) : resolve(projectRoot, file)
}

function toImportSpecifier(fromFile, targetFile) {
  const rel = relative(dirname(fromFile), targetFile).split(sep).join('/')
  if (rel.startsWith('./') || rel.startsWith('../')) return rel
  return `./${rel}`
}

const NODE_MODULES_SEGMENT_RE = /(?:^|[\\/])node_modules(?:[\\/]|$)/
const CSS_MODULE_RE = /\.module\.(s?css|sass)$/
const warnedForeignCss = new Set()

/**
 * Whether a `.css` file the bundler hands over on iOS or Android is CSS that styles DOM
 * elements rather than the app's native views: a dependency's stylesheet (under `node_modules`)
 * or a CSS module (`*.module.css`), as `'use dom'` components such as Expo's log-box overlay
 * import. The configured `input` is never foreign.
 */
export function isForeignNativeCss(projectRoot, file, allowedInput) {
  const abs = normalizePath(projectRoot, file)
  if (allowedInput && safeRealpath(normalizePath(projectRoot, allowedInput)) === safeRealpath(abs)) {
    return false
  }
  const realAbs = safeRealpath(abs)
  return NODE_MODULES_SEGMENT_RE.test(realAbs) || CSS_MODULE_RE.test(abs)
}

/**
 * The module that replaces foreign CSS on iOS and Android: the shape Expo's own transform
 * worker gives CSS on native (an object for CSS modules, an empty module otherwise).
 */
export function foreignNativeCssModuleCode(file) {
  return CSS_MODULE_RE.test(file) ? 'module.exports = { unstable_styles: {} };\n' : '\n'
}

/** Warns once per file that foreign CSS does not style native views. */
export function warnForeignNativeCss(
  projectRoot,
  file,
  warn = (msg) => console.warn(msg),
  packageName = '@nucss/rn-lite',
) {
  const abs = normalizePath(projectRoot, file)
  if (warnedForeignCss.has(abs)) return
  warnedForeignCss.add(abs)
  warn(
    `[${packageName}] ${appName(resolve(projectRoot), abs)} is foreign CSS (dependency stylesheet or CSS module): ` +
      `on iOS and Android it styles nothing and is bundled as an empty module.`,
  )
}

/** Resets the once-per-file foreign CSS warnings (for tests). */
export function resetForeignCssWarnings() {
  warnedForeignCss.clear()
}

const shownWarnings = new Set()

/** The identity of a warning across rebuilds: its message, help and source. */
function warningKey(warning) {
  // A folded Preflight selector list can have identical source lines in
  // several rules. Each distinct position still contributes to the count.
  if (isPreflight(warning)) {
    return `preflight\0${warning.file}\0${warning.offset}\0${warning.message}\0${warning.help ?? ''}`
  }
  const normalized = (warning.text || '')
    .replace(/:\d+:\d+/g, ':#:#')
    .replace(/^\s*\d*\s*\|/gm, ' # |')
  return `${warning.file}\0${warning.message}\0${warning.help ?? ''}\0${normalized}`
}

/**
 * Prints a compile's warnings that this process has not printed before. Metro compiles the stylesheet for each
 * platform and the dev watcher again after every saved file, so a warning is shown once, not on every compile.
 * By default the new warnings are grouped by message and help, with a count and where the first ones are; with
 * `verboseWarnings` each is printed with its source.
 */
export function reportCompileWarnings(relName, warnings, options = {}) {
  const pkgName = options.packageName ?? '@nucss/rn-lite'
  const emitWarn = options.warn ?? ((msg) => console.warn(msg))
  if (!options.verboseWarnings) warnings = warnings.filter(w => !isAuxiliary(w))
  const fresh = []
  for (const warning of warnings) {
    const key = warningKey(warning)
    if (shownWarnings.has(key)) continue
    shownWarnings.add(key)
    fresh.push(warning)
  }
  if (fresh.length === 0) return
  if (options.verboseWarnings) {
    for (const warning of fresh) {
      emitWarn(`[${pkgName}] ${warning.text || warning.message}`)
    }
    return
  }
  const groups = new Map()
  let preflight = 0
  for (const warning of fresh) {
    if (isPreflight(warning) && options.target !== 'nitro') {
      preflight++
      continue
    }
    const key = `${summaryMessage(warning)}\0${warning.help ?? ''}`
    const group = groups.get(key)
    if (group) group.push(warning)
    else groups.set(key, [warning])
  }
  const summary = `${preflight} Tailwind Preflight ${preflight === 1 ? 'warning' : 'warnings'}`
  if (preflight === fresh.length) {
    emitWarn(`[${pkgName}] ${summary}. Show each source with verboseWarnings: true.`)
    return
  }
  const lines = [
    `[${pkgName}] ${relName}: ${fresh.length} ${fresh.length === 1 ? 'warning' : 'warnings'}` +
      (fresh.length === warnings.length ? '' : ` (${warnings.length - fresh.length} shown before)`) +
      `: CSS that iOS and Android cannot apply is dropped.`,
  ]
  if (preflight) lines.push(`  ${summary}`)
  for (const list of [...groups.values()].sort((a, b) => b.length - a.length)) {
    const message = summaryMessage(list[0])
    const { help } = list[0]
    const at = list
      .slice(0, 3)
      .map((w) => w.usage ?? (w.line ? `${w.file}:${w.line}:${w.column}` : w.file))
      .join(', ')
    lines.push(`  ${String(list.length).padStart(3)}× ${message} (${at}${list.length > 3 ? ', …' : ''})`)
    if (help) lines.push(`       ${help}`)
  }
  lines.push(`  Each warning with its source: withNucss(config, { verboseWarnings: true }).`)
  emitWarn(lines.join('\n'))
}

/** Forgets which warnings were printed (for tests). */
export function resetShownWarnings() {
  shownWarnings.clear()
}

function assertAllowedSingleInput(projectRoot, file, allowedInput, packageName = '@nucss/rn-lite') {
  if (!allowedInput) return
  const root = resolve(projectRoot)
  const actual = normalizePath(root, file)
  const expected = normalizePath(root, allowedInput)
  if (safeRealpath(actual) !== safeRealpath(expected)) {
    throw new Error(
      `[${packageName}] Expected CSS input ${appName(root, expected)}, got ${appName(root, actual)}.`,
    )
  }
}

/** Generates the runtime JS module that registers the compiled stylesheet and accepts Hot CSS updates. */
export function generateSheetModuleCode(base64, order = 0, packageName = '@nucss/rn-lite') {
  return [
    `import '${packageName}/bootstrap';`,
    `import { registerEncodedStyles } from '${packageName}/sheet';`,
    `registerEncodedStyles(${JSON.stringify(base64)}, ${order});`,
    `if (typeof module !== 'undefined' && module.hot) {`,
    `  module.hot.accept();`,
    `}`,
    ``,
  ].join('\n')
}

function hashBytes(bytes) {
  return createHash('sha256').update(bytes).digest('hex')
}

// Without a graph platform, keep both native hosts. Web preprocessing
// bypasses this path and continues to scan the full Tailwind source set.
function scanPlatform(options) {
  if (options.target === 'nitro') return undefined
  return options.platform === 'ios' || options.platform === 'android' ? options.platform : 'native'
}

function compileSourceList(sources, options) {
  const target = options.target ?? 'rn-lite'
  return compileRnLite(sources, appFiles(options.projectRoot), target, options.packageName, options.platform)
}

/** Unescapes a CSS identifier as a selector writes it: `w-\[12ppx\]` is `w-[12ppx]`, `\32 xl` is `2xl`. */
export function unescapeCssIdentifier(text) {
  return text.replace(/\\(?:([0-9a-fA-F]{1,6})[ \t\n\r\f]?|([^\n]))/g, (_, hex, char) => {
    if (hex === undefined) return char
    const cp = Number.parseInt(hex, 16)
    if (cp === 0 || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff)) return '\ufffd'
    return String.fromCodePoint(cp)
  })
}

const FIRST_CLASS = /\.((?:\\[0-9a-fA-F]{1,6}[ \t\n\r\f]?|\\[^\n]|[\w\u00a0-\uffff-])+)/

function stripCssComments(text) {
  if (!text.includes('/*')) return text
  let out = ''
  for (let i = 0; i < text.length; i++) {
    const c = text[i]
    if (c === '/' && text[i + 1] === '*') {
      const end = text.indexOf('*/', i + 2)
      if (end === -1) break
      i = end + 1
    } else if (c === '"' || c === "'") {
      const start = i
      for (i++; i < text.length && text[i] !== c; i++) {
        if (text[i] === '\\') i++
      }
      out += text.slice(start, i + 1)
    } else if (c === '\\') {
      out += text.slice(i, i + 2)
      i++
    } else {
      out += c
    }
  }
  return out
}

/**
 * The class of the rule around character `index` of Tailwind's CSS: the first class of the outermost style rule
 * there. Tailwind writes a utility as a rule for `.<the class, escaped>`, with its variants nested inside it or as
 * at-rules around it. `undefined` outside a style rule, or in one without a class (the theme, preflight).
 */
export function classOfRuleAt(css, index) {
  return classLookup(css)(index)
}

// Compiler diagnostics normally arrive in source order. Keep the parser cursor
// so a sheet with many utility warnings needs only one pass over its rules.
function classLookup(css) {
  const open = []
  let start = 0
  let i = 0
  return (index, usages) => {
    if (index < i) {
      i = start = 0
      open.length = 0
    }
    for (; i < index && i < css.length; i++) {
      const char = css[i]
      if (char === '/' && css[i + 1] === '*') {
        const end = css.indexOf('*/', i + 2)
        i = end === -1 ? css.length : end + 1
      } else if (char === '"' || char === "'") {
        for (i++; i < css.length && css[i] !== char; i++) if (css[i] === '\\') i++
      } else if (char === '\\') {
        i++
      } else if (char === '{') {
        open.push(stripCssComments(css.slice(start, i)).trim())
        start = i + 1
      } else if (char === '}') {
        open.pop()
        start = i + 1
      } else if (char === ';') {
        start = i + 1
      }
    }
    const rule = open.find((prelude) => !prelude.startsWith('@'))
    if (!rule) return undefined
    const match = FIRST_CLASS.exec(rule)
    if (!match) return undefined
    const first = unescapeCssIdentifier(match[1])
    // An arbitrary variant may put a class on an ancestor before the utility.
    if (usages && !first.includes(':') && rule.includes('\\:')) {
      for (const part of rule.matchAll(new RegExp(FIRST_CLASS, 'g'))) {
        const name = unescapeCssIdentifier(part[1])
        if (name.includes(':') && usages.has(name)) return name
      }
    }
    return first
  }
}

/**
 * Notes in `blame` (class -> the error) the classes of Tailwind's rules that `errors` are in, and says whether one is
 * new. Only a class that brings its own CSS is blamed: an arbitrary value, property or variant (`w-[12ppx]`,
 * `bg-(--x)`, `[&>p]:flex`). The CSS of any other class comes from the stylesheet (an `@utility`, the theme), so
 * its mistake is the app's CSS and stays an error, as does an error outside Tailwind's rules or in another file.
 */
function blameClasses(relName, css, errors, blame) {
  let added = false
  let bytes
  for (const error of errors) {
    if (error.file !== relName || typeof error.offset !== 'number') continue
    bytes ??= Buffer.from(css)
    const index = bytes.subarray(0, error.offset).toString('utf8').length
    const name = classOfRuleAt(css, index)
    if (name === undefined || !/[[(]/.test(name) || blame.has(name)) continue
    blame.set(name, error)
    added = true
  }
  return added
}

const blamedClassesByFile = new Map()

/** Resets cached blamed classes across rebuilds (for tests). */
export function resetBlamedClasses() {
  blamedClassesByFile.clear()
}

function leftOutWarning(relName, candidate, at, error) {
  const place = at[0] ?? { file: relName }
  const where = at.map((a) => (a.line ? `${a.file}:${a.line}:${a.column}` : a.file)).join(', ') || relName
  const note = at.length && at.every(a => a.auxiliary) ? ' (only found in tests or non-source files)' : ''
  const message = `\`${candidate}\` is not CSS${error ? ` (${error.message})` : ''}: the class is left out${note}`
  return {
    file: place.file,
    line: place.line,
    column: place.column,
    message,
    help: 'fix or remove the class; to keep a folder out of the scan, use `@source not` or `source()` on the import',
    text:
      `${message}\n  found in ${where}` +
      (error?.text ? `\n  Tailwind's CSS for it:\n${error.text.replace(/^/gm, '    ')}` : ''),
  }
}

function normalizeFileEntries(projectRoot, files) {
  const root = resolve(projectRoot)
  return files.map((entry) => {
    const file = typeof entry === 'string' ? entry : entry.file
    const absFile = normalizePath(root, file)
    const rawCss = typeof entry === 'string' || entry.css === undefined ? readFileSync(absFile, 'utf8') : entry.css
    return {
      absFile,
      relName: appName(root, absFile),
      rawCss,
      cssHash: hashBytes(rawCss),
      css: rawCss,
      dependencies: [],
      excluded: [],
      usesTailwind: false,
      blame: undefined,
    }
  })
}

function initBlameForEntry(entry, options) {
  entry.blameKey = `${entry.absFile}\0${options.target ?? 'rn-lite'}\0${scanPlatform(options)}`
  const cached = blamedClassesByFile.get(entry.blameKey)
  if (cached !== undefined && cached.cssHash === entry.cssHash) {
    entry.blame = new Map(cached.blame)
  } else {
    if (cached !== undefined) blamedClassesByFile.delete(entry.blameKey)
    entry.blame = new Map()
  }
}

function commitBlameCaches(entries, compiledOk) {
  const extraWarnings = []
  for (const entry of entries) {
    if (!entry.usesTailwind || entry.blame === undefined) continue
    const excluded = entry.excluded ?? []
    if (compiledOk) {
      if (entry.blame.size > 0 && excluded.length > 0) {
        const active = new Set(excluded.map((e) => e.candidate))
        const kept = new Map()
        for (const [candidate, error] of entry.blame) {
          if (active.has(candidate)) kept.set(candidate, error)
        }
        if (kept.size > 0) {
          blamedClassesByFile.set(entry.blameKey, { cssHash: entry.cssHash, blame: kept })
        } else {
          blamedClassesByFile.delete(entry.blameKey)
        }
      } else {
        blamedClassesByFile.delete(entry.blameKey)
      }
    }
    for (const { candidate, at } of excluded) {
      extraWarnings.push(leftOutWarning(entry.relName, candidate, at, entry.blame.get(candidate)))
    }
  }
  return extraWarnings
}

function applyTailwind(entry, processed) {
  entry.css = processed.css
  entry.dependencies = processed.dependencies ?? []
  entry.excluded = processed.excluded ?? []
  entry.diagnostics = processed.diagnostics
}

function finalizeCompiledEntries(entries, options, compiled, extraWarnings = []) {
  if (options.target !== 'nitro') {
    compiled = mapDiagnostics(entries, options.projectRoot, compiled, classLookup)
  }
  const packageName = options.packageName ?? '@nucss/rn-lite'
  const warnings = [...extraWarnings, ...compiled.warnings]
  const deps = new Set()
  const fonts = compiled.ok && compiled.fonts?.length
    ? packFonts(options.projectRoot, compiled.fonts, deps, warnings)
    : ''
  const summaryLabel = entries.length === 1 ? entries[0].relName : `${entries.length} stylesheets`

  if (!options.silentWarnings) {
    reportCompileWarnings(summaryLabel, warnings, options)
  }

  if (!compiled.ok) {
    throw new Error(`[${packageName}] CSS compilation failed:\n${formatDiagnostics(compiled.errors)}`)
  }

  const base64 = Buffer.from(compiled.bytes).toString('base64')
  const payload = base64 + fonts
  const hash = fonts ? hashBytes(payload) : hashBytes(compiled.bytes)
  const code = generateSheetModuleCode(payload, 0, packageName)

  const entrySet = new Set(entries.map((e) => e.absFile))
  for (const f of compiled.files) {
    deps.add(normalizePath(options.projectRoot, f))
  }
  for (const entry of entries) {
    for (const d of entry.dependencies) {
      deps.add(d)
    }
  }
  for (const abs of entrySet) {
    deps.delete(abs)
  }

  return {
    code,
    bytes: compiled.bytes,
    base64,
    ...(fonts ? { payload } : {}),
    hash,
    rules: compiled.rules,
    warnings,
    files: compiled.files,
    dependencies: [...deps],
  }
}

function emptyCompiledResult(packageName = '@nucss/rn-lite') {
  const bytes = new Uint8Array(0)
  return {
    code: generateSheetModuleCode('', 0, packageName),
    bytes,
    base64: '',
    hash: hashBytes(bytes),
    rules: 0,
    warnings: [],
    files: [],
    dependencies: [],
  }
}

/**
 * Synchronously compiles an ordered list of CSS files into a single stylesheet in one
 * `compileRnLite(...)` call. Only files that may use Tailwind CSS 4 features are run
 * through `@nucss/tailwind/metro`; plain component CSS bypasses Tailwind scanning completely.
 */
export function compileStylesheets(options) {
  const packageName = options.packageName ?? '@nucss/rn-lite'
  const entries = normalizeFileEntries(options.projectRoot, options.files)
  if (entries.length === 0) return emptyCompiledResult(packageName)

  const tailwindMode = options.tailwind ?? 'auto'
  let twPath
  if (tailwindMode !== false) {
    twPath = options.tailwindModulePath ?? resolveTailwindMetroModule(options.projectRoot)
    if (twPath === undefined && tailwindMode === true) {
      throw new Error(
        `[${packageName}] tailwind: true was configured, but @nucss/tailwind/metro could not be resolved from ${options.projectRoot}.`,
      )
    }
  }

  const runTwEntry = (entry) => {
    const exclude = entry.blame.size > 0 ? [...entry.blame.keys()] : undefined
    const processed = runTailwindSync({
      appRoot: options.projectRoot,
      file: entry.absFile,
      css: entry.rawCss,
      exclude,
      tailwindModulePath: twPath,
      checkVersions: options.checkTailwindVersions !== false,
      diagnostics: options.target !== 'nitro',
      platform: scanPlatform(options),
    })
    applyTailwind(entry, processed)
  }

  if (twPath !== undefined) {
    for (const entry of entries) {
      if (!mayUseTailwindCss(entry.rawCss)) continue
      entry.usesTailwind = true
      initBlameForEntry(entry, options)
      runTwEntry(entry)
    }
  }

  let compiled = compileSourceList(
    entries.map((e) => ({ name: e.relName, css: e.css })),
    options,
  )

  let rounds = 0
  while (!compiled.ok && rounds++ < 8) {
    const affected = []
    for (const entry of entries) {
      if (!entry.usesTailwind || entry.blame === undefined) continue
      if (blameClasses(entry.relName, entry.css, compiled.errors, entry.blame)) {
        affected.push(entry)
      }
    }
    if (affected.length === 0) break
    for (const entry of affected) {
      runTwEntry(entry)
    }
    compiled = compileSourceList(
      entries.map((e) => ({ name: e.relName, css: e.css })),
      options,
    )
  }

  const extraWarnings = commitBlameCaches(entries, compiled.ok)
  return finalizeCompiledEntries(entries, options, compiled, extraWarnings)
}

/**
 * Synchronously compiles a single CSS file for `@nucss/rn-lite` (retained for direct callers and
 * standalone `babelTransformer.transform()` calls outside `withNucss()`).
 */
export function compileGlobalCss(options) {
  const absFile = normalizePath(options.projectRoot, options.file)
  assertAllowedSingleInput(options.projectRoot, absFile, options.allowedInput, options.packageName)
  return compileStylesheets({
    ...options,
    files: [{ file: absFile, css: options.css }],
  })
}

const tailwindProcessorCache = new Map()

async function getCachedAsyncTailwindProcessor(projectRoot, twPath, checkVersions, diagnostics = false, platform) {
  const key = `${resolve(projectRoot)}\0${twPath}\0${checkVersions ? '1' : '0'}\0${diagnostics}\0${platform ?? ''}`
  let promise = tailwindProcessorCache.get(key)
  if (promise === undefined) {
    promise = (async () => {
      const twUrl = twPath.startsWith('file://') ? twPath : pathToFileURL(twPath).href
      const mod = await import(twUrl)
      if (typeof mod.createMetroTailwind !== 'function') {
        throw new Error(`[@nucss/rn-lite] Module "${twPath}" does not export createMetroTailwind`)
      }
      return mod.createMetroTailwind(projectRoot, { checkVersions, diagnostics, platform })
    })().catch((error) => {
      tailwindProcessorCache.delete(key)
      throw error
    })
    tailwindProcessorCache.set(key, promise)
  }
  return promise
}

/**
 * Asynchronously compiles an ordered list of CSS files into a single `@nucss/rn-lite` stylesheet
 * in one `compileRnLite(...)` call. Used by `serializer.js`, the multi-file Hot CSS dev watcher,
 * and custom async preprocessors.
 */
export async function compileStylesheetsAsync(options) {
  const packageName = options.packageName ?? '@nucss/rn-lite'
  const entries = normalizeFileEntries(options.projectRoot, options.files)
  if (entries.length === 0) return emptyCompiledResult(packageName)

  let processor
  if (options.preprocess !== undefined) {
    for (const entry of entries) {
      const processed = await options.preprocess({ file: entry.absFile, css: entry.rawCss })
      entry.css = processed.css
      entry.dependencies = processed.dependencies ?? []
    }
  } else {
    const tailwindMode = options.tailwind ?? 'auto'
    if (tailwindMode !== false) {
      const twPath = options.tailwindModulePath ?? resolveTailwindMetroModule(options.projectRoot)
      if (twPath !== undefined) {
        const tailwindEntries = entries.filter((entry) => mayUseTailwindCss(entry.rawCss))
        if (tailwindEntries.length > 0) {
          processor = await getCachedAsyncTailwindProcessor(
            options.projectRoot,
            twPath,
            options.checkTailwindVersions !== false,
            options.target !== 'nitro',
            scanPlatform(options),
          )
          for (const entry of tailwindEntries) {
            entry.usesTailwind = true
            initBlameForEntry(entry, options)
            const exclude = entry.blame.size > 0 ? [...entry.blame.keys()] : undefined
            const processed = await processor({ file: entry.absFile, css: entry.rawCss, exclude })
            applyTailwind(entry, processed)
          }
        }
      } else if (tailwindMode === true) {
        throw new Error(
          `[${packageName}] tailwind: true was configured, but @nucss/tailwind/metro could not be resolved from ${options.projectRoot}.`,
        )
      }
    }
  }

  let compiled = compileSourceList(
    entries.map((e) => ({ name: e.relName, css: e.css })),
    options,
  )

  let rounds = 0
  while (!compiled.ok && processor !== undefined && rounds++ < 8) {
    const affected = []
    for (const entry of entries) {
      if (!entry.usesTailwind || entry.blame === undefined) continue
      if (blameClasses(entry.relName, entry.css, compiled.errors, entry.blame)) {
        affected.push(entry)
      }
    }
    if (affected.length === 0) break
    for (const entry of affected) {
      const processed = await processor({
        file: entry.absFile,
        css: entry.rawCss,
        exclude: [...entry.blame.keys()],
      })
      applyTailwind(entry, processed)
    }
    compiled = compileSourceList(
      entries.map((e) => ({ name: e.relName, css: e.css })),
      options,
    )
  }

  const extraWarnings = commitBlameCaches(entries, compiled.ok)
  return finalizeCompiledEntries(entries, options, compiled, extraWarnings)
}

/**
 * Async version of `compileGlobalCss` (retained for direct callers and custom async preprocessors).
 */
export async function compileGlobalCssAsync(options) {
  const absFile = normalizePath(options.projectRoot, options.file)
  assertAllowedSingleInput(options.projectRoot, absFile, options.allowedInput, options.packageName)
  return compileStylesheetsAsync({
    ...options,
    files: [{ file: absFile, css: options.css }],
  })
}

export function preprocessWebCss(options) {
  const absFile = normalizePath(options.projectRoot, options.file)
  let cssText = options.css ?? readFileSync(absFile, 'utf8')
  let tailwindRan = false
  const tailwindMode = options.tailwind ?? 'auto'
  if (tailwindMode !== false && mayUseTailwindCss(cssText)) {
    const twPath = options.tailwindModulePath ?? resolveTailwindMetroModule(options.projectRoot)
    if (twPath !== undefined) {
      const processed = runTailwindSync({
        appRoot: options.projectRoot,
        file: absFile,
        css: cssText,
        tailwindModulePath: twPath,
        checkVersions: options.checkTailwindVersions !== false,
      })
      cssText = processed.css
      tailwindRan = true
    } else if (tailwindMode === true) {
      throw new Error(
        `[@nucss/rn-lite] tailwind: true was configured, but @nucss/tailwind/metro could not be resolved from ${options.projectRoot}.`,
      )
    }
  }
  return { css: resolvePlatformMediaForWeb(cssText), tailwindRan }
}

export async function preprocessWebCssAsync(options) {
  const absFile = normalizePath(options.projectRoot, options.file)
  let cssText = options.css ?? readFileSync(absFile, 'utf8')
  let tailwindRan = false
  const tailwindMode = options.tailwind ?? 'auto'
  if (tailwindMode !== false && mayUseTailwindCss(cssText)) {
    const twPath = options.tailwindModulePath ?? resolveTailwindMetroModule(options.projectRoot)
    if (twPath !== undefined) {
      const processor = await getCachedAsyncTailwindProcessor(
        options.projectRoot,
        twPath,
        options.checkTailwindVersions !== false,
      )
      const processed = await processor({ file: absFile, css: cssText })
      cssText = processed.css
      tailwindRan = true
    } else if (tailwindMode === true) {
      throw new Error(
        `[@nucss/rn-lite] tailwind: true was configured, but @nucss/tailwind/metro could not be resolved from ${options.projectRoot}.`,
      )
    }
  }
  return { css: resolvePlatformMediaForWeb(cssText), tailwindRan }
}

export function readEnvConfig(envVar = NUC_RN_LITE_METRO_ENV) {
  const raw = process.env[envVar]
  if (!raw) return undefined
  try {
    return JSON.parse(raw)
  } catch {
    return undefined
  }
}

function recordDiscoveredCss(discoveredFile, absFile) {
  if (!discoveredFile) return
  const key = `${discoveredFile}\0${absFile}`
  if (reportedDiscoveredCss.has(key)) return
  reportedDiscoveredCss.add(key)
  try {
    mkdirSync(dirname(discoveredFile), { recursive: true })
    appendFileSync(discoveredFile, `${absFile}\n`, 'utf8')
  } catch {
    // Ignore transient filesystem errors during discovery hint writes.
  }
}

/**
 * Generates a runtime-safe placeholder sheet module whose empty base64 payload decodes cleanly to
 * `Uint8Array(0)` if ever evaluated before serialization, while `serializer.js` replaces the empty
 * payload with the compiled stylesheet bytes.
 */
export function generatePlaceholderSheetModuleCode(packageName = '@nucss/rn-lite') {
  return `/* ${SHEET_PLACEHOLDER} */\n${generateSheetModuleCode('', 0, packageName)}`
}

function ensureSheetPlaceholderFile(sheetFile, packageName = '@nucss/rn-lite') {
  if (existsSync(sheetFile)) return
  writeFileAtomic(sheetFile, generatePlaceholderSheetModuleCode(packageName))
}

export function compileNativeCssModule({
  file,
  css,
  projectRoot,
  dev,
  platform,
  envCfg,
  packageName: defaultPkg = '@nucss/rn-lite',
  target: defaultTarget = 'rn-lite',
}) {
  const packageName = envCfg?.packageName ?? defaultPkg
  const target = envCfg?.target ?? defaultTarget
  const absFile = normalizePath(projectRoot, file)
  if (isForeignNativeCss(projectRoot, absFile, envCfg?.input)) {
    if (!envCfg?.silentWarnings) warnForeignNativeCss(projectRoot, absFile, undefined, packageName)
    return foreignNativeCssModuleCode(absFile)
  }

  // Under `withNucss()`, every non-foreign app `.css` file forwards to the single shared sheet
  // module (`node_modules/.cache/nucss/global.sheet.js`), whose payload is compiled in exact DFS
  // module-graph order by `serializer.js` (and updated in-place by the dev watcher on Hot CSS reload).
  const paths = platform === 'android' && envCfg?.android ? envCfg.android : envCfg
  const sheetFile = paths?.sheetFile ?? paths?.cacheFile
  if (sheetFile) {
    ensureSheetPlaceholderFile(sheetFile, packageName)
    if (dev !== false && paths?.discoveredFile) {
      recordDiscoveredCss(paths.discoveredFile, absFile)
    }
    const relSheetPath = toImportSpecifier(absFile, sheetFile)
    return `import ${JSON.stringify(relSheetPath)};\n`
  }

  const compiled = compileStylesheets({
    files: [{ file: absFile, css }],
    projectRoot,
    packageName,
    target,
    platform,
    tailwind: envCfg?.tailwind,
    tailwindModulePath: envCfg?.tailwindModulePath,
    checkTailwindVersions: envCfg?.checkTailwindVersions,
    silentWarnings: envCfg?.silentWarnings,
    verboseWarnings: envCfg?.verboseWarnings,
  })
  return compiled.code
}

export async function compileNativeCssModuleAsync({
  file,
  css,
  projectRoot,
  dev,
  platform,
  envCfg,
  packageName: defaultPkg = '@nucss/rn-lite',
  target: defaultTarget = 'rn-lite',
}) {
  const packageName = envCfg?.packageName ?? defaultPkg
  const target = envCfg?.target ?? defaultTarget
  const absFile = normalizePath(projectRoot, file)
  if (isForeignNativeCss(projectRoot, absFile, envCfg?.input)) {
    if (!envCfg?.silentWarnings) warnForeignNativeCss(projectRoot, absFile, undefined, packageName)
    return foreignNativeCssModuleCode(absFile)
  }

  const paths = platform === 'android' && envCfg?.android ? envCfg.android : envCfg
  const sheetFile = paths?.sheetFile ?? paths?.cacheFile
  if (sheetFile) {
    ensureSheetPlaceholderFile(sheetFile, packageName)
    if (dev !== false && paths?.discoveredFile) {
      recordDiscoveredCss(paths.discoveredFile, absFile)
    }
    const relSheetPath = toImportSpecifier(absFile, sheetFile)
    return `import ${JSON.stringify(relSheetPath)};\n`
  }

  const compiled = await compileStylesheetsAsync({
    files: [{ file: absFile, css }],
    projectRoot,
    packageName,
    target,
    platform,
    tailwind: envCfg?.tailwind,
    tailwindModulePath: envCfg?.tailwindModulePath,
    checkTailwindVersions: envCfg?.checkTailwindVersions,
    silentWarnings: envCfg?.silentWarnings,
    verboseWarnings: envCfg?.verboseWarnings,
  })
  return compiled.code
}

const METRO_RESOLVER_ANCHORS = [
  '@react-native/metro-config',
  '@expo/metro-config',
  'expo',
  '@react-native-community/cli-plugin-metro',
  '@react-native-community/cli',
  'metro-config',
  'metro',
]

/**
 * Resolves a Metro package from `projectRoot`, falling back through transitive Metro anchor
 * packages (`@react-native/metro-config` -> `metro-config` -> `metro`, etc.) so isolated
 * `node_modules` linkers (pnpm, `bun --linker=isolated`) can still locate `metro-transform-worker`,
 * `metro-babel-transformer`, and Metro's default serializer modules.
 */
export function resolveMetroModule(projectRoot, specifier) {
  const roots = [join(projectRoot, 'noop.js')]
  const seen = new Set(roots)
  const queue = [createRequire(roots[0])]

  for (let i = 0; i < queue.length; i++) {
    const req = queue[i]
    try {
      return { req, resolved: req.resolve(specifier) }
    } catch {
      // Keep searching via transitive Metro anchors
    }
    for (const anchor of METRO_RESOLVER_ANCHORS) {
      try {
        const anchorPath = req.resolve(`${anchor}/package.json`)
        if (!seen.has(anchorPath)) {
          seen.add(anchorPath)
          queue.push(createRequire(anchorPath))
        }
      } catch {
        // Anchor not visible from this package
      }
    }
  }
  return undefined
}

let cachedUpstream

function loadUpstreamTransformer(projectRoot, explicitPath) {
  const candidates = explicitPath
    ? [explicitPath]
    : [
        '@expo/metro-config/babel-transformer',
        '@react-native/metro-babel-transformer',
        'metro-babel-transformer',
      ]

  for (const candidate of candidates) {
    if (cachedUpstream?.path === candidate) return cachedUpstream.mod
    try {
      const hit = resolveMetroModule(projectRoot, candidate)
      if (!hit) continue
      const { req, resolved } = hit
      if (cachedUpstream?.path === resolved) return cachedUpstream.mod
      const loaded = req(resolved)
      if (typeof loaded.transform === 'function') {
        cachedUpstream = { path: resolved, mod: loaded }
        return loaded
      }
    } catch {
      // Try next candidate
    }
  }

  throw new Error(
    `[@nucss/rn-lite] Could not load an upstream Metro Babel transformer (tried: ${candidates.join(', ')}).`,
  )
}

function getWasmStamp() {
  try {
    const st = statSync(wasmPath)
    return `${st.size}:${Math.trunc(st.mtimeMs)}`
  } catch {
    return 'missing'
  }
}

export function getNucssCacheKeySegment(envCfg = readEnvConfig(), defaults = {}) {
  const pkgName = envCfg?.packageName ?? defaults.packageName ?? '@nucss/rn-lite'
  const target = envCfg?.target ?? defaults.target ?? 'rn-lite'
  return createHash('sha256')
    .update(
      [
        `${pkgName}/metro:v6`,
        target,
        envCfg?.input ?? '',
        String(envCfg?.tailwind ?? 'auto'),
        envCfg?.sheetFile ?? envCfg?.cacheFile ?? '',
        envCfg?.discoveredFile ?? '',
        envCfg?.android?.sheetFile ?? '',
        envCfg?.android?.discoveredFile ?? '',
        String(envCfg?.silentWarnings ?? false),
        String(envCfg?.verboseWarnings ?? false),
        getWasmStamp(),
      ].join(':'),
    )
    .digest('hex')
}

/**
 * Creates a package-bound Metro `babelTransformerPath` implementation (`transform` + `getCacheKey`).
 */
export function createMetroTransformer(defaults = {}) {
  const envVar = defaults.envVar ?? NUC_RN_LITE_METRO_ENV
  const packageName = defaults.packageName ?? '@nucss/rn-lite'
  const target = defaults.target ?? 'rn-lite'

  function boundTransform(args) {
    const envCfg = readEnvConfig(envVar)
    const projectRoot = args.options.projectRoot ?? envCfg?.projectRoot ?? process.cwd()
    const upstream = loadUpstreamTransformer(projectRoot, envCfg?.upstreamTransformerPath)

    if (!args.filename.endsWith('.css')) {
      return upstream.transform(args)
    }

    if (args.options?.platform === 'web') {
      const { css } = preprocessWebCss({
        file: args.filename,
        css: args.src,
        projectRoot,
        tailwind: envCfg?.tailwind,
        tailwindModulePath: envCfg?.tailwindModulePath,
        checkTailwindVersions: envCfg?.checkTailwindVersions,
      })
      return upstream.transform({ ...args, src: css })
    }

    const jsCode = compileNativeCssModule({
      file: args.filename,
      css: args.src,
      projectRoot,
      dev: args.options.dev,
      platform: args.options.platform,
      envCfg,
      packageName,
      target,
    })

    return upstream.transform({
      ...args,
      src: jsCode,
    })
  }

  function boundGetCacheKey() {
    const envCfg = readEnvConfig(envVar)
    let upstreamKey = ''
    if (envCfg?.projectRoot) {
      try {
        const upstream = loadUpstreamTransformer(envCfg.projectRoot, envCfg.upstreamTransformerPath)
        upstreamKey = upstream.getCacheKey?.() ?? ''
      } catch {
        upstreamKey = ''
      }
    }
    return createHash('sha256')
      .update([getNucssCacheKeySegment(envCfg, { packageName, target }), upstreamKey].join(':'))
      .digest('hex')
  }

  return { transform: boundTransform, getCacheKey: boundGetCacheKey }
}

const defaultTransformer = createMetroTransformer()

/** Metro `babelTransformerPath` entrypoint. */
export const transform = defaultTransformer.transform

export const getCacheKey = defaultTransformer.getCacheKey
