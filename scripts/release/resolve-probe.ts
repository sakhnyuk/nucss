#!/usr/bin/env bun
// One row of scripts/release/resolve-matrix.sh: asks NitroUI's own CLI code (at the pin, third_party/nitro-ui) what
// it finds in an installed app — the layout engine, the native modules, the bundler plugin — and whether the
// Tailwind plugin accepts the Tailwind versions the install brought.
//
//   bun scripts/release/resolve-probe.ts <app folder> <main package> <tailwind package> <check the plugin: yes|no>
import { realpathSync } from 'node:fs'
import { join, relative, resolve } from 'node:path'

const [app, main, tailwind, plugin] = process.argv.slice(2) as [string, string, string, string]
const cli = resolve(import.meta.dir, '../../third_party/nitro-ui/packages/nitro-ui-cli/src')
const { packageDirectory } = await import(join(cli, 'packageDirectory.ts')) as { packageDirectory(name: string, from: string): string }
const { discoverModules } = await import(join(cli, 'nativeModules.ts')) as { discoverModules(root: string, patterns: string[]): Promise<{ name: string; directory: string }[]> }
const root = realpathSync(app)
const config = await Bun.file(join(root, 'app.json')).json() as { layoutEngine: string; modules: string[] }
const result: Record<string, string> = {}
const where = (path: string) => relative(root, path).replaceAll(/[^/]+@[^/]+(?=\/node_modules)/g, '<version>')

// app.json `layoutEngine`: nitro-ui-cli's prepare.ts resolves the provider from the app's folder.
try {
  result.layoutEngine = `found at ${where(packageDirectory(config.layoutEngine, root))}`
} catch {
  result.layoutEngine = 'not found from the app'
}
// Explicit configuration and automatic discovery must identify the same module exactly once.
try {
  const directory = realpathSync(join(root, 'node_modules', main))
  for (const patterns of [['Modules/*'], config.modules]) {
    const modules = await discoverModules(root, patterns)
    const ours = modules.filter((item) => realpathSync(item.directory) === directory)
    if (ours.length !== 1 || ours[0]!.name !== 'NitroCss') throw new Error('expected exactly one NitroCss module')
    result.module = `found as ${ours[0]!.name}`
  }
} catch (error) {
  result.module = `error: ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`
}
// app.json `bundler.plugins`: nitro-ui-bundler's plugins.ts resolves the entry with Bun from the app's folder.
let entry: string | undefined
try {
  entry = Bun.resolveSync(`${tailwind}/bundler`, root)
  result.plugin = `found at ${where(realpathSync(entry))}`
} catch {
  result.plugin = 'not found from the app'
}
// The main package's own plugin (an app without Tailwind lists it).
try {
  result.cssPlugin = `found at ${where(realpathSync(Bun.resolveSync(`${main}/bundler`, root)))}`
} catch {
  result.cssPlugin = 'not found from the app'
}
if (plugin === 'yes' && entry !== undefined) {
  try {
    const module = await import(entry) as { default(context: { root: string; platform: string; mode: string }): unknown }
    module.default({ root: root, platform: 'ios', mode: 'production' })
    result.tailwind = 'one version'
  } catch (error) {
    result.tailwind = `refused: ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`
  }
}
console.log(JSON.stringify(result))
