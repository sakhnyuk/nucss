// Metro configuration wrapper (`withNucss`) shared by `@nucss/rn-lite` and `@nucss/rn`.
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
// 4. `transformer.babelTransformerPath` (or top-level `transformerPath` on Expo Metro) so non-foreign
//    app `.css` files forward to one shared sheet module (`node_modules/.cache/nucss/global.sheet.js`),
//    while `serializer.customSerializer` collects all reachable `.css` files in DFS order and compiles
//    them into one `StyleSheet` (`TargetProfile::RnLite`) with optional `@nucss/tailwind/metro` and
//    hash-deduplicated Hot CSS reload in dev.
//
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/` via
// `require('@nucss/rn-lite/metro')` or `import('@nucss/rn-lite/metro')`.
import { existsSync, mkdirSync, readFileSync, realpathSync, watch, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { basename, dirname, isAbsolute, join, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createNucssSerializer } from './serializer.js'
import {
  compileStylesheetsAsync,
  generatePlaceholderSheetModuleCode,
  getNucssCacheKeySegment,
  isForeignNativeCss,
  NUC_RN_LITE_METRO_ENV,
  resolveTailwindMetroModule,
  safeRealpath,
  writeFileAtomic,
} from './transformer.js'

const RN_PRIVATE_INTERFACE_CANDIDATES = [
  'react-native/react-private-interface',
  'react-native/Libraries/ReactPrivate/ReactNativePrivateInterface',
]

const thisDir = dirname(fileURLToPath(import.meta.url))
const sharedPackageRoot = resolve(thisDir, '..')
const realSharedPackageRoot = safeRealpath(sharedPackageRoot)
const sharedPrivateInterfaceTargetPath = safeRealpath(
  resolve(sharedPackageRoot, 'src/privateInterfaceTarget.ts'),
)

const NODE_MODULES_SEGMENT_RE = /(?:^|[\\/])node_modules(?:[\\/]|$)/
const NUCSS_RN_PACKAGE_SEGMENT_RE = /[\\/]@nucss[\\/](?:rn-shared|rn-lite|rn)(?:[\\/]|$)/

function isPathInsideDir(filePath, dirPath) {
  if (!dirPath) return false
  if (filePath === dirPath) return true
  const prefix = dirPath.endsWith(sep) ? dirPath : `${dirPath}${sep}`
  return filePath.startsWith(prefix)
}

function isOriginInsideNucssPackage(originModulePath, realOrigin, pkgRoot, realPkgRoot) {
  const absOrigin = resolve(originModulePath)
  return (
    isPathInsideDir(absOrigin, pkgRoot) ||
    isPathInsideDir(realOrigin, realPkgRoot) ||
    isPathInsideDir(absOrigin, sharedPackageRoot) ||
    isPathInsideDir(realOrigin, realSharedPackageRoot) ||
    NUCSS_RN_PACKAGE_SEGMENT_RE.test(originModulePath) ||
    NUCSS_RN_PACKAGE_SEGMENT_RE.test(realOrigin)
  )
}

function shouldRedirectJsxRuntime(originModulePath, jsxInclude, pkgRoot, realPkgRoot) {
  if (typeof originModulePath !== 'string' || originModulePath.length === 0) return false
  const realOrigin = safeRealpath(originModulePath)
  // Always guard `@nucss/rn-shared`, `@nucss/rn-lite`, and `@nucss/rn` BEFORE checking `jsxInclude`
  // to prevent infinite recursion.
  if (isOriginInsideNucssPackage(originModulePath, realOrigin, pkgRoot, realPkgRoot)) return false
  if (NODE_MODULES_SEGMENT_RE.test(realOrigin)) {
    return (
      typeof jsxInclude === 'function' &&
      (Boolean(jsxInclude(originModulePath)) || Boolean(jsxInclude(realOrigin)))
    )
  }
  return true
}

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
export function resolveRnPrivateInterfacePath(projectRoot, packageName = '@nucss/rn-lite') {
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
    `[${packageName}/metro] Could not resolve React Native's private interface from "${projectRoot}". ` +
      `${packageName} requires React Native >=0.86.3 <0.89.0.\nTried:\n  - ${errors.join('\n  - ')}`,
  )
}

