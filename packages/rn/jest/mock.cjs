// `@nucss/rn` under Jest (`@nucss/rn/jest`): the public API with nothing drawn, including `CssView`.
const React = require('react')
const { createNucssJestMock } = require('@nucss/rn-shared/jest/mock')

const no = () => false

const CssView = React.forwardRef(function CssView({ children, ...props }, ref) {
  let Host = 'NucCssView'
  try {
    const rn = require('react-native')
    if (rn?.View != null) Host = rn.View
  } catch {
    // Fall back to intrinsic `NucCssView` when `react-native` is unavailable.
  }
  return React.createElement(Host, ref != null ? { ...props, ref } : props, children)
})
CssView.displayName = 'CssView'

module.exports = createNucssJestMock({
  packageName: '@nucss/rn',
  extraExports: {
    bootstrapRn: no,
    installRnRuntime: no,
    CssView,
  },
})
