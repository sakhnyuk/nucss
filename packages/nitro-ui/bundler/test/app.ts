// A throwaway app on disk for the plugin's tests: files written from a map, removed after the test.
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { appFiles, appName, compile, type Compiled, type Source } from '../compiler'

export const plugin = resolve(import.meta.dir, '../index.ts')
export const stub = resolve(import.meta.dir, 'stubEngine.ts')

export interface App {
  root: string
  entry: string
  path(file: string): string
  write(file: string, text: string): void
  delete(file: string): void
  remove(): void
}

export function app(files: Record<string, string>): App {
  // The real path: Rolldown names modules by it (on macOS the temp folder is behind a symlink).
  const root = mkdtempSync(join(realpathSync(tmpdir()), 'nucss-test-'))
  const made: App = {
    root,
    entry: join(root, 'src/index.ts'),
    path: (file) => join(root, file),
    write(file, text) {
      mkdirSync(dirname(join(root, file)), { recursive: true })
      writeFileSync(join(root, file), text)
    },
    delete: (file) => rmSync(join(root, file)),
    remove: () => rmSync(root, { recursive: true, force: true }),
  }
  made.write('package.json', '{ "name": "fixture-app", "private": true }')
  for (const [file, text] of Object.entries(files)) made.write(file, text)
  return made
}

/** The stylesheet of the app's files `names`, in that order, as the plugin compiles it: names from the app folder. */
export function expected(made: App, names: string[], read: (file: string) => string): Compiled {
  return compile(
    names.map((name) => ({ name: appName(made.root, made.path(name)), css: read(made.path(name)) })),
    appFiles(made.root),
  )
}

/** What the stub of the painters' face registry recorded (stubEngine.ts): a `.css` file's faces, or a font file's bytes. */
export type FontCall = { file: string; faces: Record<string, unknown>[] } | { name: string; base64: string }

/**
 * Runs a bundle; gives every stylesheet it registered, in order, what the entry left in `globalThis.__ran`, and the
 * calls to the painters' face registry.
 */
export function run(code: string): { sheets: number[][]; ran: unknown; fonts: FontCall[] } {
  const sandbox: { __sheets: number[][]; __ran?: unknown; __fonts: FontCall[]; console: Console } = { __sheets: [], __fonts: [], console }
  const vm = require('node:vm') as typeof import('node:vm')
  vm.runInNewContext(code, sandbox)
  return { sheets: sandbox.__sheets, ran: sandbox.__ran, fonts: sandbox.__fonts }
}

const repo = resolve(import.meta.dir, '../../../..')

/** The gallery's stylesheet: base.css, then bench/src/gallery/css in name order (the wire guard's order). */
export function gallerySources(): Source[] {
  const css = readdirSync(resolve(repo, 'bench/src/gallery/css')).filter((name) => name.endsWith('.css')).sort().map((name) => `bench/src/gallery/css/${name}`)
  return ['packages/nitro-ui/base.css', ...css].map((name) => ({ name, css: readFileSync(resolve(repo, name), 'utf8') }))
}
