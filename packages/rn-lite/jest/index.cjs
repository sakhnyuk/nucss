// Jest support for apps that use `@nucss/rn-lite` (CommonJS, so Jest loads it without a transform).
const path = require('node:path')
const { createNucssJest } = require('@nucss/rn-shared/jest')

const nucssJest = createNucssJest({
  packageName: '@nucss/rn-lite',
  mockModule: path.join(__dirname, 'mock.cjs'),
  emptyModule: path.join(__dirname, 'empty.cjs'),
})

module.exports = { nucssJest }
