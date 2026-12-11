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

export interface WithNucssExpoPluginOptions {
  tailwind?: boolean
  cssInput?: string
  iosDeploymentTarget?: string
  androidMinSdkVersion?: number
  silent?: boolean
  warn?: (message: string) => void
}

export interface NormalizedWithNucssExpoPluginOptions {
  tailwind: boolean | undefined
  cssInput: string | undefined
  iosDeploymentTarget: string
  androidMinSdkVersion: number
  silent: boolean
  warn: ((message: string) => void) | undefined
}

export type GradlePropertiesEntry =
  | { type: 'property'; key: string; value: string }
  | { type: 'comment'; value: string }
  | { type: 'empty' }

export interface CreateNucssExpoPluginSpec<IosTarget extends string = string> {
  packageName: string
  warningPrefix: string
  defaultIosDeploymentTarget: IosTarget
  defaultAndroidMinSdkVersion?: number
  supportedAndroidAbis?: readonly string[]
}

export declare const DEFAULT_ANDROID_MIN_SDK_VERSION: 24
export declare const SUPPORTED_ANDROID_ABIS: readonly ['arm64-v8a', 'x86_64']

export declare function createNucssExpoPlugin<IosTarget extends string>(
  spec: CreateNucssExpoPluginSpec<IosTarget>,
): {
  DEFAULT_IOS_DEPLOYMENT_TARGET: IosTarget
  DEFAULT_ANDROID_MIN_SDK_VERSION: 24
  SUPPORTED_ANDROID_ABIS: readonly ['arm64-v8a', 'x86_64']
  sixtyFourBitArchitectures: (properties: readonly GradlePropertiesEntry[]) => {
    properties: GradlePropertiesEntry[]
    kept: string[]
    dropped: string[]
  }
  validateOptions: (options?: WithNucssExpoPluginOptions) => NormalizedWithNucssExpoPluginOptions
  validateConfig: <T extends ExpoConfigLike>(config: T, options?: WithNucssExpoPluginOptions) => T
  withPlugin: <T extends ExpoConfigLike>(config: T, options?: WithNucssExpoPluginOptions) => T
}
