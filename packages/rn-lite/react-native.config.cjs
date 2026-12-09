module.exports = {
  dependency: {
    platforms: {
      ios: {},
      android: {
        sourceDir: './android',
        packageImportPath: 'import com.nucss.rnlite.NucRnLitePackage;',
        packageInstance: 'new NucRnLitePackage()',
      },
    },
  },
};
