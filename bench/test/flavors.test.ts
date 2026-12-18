// The bench app's flavors (flavors.json, written into app.json by scripts/bench-setup.sh): each makes an app.json
// NitroUI's CLI accepts, and the yoga and starlight builds hold nothing of nucss — their entries' import graph,
// walked from the source, never reaches nucss's packages (an import of CSS into the shared bench screen would
// break those builds, or measure nucss's code under another provider's name).
//
//   cd bench && bun test test/      (after scripts/bench-setup.sh: NitroUI's CLI is read from node_modules)
import { expect, test } from 'bun:test'
import { existsSync, readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
// NitroUI's own schema of app.json (its package exports no such path: read from the linked source).
import { appConfigSchema } from '../node_modules/nitro-ui-cli/src/appConfig'

const app = resolve(import.meta.dir, '..')
const file = JSON.parse(readFileSync(resolve(app, 'flavors.json'), 'utf8')) as {
  base: Record<string, unknown>
  flavors: Record<string, Record<string, unknown> & { android?: Record<string, unknown> }>
}

/** What bench-setup.sh writes for a flavor and platform. */
function config(name: string, platform: 'ios' | 'android') {
  const { android, ...entries } = file.flavors[name]!
  return { ...file.base, ...entries, ...(platform === 'android' ? android : {}) }
}

/** Every bare package an entry's code imports, following its relative imports (Bun's own import scan). */
function packagesOf(entry: string): Set<string> {
  const transpiler = new Bun.Transpiler({ loader: 'tsx' })
  const seen = new Set<string>()
  const packages = new Set<string>()
  const visit = (path: string) => {
    if (seen.has(path)) return
    seen.add(path)
    for (const { path: spec } of transpiler.scanImports(readFileSync(path, 'utf8'))) {
      if (spec.startsWith('.')) {
        const base = resolve(dirname(path), spec)
        const found = [base, `${base}.ts`, `${base}.tsx`, `${base}/index.ts`, `${base}/index.tsx`].find((p) => existsSync(p) && !p.endsWith('/'))
        if (found !== undefined && /\.tsx?$/.test(found)) visit(found)
      } else {
        packages.add(spec.startsWith('@') ? spec.split('/').slice(0, 2).join('/') : spec.split('/')[0]!)
      }
    }
  }
  visit(entry)
  return packages
}

for (const name of Object.keys(file.flavors)) {
  for (const platform of ['ios', 'android'] as const) {
    test(`${name} (${platform}): an app.json NitroUI's CLI accepts, with an entry that exists`, () => {
      const parsed = appConfigSchema.parse(config(name, platform))
      expect(existsSync(resolve(app, parsed.entry))).toBe(true)
      if (name === 'css' || name === 'kit') {
        expect(parsed.layoutEngine).toBe('@nucss/nitro-ui/layout')
        expect(parsed.modules.filter((path) => path.startsWith('node_modules/@nucss/nitro-ui'))).toEqual(['node_modules/@nucss/nitro-ui'])
      }
    })
  }
}

for (const name of ['yoga', 'starlight']) {
  test(`${name}: nothing of nucss in the build`, () => {
    const c = config(name, 'ios')
    expect(c.layoutEngine).not.toBe('@nucss/nitro-ui/layout')
    expect((c.modules as string[]).filter((m) => /@nucss\/(?!bench)/.test(m))).toEqual([])
    expect(c.bundler).toBeUndefined()
    const packages = [...packagesOf(resolve(app, c.entry as string))]
    expect(packages.filter((p) => p.startsWith('@nucss/') && p !== '@nucss/bench')).toEqual([])
  })
}

test('css: the gallery and both bench variants, through nucss', () => {
  const packages = packagesOf(resolve(app, config('css', 'ios').entry as string))
  expect(packages.has('@nucss/nitro-ui')).toBe(true)
  expect(packages.has('@nucss/bench')).toBe(true)
})
