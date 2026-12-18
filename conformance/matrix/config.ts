import { mkdirSync, readFileSync, symlinkSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { port } from '../../bench/harness/pixels/scenes'

// NitroUI reads harness.servers from its root's app.json. Give the test command its own
// root and reuse the normal bench build products without ever writing bench/app.json.
export function configure(bench: string, dir: string, args: string[]) {
  const config = JSON.parse(readFileSync(join(bench, 'app.json'), 'utf8'))
  if (config.layoutEngine !== '@nucss/nitro-ui/layout' || config.entry !== 'src/index.tsx') throw Error('Expected bench css flavor')
  const root = join(dir, '.app')
  mkdirSync(root)
  for (const name of ['node_modules', '.nitro']) symlinkSync(join(bench, name), join(root, name), 'dir')
  config.entry = resolve(bench, config.entry)
  config.ios ??= {}
  config.android ??= {}
  config.ios.project = resolve(bench, config.ios.project ?? 'ios/NitroUI.xcodeproj')
  config.android.project = resolve(bench, config.android.project ?? 'android')
  const command = ['bun', join(import.meta.dir, 'server.ts'), dir, ...args]
  config.harness = { servers: [{ port, command }] }
  writeFileSync(join(root, 'app.json'), JSON.stringify(config))
  const test = join(bench, 'harness/pixels/pixels.harness.tsx')
  writeFileSync(join(root, 'pixels.harness.tsx'), 'import ' + JSON.stringify(test) + '\n')
}

if (import.meta.main) {
  const check = Bun.listen({ hostname: '127.0.0.1', port, socket: { data() {} } })
  check.stop()
  configure(resolve('bench'), process.argv[2]!, process.argv.slice(3))
}
