import type { MetroConfigLike, WithNucssMetroConfig, WithNucssOptions } from '@nucss/rn-shared/metro'

/**
 * Wraps a React Native / Expo Metro configuration for `@nucss/rn` (`TargetProfile::RnFull`, mode 4).
 */
export declare function withNucss<T extends MetroConfigLike>(
  metroConfig: T,
  options?: WithNucssOptions,
): WithNucssMetroConfig<T>

/** Defaults to the Full profile. Pass an explicit target to compile for another runtime. */
export declare const compileCss: typeof import('@nucss/rn-shared/metro').compileCss

export {
  bootstrapInsertIndex,
  closeGlobalCssWatchers,
  collectOrderedCssFiles,
  compileGlobalCss,
  compileGlobalCssAsync,
  compileRnFull,
  compileStylesheets,
  compileStylesheetsAsync,
  createGlobalCssWatcher,
  createNucssSerializer,
  formatDiagnostics,
  generatePlaceholderSheetModuleCode,
  generateSheetModuleCode,
  getActiveGlobalCssWatcher,
  NUC_RN_METRO_ENV,
  replaceSheetPayloadInCode,
  resolveRnPrivateInterfacePath,
  SHEET_PLACEHOLDER,
  shutdownTailwindWorker,
  stylesheetFiles,
  type Compiled,
  type CompiledGlobalCssModule,
  type CompileGlobalCssAsyncOptions,
  type CompileGlobalCssOptions,
  type CompileStylesheetsAsyncOptions,
  type CompileStylesheetsOptions,
  type CreateNucssSerializerOptions,
  type CssFileEntry,
  type Diagnostic,
  type Files,
  type GlobalCssWatcher,
  type MetroConfigLike,
  type MetroCssPreprocessor,
  type MetroCssPreprocessorInput,
  type MetroCssPreprocessorOutput,
  type MetroCustomResolver,
  type MetroCustomSerializer,
  type MetroGraphDependency,
  type MetroGraphLike,
  type MetroGraphModule,
  type MetroModuleOutput,
  type MetroResolution,
  type MetroResolutionContext,
  type RnCompileTarget,
  type Source,
  type WithNucssMetroConfig,
  type WithNucssOptions,
} from '@nucss/rn-shared/metro'