function isPrivateInterfaceTargetRequest(originModulePath, moduleName, targetPaths) {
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
    const real = safeRealpath(resolved)
    return targetPaths.has(real)
  } catch {
    return false
  }
}

function normalizeAbsolute(projectRoot, file) {
  return isAbsolute(file) ? resolve(file) : resolve(projectRoot, file)
}

function dedupeFilePaths(projectRoot, files) {
  const out = []
  const seen = new Set()
  for (const file of files) {
    if (typeof file !== 'string' || file.length === 0) continue
    const abs = normalizeAbsolute(projectRoot, file)
    const canon = safeRealpath(abs)
    if (seen.has(canon)) continue
    seen.add(canon)
    out.push(abs)
  }
  return out
}

/**
 * Creates a hash-deduplicated Hot CSS reload manager for one or more app `.css` files.
 * Recompiles on `.css` / `.tsx` edits and atomically writes `node_modules/.cache/nucss/global.sheet.js`
 * ONLY when the compiled stylesheet byte hash actually changes.
 *
 * Syncs with `serializer.customSerializer` for exact DFS order and monitors `discoveredFile`
 * so newly added `import './New.css'` statements during HMR are compiled without a full reload.
 *
 * Caches the `createMetroTailwind` instance across rebuilds so Tailwind's incremental `Root`
 * scanner cache stays warm.
 */
