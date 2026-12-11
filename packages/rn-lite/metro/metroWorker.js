// Metro `transformerPath` wrapper for `@nucss/rn-lite` (Expo Metro configs).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { fileURLToPath } from 'node:url'
import { createMetroWorker } from '@nucss/rn-shared/metro/metroWorker'
import { NUC_RN_LITE_METRO_ENV } from '@nucss/rn-shared/metro/transformer'

const worker = createMetroWorker({
  envVar: NUC_RN_LITE_METRO_ENV,
  packageName: '@nucss/rn-lite',
  target: 'rn-lite',
  selfPath: fileURLToPath(import.meta.url),
})

export const transform = worker.transform
export const getCacheKey = worker.getCacheKey
