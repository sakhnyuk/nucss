// Early initialization module executed before `ReactFabric` (injected via Metro's
// `serializer.getModulesRunBeforeMainModule` and statically imported by `jsx-runtime`).
import {
  createBootstrap,
  rendererLoadedBeforeBootstrap,
  type BootstrapOptions,
  type NativeInstallableModule,
} from '@nucss/rn-shared/native/bootstrap'

declare const require: ((id: string) => unknown) | undefined

export { rendererLoadedBeforeBootstrap, type BootstrapOptions }

export const bootstrapRnLite = createBootstrap({
  packageName: '@nucss/rn-lite',
  moduleName: 'NucRnLite',
  bootstrappedSymbol: Symbol.for('nucss.rnLite.bootstrapped'),
  loadNativeModule() {
    if (typeof require !== 'function') return undefined
    const mod = require('../specs/NativeNucRnLite.ts') as
      | { default?: NativeInstallableModule; install?: () => boolean }
      | null
      | undefined
    return mod?.default ?? mod
  },
})

bootstrapRnLite()
