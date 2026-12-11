// Metro configuration wrapper (`withNucss`) for `@nucss/rn` (TargetProfile::RnFull, mode 4).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
  bootstrapInsertIndex,
  closeGlobalCssWatchers,
  collectOrderedCssFiles,
  compileCss,
  compileGlobalCss as sharedCompileGlobalCss,
  compileGlobalCssAsync as sharedCompileGlobalCssAsync,
  compileRnFull,
  compileStylesheets as sharedCompileStylesheets,
  compileStylesheetsAsync as sharedCompileStylesheetsAsync,
  createGlobalCssWatcher as sharedCreateGlobalCssWatcher,
  createNucssSerializer as sharedCreateNucssSerializer,
  createWithNucss,
  formatDiagnostics,
  generatePlaceholderSheetModuleCode as sharedGeneratePlaceholderSheetModuleCode,
  generateSheetModuleCode as sharedGenerateSheetModuleCode,
  getActiveGlobalCssWatcher,
  NUC_RN_METRO_ENV,
  replaceSheetPayloadInCode,
  resolveRnPrivateInterfacePath as sharedResolveRnPrivateInterfacePath,
  SHEET_PLACEHOLDER,
  shutdownTailwindWorker,
  stylesheetFiles,
} from '@nucss/rn-shared/metro'

const thisDir = dirname(fileURLToPath(import.meta.url))
const packageRoot = resolve(thisDir, '..')

/**
 * Wraps a React Native / Expo Metro configuration for `@nucss/rn` (`TargetProfile::RnFull`, mode 4).
 */
export const withNucss = createWithNucss({
  packageName: '@nucss/rn',
  target: 'rn-full',
  envVar: NUC_RN_METRO_ENV,
  packageRoot,
  bootstrapModulePath: resolve(packageRoot, 'src/bootstrap.ts'),
  nativeJsxRuntimePath: resolve(packageRoot, 'jsx-runtime.ts'),
  nativeJsxDevRuntimePath: resolve(packageRoot, 'jsx-dev-runtime.ts'),
  webJsxRuntimePath: resolve(packageRoot, 'web/jsx-runtime.js'),
  webJsxDevRuntimePath: resolve(packageRoot, 'web/jsx-dev-runtime.js'),
  transformerModulePath: resolve(thisDir, 'transformer.js'),
  metroWorkerModulePath: resolve(thisDir, 'metroWorker.js'),
})

export function resolveRnPrivateInterfacePath(projectRoot) {
  return sharedResolveRnPrivateInterfacePath(projectRoot, '@nucss/rn')
}

export function generateSheetModuleCode(base64, order = 0) {
  return sharedGenerateSheetModuleCode(base64, order, '@nucss/rn')
}

export function generatePlaceholderSheetModuleCode() {
  return sharedGeneratePlaceholderSheetModuleCode('@nucss/rn')
}

export function compileStylesheets(options) {
  return sharedCompileStylesheets({
    packageName: '@nucss/rn',
    target: 'rn-full',
    ...options,
  })
}

export function compileStylesheetsAsync(options) {
  return sharedCompileStylesheetsAsync({
    packageName: '@nucss/rn',
    target: 'rn-full',
    ...options,
  })
}

export function compileGlobalCss(options) {
  return sharedCompileGlobalCss({
    packageName: '@nucss/rn',
    target: 'rn-full',
    ...options,
  })
}

export function compileGlobalCssAsync(options) {
  return sharedCompileGlobalCssAsync({
    packageName: '@nucss/rn',
    target: 'rn-full',
    ...options,
  })
}

export function createGlobalCssWatcher(options) {
  return sharedCreateGlobalCssWatcher({
    packageName: '@nucss/rn',
    target: 'rn-full',
    ...options,
  })
}

export function createNucssSerializer(config) {
  return sharedCreateNucssSerializer({
    packageName: '@nucss/rn',
    target: 'rn-full',
    ...config,
  })
}

export {
  bootstrapInsertIndex,
  closeGlobalCssWatchers,
  collectOrderedCssFiles,
  compileCss,
  compileRnFull,
  formatDiagnostics,
  getActiveGlobalCssWatcher,
  NUC_RN_METRO_ENV,
  replaceSheetPayloadInCode,
  SHEET_PLACEHOLDER,
  shutdownTailwindWorker,
  stylesheetFiles,
}
