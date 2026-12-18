// The plugin's hooks called as Rolldown's dev engine calls them, without the engine: what the engine reports and
// what it leaves out is then exact, and a test of what the plugin does about a file nobody reported needs no luck
// with timing.
import { readFileSync, utimesSync } from 'node:fs'
import { join } from 'node:path'
import type { Plugin } from 'rolldown'
import type { App } from './app'

export const SHEET = 'virtual:nucss/sheet'

export interface Loaded { code: string }
interface Info { id: string; importedIds: string[]; dynamicallyImportedIds: string[]; isEntry: boolean }
/** The hooks of the plugin the dev engine calls. */
interface Hooks {
  options(input: { experimental: { devMode: object } }): null
  buildStart(this: unknown): void
  watchChange(this: unknown, id: string): void
  closeWatcher(this: unknown): void
  load: { handler(this: unknown, id: string): Promise<Loaded | null> | Loaded | null }
  moduleParsed(this: unknown, info: Info): void
  renderChunk(this: unknown, code: string): Promise<{ code: string } | null>
}

export interface Driven {
  /** A module's `load`, as a round asks for it. */
  load(id: string): Promise<Loaded>
  /** The dev engine reports a file as changed. */
  reported(file: string): void
  /** What the plugin last wrote into the stamp file the sheet module watches: a new text is a round asked for. */
  stamp(): string
  /** Waits until the stamp is written again, at most `budget` ms; whether it was. */
  stamped(was: string, budget: number): Promise<boolean>
  close(): void
}

/**
 * The app built once under the dev server and running, so the plugin is where a hot update finds it. `css`: the
 * `.css` files (names in the app) its entry imports, in that order.
 */
export async function drive(fixture: App, css: string[], made: Plugin): Promise<Driven> {
  const plugin = made as unknown as Hooks
  const entry = fixture.path('src/index.ts')
  const files = css.map((name) => fixture.path(name))
  const modules = new Map<string, Info>([
    [entry, { id: entry, importedIds: files, dynamicallyImportedIds: [], isEntry: true }],
    ...files.map((id): [string, Info] => [id, { id, importedIds: [SHEET], dynamicallyImportedIds: [], isEntry: false }]),
    [SHEET, { id: SHEET, importedIds: [], dynamicallyImportedIds: [], isEntry: false }],
  ])
  // What a plugin's hook has as `this`.
  const context = {
    addWatchFile() {},
    warn() {},
    error(problem: string | { message: string }): never {
      throw new Error(typeof problem === 'string' ? problem : problem.message)
    },
    getModuleIds: () => modules.keys(),
    getModuleInfo: (id: string) => modules.get(id) ?? null,
  }
  const load = async (id: string): Promise<Loaded> => (await plugin.load.handler.call(context, id))!
  plugin.options({ experimental: { devMode: {} } })
  plugin.buildStart.call(context)
  for (const id of files) await load(id)
  const sheet = await load(SHEET)
  for (const info of modules.values()) plugin.moduleParsed.call(context, info)
  await plugin.renderChunk.call(context, sheet.code)
  const file = join(fixture.root, 'node_modules/.cache/nucss/ios-development.stamp')
  const stamp = (): string => readFileSync(file, 'utf8')
  return {
    load,
    reported: (changed) => plugin.watchChange.call(context, changed),
    stamp,
    async stamped(was, budget) {
      const end = Date.now() + budget
      while (Date.now() < end) {
        if (stamp() !== was) return true
        await Bun.sleep(20)
      }
      return false
    },
    close: () => plugin.closeWatcher.call(context),
  }
}

/** A file as one written a while ago: its state is then its own, not a young file's (the plugin reads those again). */
export function aged(fixture: App, name: string): void {
  const then = new Date(Date.now() - 5000)
  utimesSync(fixture.path(name), then, then)
}
