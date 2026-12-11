const fs = require('fs');
const path = require('path');
const { getDefaultConfig } = require('expo/metro-config');
const { withNucss } = require('@nucss/rn/metro');

const projectRoot = __dirname;
const config = getDefaultConfig(projectRoot);

// Watch workspace packages only when installed as symlinks (e.g. `npm install` without `--install-links`).
const rnLink = path.resolve(projectRoot, 'node_modules/@nucss/rn');
if (fs.existsSync(rnLink) && fs.lstatSync(rnLink).isSymbolicLink()) {
  config.watchFolders = [
    ...(config.watchFolders ?? []),
    path.resolve(projectRoot, '../../packages/rn'),
    path.resolve(projectRoot, '../../packages/rn-shared'),
    path.resolve(projectRoot, '../../packages/tailwind'),
  ];
}

module.exports = withNucss(config);
