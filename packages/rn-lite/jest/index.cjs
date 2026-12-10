// Jest support for apps that use `@nucss/rn-lite` (CommonJS, so Jest loads it without a transform).
//
//   // jest.config.js
//   const { nucssJest } = require('@nucss/rn-lite/jest')
//   module.exports = { preset: 'jest-expo', moduleNameMapper: { ...nucssJest.moduleNameMapper } }
//
// Tests run in Node, without Fabric and without the stylesheet engine, so nothing a test renders is styled:
// - the JSX runtime (`jsxImportSource: '@nucss/rn-lite'`) is React's own, and `className` reaches the
//   component as a plain prop;
// - `@nucss/rn-lite` is `mock.cjs`: the public API, keeping its state in memory (`documentElement.classList`,
//   root custom properties) and drawing nothing;
// - the compiled stylesheet module and the bootstrap are empty.
const path = require('node:path')

const mock = path.join(__dirname, 'mock.cjs')
const empty = path.join(__dirname, 'empty.cjs')

const nucssJest = {
  moduleNameMapper: {
    '^@nucss/rn-lite/jsx-runtime$': require.resolve('react/jsx-runtime', { paths: [process.cwd(), __dirname] }),
    '^@nucss/rn-lite/jsx-dev-runtime$': require.resolve('react/jsx-dev-runtime', { paths: [process.cwd(), __dirname] }),
    '^@nucss/rn-lite/(bootstrap|sheet)$': mock,
    '^@nucss/rn-lite$': mock,
  },
  /** For a `moduleNameMapper` entry of the app's global stylesheet: `'\\.css$': nucssJest.emptyModule`. */
  emptyModule: empty,
  mockModule: mock,
}

module.exports = { nucssJest }