export function createGlobalCssWatcher(options) {
  const projectRoot = resolve(options.projectRoot)
  const absInput = options.input ? normalizeAbsolute(projectRoot, options.input) : undefined
  const initialInputs = Array.isArray(options.inputs)
    ? options.inputs
    : absInput !== undefined
      ? [absInput]
      : []

  const cacheFile = options.cacheFile
    ? normalizeAbsolute(projectRoot, options.cacheFile)
    : resolve(projectRoot, 'node_modules/.cache/nucss/global.sheet.js')
  const discoveredFile = options.discoveredFile
    ? normalizeAbsolute(projectRoot, options.discoveredFile)
    : undefined

  let platform = options.platform
  let graphFiles = dedupeFilePaths(projectRoot, initialInputs)
  const chunkFilesByEntry = new Map()
  const extraWatchFolders = Array.isArray(options.watchFolders) ? options.watchFolders : []
  let lastServedHash
  let lastDiskHash
  let hmrRev = 0
  let watcher
  const extraWatchers = []
  let discoveredWatcher
  let suppressEmptyDiscoveredUntil = 0
  let timer
  let inFlight
  let isClosed = false

  const getEffectiveFiles = () => {
    const effective = []
    const seen = new Set()
    const pushIfExists = (file) => {
      const abs = normalizeAbsolute(projectRoot, file)
      if (!existsSync(abs)) return
      const canon = safeRealpath(abs)
      if (seen.has(canon)) return
      seen.add(canon)
      effective.push(abs)
    }

    for (const file of graphFiles) {
      pushIfExists(file)
    }

    for (const [entryKey, chunkFiles] of chunkFilesByEntry) {
      if (!existsSync(entryKey)) {
        chunkFilesByEntry.delete(entryKey)
        continue
      }
      for (const file of chunkFiles) {
        pushIfExists(file)
      }
    }

    if (discoveredFile !== undefined && existsSync(discoveredFile)) {
      try {
        const lines = readFileSync(discoveredFile, 'utf8').split(/\r?\n/)
        for (const rawLine of lines) {
          const trimmed = rawLine.trim()
          if (trimmed.length === 0) continue
          const abs = normalizeAbsolute(projectRoot, trimmed)
          if (isForeignNativeCss(projectRoot, abs, absInput)) continue
          pushIfExists(abs)
        }
      } catch {
        // Ignore transient read errors while worker appends.
      }
    }

    return effective
  }

  const getChunkFiles = () => {
    const out = []
    const seen = new Set()
    for (const [entryKey, chunkFiles] of chunkFilesByEntry) {
      if (!existsSync(entryKey)) {
        chunkFilesByEntry.delete(entryKey)
        continue
      }
      for (const file of chunkFiles) {
        const abs = normalizeAbsolute(projectRoot, file)
        if (!existsSync(abs)) continue
        const canon = safeRealpath(abs)
        if (seen.has(canon)) continue
        seen.add(canon)
        out.push(abs)
      }
    }
    return out
  }

  const setFiles = (files) => {
    graphFiles = dedupeFilePaths(projectRoot, files)
  }

  const recordChunkFiles = (entryPoint, files) => {
    if (typeof entryPoint !== 'string' || entryPoint.length === 0) return
    const entryKey = safeRealpath(normalizeAbsolute(projectRoot, entryPoint))
    const cleaned = dedupeFilePaths(projectRoot, files).filter(
      (abs) => !isForeignNativeCss(projectRoot, abs, absInput),
    )
    if (cleaned.length === 0) {
      const existed = chunkFilesByEntry.delete(entryKey)
      if (existed && watcher !== undefined && !isClosed) {
        scheduleRebuild()
      }
      return
    }
    chunkFilesByEntry.set(entryKey, cleaned)
    if (watcher !== undefined && !isClosed) {
      scheduleRebuild()
    }
  }

  const syncFromSerializer = (files, hash) => {
    graphFiles = dedupeFilePaths(projectRoot, files)
    if (typeof hash === 'string') {
      lastServedHash = hash
    }
    if (discoveredFile !== undefined && existsSync(discoveredFile)) {
      try {
        const current = readFileSync(discoveredFile, 'utf8')
        if (current.length > 0) {
          suppressEmptyDiscoveredUntil = Date.now() + 150
          writeFileSync(discoveredFile, '', 'utf8')
        }
      } catch {
        // Ignore transient truncation errors.
      }
    }
  }

  const rebuild = async () => {
    const run = async () => {
      const files = getEffectiveFiles()
      if (files.length === 0) {
        return { updated: false, result: undefined }
      }
      const result = await compileStylesheetsAsync({
        files,
        platform,
        projectRoot,
        packageName: options.packageName,
        target: options.target,
        tailwind: options.preprocess !== undefined ? false : options.tailwind,
        tailwindModulePath: options.tailwindModulePath,
        checkTailwindVersions: options.checkTailwindVersions,
        preprocess: options.preprocess,
        silentWarnings: options.silentWarnings,
        verboseWarnings: options.verboseWarnings,
        warn: options.warn,
      })
      if (result.hash === lastDiskHash && result.hash === lastServedHash) {
        return { updated: false, result }
      }
      let codeToWrite = result.code
      if (result.hash === lastDiskHash) {
        // Disk already holds identical bytes for this hash, while the runtime served a different
        // hash. Append a monotonic revision comment so the file's SHA-1 changes and Metro's delta
        // bundler emits an HMR update for `cacheFile` instead of dropping it as unchanged.
        hmrRev += 1
        codeToWrite = `${result.code}// nucss-hmr-rev: ${hmrRev}\n`
      }
      writeFileAtomic(cacheFile, codeToWrite)
      lastDiskHash = result.hash
      lastServedHash = result.hash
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

  const IGNORE_DIR_RE = /^target(?:\/|$)|(?:^|\/)(?:node_modules|\.git|ios\/build|android\/build)(?:\/|$)/

  const shouldIgnore = (filename) => {
    if (!filename) return false
    const normalized = String(filename).replace(/\\/g, '/')
    return IGNORE_DIR_RE.test(normalized)
  }

  const scheduleRebuild = () => {
    if (isClosed) return
    const debounceMs = options.debounceMs ?? 40
    if (timer !== undefined) clearTimeout(timer)
    timer = setTimeout(() => {
      timer = undefined
      if (isClosed) return
      void rebuild().catch((error) => {
        const emitWarn = options.warn ?? ((msg) => console.warn(msg))
        emitWarn(error instanceof Error ? error.message : String(error))
      })
    }, debounceMs)
  }

  const start = (host = options.platform) => {
    if (watcher !== undefined) return
    platform = host
    isClosed = false
    watcher = watch(projectRoot, { recursive: true }, (_event, filename) => {
      if (shouldIgnore(filename)) return
      scheduleRebuild()
    })
    watcher.on?.('error', () => {})
    watcher.unref?.()

    const realProjectRoot = safeRealpath(projectRoot)
    const watchedRoots = new Set([realProjectRoot])
    for (const rawFolder of extraWatchFolders) {
      if (typeof rawFolder !== 'string' || rawFolder.length === 0) continue
      const absFolder = normalizeAbsolute(projectRoot, rawFolder)
      if (!existsSync(absFolder)) continue
      const realFolder = safeRealpath(absFolder)
      if (watchedRoots.has(realFolder) || isPathInsideDir(realFolder, realProjectRoot)) continue
      if (NODE_MODULES_SEGMENT_RE.test(realFolder)) continue
      watchedRoots.add(realFolder)
      try {
        const folderWatcher = watch(absFolder, { recursive: true }, (_event, filename) => {
          if (shouldIgnore(filename)) return
          scheduleRebuild()
        })
        folderWatcher.on?.('error', () => {})
        folderWatcher.unref?.()
        extraWatchers.push(folderWatcher)
      } catch {
        // Ignore unreadable or non-directory watchFolders entries.
      }
    }

    if (discoveredFile !== undefined) {
      const discoveredDir = dirname(discoveredFile)
      const discoveredName = basename(discoveredFile)
      mkdirSync(discoveredDir, { recursive: true })
      discoveredWatcher = watch(discoveredDir, (_event, filename) => {
        if (!filename) return
        if (basename(String(filename)) === discoveredName) {
          if (Date.now() < suppressEmptyDiscoveredUntil) {
            try {
              if (!existsSync(discoveredFile) || readFileSync(discoveredFile, 'utf8').trim().length === 0) {
                return
              }
            } catch {
              return
            }
          }
          scheduleRebuild()
        }
      })
      discoveredWatcher.on?.('error', () => {})
      discoveredWatcher.unref?.()
    }
  }

  const handle = {
    cacheFile,
    get closed() {
      return isClosed
    },
    getFiles: getEffectiveFiles,
    getChunkFiles,
    setFiles,
    recordChunkFiles,
    syncFromSerializer,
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
      for (const extra of extraWatchers.splice(0)) {
        try {
          extra.close()
        } catch {
          // Ignore teardown errors on extra watchFolders watchers.
        }
      }
      if (discoveredWatcher !== undefined) {
        discoveredWatcher.close()
        discoveredWatcher = undefined
      }
      if (activeWatchers.get(cacheFile) === handle) {
        activeWatchers.delete(cacheFile)
      }
    },
  }

  return handle
}

function ensureSheetFileExists(
  sheetFile,
  resetToPlaceholder = false,
  packageName = '@nucss/rn-lite',
) {
  const placeholder = generatePlaceholderSheetModuleCode(packageName)
  if (existsSync(sheetFile)) {
    try {
      const existing = readFileSync(sheetFile, 'utf8')
      const matchesPackage = existing.includes(`'${packageName}/bootstrap'`)
      if (!resetToPlaceholder && matchesPackage) return
      if (existing === placeholder) return
    } catch {
      // Rewrite below if unreadable.
    }
  }
  writeFileAtomic(sheetFile, placeholder)
}

/**
 * Creates a package-bound `withNucss(metroConfig, options)` wrapper (`@nucss/rn-lite` or `@nucss/rn`).
 */
export function createWithNucss(defaults) {
  const packageName = defaults.packageName ?? '@nucss/rn-lite'
  const target = defaults.target ?? 'rn-lite'
  const envVar = defaults.envVar ?? NUC_RN_LITE_METRO_ENV
  const pkgRoot = resolve(defaults.packageRoot)
  const realPkgRoot = safeRealpath(pkgRoot)
  const bootstrapModulePath = safeRealpath(defaults.bootstrapModulePath)
  const nativeJsxRuntimePath = safeRealpath(defaults.nativeJsxRuntimePath)
  const nativeJsxDevRuntimePath = safeRealpath(defaults.nativeJsxDevRuntimePath)
  const webJsxRuntimePath = safeRealpath(defaults.webJsxRuntimePath)
  const webJsxDevRuntimePath = safeRealpath(defaults.webJsxDevRuntimePath)
  const transformerModulePath = safeRealpath(defaults.transformerModulePath)
  const metroWorkerModulePath = safeRealpath(defaults.metroWorkerModulePath)

  const privateInterfaceTargetPaths = new Set([sharedPrivateInterfaceTargetPath])
  if (Array.isArray(defaults.extraPrivateInterfaceTargetPaths)) {
    for (const p of defaults.extraPrivateInterfaceTargetPaths) {
      if (typeof p === 'string' && p.length > 0) {
        privateInterfaceTargetPaths.add(safeRealpath(p))
      }
    }
  }

  return function withNucss(metroConfig, options = {}) {
    const projectRoot = resolve(options.projectRoot ?? metroConfig.projectRoot ?? process.cwd())
    const privateInterfaceTarget = resolveRnPrivateInterfacePath(projectRoot, packageName)

    const existingResolver = metroConfig.resolver ?? {}
    const existingSourceExts = existingResolver.sourceExts ?? ['js', 'jsx', 'json', 'ts', 'tsx']
    const existingAssetExts = existingResolver.assetExts ?? []
    const sourceExts = existingSourceExts.includes('css')
      ? [...existingSourceExts]
      : [...existingSourceExts, 'css']
    const assetExts = existingAssetExts.filter((ext) => ext !== 'css')

    const jsxRuntime = options.jsxRuntime ?? 'auto'
    const jsxInclude = options.jsxInclude

    const upstreamResolveRequest = existingResolver.resolveRequest
    const resolveRequest = (context, moduleName, platform) => {
      if (
        platform !== 'web' &&
        isPrivateInterfaceTargetRequest(
          context.originModulePath,
          moduleName,
          privateInterfaceTargetPaths,
        )
      ) {
        return { type: 'sourceFile', filePath: privateInterfaceTarget }
      }
      if (
        jsxRuntime !== false &&
        (moduleName === 'react/jsx-runtime' || moduleName === 'react/jsx-dev-runtime') &&
        shouldRedirectJsxRuntime(context.originModulePath, jsxInclude, pkgRoot, realPkgRoot)
      ) {
        const isDev = moduleName === 'react/jsx-dev-runtime'
        const filePath =
          platform === 'web'
            ? isDev
              ? webJsxDevRuntimePath
              : webJsxRuntimePath
            : isDev
              ? nativeJsxDevRuntimePath
              : nativeJsxRuntimePath
        return { type: 'sourceFile', filePath }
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
    // Expo's `withExpoSerializers(config)` captures `config.serializer` by reference inside
    // `getDefaultConfig()` and calls `config.serializer.getModulesRunBeforeMainModule` directly
    // during static / production exports (`expo export:embed`, `Chunk.serializeToCode`), bypassing
    // the shallow copy returned below. Sync the captured serializer in place so production bundles
    // still run `bootstrap` before `@expo/metro-runtime` loads `ReactFabric`.
    if (
      metroConfig.serializer &&
      typeof metroConfig.serializer === 'object' &&
      !Object.isFrozen(metroConfig.serializer)
    ) {
      const desc = Object.getOwnPropertyDescriptor(
        metroConfig.serializer,
        'getModulesRunBeforeMainModule',
      )
      if (!desc || desc.writable || typeof desc.set === 'function') {
        metroConfig.serializer.getModulesRunBeforeMainModule = getModulesRunBeforeMainModule
      }
    }

    const existingTransformer = metroConfig.transformer ?? {}
    const absInput = options.input
      ? normalizeAbsolute(projectRoot, options.input)
      : undefined

    const shouldWatch = options.watch ?? isLikelyDevServer()
    const cacheDir = resolve(projectRoot, 'node_modules/.cache/nucss')
    const sheetFile = options.cacheFile
      ? normalizeAbsolute(projectRoot, options.cacheFile)
      : resolve(cacheDir, 'global.sheet.js')
    const discoveredFile = shouldWatch ? resolve(cacheDir, 'discovered-css.txt') : undefined

    // In non-watch / production builds (`!shouldWatch`), reset any stale dev sheet on disk back to
    // the safe empty placeholder so a path bypassing `customSerializer` can never ship stale dev CSS.
    if (!shouldWatch) ensureSheetFileExists(sheetFile, true, packageName)

    const resolvedTailwindModulePath =
      options.tailwindModulePath ??
      (options.tailwind === false ? undefined : resolveTailwindMetroModule(projectRoot))

    const compileOptions = {
      projectRoot,
      packageName,
      target,
      input: absInput,
      tailwind: options.tailwind,
      tailwindModulePath: resolvedTailwindModulePath,
      checkTailwindVersions: options.checkTailwindVersions,
      preprocess: options.preprocess,
      silentWarnings: options.silentWarnings,
      verboseWarnings: options.verboseWarnings,
      warn: options.warn,
    }

    // A production serializer patches its own graph. Hot CSS writes to disk,
    // so simultaneous builds need different modules, discovery logs and hashes.
    // Keep the existing path for iOS and the platform-less fallback.
    const android = shouldWatch ? {
      sheetFile: join(dirname(sheetFile), 'android.' + basename(sheetFile)),
      discoveredFile: resolve(cacheDir, 'android.discovered-css.txt'),
    } : undefined
    function devSession(paths) {
      ensureSheetFileExists(paths.sheetFile, false, packageName)
      mkdirSync(cacheDir, { recursive: true })
      writeFileSync(paths.discoveredFile, '', 'utf8')
      const watcher = createGlobalCssWatcher({
        ...compileOptions,
        watchFolders: metroConfig.watchFolders,
        cacheFile: paths.sheetFile,
        discoveredFile: paths.discoveredFile,
      })
      registerActiveWatcher(paths.sheetFile, watcher)
      return {
        sheetFile: paths.sheetFile,
        start: watcher.start,
        onCompiled: (files, compiled) => watcher.syncFromSerializer(files, compiled.hash),
        onChunkCss: watcher.recordChunkFiles,
        getExtraCssFiles: watcher.getChunkFiles,
      }
    }
    const mainSession = shouldWatch && devSession({ sheetFile, discoveredFile })
    const androidSession = android && devSession(android)
    const customSerializer = createNucssSerializer({
      ...compileOptions,
      sheetFile,
      upstreamCustomSerializer: existingSerializer.customSerializer,
      // Start only for platforms actually requested by Metro. An idle watcher
      // would compile the other platform's sources and print its warnings.
      sessionForPlatform: shouldWatch ? (platform) => {
        const session = platform === 'android' ? androidSession : mainSession
        session.start(platform)
        return session
      } : undefined,
    })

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
      packageName,
      target,
      projectRoot,
      upstreamTransformerPath: upstreamBabelTransformerPath,
      upstreamMetroWorkerPath,
      input: absInput,
      tailwind: options.tailwind ?? 'auto',
      tailwindModulePath: resolvedTailwindModulePath,
      checkTailwindVersions: options.checkTailwindVersions,
      silentWarnings: options.silentWarnings,
      verboseWarnings: options.verboseWarnings,
      sheetFile,
      cacheFile: shouldWatch ? sheetFile : undefined,
      android,
      discoveredFile,
    }
    process.env[envVar] = JSON.stringify(serialized)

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
          _nucssCacheKey: getNucssCacheKeySegment(serialized, { packageName, target }),
        },
        serializer: {
          ...existingSerializer,
          getModulesRunBeforeMainModule,
          customSerializer,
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
        customSerializer,
      },
    }
  }
}

export {
  compileGlobalCss,
  compileGlobalCssAsync,
  compileStylesheets,
  compileStylesheetsAsync,
  createMetroTransformer,
  generatePlaceholderSheetModuleCode,
  generateSheetModuleCode,
  getNucssCacheKeySegment,
  NUC_RN_LITE_METRO_ENV,
  NUC_RN_METRO_ENV,
  SHEET_PLACEHOLDER,
} from './transformer.js'
export { createMetroWorker } from './metroWorker.js'
export {
  collectOrderedCssFiles,
  createNucssSerializer,
  replaceSheetPayloadInCode,
} from './serializer.js'
export { compileCss, compileRnFull, compileRnLite, formatDiagnostics, stylesheetFiles } from './compiler.js'
export { shutdownTailwindWorker } from './tailwindWorker.js'
