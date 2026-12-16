import { afterAll, expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'

const made: string[] = []
afterAll(() => made.forEach((dir) => rmSync(dir, { recursive: true, force: true })))

function check(pages: Record<string, string>, ...flags: string[]): { code: number; out: string } {
  const root = mkdtempSync(join(tmpdir(), 'check-docs-'))
  made.push(root)
  Bun.spawnSync(['git', '-C', root, 'init', '-q'])
  for (const [path, content] of Object.entries(pages)) {
    mkdirSync(dirname(join(root, path)), { recursive: true })
    writeFileSync(join(root, path), content)
  }
  const run = Bun.spawnSync(['bun', join(import.meta.dir, 'check-docs.ts'), ...flags, root])
  return { code: run.exitCode, out: run.stdout.toString() }
}

test('links, anchors and named pages that resolve pass', () => {
  const { code, out } = check({
    'README.md': '[a](docs/A.md#two-words) [b](https://github.com/sakhnyuk/nucss/blob/main/docs/A.md) [w](https://example.com)\n```\n[not](a-link)\n```\n',
    'docs/A.md': '## Two words\n[up](../README.md)\n',
    'src/x.rs': '// see docs/A.md\n',
  })
  expect(out).toBe('check-docs: ok\n')
  expect(code).toBe(0)
})

test('a missing file, a missing anchor, a missing named page and a leftover fail', () => {
  const { code, out } = check({
    'README.md': '[a](docs/B.md) [c](docs/A.md#none)\nDecided with the user.\n',
    'CLAUDE.md': 'Run /Users/me/x.\n',
    'docs/A.md': '# A\n',
    'src/x.rs': '// see docs/GONE.md\n',
    'tool': '# a script without an extension (docs/LOST.md)\n',
  })
  expect(code).toBe(1)
  expect(out).toContain('README.md:1: no file for the link docs/B.md')
  expect(out).toContain('no heading for the anchor docs/A.md#none')
  expect(out).toContain('src/x.rs:1: docs/GONE.md does not exist')
  expect(out).toContain('tool:1: docs/LOST.md does not exist')
  expect(out).toContain('README.md:2: "the user"')
  expect(out).toContain('CLAUDE.md:1: a path of one machine')
})

test('a placeholder is listed, and fails a release', () => {
  const pages = { 'README.md': '<!-- TODO(docs): a number -->\n```sh\nbunx create-nitro-ui@<nitro-ui-version> MyApp\n```\n' }
  expect(check(pages)).toMatchObject({ code: 0 })
  expect(check(pages).out).toContain('pending: README.md:1')
  expect(check(pages).out).toContain('pending: README.md:3')
  expect(check(pages, '--release').code).toBe(1)
})

/** The manifests check-docs reads the declared versions from. */
function packages(version: string): Record<string, string> {
  return {
    'scripts/release/packages.json': '{ "layout": "packages/layout", "main": "packages/core", "tailwind": "packages/tailwind" }\n',
    'packages/layout/package.json': `{ "name": "@nucss/layout", "version": "${version}" }\n`,
    'packages/core/package.json': `{ "name": "@nucss/core", "version": "${version}", "peerDependencies": { "nitro-ui-renderer": "~0.4.0" } }\n`,
    'packages/tailwind/package.json': `{ "name": "@nucss/tailwind", "version": "${version}", "peerDependencies": { "tailwindcss": "4.3.5" } }\n`,
  }
}

test('a version beside a package name is the declared one, or none', () => {
  const good = check({
    ...packages('0.1.0'),
    'README.md': '```sh\nbunx create-nitro-ui@0.4.0 MyApp\nbun add @nucss/core @nucss/layout@0.1.0 tailwindcss@4.3.5 clsx@2.1.1\n```\n',
  })
  expect(good).toEqual({ code: 0, out: 'check-docs: ok\n' })
  const { code, out } = check({
    ...packages('0.1.0'),
    'README.md': '```sh\nbunx create-nitro-ui@0.3.0 MyApp\nbun add @nucss/core@0.0.9 tailwindcss@4.3.4\n```\n',
    '.github/workflows/publish.yml': '# the tag (v0.0.9)\n- uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n',
  })
  expect(code).toBe(1)
  expect(out).toContain('README.md:2: create-nitro-ui@0.3.0, and the packages declare 0.4.0')
  expect(out).toContain('README.md:3: @nucss/core@0.0.9, and the packages declare 0.1.0')
  expect(out).toContain('README.md:3: tailwindcss@4.3.4, and the packages declare 4.3.5')
  expect(out).toContain('.github/workflows/publish.yml:1: the tag v0.0.9, and the packages are 0.1.0')
  expect(out).toContain('check-docs: 4 problem(s)')
})

test('a page of a release does not speak of a pre-release; a color\'s alpha is not one', () => {
  const pages = {
    'README.md': 'Alpha. What works.\nNot part of the alpha.\n`bun add @nucss/core@beta`\nIt was 1.0.0-rc.1 once.\n',
    'docs/A.md': '`opacity()` multiplies the alpha; an alpha of 1; the peer nitro-core 1.0.0-alpha.nightly.137.gd4793c40b8b8.\n',
  }
  const { code, out } = check({ ...packages('0.1.0'), ...pages })
  expect(code).toBe(1)
  for (const line of [1, 2, 3, 4]) expect(out).toContain(`README.md:${line}: a pre-release in a page of a release (0.1.0)`)
  expect(out).not.toContain('docs/A.md')
  // While the packages are a pre-release themselves, the pages may say so.
  expect(check({ ...packages('0.2.0-beta.1'), 'README.md': 'Not part of the beta.\n' })).toEqual({ code: 0, out: 'check-docs: ok\n' })
})

test('the release guide lists the workflow jobs, including matrix jobs only once', () => {
  const pages = {
    '.github/workflows/ci.yml': 'jobs:\n  rn-minimum:\n    name: Release\n    strategy:\n      matrix:\n        platform: [ios, android]\n',
    'docs/internals/RELEASE.md': '| Job ID | Check |\n|---|---|\n| `rn-minimum` | Release |\n',
  }
  expect(check(pages).code).toBe(0)
  const guide = 'docs/internals/RELEASE.md'
  expect(check({ ...pages, [guide]: pages[guide] + '| `rn-minimum` | Again |\n' }).out).toContain('duplicate CI job rn-minimum')
  const { code, out } = check({ ...pages, [guide]: pages[guide].replace('rn-minimum', 'old') })
  expect(code).toBe(1)
  expect(out).toContain('missing CI job rn-minimum')
  expect(out).toContain('unknown CI job old')
})

test('script paths in setup commands resolve from the root', () => {
  const { code, out } = check({
    'CONTRIBUTING.md': '```sh\nbun scripts/types.ts\nscripts/ci/gone.sh --run\n```',
    'scripts/types.ts': '',
  })
  expect(code).toBe(1)
  expect(out).toContain('CONTRIBUTING.md:3: missing script scripts/ci/gone.sh')
  expect(out).toContain('check-docs: 1 problem(s)')
})
