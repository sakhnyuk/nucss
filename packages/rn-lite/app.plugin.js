import withNucssRnLite, {
  DEFAULT_ANDROID_MIN_SDK_VERSION,
  DEFAULT_IOS_DEPLOYMENT_TARGET,
  validateNucssRnLiteConfig,
  validateNucssRnLiteOptions,
} from './plugin/withNucssRnLite.js'

export {
  DEFAULT_ANDROID_MIN_SDK_VERSION,
  DEFAULT_IOS_DEPLOYMENT_TARGET,
  validateNucssRnLiteConfig,
  validateNucssRnLiteOptions,
  withNucssRnLite,
}
export default withNucssRnLite
export { withNucssRnLite as 'module.exports' }
