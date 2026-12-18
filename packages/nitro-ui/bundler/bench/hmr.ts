// From a saved `.css` file to the patch the dev server would send: the plugin under Rolldown's dev engine with
// NitroUI's dev options (test/devServer.ts), on a throwaway app that imports the sheet's files.
//
//   bun bench/hmr.ts                (from packages/nitro-ui/bundler)
//
// For each sheet: the time from writing the file to the patch being ready (the watcher's delay, the plugin reading
// every file, the compile, Rolldown building the patch), and the patch's size. Milliseconds, median (min–max).
import { readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { app, plugin, stub } from '../test/app'
import { DevServer } from '../test/devServer'
import { repo, sheets, summary } from './sheets'

const RUNS = 15

console.log(`runs: ${RUNS}; ms, median (min–max)`)
console.log('| Sheet | Files | Save → patch ready | Patch, bytes |')
console.log('|---|---|---|---|')
for (const { name, sources } of sheets()) {
  const files: Record<string, string> = {}
  const imports: string[] = []
  sources.forEach((source, index) => {
    files[`src/css/${index}.css`] = source.css
    imports.push(`import './css/${index}.css'`)
    // The files a sheet names beside itself (an SVG mask) go beside its copy: the plugin reads them.
    for (const [, name] of source.css.matchAll(/url\(\s*["']?\.\/([^"')\s]+)/g)) {
      files[`src/css/${name}`] = readFileSync(resolve(repo, dirname(source.name.replace(/\.\d+\.css$/, '.css')), name!), 'utf8')
    }
  })
  files['src/index.ts'] = `${imports.join('\n')}\nglobalThis.__runs += 1\n`
  const made = app(files)
  const dev = await DevServer.start(made, 'bench', [plugin, stub, resolve(import.meta.dir, 'assets.ts')])
  await dev.open()
  await dev.settle()
  const edited = 'src/css/1.css'
  const original = files[edited]!
  const times: number[] = []
  let size = 0
  // The first edit takes two rounds (docs/CSS-LOADING.md): not timed.
  for (let i = 0; i < RUNS + 1; i++) {
    const start = performance.now()
    made.write(edited, `${original}\n.bench-edit-${i} { width: ${i + 1}px }\n`)
    const patch = await dev.nextChange()
    const elapsed = performance.now() - start
    if (patch.type !== 'Patch') throw new Error('expected a patch')
    await dev.applyPatch(patch)
    await dev.settle(300)
    if (i > 0) {
      times.push(elapsed)
      size = patch.code.length
    }
  }
  console.log(`| ${name} | ${sources.length} | ${summary(times)} | ${size} |`)
  await dev.close()
  made.remove()
}
process.exit(0)
