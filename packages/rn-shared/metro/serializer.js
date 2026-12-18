// Metro `serializer.customSerializer` wrapper shared by `@nucss/rn-lite` and `@nucss/rn`.
//
// Collects all reachable non-foreign app `.css` files in deterministic post-order DFS order
// (static imports in module order, dynamic `import()` modules after — matching `docs/CSS-LOADING.md`),
// compiles them into a single `StyleSheet` via one compiler call (`rn-lite` or `rn-full`), injects the
// base64 payload into a non-mutating clone of the shared sheet module, and delegates to the upstream
// `customSerializer` (Expo) or Metro's default `baseJSBundle` + `bundleToString`.
//
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { existsSync } from 'node:fs'
import { basename, isAbsolute, resolve } from 'node:path'
import {
  compileStylesheetsAsync,
  isForeignNativeCss,
  resolveMetroModule,
  safeRealpath,
  SHEET_PLACEHOLDER,
} from './transformer.js'

function normalizePath(projectRoot, file) {
  return isAbsolute(file) ? resolve(file) : resolve(projectRoot, file)
}

function resolveGraphEntryKeys(entryPoint, graph) {
  const deps = graph?.dependencies
  if (!deps || typeof deps.get !== 'function') return []

  const roots = []
  const seenRoots = new Set()
  const addRoot = (candidate) => {
    if (typeof candidate !== 'string' || candidate.length === 0) return
    let key
    if (deps.has(candidate)) {
      key = candidate
    } else {
      const real = safeRealpath(candidate)
      if (deps.has(real)) {
        key = real
      }
    }
    if (key !== undefined && !seenRoots.has(key)) {
      seenRoots.add(key)
      roots.push(key)
    }
  }

  addRoot(entryPoint)
  if (graph?.entryPoints) {
    for (const ep of graph.entryPoints) {
      addRoot(ep)
    }
  }
  return roots
}

/**
 * Traverses Metro's module graph in deterministic post-order DFS from `entryPoint` (and any
 * additional `graph.entryPoints`) to collect all reachable non-foreign app `.css` files in
 * execution order:
 * - Static dependencies (`dep.data.data.asyncType == null`) in exact declaration order, a module
 *   after what it imports, each file once at its first position.
 * - Dynamic dependencies (`dep.data.data.asyncType != null`, i.e. `import()`) after all static
 *   dependencies, preserving discovery order (including nested dynamic imports).
 * - Foreign CSS (`node_modules/` and `*.module.css`) is excluded.
 * - If `options.input` is configured and already reachable in the graph, it stays at its exact
 *   DFS position; if absent from the graph and present on disk, it is prepended.
 */
export function collectOrderedCssFiles(entryPoint, graph, options = {}) {
  const projectRoot = resolve(options.projectRoot ?? process.cwd())
  const allowedInput = options.input ? normalizePath(projectRoot, options.input) : undefined
  const deps = graph?.dependencies
  if (!deps || typeof deps.get !== 'function') {
    return allowedInput && existsSync(allowedInput) ? [allowedInput] : []
  }

  const roots = resolveGraphEntryKeys(entryPoint, graph)
  const seen = new Set()
  const dynamicQueue = []
  const rawOrder = []

  const isAppCss = (filePath) =>
    typeof filePath === 'string' &&
    filePath.endsWith('.css') &&
    !filePath.startsWith('virtual:') &&
    !isForeignNativeCss(projectRoot, filePath, allowedInput)

  const walk = (start) => {
    const stack = []
    const enter = (id) => {
      if (seen.has(id)) return
      seen.add(id)
      const mod = deps.get(id)
      const staticDeps = []
      if (mod?.dependencies && typeof mod.dependencies.values === 'function') {
        for (const dep of mod.dependencies.values()) {
          if (!dep || typeof dep.absolutePath !== 'string') continue
          const asyncType = dep.data?.data?.asyncType
          if (asyncType === 'weak' || asyncType === 'prefetch') continue
          if (asyncType != null) {
            dynamicQueue.push(dep.absolutePath)
          } else {
            staticDeps.push(dep.absolutePath)
          }
        }
      }
      stack.push({ id, staticDeps, next: 0 })
    }

    enter(start)
    while (stack.length > 0) {
      const top = stack[stack.length - 1]
      if (top.next < top.staticDeps.length) {
        const nextId = top.staticDeps[top.next++]
        enter(nextId)
      } else {
        stack.pop()
        if (isAppCss(top.id)) {
          rawOrder.push(top.id)
        }
      }
    }
  }

  for (const root of roots) {
    walk(root)
  }
  for (let i = 0; i < dynamicQueue.length; i++) {
    walk(dynamicQueue[i])
  }

  const deduped = []
  const seenCanonical = new Set()
  for (const filePath of rawOrder) {
    const canon = safeRealpath(filePath)
    if (seenCanonical.has(canon)) continue
    seenCanonical.add(canon)
    deduped.push(filePath)
  }

  if (allowedInput !== undefined) {
    const inputCanon = safeRealpath(allowedInput)
    if (!seenCanonical.has(inputCanon) && existsSync(allowedInput)) {
      deduped.unshift(allowedInput)
    }
  }

  return deduped
}

