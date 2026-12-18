import { expect, test } from 'bun:test'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import roles from './packages.json'

test('the private provider follows the published package across a version change', () => {
  const root = resolve(import.meta.dir, '../..')
  const copy = mkdtempSync(join(tmpdir(), 'nucss-version-'))
  const provider = join(roles.main, 'layout/package.json')
  const manifests = Object.values(roles).map((path) => join(path, 'package.json'))
  const read = (path: string) => JSON.parse(readFileSync(join(copy, path), 'utf8'))
  const run = (arg: string) => Bun.spawnSync(['bun', 'scripts/release/set-version.ts', arg], { cwd: copy })
  try {
    for (const path of [...manifests, provider, 'showcase/package.json', 'scripts/release/packages.json',
      'scripts/release/set-version.ts', 'scripts/clean-install/nitro-pack.sh']) {
      mkdirSync(dirname(join(copy, path)), { recursive: true })
      copyFileSync(join(root, path), join(copy, path))
    }
    const version = '1.2.3-test.1'
    expect(run(version).exitCode).toBe(0)
    expect(run('--check').exitCode).toBe(0)
    expect(read(provider)).toMatchObject({ private: true, version })
    expect(manifests).not.toContain(provider)
    for (const path of manifests) expect(read(path).version).toBe(version)
    expect(read('showcase/package.json').dependencies['@nucss/nitro-ui']).toBe(version)
    expect(read(join(roles.tailwind, 'package.json')).peerDependencies['@nucss/nitro-ui']).toBe(version)

    writeFileSync(join(copy, provider), JSON.stringify({ ...read(provider), version: '0.0.1' }))
    const stale = run('--check')
    expect(stale.exitCode).toBe(1)
    expect(stale.stderr.toString()).toContain('nucss-layout-provider is 0.0.1')
  } finally {
    rmSync(copy, { recursive: true, force: true })
  }
})
