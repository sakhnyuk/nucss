module.exports = {
  dependency: {
    platforms: {
      ios: {},
      android: {
        sourceDir: './android',
        packageImportPath: 'import com.nucss.rn.NucRnPackage;',
        packageInstance: 'new NucRnPackage()',
      },
    },
  },
};