const PLACEHOLDER_COMMENT_RE = /\/\*\s*__NUCSS_SHEET_PLACEHOLDER__\s*\*\//g
const REGISTER_ENCODED_CALL_RE = /(registerEncodedStyles\s*\)?\s*\(\s*)(["'])([A-Za-z0-9+/=]*(?::F1:[^"\x27\\\r\n]+)?)\2/g

function replaceSheetPayloadWithCount(code, base64) {
  if (typeof code !== 'string') return { code, replacements: 0 }
  const withoutMarker = code.replace(PLACEHOLDER_COMMENT_RE, '/* nucss */')
  if (withoutMarker.includes(SHEET_PLACEHOLDER)) {
    let replacements = 0
    const nextCode = withoutMarker.replaceAll(SHEET_PLACEHOLDER, () => {
      replacements += 1
      return base64
    })
    return { code: nextCode, replacements }
  }
  let replacements = 0
  const nextCode = withoutMarker.replace(
    REGISTER_ENCODED_CALL_RE,
    (_match, prefix, quote) => {
      replacements += 1
      return `${prefix}${quote}${base64}${quote}`
    },
  )
  return { code: nextCode, replacements }
}

/**
 * Injects `base64` into the transformed JS code of the shared sheet module without adding or
 * removing newlines (preserving Metro's `lineCount` and source maps).
 *
 * Replaces the empty payload in the placeholder module (`registerEncodedStyles("", 0)`), an
 * existing base64 payload on dev reloads after Hot CSS watcher writes, or a literal
 * `SHEET_PLACEHOLDER` string token.
 */
export function replaceSheetPayloadInCode(code, base64) {
  return replaceSheetPayloadWithCount(code, base64).code
}

/** Finds the key of `sheetFile` inside `graph.dependencies`, tolerating symlinks. */
export function findSheetModuleKey(graph, sheetFile) {
  const deps = graph?.dependencies
  if (!deps || typeof deps.has !== 'function' || !sheetFile) return undefined
  if (deps.has(sheetFile)) return sheetFile

  const realSheet = safeRealpath(sheetFile)
  if (deps.has(realSheet)) return realSheet

  const targetBase = basename(sheetFile)
  for (const key of deps.keys()) {
    if (typeof key === 'string' && key.endsWith(targetBase) && safeRealpath(key) === realSheet) {
      return key
    }
  }
  return undefined
}

/**
 * Returns a non-mutating `Proxy` around `graph` whose `dependencies` map replaces only `sheetKey`
 * with a cloned `Module` containing `base64` in its JS output. The cached Metro `Graph` and its
 * modules remain completely unmutated.
 */
export function cloneGraphWithSheetModule(graph, sheetKey, base64, packageName = '@nucss/rn-lite') {
  const originalMod = graph.dependencies.get(sheetKey)
  if (!originalMod) return graph

  let totalReplacements = 0
  const nextOutput = Array.isArray(originalMod.output)
    ? originalMod.output.map((item) => {
        if (
          item &&
          typeof item.type === 'string' &&
          item.type.startsWith('js/') &&
          item.data &&
          typeof item.data.code === 'string'
        ) {
          const { code, replacements } = replaceSheetPayloadWithCount(item.data.code, base64)
          totalReplacements += replacements
          return {
            ...item,
            data: {
              ...item.data,
              code,
            },
          }
        }
        return item
      })
    : originalMod.output

  if (totalReplacements === 0) {
    throw new Error(
      `[${packageName}/metro] Failed to inject compiled stylesheet payload into "${sheetKey}": ` +
        `no registerEncodedStyles(...) call or placeholder found in transformed module output.`,
    )
  }

  const patchedMod = {
    ...originalMod,
    output: nextOutput,
  }

  const nextDeps = new Map(graph.dependencies)
  nextDeps.set(sheetKey, patchedMod)

  return new Proxy(graph, {
    get(target, prop) {
      if (prop === 'dependencies') return nextDeps
      const value = Reflect.get(target, prop, target)
      return typeof value === 'function' ? value.bind(target) : value
    },
  })
}

const defaultSerializerCache = new Map()

function unwrapDefault(mod) {
  return typeof mod === 'function' ? mod : mod?.default
}

/**
 * Loads Metro's default bundle serializer (`baseJSBundle` + `bundleToString`), supporting both
 * Metro >=0.83 (`metro/private/*` exports map) and earlier Metro (`metro/src/*`).
 */
