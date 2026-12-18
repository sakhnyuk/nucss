// A throwaway app with Tailwind installed, for the package's tests: nucss's fixture app plus `node_modules`
// links to this package, to nucss and to the Tailwind this package's tests are pinned to.
import { mkdirSync, symlinkSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { compile, type Compiled } from '../../nitro-ui/bundler/compiler'
import { app, stub, type App } from '../../nitro-ui/bundler/test/app'
import { tailwind } from '../bundler'

export const packageRoot = resolve(import.meta.dir, '..')
export const plugin = resolve(packageRoot, 'bundler.ts')
/** The app's `bundler.plugins`: this package's plugin, and the tests' stand-in for the native engine. */
export const entries = [plugin, stub]

const links: Record<string, string> = {
  '@nucss/tailwind': packageRoot,
  '@nucss/nitro-ui': resolve(packageRoot, '../nitro-ui'),
  tailwindcss: resolve(packageRoot, 'node_modules/tailwindcss'),
}

/** `without`: packages left out of the app's `node_modules`. */
export function tailwindApp(files: Record<string, string>, without: string[] = []): App {
  const made = app(files)
  for (const [name, target] of Object.entries(links)) {
    if (without.includes(name)) continue
    const link = made.path(`node_modules/${name}`)
    mkdirSync(dirname(link), { recursive: true })
    symlinkSync(target, link)
  }
  return made
}

/** Tailwind's CSS for the app's file `name`, by a preprocessor of its own (nothing kept from another run). */
export async function generated(made: App, name: string, css: string): Promise<string> {
  const output = await tailwind(made.root)({ root: made.root, platform: 'ios', mode: 'development', file: made.path(name), css })
  return output.css
}

/** The stylesheet nucss compiles from these texts, each named as the app's file it stands for. */
export function sheetOf(made: App, sources: [name: string, css: string][]): Compiled {
  return compile(sources.map(([name, css]) => ({ name: made.path(name), css })))
}
