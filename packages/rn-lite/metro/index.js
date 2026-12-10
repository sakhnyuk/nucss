// Metro configuration wrapper (`withNucss`) for `@nucss/rn-lite`.
//
// Wires:
// 1. `resolver.sourceExts` / `resolver.assetExts` so `.css` is transformed as source.
// 2. `resolver.resolveRequest` to redirect `@nucss/rn-lite`'s internal `privateInterfaceTarget.ts`
//    module directly to the single private interface file of the installed React Native version
//    (`react-native/react-private-interface` on 0.88+, or
//    `react-native/Libraries/ReactPrivate/ReactNativePrivateInterface` on 0.82–0.87), leaving
//    `privateInterface.ts` untouched so public exports from `src/index.ts` keep working under Metro.
// 3. `serializer.getModulesRunBeforeMainModule` to execute `src/bootstrap.ts` right after `InitializeCore`, before
//    the framework's own modules, so it runs before anything loads `ReactFabric` (bootstrapInsertIndex).
// 4. `transformer.babelTransformerPath` for single `global.css` compilation (`TargetProfile::RnLite`)
//    with optional `@nucss/tailwind/metro` and hash-deduplicated Hot CSS reload in dev.
//
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/` via
// `require('@nucss/rn-lite/metro')` or `import('@nucss/rn-lite/metro')`.
import { mkdirSync, realpathSync, watch, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { dirname, isAbsolute, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import {
  compileGlobalCssAsync,
  getNucssCacheKeySegment,
  NUC_RN_LITE_METRO_ENV,
  resolveTailwindMetroModule,
} from './transformer.js'

const RN_PRIVATE_INTERFACE_CANDIDATES = [
  'react-native/react-private-interface',
  'react-native/Libraries/ReactPrivate/ReactNativePrivateInterface',
]

const thisDir = dirname(fileURLToPath(import.meta.url))
const packageRoot = resolve(thisDir, '..')
const privateInterfaceTargetPath = realpathSync(resolve(packageRoot, 'src/privateInterfaceTarget.ts'))
const bootstrapModulePath = realpathSync(resolve(packageRoot, 'src/bootstrap.ts'))
const transformerModulePath = realpathSync(resolve(thisDir, 'transformer.js'))
const metroWorkerModulePath = realpathSync(resolve(thisDir, 'metroWorker.js'))

const activeWatchers = new Map()
let exitHookRegistered = false

function closeAllActiveWatchers() {
  for (const watcher of [...activeWatchers.values()]) {
    try {
      watcher.close()
    } catch {
      // Ignore errors during process teardown.
    }
  }
  activeWatchers.clear()
}

function registerActiveWatcher(cacheFile, watcher) {
  const prev = activeWatchers.get(cacheFile)
  if (prev !== undefined && prev !== watcher) {
    prev.close()
  }
  activeWatchers.set(cacheFile, watcher)
  if (!exitHookRegistered) {
    exitHookRegistered = true
    process.once('exit', closeAllActiveWatchers)
  }
}

/** Closes all active Hot CSS watchers registered by `withNucss()` (useful for clean test teardown). */
export function closeGlobalCssWatchers() {
  closeAllActiveWatchers()
}

/** Returns the active Hot CSS watcher registered for `cacheFile`, if any (diagnostics/tests). */
export function getActiveGlobalCssWatcher(cacheFile) {
  return activeWatchers.get(resolve(cacheFile))
}

function resolveInitializeCorePath(projectRoot) {
  try {
    const req = createRequire(join(projectRoot, 'noop.js'))
    return realpathSync(req.resolve('react-native/Libraries/Core/InitializeCore'))
  } catch {
    return undefined
  }
}

// React Native's own setup: `Libraries/Core/InitializeCore.js`, or `src/setup-env.js`, which a framework such as Expo
// lists in its place.
const RN_CORE_SETUP_RE = /[\\/]react-native[\\/](?:Libraries[\\/]Core[\\/]InitializeCore|src[\\/]setup-env)\.js$/

/**
 * Where `src/bootstrap.ts` goes in the modules run before the main module: right after React Native's setup, before
 * any other. `ReactFabric` takes `createNode` and the clone functions from the private interface when it loads, so the
 * bootstrap must wrap them first, and the other modules a framework runs there can load it: Expo's
 * `@expo/metro-runtime` loads `expo-asset`, whose `Image.resolveAssetSource` loads the renderer.
 */
export function bootstrapInsertIndex(modules, initializeCorePath) {
  let index = -1
  modules.forEach((path, i) => {
    if (path === initializeCorePath || RN_CORE_SETUP_RE.test(path)) index = i
  })
  return index + 1
}

function isLikelyDevServer() {
  if (process.env.NODE_ENV === 'production') return false
  if (process.env.BABEL_ENV === 'production') return false
  if (process.env.CI === 'true' || process.env.CI === '1') return false
  const args = process.argv.slice(2)
  if (
    args.some(
      (arg) =>
        arg === 'bundle' ||
        arg === 'export' ||
        arg === 'export:embed' ||
        arg === 'ram-bundle' ||
        arg === '--dev=false',
    )
  ) {
    return false
  }
  const devIdx = args.indexOf('--dev')
  if (devIdx !== -1 && args[devIdx + 1] === 'false') {
    return false
  }
  return true
}

/**
 * Resolves the exact React Native private interface file installed in `projectRoot`:
 * - RN 0.88+: `react-native/react-private-interface`
 * - RN 0.82–0.87: `react-native/Libraries/ReactPrivate/ReactNativePrivateInterface`
 */
export function resolveRnPrivateInterfacePath(projectRoot) {
  const req = createRequire(join(projectRoot, 'noop.js'))
  const errors = []
  for (const candidate of RN_PRIVATE_INTERFACE_CANDIDATES) {
    try {
      return realpathSync(req.resolve(candidate))
    } catch (error) {
      errors.push(`${candidate}: ${error instanceof Error ? error.message : String(error)}`)
    }
  }
  throw new Error(
    `[@nucss/rn-lite/metro] Could not resolve React Native's private interface from "${projectRoot}". ` +
      `@nucss/rn-lite requires React Native >=0.82.0.\nTried:\n  - ${errors.join('\n  - ')}`,
  )
}