export function loadDefaultMetroSerializer(projectRoot, packageName = '@nucss/rn-lite') {
  const root = resolve(projectRoot)
  const cached = defaultSerializerCache.get(root)
  if (cached !== undefined) return cached

  const baseBundleHit =
    resolveMetroModule(root, 'metro/private/DeltaBundler/Serializers/baseJSBundle') ??
    resolveMetroModule(root, 'metro/src/DeltaBundler/Serializers/baseJSBundle')
  const bundleToStringHit =
    resolveMetroModule(root, 'metro/private/lib/bundleToString') ??
    resolveMetroModule(root, 'metro/src/lib/bundleToString')

  if (!baseBundleHit || !bundleToStringHit) {
    throw new Error(
      `[${packageName}/metro] Could not load Metro's default serializer (` +
        `baseJSBundle / bundleToString) from "${root}".`,
    )
  }

  const baseJSBundle = unwrapDefault(baseBundleHit.req(baseBundleHit.resolved))
  const bundleToString = unwrapDefault(bundleToStringHit.req(bundleToStringHit.resolved))

  if (typeof baseJSBundle !== 'function' || typeof bundleToString !== 'function') {
    throw new Error(
      `[${packageName}/metro] Resolved Metro default serializer modules did not export functions.`,
    )
  }

  const serializer = (entryPoint, preModules, graph, options) =>
    bundleToString(baseJSBundle(entryPoint, preModules, graph, options)).code

  defaultSerializerCache.set(root, serializer)
  return serializer
}

/**
 * Creates the shared `serializer.customSerializer` wrapper for `@nucss/rn-lite` or `@nucss/rn`.
 */
export function createNucssSerializer(config) {
  const packageName = config.packageName ?? '@nucss/rn-lite'
  const delegate = async (entryPoint, preModules, graph, options) => {
    if (typeof config.upstreamCustomSerializer === 'function') {
      return await config.upstreamCustomSerializer(entryPoint, preModules, graph, options)
    }
    const defaultSerializer = loadDefaultMetroSerializer(config.projectRoot, packageName)
    return defaultSerializer(entryPoint, preModules, graph, options)
  }

  return async function nucssCustomSerializer(entryPoint, preModules, graph, options) {
    const platform = graph?.transformOptions?.platform ?? options?.platform
    if (platform === 'web') {
      return delegate(entryPoint, preModules, graph, options)
    }

    const session = config.sessionForPlatform?.(platform) ?? config

    // Partial/lazy split chunks (`modulesOnly: true`) only contain a subgraph of the app.
    // Delegate untouched so they never overwrite the main bundle's CSS list or re-register a
    // partial stylesheet, but report their DFS-ordered `.css` files additively to the dev watcher
    // (including an empty list if a chunk dropped its CSS imports).
    if (options?.modulesOnly === true) {
      if (typeof session.onChunkCss === 'function') {
        const chunkCssFiles = collectOrderedCssFiles(entryPoint, graph, {
          projectRoot: config.projectRoot,
        })
        session.onChunkCss(entryPoint, chunkCssFiles)
      }
      return delegate(entryPoint, preModules, graph, options)
    }

    const sheetKey = findSheetModuleKey(graph, session.sheetFile)
    if (sheetKey === undefined) {
      return delegate(entryPoint, preModules, graph, options)
    }

    const orderedCssFiles = collectOrderedCssFiles(entryPoint, graph, {
      projectRoot: config.projectRoot,
      input: config.input,
    })

    const extraCssFiles =
      typeof session.getExtraCssFiles === 'function' ? session.getExtraCssFiles() : []
    const filesToCompile = [...orderedCssFiles]
    if (extraCssFiles.length > 0) {
      const seenCss = new Set(orderedCssFiles.map((f) => safeRealpath(f)))
      for (const extraFile of extraCssFiles) {
        if (typeof extraFile !== 'string' || !existsSync(extraFile)) continue
        const canon = safeRealpath(extraFile)
        if (seenCss.has(canon)) continue
        seenCss.add(canon)
        filesToCompile.push(extraFile)
      }
    }

    if (filesToCompile.length === 0) {
      const patchedGraph = cloneGraphWithSheetModule(graph, sheetKey, '', packageName)
      return delegate(entryPoint, preModules, patchedGraph, options)
    }

    const compiled = await compileStylesheetsAsync({
      files: filesToCompile,
      projectRoot: config.projectRoot,
      packageName: config.packageName,
      target: config.target,
      platform,
      tailwind: config.preprocess !== undefined ? false : config.tailwind,
      tailwindModulePath: config.tailwindModulePath,
      checkTailwindVersions: config.checkTailwindVersions,
      preprocess: config.preprocess,
      silentWarnings: config.silentWarnings,
      verboseWarnings: config.verboseWarnings,
      warn: config.warn,
    })

    session.onCompiled?.(orderedCssFiles, compiled)

    const patchedGraph = cloneGraphWithSheetModule(graph, sheetKey, compiled.payload ?? compiled.base64, packageName)
    return delegate(entryPoint, preModules, patchedGraph, options)
  }
}
