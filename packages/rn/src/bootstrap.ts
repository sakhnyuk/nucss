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

export const bootstrapRn = createBootstrap({
  packageName: '@nucss/rn',
  moduleName: 'NucRn',
  bootstrappedSymbol: Symbol.for('nucss.rn.bootstrapped'),
  loadNativeModule() {
    if (typeof require !== 'function') return undefined
    const mod = require('../specs/NativeNucRn.ts') as
      | { default?: NativeInstallableModule; install?: () => boolean }
      | null
      | undefined
    return mod?.default ?? mod
  },
})

bootstrapRn()
