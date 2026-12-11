// Metro `transformerPath` wrapper for `@nucss/rn` (Expo Metro configs, `TargetProfile::RnFull`).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { fileURLToPath } from 'node:url'
import { createMetroWorker } from '@nucss/rn-shared/metro/metroWorker'
import { NUC_RN_METRO_ENV } from '@nucss/rn-shared/metro/transformer'

const worker = createMetroWorker({
  envVar: NUC_RN_METRO_ENV,
  packageName: '@nucss/rn',
  target: 'rn-full',
  selfPath: fileURLToPath(import.meta.url),
})

export const transform = worker.transform
export const getCacheKey = worker.getCacheKey
