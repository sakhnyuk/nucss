// A NitroUI app has native projects beside its sources (create-nitro-ui's template: `android/app/debug.keystore`,
// Gradle's wrapper jar). Tailwind's automatic detection lists such a file when its extension isn't on Tailwind's list
// of binary ones, and Tailwind's own scan (`Scanner.scan()`, where its Vite and PostCSS plugins take candidates from)
// reads it as bytes. Before the fix the plugin read every listed file through oxide's
// `getCandidatesWithPositions({ file })`, which reads UTF-8 text and panicked on the keystore ("stream did not contain
// valid UTF-8"), taking the bundler's process down (found with the showcase app).
import { afterEach, expect, test } from 'bun:test'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname } from 'node:path'
import { compile } from '@tailwindcss/node'
import { Scanner } from '@tailwindcss/oxide'
import { bundle } from 'nitro-ui-bundler'
import type { App } from '../../nitro-ui/bundler/test/app'
import { entries, generated, tailwindApp } from './fixture'

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

// A Java keystore's magic number, bytes that are not UTF-8, and a class name among them.
const keystore = Buffer.concat([Buffer.from([0xfe, 0xed, 0xfe, 0xed, 0x00, 0x02, 0xc3, 0x28, 0xff, 0x20]), Buffer.from(' underline '), Buffer.from([0x80, 0xff])])

function withKeystore(files: Record<string, string>): App {
  const fixture = tailwindApp(files)
  const path = fixture.path('android/app/debug.keystore')
  mkdirSync(dirname(path), { recursive: true })
  writeFileSync(path, keystore)
  return fixture
}

const files = {
  'src/index.ts': `import './app.css'\nimport { comp } from './comp'\nglobalThis.__ran = comp\n`,
  'src/comp.tsx': `export const comp = 'flex rounded-xl after:content-["→"]'\n`,
  'src/app.css': '@import "@nucss/tailwind";\n',
}

test('a file that is not UTF-8 among the sources does not stop the build, and the classes of the app are found', async () => {
  made = withKeystore(files)
  const result = await bundle(made.entry, undefined, { platform: 'ios', mode: 'production', reactCompiler: false, appPlugins: { root: made.root, entries } })
  expect(result.output.length).toBeGreaterThan(0)
  const css = await generated(made, 'src/app.css', readFileSync(made.path('src/app.css'), 'utf8'))
  expect(css).toContain('.rounded-xl {')
})

test('the classes are those of Tailwind\'s own scan of the same sources, the bytes of the binary file included', async () => {
  made = withKeystore(files)
  const css = readFileSync(made.path('src/app.css'), 'utf8')
  const ours = await generated(made, 'src/app.css', css)
  const compiler = await compile(css, { base: made.path('src'), onDependency: () => {} })
  const scanner = new Scanner({ sources: [{ base: made.root, pattern: '**/*', negated: false }] })
  const theirs = compiler.build(scanner.scan())
  expect(ours).toBe(theirs)
  expect(ours).toContain('.underline {')
})
