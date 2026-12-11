// Metro configuration wrapper (`withNucss`) for `@nucss/rn-lite`.
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
  bootstrapInsertIndex,
  closeGlobalCssWatchers,
  collectOrderedCssFiles,
  compileGlobalCss,
  compileGlobalCssAsync,
  compileRnLite,
  compileStylesheets,
  compileStylesheetsAsync,
  createGlobalCssWatcher,
  createNucssSerializer,
  createWithNucss,
  formatDiagnostics,
  generatePlaceholderSheetModuleCode,
  generateSheetModuleCode,
  getActiveGlobalCssWatcher,
  NUC_RN_LITE_METRO_ENV,
  replaceSheetPayloadInCode,
  resolveRnPrivateInterfacePath,
  SHEET_PLACEHOLDER,
  shutdownTailwindWorker,
  stylesheetFiles,
} from '@nucss/rn-shared/metro'

const thisDir = dirname(fileURLToPath(import.meta.url))
const packageRoot = resolve(thisDir, '..')

/**
 * Wraps a React Native / Expo Metro configuration for `@nucss/rn-lite`.
 */
export const withNucss = createWithNucss({
  packageName: '@nucss/rn-lite',
  target: 'rn-lite',
  envVar: NUC_RN_LITE_METRO_ENV,
  packageRoot,
  bootstrapModulePath: resolve(packageRoot, 'src/bootstrap.ts'),
  nativeJsxRuntimePath: resolve(packageRoot, 'jsx-runtime.ts'),
  nativeJsxDevRuntimePath: resolve(packageRoot, 'jsx-dev-runtime.ts'),
  webJsxRuntimePath: resolve(packageRoot, 'web/jsx-runtime.js'),
  webJsxDevRuntimePath: resolve(packageRoot, 'web/jsx-dev-runtime.js'),
  transformerModulePath: resolve(thisDir, 'transformer.js'),
  metroWorkerModulePath: resolve(thisDir, 'metroWorker.js'),
})

export {
  bootstrapInsertIndex,
  closeGlobalCssWatchers,
  collectOrderedCssFiles,
  compileGlobalCss,
  compileGlobalCssAsync,
  compileRnLite,
  compileStylesheets,
  compileStylesheetsAsync,
  createGlobalCssWatcher,
  createNucssSerializer,
  formatDiagnostics,
  generatePlaceholderSheetModuleCode,
  generateSheetModuleCode,
  getActiveGlobalCssWatcher,
  replaceSheetPayloadInCode,
  resolveRnPrivateInterfacePath,
  SHEET_PLACEHOLDER,
  shutdownTailwindWorker,
  stylesheetFiles,
}
