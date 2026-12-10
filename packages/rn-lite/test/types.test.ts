import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'

// What an app's TypeScript reads must be declarations: a `.ts` source of the package imports its neighbours with
// their extension, which the app's `tsc` rejects (TS5097) unless it sets `allowImportingTsExtensions`.
const packageRoot = resolve(import.meta.dir, '..')
const manifest = JSON.parse(readFileSync(join(packageRoot, 'package.json'), 'utf8')) as {
  types: string
  exports: Record<string, string | Record<string, string>>
}

// `types/` is generated when the package is packed (scripts/rn-lite-types.ts), so the test generates its own copy.
let generated = ''
beforeAll(() => {
  generated = mkdtempSync(join(tmpdir(), 'nucss-rn-lite-types-test-'))
  const run = Bun.spawnSync(['bun', resolve(packageRoot, '../../scripts/rn-lite-types.ts'), '--out', join(generated, 'types')])
  if (run.exitCode !== 0) throw new Error(`scripts/rn-lite-types.ts failed:\n${run.stdout.toString()}${run.stderr.toString()}`)
})
afterAll(() => rmSync(generated, { recursive: true, force: true }))

/** Where a package path is read from: `types/...` from the generated copy, the rest from the package. */
function located(path: string): string {
  return path === 'types' || path.startsWith('types/') ? join(generated, path) : join(packageRoot, path)
}

function declarationFiles(dir: string): string[] {
  return readdirSync(located(dir), { withFileTypes: true }).flatMap((entry) => {
    const path = `${dir}/${entry.name}`
    if (entry.isDirectory()) return declarationFiles(path)
    return /\.d\.c?ts$/.test(entry.name) ? [path] : []
  })
}

describe('published types', () => {
  test('every `types` entry is a declaration file', () => {
    const entries = [
      manifest.types,
      ...Object.values(manifest.exports).flatMap((entry) => (typeof entry === 'string' ? [] : [entry.types])),
    ].filter((types): types is string => types !== undefined)
    expect(entries.length).toBeGreaterThan(10)
    for (const types of entries) expect([types, /\.d\.c?ts$/.test(types)]).toEqual([types, true])
    // and the declarations it names are there once they are generated
    for (const types of entries) expect([types, existsSync(located(types.replace(/^\.\//, '')))]).toEqual([types, true])
  })

  test('no declaration imports a `.ts` source', () => {
    const files = ['types', 'web', 'metro', 'plugin', 'jest'].flatMap(declarationFiles)
    expect(files).toContain('types/src/index.d.ts')
    for (const file of files) {
      const text = readFileSync(located(file), 'utf8')
      for (const [, specifier] of text.matchAll(/(?:from|import)\s+['"](\.{1,2}\/[^'"]+)['"]/g)) {
        if (specifier!.endsWith('.d.ts')) continue
        const target = resolve(packageRoot, dirname(file), specifier!)
        const inTypes = target.startsWith(join(packageRoot, 'types') + '/')
        expect([file, specifier, !specifier!.endsWith('.ts') || inTypes]).toEqual([file, specifier, true])
      }
    }
  })
})
