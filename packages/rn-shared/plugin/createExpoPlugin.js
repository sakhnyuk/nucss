// Shared Expo Config Plugin factory for `@nucss/rn-lite` and `@nucss/rn`.
// Pure ESM JavaScript (zero TS syntax) so stock Node.js >=22.18 can load it directly from
// `node_modules/@nucss/rn-shared/` via either `require()` or `import()`.
import { existsSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join } from 'node:path'

export const DEFAULT_ANDROID_MIN_SDK_VERSION = 24
/** The Android ABIs `@nucss/rn-lite` and `@nucss/rn` ship native code for. */
export const SUPPORTED_ANDROID_ABIS = Object.freeze(['arm64-v8a', 'x86_64'])

const VERSION_RE = /^(\d+)(?:\.(\d+))?(?:\.(\d+))?$/

function parseVersionTuple(value) {
  const match = VERSION_RE.exec(value.trim())
  if (match === null) return undefined
  return [
    Number.parseInt(match[1], 10),
    match[2] !== undefined ? Number.parseInt(match[2], 10) : 0,
    match[3] !== undefined ? Number.parseInt(match[3], 10) : 0,
  ]
}

function compareVersions(a, b) {
  for (let i = 0; i < 3; i++) {
    if (a[i] !== b[i]) return a[i] - b[i]
  }
  return 0
}

function tryLoadWarningAggregator(projectRoot) {
  try {
    const base = projectRoot ? join(projectRoot, 'noop.js') : import.meta.url
    const req = createRequire(base)
    const mod = req('@expo/config-plugins')
    const agg = mod?.WarningAggregator
    if (agg && typeof agg.addWarningIOS === 'function' && typeof agg.addWarningAndroid === 'function') {
      return agg
    }
  } catch {
    // `@expo/config-plugins` is optional; fall back to `warn` / `console.warn`.
  }
  return undefined
}

function findBuildPropertiesOptions(config) {
  const plugins = config?.plugins
  if (!Array.isArray(plugins)) return undefined
  for (const entry of plugins) {
    if (Array.isArray(entry) && entry[0] === 'expo-build-properties' && entry[1] && typeof entry[1] === 'object') {
      return entry[1]
    }
  }
  return undefined
}

function findFirstExisting(projectRoot, candidates) {
  for (const name of candidates) {
    const full = join(projectRoot, name)
    if (existsSync(full)) return full
  }
  return undefined
}

function canResolveFrom(projectRoot, specifier) {
  try {
    createRequire(join(projectRoot, 'noop.js')).resolve(specifier)
    return true
  } catch {
    return false
  }
}

function tryLoadConfigPlugins(projectRoot) {
  const bases = projectRoot ? [join(projectRoot, 'noop.js'), import.meta.url] : [import.meta.url]
  for (const base of bases) {
    const req = createRequire(base)
    for (const specifier of ['expo/config-plugins', '@expo/config-plugins']) {
      try {
        const mod = req(specifier)
        if (typeof mod?.withGradleProperties === 'function') return mod
      } catch {
        // Try next candidate
      }
    }
    try {
      const expoPkg = req.resolve('expo/package.json')
      const mod = createRequire(expoPkg)('@expo/config-plugins')
      if (typeof mod?.withGradleProperties === 'function') return mod
    } catch {
      // `expo` not visible from this base
    }
  }
  return undefined
}

/**
 * Creates a package-specific Expo Config Plugin (`withNucssRnLite` or `withNucssRn`).
 */
