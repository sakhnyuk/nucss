// The WebAssembly compiler against the native `nuc-css` CLI on the same files: the same bytes, the same messages.
// Needs the CLI built (`cargo build -p nuc-css`).
import { afterEach, expect, test } from 'bun:test'
import { existsSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { appFiles, compile } from '../compiler'
import { app, gallerySources, type App } from './app'

const repo = resolve(import.meta.dir, '../../../..')
const cli = resolve(repo, 'target/debug/nuc-css')

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

function nucCss(args: string[], cwd: string): { status: number; stderr: string } {
  if (!existsSync(cli)) throw new Error(`${cli} is missing: run cargo build -p nuc-css`)
  const run = Bun.spawnSync([cli, ...args], { cwd, stdout: 'pipe', stderr: 'pipe' })
  return { status: run.exitCode, stderr: run.stderr.toString() }
}

test('the gallery: the CLI and the module write the same bytes', () => {
  made = app({})
  const sources = gallerySources()
  const out = made.path('gallery.bin')
  const run = nucCss([...sources.map((source) => source.name), '-o', out], repo)
  expect(run.status).toBe(0)
  // Names from the repository, where the CLI runs: its images are read from there too.
  const compiled = compile(sources, appFiles(repo))
  expect(Buffer.compare(readFileSync(out), compiled.bytes)).toBe(0)
  // The CLI prints the warnings, then its summary.
  expect(run.stderr).toBe(compiled.warnings.map((warning) => `${warning.text}\n`).join('') + `${compiled.rules} rules, ${compiled.bytes.length} bytes, ${compiled.warnings.length} warning(s)\n`)
})

test('mistakes: the CLI and the module print the same', () => {
  made = app({
    'a.css': '.a {\n  colr: red;\n  display: flexx;\n}\n',
    'b.css': '@import "gone.css";\n.b { color: }\n.c::before { color: red }\n',
  })
  const names = ['a.css', 'b.css']
  const run = nucCss([...names, '--check'], made.root)
  expect(run.status).toBe(1)
  const fixture = made
  // The module is given the names the CLI was, and reads from the same folder.
  const compiled = compile(
    names.map((name) => ({ name, css: readFileSync(fixture.path(name), 'utf8') })),
    { locate: (importer, url) => importer.replace(/[^/]*$/, '') + url, load: () => { throw new Error('No such file or directory (os error 2)') } },
  )
  expect(compiled.ok).toBe(false)
  expect(compiled.errors.length).toBe(4)
  expect(run.stderr).toBe(compiled.errors.map((error) => `${error.text}\n`).join('') + '4 mistake(s)\n')
})

test('@import from disk: the CLI and the plugin\'s file loader build the same stylesheet', () => {
  made = app({
    'src/app.css': '@layer base, parts;\n@import "./parts/one.css" layer(parts);\n@import "two.css" (min-width: 600px);\n@import "fixture-lib/lib.css" supports(display: grid);\n.a { color: red }\n',
    'src/parts/one.css': '@import "../shared.css";\n.one { color: blue }\n',
    'src/two.css': '.two { color: green }\n',
    'src/shared.css': '.shared { color: black }\n',
    'node_modules/fixture-lib/package.json': '{ "name": "fixture-lib", "version": "1.0.0" }',
    'node_modules/fixture-lib/lib.css': '.lib { color: white }\n',
  })
  const file = made.path('src/app.css')
  const out = made.path('app.bin')
  const run = nucCss([file, '-o', out], made.root)
  expect(run.stderr).toEndWith('bytes\n')
  expect(run.status).toBe(0)
  const compiled = compile([{ name: file, css: readFileSync(file, 'utf8') }])
  expect(compiled.ok).toBe(true)
  expect(compiled.files).toEqual(['src/shared.css', 'src/parts/one.css', 'src/two.css', 'node_modules/fixture-lib/lib.css', 'src/app.css'].map((name) => made!.path(name)))
  expect(Buffer.compare(readFileSync(out), compiled.bytes)).toBe(0)
})

test('an @import cycle: the CLI and the module report it alike', () => {
  made = app({ 'src/a.css': '@import "b.css";\n.a { color: red }\n', 'src/b.css': '@import "a.css";\n.b { color: blue }\n' })
  const file = made.path('src/a.css')
  const run = nucCss([file, '--check'], made.root)
  expect(run.status).toBe(1)
  const compiled = compile([{ name: file, css: readFileSync(file, 'utf8') }])
  expect(compiled.errors.length).toBe(1)
  expect(compiled.errors[0]!.message).toContain('imports itself through')
  expect(run.stderr).toBe(`${compiled.errors[0]!.text}\n1 mistake(s)\n`)
})