function isPrivateInterfaceTargetRequest(originModulePath, moduleName) {
  if (!originModulePath) return false
  if (
    moduleName !== './privateInterfaceTarget.ts' &&
    moduleName !== './privateInterfaceTarget' &&
    !moduleName.endsWith('/privateInterfaceTarget.ts') &&
    !moduleName.endsWith('/privateInterfaceTarget')
  ) {
    return false
  }
  try {
    const resolved = resolve(
      dirname(originModulePath),
      moduleName.endsWith('.ts') ? moduleName : `${moduleName}.ts`,
    )
    return realpathSync(resolved) === privateInterfaceTargetPath
  } catch {
    return false
  }
}

/**
 * Creates a hash-deduplicated Hot CSS reload manager for a single `global.css` entry.
 * Recompiles on `.css` / `.tsx` edits and writes `node_modules/.cache/nucss/global.sheet.js`
 * ONLY when the compiled stylesheet byte hash actually changes.
 *
 * Caches the `createMetroTailwind` instance across rebuilds so Tailwind's incremental `Root`
 * scanner cache stays warm.
 */
export function createGlobalCssWatcher(options) {
  const absInput = isAbsolute(options.input)
    ? resolve(options.input)
    : resolve(options.projectRoot, options.input)
  const cacheFile = resolve(
    options.cacheFile ?? resolve(options.projectRoot, 'node_modules/.cache/nucss/global.sheet.js'),
  )

  let lastHash
  let watcher
  let timer
  let inFlight
  let isClosed = false
  let cachedPreprocess = options.preprocess
  let tailwindLoadPromise

  const resolvePreprocess = async () => {
    if (cachedPreprocess !== undefined) return cachedPreprocess
    const tailwindMode = options.tailwind ?? 'auto'
    if (tailwindMode === false) return undefined
    if (tailwindLoadPromise === undefined) {
      tailwindLoadPromise = (async () => {
        const twPath = options.tailwindModulePath ?? resolveTailwindMetroModule(options.projectRoot)
        if (twPath === undefined) {
          if (tailwindMode === true) {
            throw new Error(
              `[@nucss/rn-lite] tailwind: true was configured, but @nucss/tailwind/metro could not be resolved from ${options.projectRoot}.`,
            )
          }
          return undefined
        }
        const twUrl = twPath.startsWith('file://') ? twPath : pathToFileURL(twPath).href
        const mod = await import(twUrl)
        if (typeof mod.createMetroTailwind !== 'function') {
          throw new Error(`[@nucss/rn-lite] Module "${twPath}" does not export createMetroTailwind`)
        }
        const processor = mod.createMetroTailwind(options.projectRoot, {
          checkVersions: options.checkTailwindVersions !== false,
        })
        cachedPreprocess = processor
        return processor
      })().catch((error) => {
        tailwindLoadPromise = undefined
        throw error
      })
    }
    return tailwindLoadPromise
  }

  const rebuild = async () => {
    const run = async () => {
      const preprocess = await resolvePreprocess()
      const result = await compileGlobalCssAsync({
        file: absInput,
        projectRoot: options.projectRoot,
        allowedInput: absInput,
        tailwind: preprocess !== undefined ? false : options.tailwind,
        tailwindModulePath: options.tailwindModulePath,
        checkTailwindVersions: options.checkTailwindVersions,
        preprocess,
        silentWarnings: options.silentWarnings,
        verboseWarnings: options.verboseWarnings,
        warn: options.warn,
      })
      if (result.hash === lastHash) {
        return { updated: false, result }
      }
      mkdirSync(dirname(cacheFile), { recursive: true })
      writeFileSync(cacheFile, result.code, 'utf8')
      lastHash = result.hash
      return { updated: true, result }
    }
    const next = inFlight ? inFlight.then(run, run) : run()
    inFlight = next
    try {
      return await next
    } finally {
      if (inFlight === next) inFlight = undefined
    }
  }

  const shouldIgnore = (filename) => {
    if (!filename) return false
    const normalized = filename.replace(/\\/g, '/')
    if (
      normalized.startsWith('node_modules/') ||
      normalized.includes('/node_modules/') ||
      normalized.startsWith('.git/') ||
      normalized.includes('/.git/') ||
      normalized.startsWith('ios/build/') ||
      normalized.startsWith('android/build/')
    ) {
      return true
    }
    return false
  }

  const start = () => {
    if (watcher !== undefined) return
    isClosed = false
    const debounceMs = options.debounceMs ?? 40
    watcher = watch(options.projectRoot, { recursive: true }, (_event, filename) => {
      if (shouldIgnore(filename)) return
      if (timer !== undefined) clearTimeout(timer)
      timer = setTimeout(() => {
        timer = undefined
        void rebuild().catch((error) => {
          const emitWarn = options.warn ?? ((msg) => console.warn(msg))
          emitWarn(error instanceof Error ? error.message : String(error))
        })
      }, debounceMs)
    })
    watcher.unref?.()
  }

  const handle = {
    cacheFile,
    get closed() {
      return isClosed
    },
    rebuild,
    start,
    close() {
      isClosed = true
      if (timer !== undefined) {
        clearTimeout(timer)
        timer = undefined
      }
      if (watcher !== undefined) {
        watcher.close()
        watcher = undefined
      }
      if (activeWatchers.get(cacheFile) === handle) {
        activeWatchers.delete(cacheFile)
      }
    },
  }

  return handle
}

