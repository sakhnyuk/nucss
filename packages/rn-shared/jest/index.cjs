// Shared Jest moduleNameMapper factory for `@nucss/rn-lite` and `@nucss/rn` (CommonJS).
const path = require('node:path')

function escapeRegExp(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

function createNucssJest({ packageName, mockModule, emptyModule }) {
  const escaped = escapeRegExp(packageName)
  const empty = emptyModule || path.join(__dirname, 'empty.cjs')
  return {
    moduleNameMapper: {
      [`^${escaped}/jsx-runtime$`]: require.resolve('react/jsx-runtime', {
        paths: [process.cwd(), __dirname],
      }),
      [`^${escaped}/jsx-dev-runtime$`]: require.resolve('react/jsx-dev-runtime', {
        paths: [process.cwd(), __dirname],
      }),
      [`^${escaped}/(bootstrap|sheet)$`]: mockModule,
      [`^${escaped}$`]: mockModule,
    },
    emptyModule: empty,
    mockModule,
  }
}

module.exports = { createNucssJest }
