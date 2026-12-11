import type {
  ExpoBuildPropertiesPluginOptions,
  ExpoConfigLike,
  GradlePropertiesEntry,
  NormalizedWithNucssExpoPluginOptions,
  WithNucssExpoPluginOptions,
} from '@nucss/rn-shared/plugin'

export type { ExpoBuildPropertiesPluginOptions, ExpoConfigLike, GradlePropertiesEntry }
export type WithNucssRnOptions = WithNucssExpoPluginOptions
export type NormalizedWithNucssRnOptions = NormalizedWithNucssExpoPluginOptions

export declare const DEFAULT_IOS_DEPLOYMENT_TARGET: '16.0'
export declare const DEFAULT_ANDROID_MIN_SDK_VERSION: 24
export declare const SUPPORTED_ANDROID_ABIS: readonly ['arm64-v8a', 'x86_64']

export declare function sixtyFourBitArchitectures(properties: readonly GradlePropertiesEntry[]): {
  properties: GradlePropertiesEntry[]
  kept: string[]
  dropped: string[]
}

export declare function validateNucssRnOptions(
  options?: WithNucssRnOptions,
): NormalizedWithNucssRnOptions

export declare function validateNucssRnConfig<T extends ExpoConfigLike>(
  config: T,
  options?: WithNucssRnOptions,
): T

export declare function withNucssRn<T extends ExpoConfigLike>(
  config: T,
  options?: WithNucssRnOptions,
): T

export default withNucssRn
