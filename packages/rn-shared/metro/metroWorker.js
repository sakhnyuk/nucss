// Metro `transformerPath` wrapper factory (used automatically when wrapping
// `expo/metro-config` or any Metro config with a custom top-level `transformerPath`).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { createHash } from 'node:crypto'
import { realpathSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import {
  compileNativeCssModuleAsync,
  getNucssCacheKeySegment,
  NUC_RN_LITE_METRO_ENV,
  preprocessWebCssAsync,
  readEnvConfig,
  resolveMetroModule,
} from './transformer.js'

const sharedSelfPath = realpathSync(fileURLToPath(import.meta.url))

/**
 * Creates a package-bound Metro `transformerPath` worker (`transform` + `getCacheKey`).
 */
export function createMetroWorker(defaults = {}) {
  const envVar = defaults.envVar ?? NUC_RN_LITE_METRO_ENV
  const packageName = defaults.packageName ?? '@nucss/rn-lite'
  const target = defaults.target ?? 'rn-lite'
  const selfPaths = new Set([sharedSelfPath])
  if (typeof defaults.selfPath === 'string' && defaults.selfPath.length > 0) {
    try {
      selfPaths.add(realpathSync(defaults.selfPath))
    } catch {
      selfPaths.add(defaults.selfPath)
    }
  }

  let cachedUpstream

  function loadUpstreamMetroWorker(projectRoot, explicitPath) {
    const candidates = explicitPath
      ? [explicitPath]
      : ['@expo/metro-config/build/transform-worker/transform-worker', 'metro-transform-worker']

    for (const candidate of candidates) {
      if (cachedUpstream?.path === candidate) return cachedUpstream.mod
      try {
        const hit = resolveMetroModule(projectRoot, candidate)
        if (!hit) continue
        const resolved = realpathSync(hit.resolved)
        if (selfPaths.has(resolved)) continue
        if (cachedUpstream?.path === resolved) return cachedUpstream.mod
        const loaded = hit.req(resolved)
        if (typeof loaded.transform === 'function') {
          cachedUpstream = { path: resolved, mod: loaded }
          return loaded
        }
      } catch {
        // Try next candidate
      }
    }

    throw new Error(
      `[${packageName}] Could not load an upstream Metro transform worker (tried: ${candidates.join(', ')}).`,
    )
  }

  async function transform(config, projectRoot, filename, data, options) {
    const envCfg = readEnvConfig(envVar)
    const effectiveRoot = projectRoot ?? envCfg?.projectRoot ?? process.cwd()
    const upstream = loadUpstreamMetroWorker(effectiveRoot, envCfg?.upstreamMetroWorkerPath)

    if (options?.type === 'asset' || !filename.endsWith('.css')) {
      return upstream.transform(config, projectRoot, filename, data, options)
    }

    const cssSource = Buffer.isBuffer(data) ? data.toString('utf8') : String(data)

    if (options?.platform === 'web') {
      const { css, tailwindRan } = await preprocessWebCssAsync({
        file: filename,
        css: cssSource,
        projectRoot: effectiveRoot,
        tailwind: envCfg?.tailwind,
        tailwindModulePath: envCfg?.tailwindModulePath,
        checkTailwindVersions: envCfg?.checkTailwindVersions,
      })
      const result = await upstream.transform(
        config,
        projectRoot,
        filename,
        Buffer.from(css, 'utf8'),
        options,
      )
      if (tailwindRan && result?.output?.[0]?.data?.css) {
        result.output[0].data.css.skipCache = true
      }
      return result
    }

    const jsCode = await compileNativeCssModuleAsync({
      file: filename,
      css: cssSource,
      projectRoot: effectiveRoot,
      dev: options?.dev,
      platform: options?.platform,
      envCfg,
      packageName,
      target,
    })

    // Pass a `.js` suffix so upstream CSS branches (e.g. Expo's native CSS stubbing) route the
    // compiled module through the standard JS/Babel transform worker.
    const result = await upstream.transform(
      config,
      projectRoot,
      `${filename}.js`,
      Buffer.from(jsCode, 'utf8'),
      options,
    )
    if (
      !envCfg?.sheetFile &&
      !envCfg?.cacheFile &&
      result?.output?.[0]?.data &&
      typeof result.output[0].data === 'object'
    ) {
      result.output[0].data.__nucssNoCache = true
    }
    return result
  }

  function getCacheKey(config) {
    const envCfg = readEnvConfig(envVar)
    let upstreamKey = ''
    const effectiveRoot = envCfg?.projectRoot ?? process.cwd()
    try {
      const upstream = loadUpstreamMetroWorker(effectiveRoot, envCfg?.upstreamMetroWorkerPath)
      upstreamKey = upstream.getCacheKey?.(config) ?? ''
    } catch {
      upstreamKey = ''
    }
    return createHash('sha256')
      .update([getNucssCacheKeySegment(envCfg, { packageName, target }), upstreamKey].join(':'))
      .digest('hex')
  }

  return { transform, getCacheKey }
}

const defaultWorker = createMetroWorker()

/** Metro `transformerPath` entrypoint. */
export const transform = defaultWorker.transform

/** Metro `transformerPath` cache key entrypoint. */
export const getCacheKey = defaultWorker.getCacheKey
