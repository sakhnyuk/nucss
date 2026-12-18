// Compile time of a stylesheet: the WebAssembly module the plugin uses against the native `nuc-css` CLI.
//
//   bun bench/compile.ts            (from packages/nitro-ui/bundler; needs `cargo build --release -p nuc-css`)
//
// For each sheet: the module's first call in a new process (reading, compiling and instantiating the module
// included), its later calls in the same process, and the CLI as a process started from Bun (what a plugin without
// the module would do: start it, let it write the file, read the file). Milliseconds, median (min–max).
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { compile } from '../compiler'
import { repo, sheets, summary } from './sheets'

const RUNS = 21
const cli = resolve(repo, 'target/release/nuc-css')
if (process.argv[2] === '--first') {
  // A child of this script: one sheet, the very first call of this process.
  const { sources } = sheets()[Number(process.argv[3])]!
  const start = performance.now()
  compile(sources)
  console.log(performance.now() - start)
  process.exit(0)
}

const work = mkdtempSync(join(tmpdir(), 'nuc-css-bench-'))
process.on('exit', () => rmSync(work, { recursive: true, force: true }))
console.log(`runs: 7 first calls, ${RUNS} warm calls and CLI runs; ms, median (min–max)`)
console.log('| Sheet | Rules | Bytes | Base64 | Module, first call | Module, later calls | Native CLI process |')
console.log('|---|---|---|---|---|---|---|')
for (const [index, { name, sources }] of sheets().entries()) {
  const first: number[] = []
  for (let i = 0; i < 7; i++) {
    const child = Bun.spawnSync(['bun', import.meta.path, '--first', String(index)], { stdout: 'pipe' })
    if (child.exitCode !== 0) throw new Error(child.stderr.toString())
    first.push(Number(child.stdout.toString()))
  }
  const compiled = compile(sources)
  const warm: number[] = []
  for (let i = 0; i < RUNS + 2; i++) {
    const start = performance.now()
    compile(sources)
    if (i >= 2) warm.push(performance.now() - start)
  }
  // Relative asset URLs in the binary depend on the importing file's name. Give both compilers the same paths.
  const files = sources.map(({ name, css }) => {
    const file = join(work, name)
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, css)
    return name
  })
  const out = join(work, `${index}.bin`)
  const native: number[] = []
  for (let i = 0; i < RUNS + 2; i++) {
    const start = performance.now()
    const child = Bun.spawnSync([cli, ...files, '-o', out], { cwd: work, stdout: 'ignore', stderr: 'pipe' })
    if (child.exitCode !== 0) throw new Error(child.stderr.toString())
    const bytes = readFileSync(out)
    if (i >= 2) native.push(performance.now() - start)
    if (!bytes.equals(compiled.bytes)) throw new Error(`${name}: CLI and WebAssembly output differ`)
  }
  const base64 = Buffer.from(compiled.bytes).toString('base64').length
  console.log(`| ${name} | ${compiled.rules} | ${compiled.bytes.length} | ${base64} | ${summary(first)} | ${summary(warm)} | ${summary(native)} |`)
}
