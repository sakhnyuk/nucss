import withNucssRn, {
  DEFAULT_ANDROID_MIN_SDK_VERSION,
  DEFAULT_IOS_DEPLOYMENT_TARGET,
  validateNucssRnConfig,
  validateNucssRnOptions,
} from './plugin/withNucssRn.js'

export {
  DEFAULT_ANDROID_MIN_SDK_VERSION,
  DEFAULT_IOS_DEPLOYMENT_TARGET,
  validateNucssRnConfig,
  validateNucssRnOptions,
  withNucssRn,
}
export default withNucssRn
export { withNucssRn as 'module.exports' }
