// Metro `babelTransformerPath` for `@nucss/rn-lite`.
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { createMetroTransformer, NUC_RN_LITE_METRO_ENV } from '@nucss/rn-shared/metro/transformer'

const transformer = createMetroTransformer({
  envVar: NUC_RN_LITE_METRO_ENV,
  packageName: '@nucss/rn-lite',
  target: 'rn-lite',
})

export const transform = transformer.transform
export const getCacheKey = transformer.getCacheKey

export {
  classOfRuleAt,
  compileGlobalCss,
  compileGlobalCssAsync,
  compileNativeCssModule,
  compileNativeCssModuleAsync,
  compileStylesheets,
  compileStylesheetsAsync,
  foreignNativeCssModuleCode,
  generatePlaceholderSheetModuleCode,
  generateSheetModuleCode,
  getNucssCacheKeySegment,
  isForeignNativeCss,
  mayUseTailwindCss,
  NUC_RN_LITE_METRO_ENV,
  preprocessWebCss,
  preprocessWebCssAsync,
  readEnvConfig,
  reportCompileWarnings,
  resetBlamedClasses,
  resetDiscoveredCssTracking,
  resetForeignCssWarnings,
  resetLockedGlobalCssInput,
  resetShownWarnings,
  resolveMetroModule,
  resolveTailwindMetroModule,
  safeRealpath,
  SHEET_PLACEHOLDER,
  unescapeCssIdentifier,
  warnForeignNativeCss,
  writeFileAtomic,
} from '@nucss/rn-shared/metro/transformer'
