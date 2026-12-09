// Internal Metro redirect target for React Native's private interface.
//
// Under Metro, `withNucss()` redirects imports of THIS module directly to the single private
// interface file of the installed React Native version (`react-native/react-private-interface`
// on 0.88+, or `react-native/Libraries/ReactPrivate/ReactNativePrivateInterface` on 0.82–0.87),
// leaving `privateInterface.ts` untouched so public helpers exported from `src/index.ts`
// continue to work under Metro.
export {}
