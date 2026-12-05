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
