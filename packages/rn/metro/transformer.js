// Metro `babelTransformerPath` for `@nucss/rn` (`TargetProfile::RnFull`, mode 4).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { createMetroTransformer, NUC_RN_METRO_ENV } from '@nucss/rn-shared/metro/transformer'

const transformer = createMetroTransformer({
  envVar: NUC_RN_METRO_ENV,
  packageName: '@nucss/rn',
  target: 'rn-full',
})

export const transform = transformer.transform
export const getCacheKey = transformer.getCacheKey
export { NUC_RN_METRO_ENV }
