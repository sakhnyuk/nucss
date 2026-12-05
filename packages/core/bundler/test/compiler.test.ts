// The WebAssembly compiler gives the native compiler's bytes: the report of crates/nucss-engine's
// tests/wire_guard.rs (the gallery's stylesheet and the 193 scenarios of the Chrome harness: rules, length, FNV-1a
// hash, every warning and error) is rebuilt here with the module and must equal tests/wire/golden.txt's.
import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { appFiles, compile, stylesheetFiles, type Diagnostic, type Files, type Source } from '../compiler'
import { gallerySources } from './app'

const repo = resolve(import.meta.dir, '../../../..')
const wire = resolve(repo, 'crates/nucss-engine/tests/wire')

function fnv1a(bytes: Uint8Array): string {
  let hash = 0xcbf29ce484222325n
  for (const byte of bytes) hash = ((hash ^ BigInt(byte)) * 0x100000001b3n) & 0xffffffffffffffffn
  return hash.toString(16).padStart(16, '0')
}

function line(d: Diagnostic): string {
  const help = d.help === null ? '' : ` [help: ${d.help}]`
  return `${d.file}:${d.line}:${d.column} (${d.offset}+${d.len}): ${d.message}${help}`
}

function report(name: string, sources: Source[]): string[] {
  // Names from the repository's root, as the guard reads them (its images too, for their sizes).
  const compiled = compile(sources, appFiles(repo))
  if (!compiled.ok) return [`sheet ${name}: error`, ...compiled.errors.map((e) => `  error ${line(e)}`)]
  return [
    `sheet ${name}: ${compiled.rules} rules, ${compiled.bytes.length} bytes, fnv ${fnv1a(compiled.bytes)}`,
    ...compiled.warnings.map((w) => `  warning ${line(w)}`),
  ]
}

test('the gallery and the Chrome corpus compile to the bytes of the wire guard', () => {
  const lines = report('example', gallerySources())
  const corpus = readFileSync(resolve(wire, 'chrome-scenarios.css.txt'), 'utf8')
  const sections = corpus.split('\n=== ').slice(1)
  expect(sections.length).toBe(193)
  for (const section of sections) {
    const end = section.indexOf('\n')
    const name = end < 0 ? section : section.slice(0, end)
    const css = end < 0 ? '' : section.slice(end + 1)
    lines.push(...report(name, [{ name: `${name.replace(/[^A-Za-z0-9]/g, '_')}.css`, css }]))
  }
  const golden = readFileSync(resolve(wire, 'golden.txt'), 'utf8').split('\n')
  const sheets = golden.slice(0, golden.findIndex((l) => l.startsWith('codes ')))
  expect(lines).toEqual(sheets)
})

const memory = (files: Record<string, string>): Files => ({
  locate: (importer, url) => (url.startsWith('pkg/') ? `node_modules/${url}` : importer.replace(/[^/]*$/, '') + url),
  load(name) {
    const text = files[name]
    if (text === undefined) throw new Error('no such file')
    return text
  },
})

test('an @import is found and read through the build, before its importer', () => {
  const files = memory({ 'node_modules/pkg/base.css': '* { box-sizing: border-box }', 'src/part.css': '.b { color: blue }' })
  const sources = [{ name: 'src/app.css', css: '@import "pkg/base.css";\n@import "part.css" layer(parts);\n.a { color: red }' }]
  const compiled = compile(sources, files)
  expect(compiled.ok).toBe(true)
  expect(compiled.files).toEqual(['node_modules/pkg/base.css', 'src/part.css', 'src/app.css'])
  expect(stylesheetFiles(sources, files)).toEqual(compiled.files)
  const flat = compile([
    { name: 'a.css', css: '* { box-sizing: border-box }' },
    { name: 'b.css', css: '@layer parts { .b { color: blue } }' },
    { name: 'c.css', css: '.a { color: red }' },
  ])
  expect(fnv1a(compiled.bytes)).toBe(fnv1a(flat.bytes))
})

test('a file that cannot be read is an error at its @import, and the other mistakes are still reported', () => {
  const compiled = compile([{ name: 'src/app.css', css: '@import "gone.css";\n.a { colr: red }' }], memory({}))
  expect(compiled.ok).toBe(false)
  expect(compiled.bytes.length).toBe(0)
  expect(compiled.errors.map((e) => `${e.file}:${e.line}:${e.column} ${e.message}`)).toEqual([
    "src/app.css:1:1 can't read `src/gone.css`: no such file",
    expect.stringMatching(/^src\/app\.css:2:6 /),
  ])
  expect(compiled.errors[0]!.text).toContain('--> src/app.css:1:1')
})

test('the compiler survives many calls and a call after a failed one', () => {
  const sources = gallerySources()
  const first = fnv1a(compile(sources).bytes)
  expect(compile([{ name: 'bad.css', css: '.a { colr: red }' }]).ok).toBe(false)
  for (let i = 0; i < 20; i++) expect(fnv1a(compile(sources).bytes)).toBe(first)
})
