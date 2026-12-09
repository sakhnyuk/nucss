const path = require('path');
const { getDefaultConfig, mergeConfig } = require('@react-native/metro-config');
const { withNucss } = require('@nucss/rn-lite/metro');

const projectRoot = __dirname;
const rnLiteRoot = path.resolve(projectRoot, '../../packages/rn-lite');
const tailwindRoot = path.resolve(projectRoot, '../../packages/tailwind');

const baseConfig = mergeConfig(getDefaultConfig(projectRoot), {
  watchFolders: [rnLiteRoot, tailwindRoot],
  resolver: {
    nodeModulesPaths: [path.resolve(projectRoot, 'node_modules')],
  },
});

module.exports = withNucss(baseConfig, {
  input: './src/global.css',
});
