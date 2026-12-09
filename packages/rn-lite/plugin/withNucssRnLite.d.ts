export interface ExpoBuildPropertiesPluginOptions {
  ios?: {
    deploymentTarget?: string
    [key: string]: unknown
  }
  android?: {
    minSdkVersion?: number
    [key: string]: unknown
  }
  [key: string]: unknown
}

export interface ExpoConfigLike {
  name?: string
  slug?: string
  newArchEnabled?: boolean
  ios?: {
    newArchEnabled?: boolean
    deploymentTarget?: string
    [key: string]: unknown
  }
  android?: {
    newArchEnabled?: boolean
    minSdkVersion?: number
    [key: string]: unknown
  }
  plugins?: Array<string | [string, unknown]>
  _internal?: {
    projectRoot?: string
    [key: string]: unknown
  }
  [key: string]: unknown
}

/**
 * Options for the `@nucss/rn-lite` Expo Config Plugin.
 *
 * These options configure prebuild validation and setup diagnostics only — the plugin does not
 * rewrite `metro.config.js` or `babel.config.js`.
 */
export interface WithNucssRnLiteOptions {
  /** When `true`, validates during prebuild that `@nucss/tailwind` is installed in the project (does not edit Metro config). */
  tailwind?: boolean
  /** Relative path to the single global CSS entry used in prebuild Metro setup hints (e.g. `'./src/global.css'`; does not edit `metro.config.js`). */
  cssInput?: string
  /** Minimum iOS deployment target checked (default `'15.1'`). */
  iosDeploymentTarget?: string
  /** Minimum Android SDK version checked (default `24`). */
  androidMinSdkVersion?: number
  /** Suppress non-fatal setup warnings (default `false`). */
  silent?: boolean
  /** Custom warning sink (defaults to `@expo/config-plugins` WarningAggregator or `console.warn`). */
  warn?: (message: string) => void
}

export interface NormalizedWithNucssRnLiteOptions {
  tailwind: boolean | undefined
  cssInput: string | undefined
  iosDeploymentTarget: string
  androidMinSdkVersion: number
  silent: boolean
  warn: ((message: string) => void) | undefined
}

export declare const DEFAULT_IOS_DEPLOYMENT_TARGET: '15.1'
export declare const DEFAULT_ANDROID_MIN_SDK_VERSION: 24

export declare function validateNucssRnLiteOptions(
  options?: WithNucssRnLiteOptions,
): NormalizedWithNucssRnLiteOptions

export declare function validateNucssRnLiteConfig<T extends ExpoConfigLike>(
  config: T,
  options?: WithNucssRnLiteOptions,
): T

export declare function withNucssRnLite<T extends ExpoConfigLike>(
  config: T,
  options?: WithNucssRnLiteOptions,
): T

export default withNucssRnLite
