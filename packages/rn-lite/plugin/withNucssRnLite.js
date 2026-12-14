// Expo Config Plugin for `@nucss/rn-lite` (Expo Development Builds with React Native >=0.86.3 <0.89.0).
// Pure ESM JavaScript (zero TS syntax) so stock Node.js >=22.18 can load it directly from
// `node_modules/@nucss/rn-lite/` via either `require()` or `import()`.
import { createNucssExpoPlugin } from '@nucss/rn-shared/plugin'

const plugin = createNucssExpoPlugin({
  packageName: '@nucss/rn-lite',
  warningPrefix: 'nucss-rn-lite',
  defaultIosDeploymentTarget: '15.1',
  defaultAndroidMinSdkVersion: 24,
})

export const DEFAULT_IOS_DEPLOYMENT_TARGET = plugin.DEFAULT_IOS_DEPLOYMENT_TARGET
export const DEFAULT_ANDROID_MIN_SDK_VERSION = plugin.DEFAULT_ANDROID_MIN_SDK_VERSION
export const SUPPORTED_ANDROID_ABIS = plugin.SUPPORTED_ANDROID_ABIS
export const sixtyFourBitArchitectures = plugin.sixtyFourBitArchitectures
export const validateNucssRnLiteOptions = plugin.validateOptions
export const validateNucssRnLiteConfig = plugin.validateConfig
export const withNucssRnLite = plugin.withPlugin

export default withNucssRnLite
