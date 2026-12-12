const path = require('path');
const { getDefaultConfig, mergeConfig } = require('@react-native/metro-config');
const { withNucss } = require('@nucss/rn-lite/metro');

const projectRoot = __dirname;
const benchSharedRoot = path.resolve(projectRoot, '../rn-bench-shared');
const rnLiteRoot = path.resolve(projectRoot, '../../packages/rn-lite');
const rnSharedRoot = path.resolve(projectRoot, '../../packages/rn-shared');
const tailwindRoot = path.resolve(projectRoot, '../../packages/tailwind');

const baseConfig = mergeConfig(getDefaultConfig(projectRoot), {
  watchFolders: [benchSharedRoot, rnLiteRoot, rnSharedRoot, tailwindRoot],
  resolver: {
    nodeModulesPaths: [path.resolve(projectRoot, 'node_modules')],
  },
});

module.exports = withNucss(baseConfig);
