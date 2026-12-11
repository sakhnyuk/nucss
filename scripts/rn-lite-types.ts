#!/usr/bin/env bun
// Writes @nucss/rn-lite's declarations into packages/rn-lite/types/ (and ensures @nucss/rn-shared/types/
// is emitted first when writing in place). Backward-compatible wrapper over scripts/rn-types.ts.
//
//   bun scripts/rn-lite-types.ts               rewrite packages/rn-shared/types/ and packages/rn-lite/types/
//   bun scripts/rn-lite-types.ts --out <dir>   write rn-lite declarations to <dir> instead (packages/rn-lite/test/types.test.ts)
import { generateRnTypes } from './rn-types.ts'

const outIndex = process.argv.indexOf('--out')
if (outIndex !== -1 && process.argv[outIndex + 1] === undefined) {
  throw new Error('rn-lite-types: --out needs a directory')
}
const outDir = outIndex === -1 ? undefined : process.argv[outIndex + 1]

generateRnTypes({ packageName: 'rn-lite', outDir })
