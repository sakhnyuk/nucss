// Metro `babelTransformerPath` for `@nucss/rn-lite`: compiles the single global `.css` entry
// (with `@import` and optional `@nucss/tailwind/metro`) via `nuc_css.wasm` (`TargetProfile::RnLite`)
// into a JS module that registers the stylesheet and accepts Hot CSS reload updates.
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`
// (including via Metro's `require(babelTransformerPath)`).
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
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
import { runTailwindSync } from './tailwindWorker.js'
import { resolvePlatformMediaForWeb } from './webPlatform.js'

export const NUC_RN_LITE_METRO_ENV = 'NUC_RN_LITE_METRO_CONFIG'

const lockedInputsByRoot = new Map()

/** Resets auto-detected single global CSS tracking (for tests). */
export function resetLockedGlobalCssInput() {
  lockedInputsByRoot.clear()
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

const DEPENDENCY_DIR = `${sep}node_modules${sep}`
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
  if (allowedInput && normalizePath(projectRoot, allowedInput) === abs) return false
  return abs.includes(DEPENDENCY_DIR) || CSS_MODULE_RE.test(abs)
}

/**
 * The module that replaces foreign CSS on iOS and Android: the shape Expo's own transform
 * worker gives CSS on native (an object for CSS modules, an empty module otherwise).
 */
export function foreignNativeCssModuleCode(file) {
  return CSS_MODULE_RE.test(file) ? 'module.exports = { unstable_styles: {} };\n' : '\n'
}

/** Warns once per file that foreign CSS does not style native views. */
export function warnForeignNativeCss(projectRoot, file, warn = (msg) => console.warn(msg)) {
  const abs = normalizePath(projectRoot, file)
  if (warnedForeignCss.has(abs)) return
  warnedForeignCss.add(abs)
  warn(
    `[@nucss/rn-lite] ${appName(resolve(projectRoot), abs)} is not the global stylesheet: on iOS and Android ` +
      `it styles nothing and is bundled as an empty module. Only the global CSS entry styles native views.`,
  )
}

/** Resets the once-per-file foreign CSS warnings (for tests). */
export function resetForeignCssWarnings() {
  warnedForeignCss.clear()
}

const shownWarnings = new Set()

/** The identity of a warning across rebuilds: its message and source, not where the source sits. */
function warningKey(warning) {
  return `${warning.file}\0${warning.message}\0${(warning.text || '').replace(/\d+/g, '#')}`
}

/**
 * Prints a compile's warnings that this process has not printed before. Metro compiles the stylesheet for each
 * platform and the dev watcher again after every saved file, so a warning is shown once, not on every compile.
 * By default the new warnings are grouped by message, with a count and where the first ones are; with
 * `verboseWarnings` each is printed with its source.
 */
export function reportCompileWarnings(relName, warnings, options = {}) {
  const emitWarn = options.warn ?? ((msg) => console.warn(msg))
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
      emitWarn(`[@nucss/rn-lite] ${warning.text || warning.message}`)
    }
    return
  }
  const groups = new Map()
  for (const warning of fresh) {
    const group = groups.get(warning.message)
    if (group) group.push(warning)
    else groups.set(warning.message, [warning])
  }
  const lines = [
    `[@nucss/rn-lite] ${relName}: ${fresh.length} ${fresh.length === 1 ? 'warning' : 'warnings'}` +
      (fresh.length === warnings.length ? '' : ` (${warnings.length - fresh.length} shown before)`) +
      `: CSS that iOS and Android cannot apply is dropped.`,
  ]
  for (const [message, list] of [...groups].sort((a, b) => b[1].length - a[1].length)) {
    const at = list
      .slice(0, 3)
      .map((w) => (w.line ? `${w.file}:${w.line}:${w.column}` : w.file))
      .join(', ')
    lines.push(`  ${String(list.length).padStart(3)}× ${message} (${at}${list.length > 3 ? ', …' : ''})`)
  }
  lines.push(`  Each warning with its source: withNucss(config, { verboseWarnings: true }).`)
  emitWarn(lines.join('\n'))
}

/** Forgets which warnings were printed (for tests). */
export function resetShownWarnings() {
  shownWarnings.clear()
}

function assertSingleGlobalCss(projectRoot, file, allowedInput) {
  const root = resolve(projectRoot)
  const actual = normalizePath(root, file)
  if (allowedInput) {
    const expected = normalizePath(root, allowedInput)
    if (actual !== expected) {
      throw new Error(
        `[@nucss/rn-lite] Only one global CSS file is supported (configured input: ${appName(root, expected)}, ` +
          `got: ${appName(root, actual)}). Combine additional stylesheets via \`@import\` inside your global CSS entry.`,
      )
    }
    return
  }
  const locked = lockedInputsByRoot.get(root)
  if (locked === undefined) {
    lockedInputsByRoot.set(root, actual)
    return
  }
  if (actual !== locked) {
    throw new Error(
      `[@nucss/rn-lite] Only one global CSS file is supported (first CSS entry: ${appName(root, locked)}, ` +
        `got: ${appName(root, actual)}). Combine additional stylesheets via \`@import\` inside your global CSS entry, or configure \`input\` in \`withNucss()\`.`,
    )
  }
}