export function createNucssExpoPlugin(spec) {
  const packageName = spec.packageName
  const warningPrefix = spec.warningPrefix
  const defaultIosDeploymentTarget = spec.defaultIosDeploymentTarget
  const defaultAndroidMinSdkVersion = spec.defaultAndroidMinSdkVersion ?? DEFAULT_ANDROID_MIN_SDK_VERSION
  const supportedAndroidAbis = spec.supportedAndroidAbis ?? SUPPORTED_ANDROID_ABIS

  function validateOptions(options) {
    if (options === undefined || options === null) {
      return {
        tailwind: undefined,
        cssInput: undefined,
        iosDeploymentTarget: defaultIosDeploymentTarget,
        androidMinSdkVersion: defaultAndroidMinSdkVersion,
        silent: false,
        warn: undefined,
      }
    }
    if (typeof options !== 'object' || Array.isArray(options)) {
      throw new TypeError(`[${packageName}] Config plugin options must be a plain object.`)
    }

    const {
      tailwind,
      cssInput,
      iosDeploymentTarget = defaultIosDeploymentTarget,
      androidMinSdkVersion = defaultAndroidMinSdkVersion,
      silent = false,
      warn,
    } = options

    if (tailwind !== undefined && typeof tailwind !== 'boolean') {
      throw new TypeError(`[${packageName}] Option "tailwind" must be a boolean.`)
    }
    if (cssInput !== undefined && (typeof cssInput !== 'string' || cssInput.trim().length === 0)) {
      throw new TypeError(`[${packageName}] Option "cssInput" must be a non-empty string path.`)
    }
    if (typeof iosDeploymentTarget !== 'string' || parseVersionTuple(iosDeploymentTarget) === undefined) {
      throw new TypeError(
        `[${packageName}] Option "iosDeploymentTarget" must be a version string like "${defaultIosDeploymentTarget}" (got ${JSON.stringify(iosDeploymentTarget)}).`,
      )
    }
    if (
      typeof androidMinSdkVersion !== 'number' ||
      !Number.isInteger(androidMinSdkVersion) ||
      androidMinSdkVersion <= 0
    ) {
      throw new TypeError(
        `[${packageName}] Option "androidMinSdkVersion" must be a positive integer (got ${JSON.stringify(androidMinSdkVersion)}).`,
      )
    }
    if (typeof silent !== 'boolean') {
      throw new TypeError(`[${packageName}] Option "silent" must be a boolean.`)
    }
    if (warn !== undefined && typeof warn !== 'function') {
      throw new TypeError(`[${packageName}] Option "warn" must be a function.`)
    }

    return {
      tailwind,
      cssInput: cssInput?.trim(),
      iosDeploymentTarget: iosDeploymentTarget.trim(),
      androidMinSdkVersion,
      silent,
      warn,
    }
  }

  function validateConfig(config, options) {
    if (!config || typeof config !== 'object') {
      throw new TypeError(`[${packageName}] Expo config must be an object.`)
    }
    const opts = validateOptions(options)

    if (
      config.newArchEnabled === false ||
      config.ios?.newArchEnabled === false ||
      config.android?.newArchEnabled === false
    ) {
      throw new Error(
        `[${packageName}] ${packageName} requires React Native >=0.86.3 <0.89.0 with New Architecture (Fabric). ` +
          'Remove `newArchEnabled: false` or set `newArchEnabled: true` in app.json / app.config.js.',
      )
    }

    const projectRoot =
      typeof config._internal?.projectRoot === 'string' && config._internal.projectRoot.length > 0
        ? config._internal.projectRoot
        : undefined
    const warningAggregator = opts.warn ? undefined : tryLoadWarningAggregator(projectRoot)

    const emitWarning = (platform, property, message) => {
      if (opts.silent) return
      if (opts.warn) {
        opts.warn(message)
        return
      }
      if (warningAggregator) {
        if (platform === 'ios') {
          warningAggregator.addWarningIOS(property, message)
          return
        }
        if (platform === 'android') {
          warningAggregator.addWarningAndroid(property, message)
          return
        }
      }
      console.warn(message)
    }

    const requiredIosTuple = parseVersionTuple(defaultIosDeploymentTarget)
    const minIosTuple = parseVersionTuple(opts.iosDeploymentTarget)
    if (
      options?.iosDeploymentTarget !== undefined &&
      minIosTuple !== undefined &&
      requiredIosTuple !== undefined &&
      compareVersions(minIosTuple, requiredIosTuple) < 0
    ) {
      emitWarning(
        'ios',
        `${warningPrefix}-ios-deployment-target-option`,
        `[${packageName}] Plugin option iosDeploymentTarget "${opts.iosDeploymentTarget}" is lower than the required minimum ${defaultIosDeploymentTarget}. ` +
          `${packageName} requires iOS ${defaultIosDeploymentTarget} or higher.`,
      )
    }
    const buildProps = findBuildPropertiesOptions(config)

    const iosCandidates = [config.ios?.deploymentTarget, buildProps?.ios?.deploymentTarget]
    for (const rawTarget of iosCandidates) {
      if (typeof rawTarget === 'string' && rawTarget.trim().length > 0) {
        const parsed = parseVersionTuple(rawTarget)
        if (parsed !== undefined && compareVersions(parsed, minIosTuple) < 0) {
          emitWarning(
            'ios',
            `${warningPrefix}-ios-deployment-target`,
            `[${packageName}] iOS deploymentTarget "${rawTarget}" is lower than the required ${opts.iosDeploymentTarget}. ` +
              `Raise ios.deploymentTarget to "${opts.iosDeploymentTarget}" or higher (e.g. via expo-build-properties).`,
          )
          break
        }
      }
    }

    const androidCandidates = [config.android?.minSdkVersion, buildProps?.android?.minSdkVersion]
    for (const rawSdk of androidCandidates) {
      if (typeof rawSdk === 'number' && Number.isFinite(rawSdk) && rawSdk < opts.androidMinSdkVersion) {
        emitWarning(
          'android',
          `${warningPrefix}-android-min-sdk`,
          `[${packageName}] Android minSdkVersion ${rawSdk} is lower than the required ${opts.androidMinSdkVersion}. ` +
            `Raise android.minSdkVersion to ${opts.androidMinSdkVersion} or higher (e.g. via expo-build-properties).`,
        )
        break
      }
    }

    if (projectRoot !== undefined && !opts.silent) {
      const withNucssSnippet = opts.cssInput
        ? `withNucss(config, { input: '${opts.cssInput}' })`
        : 'withNucss(config)'
      const metroFile = findFirstExisting(projectRoot, [
        'metro.config.js',
        'metro.config.cjs',
        'metro.config.mjs',
      ])
      if (metroFile === undefined) {
        emitWarning(
          'general',
          `${warningPrefix}-metro`,
          `[${packageName}] No metro.config.{js,cjs,mjs} found in ${projectRoot}. ` +
            `Create metro.config.js wrapping \`getDefaultConfig(__dirname)\` from \`expo/metro-config\` with ` +
            `\`${withNucssSnippet}\` or CSS imports will not be compiled.`,
        )
      } else {
        const metroSrc = readFileSync(metroFile, 'utf8')
        if (!metroSrc.includes('withNucss')) {
          emitWarning(
            'general',
            `${warningPrefix}-metro`,
            `[${packageName}] ${metroFile} does not wrap Metro with \`withNucss\`. ` +
              `Wrap your Metro config with \`const { withNucss } = require('${packageName}/metro'); module.exports = ${withNucssSnippet};\`.`,
          )
        }
      }

      if (opts.tailwind === true && !canResolveFrom(projectRoot, '@nucss/tailwind/metro')) {
        emitWarning(
          'general',
          `${warningPrefix}-tailwind`,
          `[${packageName}] Option \`tailwind: true\` is enabled, but \`@nucss/tailwind\` is not installed. ` +
            'Install `@nucss/tailwind` and `tailwindcss` in this app.',
        )
      }
    }

    return config
  }

  function sixtyFourBitArchitectures(properties) {
    const entries = Array.isArray(properties) ? properties : []
    // Gradle honors the last occurrence of a key in `gradle.properties`.
    let lastIndex = -1
    let count = 0
    for (let i = 0; i < entries.length; i++) {
      const e = entries[i]
      if (e && e.type === 'property' && e.key === 'reactNativeArchitectures') {
        lastIndex = i
        count += 1
      }
    }
    const requested =
      lastIndex === -1
        ? ['armeabi-v7a', 'arm64-v8a', 'x86', 'x86_64']
        : String(entries[lastIndex].value)
            .split(',')
            .map((abi) => abi.trim())
            .filter((abi) => abi.length > 0)
    const kept = [...new Set(requested.filter((abi) => supportedAndroidAbis.includes(abi)))]
    const dropped = [...new Set(requested.filter((abi) => !supportedAndroidAbis.includes(abi)))]
    if (kept.length === 0) {
      throw new Error(
        `[${packageName}] None of the Android ABIs in reactNativeArchitectures (${requested.join(', ')}) is supported: ` +
          `${packageName} ships ${supportedAndroidAbis.join(' and ')}.`,
      )
    }
    if (dropped.length === 0 && count === 1) return { properties: entries, kept, dropped }
    const entry = { type: 'property', key: 'reactNativeArchitectures', value: kept.join(',') }
    const next =
      lastIndex === -1
        ? [...entries, entry]
        : entries
            .filter((e, i) => !(e && e.type === 'property' && e.key === 'reactNativeArchitectures' && i !== lastIndex))
            .map((e) => (e && e.type === 'property' && e.key === 'reactNativeArchitectures' ? entry : e))
    return { properties: next, kept, dropped }
  }

  function withPlugin(config, options) {
    const validated = validateConfig(config, options)
    const opts = validateOptions(options)
    const projectRoot =
      typeof validated._internal?.projectRoot === 'string' ? validated._internal.projectRoot : undefined
    const plugins = tryLoadConfigPlugins(projectRoot)
    if (plugins === undefined) {
      if (projectRoot && !opts.silent) {
        const message =
          `[${packageName}] Could not load \`expo/config-plugins\` or \`@expo/config-plugins\`, so ` +
          '`reactNativeArchitectures` in `android/gradle.properties` was not restricted to ' +
          `${supportedAndroidAbis.join(',')}.`
        if (opts.warn) opts.warn(message)
        else console.warn(message)
      }
      return validated
    }
    return plugins.withGradleProperties(validated, (modConfig) => {
      const { properties, kept, dropped } = sixtyFourBitArchitectures(modConfig.modResults)
      if (dropped.length > 0 && !opts.silent) {
        const message =
          `[${packageName}] reactNativeArchitectures in android/gradle.properties is set to ${kept.join(',')}: ` +
          `${packageName} has no native code for ${dropped.join(', ')}.`
        if (opts.warn) opts.warn(message)
        else if (typeof plugins.WarningAggregator?.addWarningAndroid === 'function') {
          plugins.WarningAggregator.addWarningAndroid(`${warningPrefix}-abis`, message)
        } else console.warn(message)
      }
      modConfig.modResults = properties
      return modConfig
    })
  }

  return {
    DEFAULT_IOS_DEPLOYMENT_TARGET: defaultIosDeploymentTarget,
    DEFAULT_ANDROID_MIN_SDK_VERSION: defaultAndroidMinSdkVersion,
    SUPPORTED_ANDROID_ABIS: supportedAndroidAbis,
    sixtyFourBitArchitectures,
    validateOptions,
    validateConfig,
    withPlugin,
  }
}
