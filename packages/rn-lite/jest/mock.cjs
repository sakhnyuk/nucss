// `@nucss/rn-lite` under Jest (`@nucss/rn-lite/jest`): the public API with nothing drawn.
const { createNucssJestMock } = require('@nucss/rn-shared/jest/mock')

const no = () => false

module.exports = createNucssJestMock({
  packageName: '@nucss/rn-lite',
  extraExports: {
    bootstrapRnLite: no,
    installRnLiteRuntime: no,
  },
})
