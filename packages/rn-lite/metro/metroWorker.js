// Metro `transformerPath` wrapper for `@nucss/rn-lite` (used automatically when wrapping
// `expo/metro-config` or any Metro config with a custom top-level `transformerPath`).
//
// Intercepts `.css` BEFORE upstream `@expo/metro-config/build/transform-worker/transform-worker`:
// - Native (`options.platform !== 'web'`): transforms non-foreign app `.css` files into imports
//   of the shared sheet module (compiled in DFS order by `serializer.js`) and hands them to the
//   upstream worker as `${filename}.js` so Expo's native CSS-stripping branch does not stub them.
// - Web (`options.platform === 'web'`): preprocesses Tailwind CSS 4 when enabled and forwards the
//   resulting standard CSS `Buffer` into Expo's native Web CSS / lightningcss / HMR pipeline.
// - Non-`.css` and asset files pass straight through to the upstream worker untouched.
//
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/` via
// Expo's `supervising-transform-worker` `require(transformerPath)`.
import { createHash } from 'node:crypto'
import { realpathSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import {
  compileNativeCssModuleAsync,
  getNucssCacheKeySegment,
  preprocessWebCssAsync,
  readEnvConfig,
  resolveMetroModule,
} from './transformer.js'

const selfPath = realpathSync(fileURLToPath(import.meta.url))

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
      if (resolved === selfPath) continue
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
    `[@nucss/rn-lite] Could not load an upstream Metro transform worker (tried: ${candidates.join(', ')}).`,
  )
}

/** Metro `transformerPath` entrypoint. */
export async function transform(config, projectRoot, filename, data, options) {
  const envCfg = readEnvConfig()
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
    envCfg,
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
  // Direct native CSS compiles (no shared sheetFile, e.g. standalone worker invocations outside
  // `withNucss()`) depend on scanned `.tsx` sources and `@import`ed CSS files, not just `.css` bytes.
  // Mark such outputs so `withNucss()`'s cacheStore wrapper skips persisting stale bytes; normal
  // forwarder modules (`import ".../global.sheet.js";`) are deterministic and safe to cache.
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

/** Metro `transformerPath` cache key entrypoint. */
export function getCacheKey(config) {
  const envCfg = readEnvConfig()
  let upstreamKey = ''
  const effectiveRoot = envCfg?.projectRoot ?? process.cwd()
  try {
    const upstream = loadUpstreamMetroWorker(effectiveRoot, envCfg?.upstreamMetroWorkerPath)
    upstreamKey = upstream.getCacheKey?.(config) ?? ''
  } catch {
    upstreamKey = ''
  }
  return createHash('sha256')
    .update([getNucssCacheKeySegment(envCfg), upstreamKey].join(':'))
    .digest('hex')
}
