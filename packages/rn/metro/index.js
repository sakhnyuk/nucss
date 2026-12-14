// Metro configuration wrapper (`withNucss`) for `@nucss/rn` (TargetProfile::RnFull, mode 4).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
  bootstrapInsertIndex,
  closeGlobalCssWatchers,
  collectOrderedCssFiles,
  compileCss as sharedCompileCss,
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

export function compileCss(sources, files, target = 'rn-full', packageName) {
  return sharedCompileCss(sources, files, target, packageName)
}

function fullOptions({ packageName = '@nucss/rn', target = 'rn-full', ...options } = {}) {
  return { ...options, packageName, target }
}

export function compileStylesheets(options) {
  return sharedCompileStylesheets(fullOptions(options))
}

export function compileStylesheetsAsync(options) {
  return sharedCompileStylesheetsAsync(fullOptions(options))
}

export function compileGlobalCss(options) {
  return sharedCompileGlobalCss(fullOptions(options))
}

export function compileGlobalCssAsync(options) {
  return sharedCompileGlobalCssAsync(fullOptions(options))
}

export function createGlobalCssWatcher(options) {
  return sharedCreateGlobalCssWatcher(fullOptions(options))
}

export function createNucssSerializer(config) {
  return sharedCreateNucssSerializer(fullOptions(config))
}

export {
  bootstrapInsertIndex,
  closeGlobalCssWatchers,
  collectOrderedCssFiles,
  compileRnFull,
  formatDiagnostics,
  getActiveGlobalCssWatcher,
  NUC_RN_METRO_ENV,
  replaceSheetPayloadInCode,
  SHEET_PLACEHOLDER,
  shutdownTailwindWorker,
  stylesheetFiles,
}