/** Generates the runtime JS module that registers the compiled stylesheet and accepts Hot CSS updates. */
export function generateSheetModuleCode(base64, order = 0) {
  return [
    `import '@nucss/rn-lite/bootstrap';`,
    `import { registerEncodedStyles } from '@nucss/rn-lite/sheet';`,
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

function finalizeCompiledCss(absFile, cssText, extraDependencies, options) {
  const relName = appName(options.projectRoot, absFile)
  const compiled = compileRnLite(
    [{ name: relName, css: cssText }],
    appFiles(options.projectRoot),
    options.target ?? 'rn-lite',
  )

  if (!options.silentWarnings) {
    reportCompileWarnings(relName, compiled.warnings, options)
  }

  if (!compiled.ok) {
    throw new Error(`[@nucss/rn-lite] CSS compilation failed:\n${formatDiagnostics(compiled.errors)}`)
  }

  const base64 = Buffer.from(compiled.bytes).toString('base64')
  const hash = hashBytes(compiled.bytes)
  const code = generateSheetModuleCode(base64, 0)

  const deps = new Set()
  for (const f of compiled.files) {
    deps.add(normalizePath(options.projectRoot, f))
  }
  for (const d of extraDependencies) {
    deps.add(d)
  }
  deps.delete(absFile)

  return {
    code,
    bytes: compiled.bytes,
    base64,
    hash,
    rules: compiled.rules,
    warnings: compiled.warnings,
    files: compiled.files,
    dependencies: [...deps],
  }
}

/**
 * Synchronously compiles the single global CSS file for `@nucss/rn-lite` (used inside Metro's
 * synchronous `babelTransformer.transform()`).
 */
export function compileGlobalCss(options) {
  const absFile = normalizePath(options.projectRoot, options.file)
  assertSingleGlobalCss(options.projectRoot, absFile, options.allowedInput)

  let cssText = options.css ?? readFileSync(absFile, 'utf8')
  let extraDeps = []

  const tailwindMode = options.tailwind ?? 'auto'
  if (tailwindMode !== false) {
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
      extraDeps = processed.dependencies ?? []
    } else if (tailwindMode === true) {
      throw new Error(
        `[@nucss/rn-lite] tailwind: true was configured, but @nucss/tailwind/metro could not be resolved from ${options.projectRoot}.`,
      )
    }
  }

  return finalizeCompiledCss(absFile, cssText, extraDeps, options)
}

const tailwindProcessorCache = new Map()

async function getCachedAsyncTailwindProcessor(projectRoot, twPath, checkVersions) {
  const key = `${resolve(projectRoot)}\0${twPath}\0${checkVersions ? '1' : '0'}`
  let promise = tailwindProcessorCache.get(key)
  if (promise === undefined) {
    promise = (async () => {
      const twUrl = twPath.startsWith('file://') ? twPath : pathToFileURL(twPath).href
      const mod = await import(twUrl)
      if (typeof mod.createMetroTailwind !== 'function') {
        throw new Error(`[@nucss/rn-lite] Module "${twPath}" does not export createMetroTailwind`)
      }
      return mod.createMetroTailwind(projectRoot, { checkVersions })
    })().catch((error) => {
      tailwindProcessorCache.delete(key)
      throw error
    })
    tailwindProcessorCache.set(key, promise)
  }
  return promise
}

/**
 * Async version of `compileGlobalCss` used by the Hot CSS dev watcher, Expo Metro `transformerPath`
 * worker, and custom async preprocessors.
 */
export async function compileGlobalCssAsync(options) {
  const absFile = normalizePath(options.projectRoot, options.file)
  assertSingleGlobalCss(options.projectRoot, absFile, options.allowedInput)

  let cssText = options.css ?? readFileSync(absFile, 'utf8')
  let extraDeps = []

  if (options.preprocess !== undefined) {
    const processed = await options.preprocess({ file: absFile, css: cssText })
    cssText = processed.css
    extraDeps = processed.dependencies ?? []
  } else {
    const tailwindMode = options.tailwind ?? 'auto'
    if (tailwindMode !== false) {
      const twPath = options.tailwindModulePath ?? resolveTailwindMetroModule(options.projectRoot)
      if (twPath !== undefined) {
        const processor = await getCachedAsyncTailwindProcessor(
          options.projectRoot,
          twPath,
          options.checkTailwindVersions !== false,
        )
        const processed = await processor({ file: absFile, css: cssText })
        cssText = processed.css
        extraDeps = processed.dependencies ?? []
      } else if (tailwindMode === true) {
        throw new Error(
          `[@nucss/rn-lite] tailwind: true was configured, but @nucss/tailwind/metro could not be resolved from ${options.projectRoot}.`,
        )
      }
    }
  }

  return finalizeCompiledCss(absFile, cssText, extraDeps, options)
}

export function preprocessWebCss(options) {
  const absFile = normalizePath(options.projectRoot, options.file)
  let cssText = options.css ?? readFileSync(absFile, 'utf8')
  let tailwindRan = false
  const tailwindMode = options.tailwind ?? 'auto'
  if (tailwindMode !== false) {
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
  if (tailwindMode !== false) {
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

export function readEnvConfig() {
  const raw = process.env[NUC_RN_LITE_METRO_ENV]
  if (!raw) return undefined
  try {
    return JSON.parse(raw)
  } catch {
    return undefined
  }
}

export function compileNativeCssModule({ file, css, projectRoot, dev, envCfg }) {
  const absFile = normalizePath(projectRoot, file)
  if (isForeignNativeCss(projectRoot, absFile, envCfg?.input)) {
    if (!envCfg?.silentWarnings) warnForeignNativeCss(projectRoot, absFile)
    return foreignNativeCssModuleCode(absFile)
  }
  assertSingleGlobalCss(projectRoot, absFile, envCfg?.input)

  // When a dev watcher manages the cached sheet module, forward the global CSS import to it so
  // Metro delivers single-module Hot CSS reload patches without resetting React state.
  // On a cold start before the async watcher finishes its first write, compile synchronously here
  // so `cacheFile` is guaranteed to exist before Metro resolves the forwarded import.
  if (
    dev !== false &&
    envCfg?.cacheFile &&
    (!envCfg.input || normalizePath(projectRoot, envCfg.input) === absFile)
  ) {
    if (!existsSync(envCfg.cacheFile)) {
      const compiled = compileGlobalCss({
        file: absFile,
        css,
        projectRoot,
        allowedInput: envCfg.input,
        tailwind: envCfg.tailwind,
        tailwindModulePath: envCfg.tailwindModulePath,
        checkTailwindVersions: envCfg.checkTailwindVersions,
        silentWarnings: envCfg.silentWarnings,
        verboseWarnings: envCfg.verboseWarnings,
      })
      mkdirSync(dirname(envCfg.cacheFile), { recursive: true })
      writeFileSync(envCfg.cacheFile, compiled.code, 'utf8')
    }
    const relCachePath = toImportSpecifier(absFile, envCfg.cacheFile)
    return `import ${JSON.stringify(relCachePath)};\n`
  }

  const compiled = compileGlobalCss({
    file: absFile,
    css,
    projectRoot,
    allowedInput: envCfg?.input,
    tailwind: envCfg?.tailwind,
    tailwindModulePath: envCfg?.tailwindModulePath,
    checkTailwindVersions: envCfg?.checkTailwindVersions,
    silentWarnings: envCfg?.silentWarnings,
    verboseWarnings: envCfg?.verboseWarnings,
  })
  return compiled.code
}

export async function compileNativeCssModuleAsync({ file, css, projectRoot, dev, envCfg }) {
  const absFile = normalizePath(projectRoot, file)
  if (isForeignNativeCss(projectRoot, absFile, envCfg?.input)) {
    if (!envCfg?.silentWarnings) warnForeignNativeCss(projectRoot, absFile)
    return foreignNativeCssModuleCode(absFile)
  }
  assertSingleGlobalCss(projectRoot, absFile, envCfg?.input)

  if (
    dev !== false &&
    envCfg?.cacheFile &&
    (!envCfg.input || normalizePath(projectRoot, envCfg.input) === absFile)
  ) {
    if (!existsSync(envCfg.cacheFile)) {
      const compiled = await compileGlobalCssAsync({
        file: absFile,
        css,
        projectRoot,
        allowedInput: envCfg.input,
        tailwind: envCfg.tailwind,
        tailwindModulePath: envCfg.tailwindModulePath,
        checkTailwindVersions: envCfg.checkTailwindVersions,
        silentWarnings: envCfg.silentWarnings,
        verboseWarnings: envCfg.verboseWarnings,
      })
      mkdirSync(dirname(envCfg.cacheFile), { recursive: true })
      writeFileSync(envCfg.cacheFile, compiled.code, 'utf8')
    }
    const relCachePath = toImportSpecifier(absFile, envCfg.cacheFile)
    return `import ${JSON.stringify(relCachePath)};\n`
  }

  const compiled = await compileGlobalCssAsync({
    file: absFile,
    css,
    projectRoot,
    allowedInput: envCfg?.input,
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
 * `node_modules` linkers (pnpm, `bun --linker=isolated`) can still locate `metro-transform-worker`
 * and `metro-babel-transformer`.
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

/** Metro `babelTransformerPath` entrypoint. */
export function transform(args) {
  const envCfg = readEnvConfig()
  const projectRoot = args.options.projectRoot ?? envCfg?.projectRoot ?? process.cwd()
  const upstream = loadUpstreamTransformer(projectRoot, envCfg?.upstreamTransformerPath)

  if (!args.filename.endsWith('.css')) {
    return upstream.transform(args)
  }

  // Web pass-through (Metro Web / react-native-web): never emit `registerEncodedStyles()` (a
  // no-op on Web) and never drop web-only CSS under `TargetProfile::RnLite`. Preprocess Tailwind
  // CSS 4 when enabled and hand standard CSS directly to the upstream Metro Web transformer.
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
    envCfg,
  })

  return upstream.transform({
    ...args,
    src: jsCode,
  })
}

function getWasmStamp() {
  try {
    const st = statSync(wasmPath)
    return `${st.size}:${Math.trunc(st.mtimeMs)}`
  } catch {
    return 'missing'
  }
}

export function getNucssCacheKeySegment(envCfg = readEnvConfig()) {
  return createHash('sha256')
    .update(
      [
        '@nucss/rn-lite/metro:v3',
        envCfg?.input ?? '',
        String(envCfg?.tailwind ?? 'auto'),
        envCfg?.cacheFile ?? '',
        String(envCfg?.silentWarnings ?? false),
        String(envCfg?.verboseWarnings ?? false),
        getWasmStamp(),
      ].join(':'),
    )
    .digest('hex')
}

export function getCacheKey() {
  const envCfg = readEnvConfig()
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
    .update([getNucssCacheKeySegment(envCfg), upstreamKey].join(':'))
    .digest('hex')
}
