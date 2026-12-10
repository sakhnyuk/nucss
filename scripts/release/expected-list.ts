#!/usr/bin/env bun
// The files each published package is expected to hold, written into scripts/release/expected/<package>.txt: what
// git tracks under the manifest's `files` (without its `!` exclusions), README.md, LICENSE and package.json, and the
// build products that are not in git (the engine archives, the wasm compiler, rn-lite's declarations). No build is
// needed.
//
//   bun scripts/release/expected-list.ts            rewrite the lists (read their diff: it is what the package gains)
//   bun scripts/release/expected-list.ts --check    fail when a committed list is stale
//
// A change that adds or removes a file of a package (a new native source, a new Nitro spec with its generated
// bindings) changes its list: run this and commit the lists with the change. scripts/ci/licenses.sh runs --check on
// every push; scripts/release/tarballs.test.ts compares the real tarballs with the same lists.
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dir, '../..')
const check = process.argv.includes('--check')
const roles = JSON.parse(readFileSync(join(root, 'scripts/release/packages.json'), 'utf8')) as Record<string, string>
// What the build scripts put into a package's folder (git-ignored): scripts/build-engine.sh with the universal
// simulator slice, scripts/build-engine-android.sh for both ABIs, scripts/build-compiler-wasm.sh.
const products: Record<string, string[]> = {
  layout: [
    'NucssEngine.xcframework/Info.plist',
    'NucssEngine.xcframework/ios-arm64/Headers/nucss_engine.h',
    'NucssEngine.xcframework/ios-arm64/libnucss_engine.a',
    'NucssEngine.xcframework/ios-arm64_x86_64-simulator/Headers/nucss_engine.h',
    'NucssEngine.xcframework/ios-arm64_x86_64-simulator/libnucss_engine.a',
    'android/arm64-v8a/libnucss_engine.a',
    'android/include/nucss_engine.h',
    'android/x86_64/libnucss_engine.a',
  ],
  main: ['bundler/nuc_css.wasm'],
  tailwind: [],
  'rn-lite': [
    'android/prebuilt/arm64-v8a/libnucss_rn.a',
    'android/prebuilt/include/nucss_rn.h',
    'android/prebuilt/x86_64/libnucss_rn.a',
    'ios/NucssRnLite.xcframework/Info.plist',
    'ios/NucssRnLite.xcframework/ios-arm64/Headers/nucss_rn.h',
    'ios/NucssRnLite.xcframework/ios-arm64/libnucss_rn.a',
    'ios/NucssRnLite.xcframework/ios-arm64_x86_64-simulator/Headers/nucss_rn.h',
    'ios/NucssRnLite.xcframework/ios-arm64_x86_64-simulator/libnucss_rn.a',
    'metro/nuc_css.wasm',
  ],
}

/** Paths in the order scripts/release/tarballs.test.ts walks a tarball: each folder's entries by name, folders in place. */
function walkOrder(paths: string[]): string[] {
  interface Folder { files: Set<string>; folders: Map<string, Folder> }
  const top: Folder = { files: new Set(), folders: new Map() }
  for (const path of paths) {
    const parts = path.split('/')
    let folder = top
    for (const part of parts.slice(0, -1)) {
      let next = folder.folders.get(part)
      if (next === undefined) {
        next = { files: new Set(), folders: new Map() }
        folder.folders.set(part, next)
      }
      folder = next
    }
    folder.files.add(parts.at(-1)!)
  }
  const out: string[] = []
  const visit = (folder: Folder, prefix: string) => {
    for (const entry of [...folder.files, ...folder.folders.keys()].sort()) {
      const inner = folder.folders.get(entry)
      if (inner !== undefined && folder.files.has(entry) === false) visit(inner, `${prefix}${entry}/`)
      else out.push(`${prefix}${entry}`)
    }
  }
  visit(top, '')
  return out
}

/**
 * rn-lite's declarations (scripts/rn-lite-types.ts, git-ignored): one `types/<path>.d.ts` for each tracked `.ts` source
 * that packages/rn-lite/tsconfig.types.json compiles, and `types/src/types.d.ts`, which the script copies beside them.
 */
function rnLiteDeclarations(folder: string): string[] {
  const listed = Bun.spawnSync(['git', 'ls-files', '--', 'jsx-runtime.ts', 'jsx-dev-runtime.ts', 'src'], { cwd: join(root, folder), stdout: 'pipe' })
  if (listed.exitCode !== 0) throw new Error(`git ls-files failed in ${folder}`)
  const sources = listed.stdout.toString().split('\n')
    .filter((path) => path.endsWith('.ts') && path.endsWith('.d.ts') === false)
    .map((path) => `types/${path.replace(/\.ts$/, '.d.ts')}`)
  return [...sources, 'types/src/types.d.ts']
}
products['rn-lite']!.push(...rnLiteDeclarations(roles['rn-lite']!))

let stale = false
for (const [role, folder] of Object.entries(roles)) {
  const manifest = JSON.parse(readFileSync(join(root, folder, 'package.json'), 'utf8')) as { files?: string[] }
  const included = (manifest.files ?? []).filter((entry) => entry.startsWith('!') === false)
  const excluded = (manifest.files ?? []).filter((entry) => entry.startsWith('!')).map((entry) => entry.slice(1))
  const listed = Bun.spawnSync(['git', 'ls-files', '--', ...included, 'README.md', 'LICENSE', 'package.json'], { cwd: join(root, folder), stdout: 'pipe' })
  if (listed.exitCode !== 0) throw new Error(`git ls-files failed in ${folder}`)
  const tracked = listed.stdout.toString().split('\n').filter((path) => path !== '')
    .filter((path) => excluded.some((entry) => path === entry || path.startsWith(`${entry}/`)) === false)
  const text = `${walkOrder(Array.from(new Set([...tracked, ...products[role]!]))).join('\n')}\n`
  const path = join(root, 'scripts/release/expected', `${role}.txt`)
  if (check) {
    const committed = existsSync(path) ? readFileSync(path, 'utf8') : ''
    if (committed === text) {
      console.log(`ok   scripts/release/expected/${role}.txt (${text.split('\n').length - 1} files)`)
    } else {
      stale = true
      const before = new Set(committed.split('\n'))
      const after = new Set(text.split('\n'))
      const added = [...after].filter((item) => before.has(item) === false)
      const removed = [...before].filter((item) => after.has(item) === false)
      console.error(`FAIL scripts/release/expected/${role}.txt is stale: ${added.length} more, ${removed.length} fewer in ${folder}. Run bun scripts/release/expected-list.ts and commit the list with the change.`)
      for (const item of added.slice(0, 12)) console.error(`  + ${item}`)
      for (const item of removed.slice(0, 12)) console.error(`  - ${item}`)
    }
  } else {
    writeFileSync(path, text)
    console.log(`wrote scripts/release/expected/${role}.txt (${text.split('\n').length - 1} files)`)
  }
}
if (stale) process.exit(1)
