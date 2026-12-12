const path = require('path');
const { getDefaultConfig, mergeConfig } = require('@react-native/metro-config');

const projectRoot = __dirname;
const benchSharedRoot = path.resolve(projectRoot, '../rn-bench-shared');

module.exports = mergeConfig(getDefaultConfig(projectRoot), {
  watchFolders: [benchSharedRoot],
  resolver: {
    nodeModulesPaths: [path.resolve(projectRoot, 'node_modules')],
  },
});
