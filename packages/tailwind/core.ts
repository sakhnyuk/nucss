// Re-export shim for `@nucss/tailwind/bundler` (`bundler.ts` imports `./core.ts`).
// Single source of truth lives in `./core.mjs`.
export {
  checkVersions,
  createTailwind,
  Root,
  type CheckVersionsOptions,
  type TailwindInput,
  type TailwindOutput,
  type TailwindProcessor,
} from './core.mjs'