/**
 * Wraps a React Native / Expo Metro configuration for `@nucss/rn-lite`.
 */
export function withNucss(metroConfig, options = {}) {
  const projectRoot = resolve(options.projectRoot ?? metroConfig.projectRoot ?? process.cwd())
  const privateInterfaceTarget = resolveRnPrivateInterfacePath(projectRoot)

  const existingResolver = metroConfig.resolver ?? {}
  const existingSourceExts = existingResolver.sourceExts ?? ['js', 'jsx', 'json', 'ts', 'tsx']
  const existingAssetExts = existingResolver.assetExts ?? []
  const sourceExts = existingSourceExts.includes('css')
    ? [...existingSourceExts]
    : [...existingSourceExts, 'css']
  const assetExts = existingAssetExts.filter((ext) => ext !== 'css')

  const upstreamResolveRequest = existingResolver.resolveRequest
  const resolveRequest = (context, moduleName, platform) => {
    if (platform !== 'web' && isPrivateInterfaceTargetRequest(context.originModulePath, moduleName)) {
      return { type: 'sourceFile', filePath: privateInterfaceTarget }
    }
    if (upstreamResolveRequest) {
      return upstreamResolveRequest(context, moduleName, platform)
    }
    return context.resolveRequest(context, moduleName, platform)
  }

  const initializeCorePath = resolveInitializeCorePath(projectRoot)
  const existingSerializer = metroConfig.serializer ?? {}
  const upstreamGetModules = existingSerializer.getModulesRunBeforeMainModule
  const getModulesRunBeforeMainModule = (entryFilePath) => {
    const base = upstreamGetModules
      ? [...upstreamGetModules(entryFilePath)]
      : initializeCorePath !== undefined
        ? [initializeCorePath]
        : []
    if (!base.includes(bootstrapModulePath)) {
      base.splice(bootstrapInsertIndex(base, initializeCorePath), 0, bootstrapModulePath)
    }
    return base
  }

  const existingTransformer = metroConfig.transformer ?? {}
  const absInput = options.input
    ? isAbsolute(options.input)
      ? resolve(options.input)
      : resolve(projectRoot, options.input)
    : undefined

  const shouldWatch = absInput !== undefined && (options.watch ?? isLikelyDevServer())

  let cacheFile

  if (shouldWatch && absInput !== undefined) {
    const cacheDir = resolve(projectRoot, 'node_modules/.cache/nucss')
    cacheFile = resolve(cacheDir, 'global.sheet.js')
    const watcher = createGlobalCssWatcher({
      projectRoot,
      input: absInput,
      cacheFile,
      tailwind: options.tailwind,
      tailwindModulePath: options.tailwindModulePath,
      checkTailwindVersions: options.checkTailwindVersions,
      preprocess: options.preprocess,
      silentWarnings: options.silentWarnings,
      verboseWarnings: options.verboseWarnings,
      warn: options.warn,
    })
    registerActiveWatcher(cacheFile, watcher)
    void watcher.rebuild().catch((error) => {
      const emitWarn = options.warn ?? ((msg) => console.warn(msg))
      emitWarn(error instanceof Error ? error.message : String(error))
    })
    watcher.start()
  }

  const upstreamBabelTransformerPath =
    existingTransformer.babelTransformerPath &&
    existingTransformer.babelTransformerPath !== transformerModulePath
      ? existingTransformer.babelTransformerPath
      : undefined
  const upstreamMetroWorkerPath =
    typeof metroConfig.transformerPath === 'string' &&
    metroConfig.transformerPath.length > 0 &&
    metroConfig.transformerPath !== metroWorkerModulePath
      ? metroConfig.transformerPath
      : undefined

  const serialized = {
    projectRoot,
    upstreamTransformerPath: upstreamBabelTransformerPath,
    upstreamMetroWorkerPath,
    input: absInput,
    tailwind: options.tailwind ?? 'auto',
    tailwindModulePath:
      options.tailwindModulePath ??
      (options.tailwind === false ? undefined : resolveTailwindMetroModule(projectRoot)),
    checkTailwindVersions: options.checkTailwindVersions,
    silentWarnings: options.silentWarnings,
    verboseWarnings: options.verboseWarnings,
    cacheFile,
  }
  process.env[NUC_RN_LITE_METRO_ENV] = JSON.stringify(serialized)

  const wrapCacheStore = (store) => {
    if (!store || typeof store !== 'object' || typeof store.set !== 'function' || store.__nucssWrapped) {
      return store
    }
    const wrapped = Object.create(Object.getPrototypeOf(store))
    Object.assign(wrapped, store)
    wrapped.__nucssWrapped = true
    wrapped.get = (...args) => store.get(...args)
    wrapped.set = (key, value) => {
      if (value?.output?.[0]?.data?.__nucssNoCache === true) return
      return store.set(key, value)
    }
    if (typeof store.clear === 'function') {
      wrapped.clear = (...args) => store.clear(...args)
    }
    return wrapped
  }

  const wrappedCacheStores = Array.isArray(metroConfig.cacheStores)
    ? metroConfig.cacheStores.map(wrapCacheStore)
    : undefined

  // When the upstream Metro config defines a top-level `transformerPath` (such as
  // `expo/metro-config`'s `transform-worker.js`, which intercepts `.css` BEFORE
  // `babelTransformerPath`), wrap `transformerPath` with `metroWorker.js` and leave
  // `babelTransformerPath` untouched so Expo Web's `wrapDevelopmentCSS` is not double-processed.
  // Otherwise (e.g. `@react-native/metro-config`), wrap `transformer.babelTransformerPath`.
  if (upstreamMetroWorkerPath !== undefined) {
    return {
      ...metroConfig,
      ...(wrappedCacheStores !== undefined ? { cacheStores: wrappedCacheStores } : {}),
      transformerPath: metroWorkerModulePath,
      resolver: {
        ...existingResolver,
        sourceExts,
        assetExts,
        resolveRequest,
      },
      transformer: {
        ...existingTransformer,
        _nucssCacheKey: getNucssCacheKeySegment(serialized),
      },
      serializer: {
        ...existingSerializer,
        getModulesRunBeforeMainModule,
      },
    }
  }

  return {
    ...metroConfig,
    ...(wrappedCacheStores !== undefined ? { cacheStores: wrappedCacheStores } : {}),
    resolver: {
      ...existingResolver,
      sourceExts,
      assetExts,
      resolveRequest,
    },
    transformer: {
      ...existingTransformer,
      babelTransformerPath: transformerModulePath,
    },
    serializer: {
      ...existingSerializer,
      getModulesRunBeforeMainModule,
    },
  }
}

export { compileGlobalCss, compileGlobalCssAsync, generateSheetModuleCode } from './transformer.js'
export { compileRnLite, formatDiagnostics, stylesheetFiles } from './compiler.js'
export { shutdownTailwindWorker } from './tailwindWorker.js'
