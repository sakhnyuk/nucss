// Expo Config Plugin for `@nucss/rn-lite` (Expo Development Builds with React Native 0.82+).
// Pure ESM JavaScript (zero TS syntax) so stock Node.js >=22.18 can load it directly from
// `node_modules/@nucss/rn-lite/` via either `require()` or `import()`.
import { existsSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join } from 'node:path'

export const DEFAULT_IOS_DEPLOYMENT_TARGET = '15.1'
export const DEFAULT_ANDROID_MIN_SDK_VERSION = 24
/** The Android ABIs `@nucss/rn-lite` ships native code for. */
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

/**
 * Validates and normalizes `withNucssRnLite` plugin options.
 * Throws a `TypeError` for malformed option values.
 */
export function validateNucssRnLiteOptions(options) {
  if (options === undefined || options === null) {
    return {
      tailwind: undefined,
      cssInput: undefined,
      iosDeploymentTarget: DEFAULT_IOS_DEPLOYMENT_TARGET,
      androidMinSdkVersion: DEFAULT_ANDROID_MIN_SDK_VERSION,
      silent: false,
      warn: undefined,
    }
  }
  if (typeof options !== 'object' || Array.isArray(options)) {
    throw new TypeError('[@nucss/rn-lite] Config plugin options must be a plain object.')
  }

  const {
    tailwind,
    cssInput,
    iosDeploymentTarget = DEFAULT_IOS_DEPLOYMENT_TARGET,
    androidMinSdkVersion = DEFAULT_ANDROID_MIN_SDK_VERSION,
    silent = false,
    warn,
  } = options

  if (tailwind !== undefined && typeof tailwind !== 'boolean') {
    throw new TypeError('[@nucss/rn-lite] Option "tailwind" must be a boolean.')
  }
  if (cssInput !== undefined && (typeof cssInput !== 'string' || cssInput.trim().length === 0)) {
    throw new TypeError('[@nucss/rn-lite] Option "cssInput" must be a non-empty string path.')
  }
  if (typeof iosDeploymentTarget !== 'string' || parseVersionTuple(iosDeploymentTarget) === undefined) {
    throw new TypeError(
      `[@nucss/rn-lite] Option "iosDeploymentTarget" must be a version string like "15.1" (got ${JSON.stringify(iosDeploymentTarget)}).`,
    )
  }
  if (
    typeof androidMinSdkVersion !== 'number' ||
    !Number.isInteger(androidMinSdkVersion) ||
    androidMinSdkVersion <= 0
  ) {
    throw new TypeError(
      `[@nucss/rn-lite] Option "androidMinSdkVersion" must be a positive integer (got ${JSON.stringify(androidMinSdkVersion)}).`,
    )
  }
  if (typeof silent !== 'boolean') {
    throw new TypeError('[@nucss/rn-lite] Option "silent" must be a boolean.')
  }
  if (warn !== undefined && typeof warn !== 'function') {
    throw new TypeError('[@nucss/rn-lite] Option "warn" must be a function.')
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

/**
 * Validates an Expo config for `@nucss/rn-lite` without mutating `config` or rewriting
 * `metro.config.*` / `babel.config.*`.
 *
 * - Rejects `newArchEnabled: false` (top-level, `ios`, or `android`).
 * - Warns on iOS deploymentTarget below 15.1, Android minSdkVersion below 24, missing or
 *   unwrapped `metro.config.*`, missing or unconfigured Babel config (`babel.config.*` /
 *   `.babelrc*`), and missing `@nucss/tailwind` when `tailwind: true` and `projectRoot` is present.
 */
export function validateNucssRnLiteConfig(config, options) {
  if (!config || typeof config !== 'object') {
    throw new TypeError('[@nucss/rn-lite] Expo config must be an object.')
  }
  const opts = validateNucssRnLiteOptions(options)

  if (
    config.newArchEnabled === false ||
    config.ios?.newArchEnabled === false ||
    config.android?.newArchEnabled === false
  ) {
    throw new Error(
      '[@nucss/rn-lite] @nucss/rn-lite requires React Native New Architecture (Fabric). ' +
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

  const minIosTuple = parseVersionTuple(opts.iosDeploymentTarget)
  const buildProps = findBuildPropertiesOptions(config)

  const iosCandidates = [config.ios?.deploymentTarget, buildProps?.ios?.deploymentTarget]
  for (const rawTarget of iosCandidates) {
    if (typeof rawTarget === 'string' && rawTarget.trim().length > 0) {
      const parsed = parseVersionTuple(rawTarget)
      if (parsed !== undefined && compareVersions(parsed, minIosTuple) < 0) {
        emitWarning(
          'ios',
          'nucss-rn-lite-ios-deployment-target',
          `[@nucss/rn-lite] iOS deploymentTarget "${rawTarget}" is lower than the required ${opts.iosDeploymentTarget}. ` +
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
        'nucss-rn-lite-android-min-sdk',
        `[@nucss/rn-lite] Android minSdkVersion ${rawSdk} is lower than the required ${opts.androidMinSdkVersion}. ` +
          `Raise android.minSdkVersion to ${opts.androidMinSdkVersion} or higher (e.g. via expo-build-properties).`,
      )
      break
    }
  }

  if (projectRoot !== undefined && !opts.silent) {
    const cssInputHint = opts.cssInput ?? './src/global.css'
    const metroFile = findFirstExisting(projectRoot, [
      'metro.config.js',
      'metro.config.cjs',
      'metro.config.mjs',
    ])
    if (metroFile === undefined) {
      emitWarning(
        'general',
        'nucss-rn-lite-metro',
        `[@nucss/rn-lite] No metro.config.{js,cjs,mjs} found in ${projectRoot}. ` +
          `Create metro.config.js wrapping \`getDefaultConfig(__dirname)\` from \`expo/metro-config\` with ` +
          `\`withNucss(config, { input: '${cssInputHint}' })\` or CSS imports will not be compiled.`,
      )
    } else {
      const metroSrc = readFileSync(metroFile, 'utf8')
      if (!metroSrc.includes('withNucss')) {
        emitWarning(
          'general',
          'nucss-rn-lite-metro',
          `[@nucss/rn-lite] ${metroFile} does not wrap Metro with \`withNucss\`. ` +
            `Wrap your Metro config with \`const { withNucss } = require('@nucss/rn-lite/metro'); module.exports = withNucss(config, { input: '${cssInputHint}' });\`.`,
        )
      }
    }

    const babelFile = findFirstExisting(projectRoot, [
      'babel.config.js',
      'babel.config.cjs',
      'babel.config.mjs',
      'babel.config.json',
      '.babelrc',
      '.babelrc.json',
    ])
    if (babelFile === undefined) {
      emitWarning(
        'general',
        'nucss-rn-lite-babel',
        `[@nucss/rn-lite] No Babel config (babel.config.{js,cjs,mjs,json} or .babelrc{,.json}) found in ${projectRoot}. ` +
          `Configure \`['babel-preset-expo', { jsxImportSource: '@nucss/rn-lite' }]\` so \`className\` and CSS props work on JSX elements.`,
      )
    } else {
      const babelSrc = readFileSync(babelFile, 'utf8')
      if (!babelSrc.includes('@nucss/rn-lite')) {
        emitWarning(
          'general',
          'nucss-rn-lite-babel',
          `[@nucss/rn-lite] ${babelFile} does not configure \`@nucss/rn-lite\` as the JSX import source. ` +
            `In Expo set \`['babel-preset-expo', { jsxImportSource: '@nucss/rn-lite' }]\`; ` +
            `in bare React Native 0.88+ set \`['module:@react-native/babel-preset', { useTransformReactJSXExperimental: true }]\` ` +
            `with \`['@babel/plugin-transform-react-jsx', { runtime: 'automatic', importSource: '@nucss/rn-lite' }]\`.`,
        )
      }
    }

    if (opts.tailwind === true && !canResolveFrom(projectRoot, '@nucss/tailwind/metro')) {
      emitWarning(
        'general',
        'nucss-rn-lite-tailwind',
        '[@nucss/rn-lite] Option `tailwind: true` is enabled, but `@nucss/tailwind` is not installed. ' +
          'Install `@nucss/tailwind` and `tailwindcss@4.3.5` in this app.',
      )
    }
  }

  return config
}

/**
 * `reactNativeArchitectures` of `android/gradle.properties` (Expo's parsed form: `{ type, key, value }` entries) cut
 * to the ABIs `@nucss/rn-lite` ships: an APK with a 32-bit ABI would install on a 32-bit device and fail there when
 * it loads the library. Returns the new entries, the ABIs kept and those left out; throws when none of the listed ABIs is
 * supported. Without the property, React Native builds every ABI, so it is added.
 */
export function sixtyFourBitArchitectures(properties) {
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
  const kept = [...new Set(requested.filter((abi) => SUPPORTED_ANDROID_ABIS.includes(abi)))]
  const dropped = [...new Set(requested.filter((abi) => !SUPPORTED_ANDROID_ABIS.includes(abi)))]
  if (kept.length === 0) {
    throw new Error(
      `[@nucss/rn-lite] None of the Android ABIs in reactNativeArchitectures (${requested.join(', ')}) is supported: ` +
        `@nucss/rn-lite ships ${SUPPORTED_ANDROID_ABIS.join(' and ')}.`,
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

function tryLoadConfigPlugins(projectRoot) {
  const bases = projectRoot ? [join(projectRoot, 'noop.js'), import.meta.url] : [import.meta.url]
  for (const base of bases) {
    const req = createRequire(base)
    // Prefer `expo/config-plugins` (works under pnpm / isolated linkers where `@expo/config-plugins`
    // is a transitive dependency of `expo`), then direct `@expo/config-plugins`, then resolving
    // `@expo/config-plugins` from `expo`'s own package directory.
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
 * Expo Config Plugin for `@nucss/rn-lite`.
 *
 * Autolinking (`NucssRnLite.podspec` and `react-native.config.cjs`) handles iOS and Android
 * native wiring automatically — no edits to `AppDelegate.swift`, `MainApplication.kt`, or
 * `index.js` are needed.
 */
export function withNucssRnLite(config, options) {
  const validated = validateNucssRnLiteConfig(config, options)
  const opts = validateNucssRnLiteOptions(options)
  const projectRoot =
    typeof validated._internal?.projectRoot === 'string' ? validated._internal.projectRoot : undefined
  const plugins = tryLoadConfigPlugins(projectRoot)
  if (plugins === undefined) {
    if (projectRoot && !opts.silent) {
      const message =
        '[@nucss/rn-lite] Could not load `expo/config-plugins` or `@expo/config-plugins`, so ' +
        '`reactNativeArchitectures` in `android/gradle.properties` was not restricted to ' +
        `${SUPPORTED_ANDROID_ABIS.join(',')}.`
      if (opts.warn) opts.warn(message)
      else console.warn(message)
    }
    return validated
  }
  return plugins.withGradleProperties(validated, (modConfig) => {
    const { properties, kept, dropped } = sixtyFourBitArchitectures(modConfig.modResults)
    if (dropped.length > 0 && !opts.silent) {
      const message =
        `[@nucss/rn-lite] reactNativeArchitectures in android/gradle.properties is set to ${kept.join(',')}: ` +
        `@nucss/rn-lite has no native code for ${dropped.join(', ')}.`
      if (opts.warn) opts.warn(message)
      else if (typeof plugins.WarningAggregator?.addWarningAndroid === 'function') {
        plugins.WarningAggregator.addWarningAndroid('nucss-rn-lite-abis', message)
      } else console.warn(message)
    }
    modConfig.modResults = properties
    return modConfig
  })
}

export default withNucssRnLite
