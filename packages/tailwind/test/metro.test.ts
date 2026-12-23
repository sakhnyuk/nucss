// @nucss/tailwind/metro: Tailwind CSS 4 preprocessing without @nucss/nitro-ui.
import { afterEach, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import type { App } from '../../nitro-ui/bundler/test/app'
import { checkVersions, createMetroTailwind } from '../metro'
import { packageRoot, tailwindApp } from './fixture'

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

const entry = '@import "@nucss/tailwind";\n'

test('works without @nucss/nitro-ui installed, falling back to @nucss/tailwind/base.css', async () => {
  made = tailwindApp(
    {
      'global.css': entry,
      'src/Card.tsx': `export const Card = () => <View className="flex gap-4 p-4 ios:pt-2 android:pt-1 dark:bg-zinc-900 rtl:ps-3" />\n`,
    },
    ['@nucss/nitro-ui'],
  )

  const preprocess = createMetroTailwind(made.root)
  const { css, dependencies } = await preprocess({ file: made.path('global.css'), css: entry })

  for (const rule of [
    '.flex {',
    '.gap-4 {',
    '.p-4 {',
    '.ios\\:pt-2 {',
    '.android\\:pt-1 {',
    '.dark\\:bg-zinc-900 {',
    '.rtl\\:ps-3:where(:dir(rtl)',
  ]) {
    expect(css).toContain(rule)
  }
  expect(css).toContain('box-sizing: border-box')
  expect(css).toContain('@media (platform: ios)')
  expect(css).toContain('@media (platform: android)')
  expect(dependencies).toContain(made.path('src/Card.tsx'))
  expect(dependencies).toContain(realpathSync(resolve(packageRoot, 'base.css')))
})

test('tracks incremental class additions and removals', async () => {
  made = tailwindApp(
    {
      'global.css': entry,
      'src/App.tsx': `export const App = () => <View className="flex p-2" />\n`,
    },
    ['@nucss/nitro-ui'],
  )

  const preprocess = createMetroTailwind(made.root)
  const first = await preprocess({ file: made.path('global.css'), css: entry })
  expect(first.css).toContain('.p-2 {')
  expect(first.css).not.toContain('.m-6 {')

  await Bun.sleep(25)
  made.write('src/App.tsx', `export const App = () => <View className="flex m-6" />\n`)
  const second = await preprocess({ file: made.path('global.css'), css: entry })
  expect(second.css).toContain('.m-6 {')
  expect(second.css).not.toContain('.p-2 {')
})

test('checkVersions allows missing app tailwindcss, warns on 4.x skew, rejects non-v4 major, and allows opting out', () => {
  // Without tailwindcss in the app: valid (CSS resolves from @tailwindcss/node).
  made = tailwindApp({}, ['@nucss/nitro-ui', 'tailwindcss'])
  const warnings: string[] = []
  expect(() => checkVersions(made!.root, { warn: (m) => warnings.push(m) })).not.toThrow()
  expect(warnings).toEqual([])
  expect(() => createMetroTailwind(made!.root, { warn: (m) => warnings.push(m) })).not.toThrow()
  made.remove()

  // Non-v4 major in app throws unless checkVersions: false.
  made = tailwindApp(
    {
      'node_modules/tailwindcss/package.json': '{ "name": "tailwindcss", "version": "3.4.17", "main": "index.js" }',
      'node_modules/tailwindcss/index.js': 'module.exports = {}\n',
    },
    ['@nucss/nitro-ui', 'tailwindcss'],
  )
  expect(() => checkVersions(made!.root)).toThrow(/Tailwind CSS 4\.x is required.*3\.4\.17/)
  expect(() => createMetroTailwind(made!.root)).toThrow(/Tailwind CSS 4\.x is required.*3\.4\.17/)
  expect(() => createMetroTailwind(made!.root, { checkVersions: false })).not.toThrow()
})

test('core.mjs, core.ts, and metro.js have zero imports of @nucss/nitro-ui', () => {
  const coreMjsSrc = readFileSync(resolve(packageRoot, 'core.mjs'), 'utf8')
  const coreTsSrc = readFileSync(resolve(packageRoot, 'core.ts'), 'utf8')
  const metroSrc = readFileSync(resolve(packageRoot, 'metro.js'), 'utf8')
  expect(coreMjsSrc).not.toMatch(/from\s+['"]@nucss\/(?:core|layout|nitro-ui)/)
  expect(coreTsSrc).not.toMatch(/from\s+['"]@nucss\/(?:core|layout|nitro-ui)/)
  expect(metroSrc).not.toMatch(/from\s+['"]@nucss\/(?:core|layout|nitro-ui)/)
})

test('stock Node.js loads @nucss/tailwind/metro via require() and import() from physical node_modules/', () => {
  const dir = mkdtempSync(join(tmpdir(), 'nucss-tw-metro-node-'))
  try {
    const pkgDir = join(dir, 'node_modules/@nucss/tailwind')
    mkdirSync(pkgDir, { recursive: true })
    for (const file of ['package.json', 'index.css', 'base.css', 'variants.css', 'roles.css', 'hairline.css', 'safe-area.css', 'react-native-web.css', 'core.mjs', 'metro.js']) {
      cpSync(resolve(packageRoot, file), join(pkgDir, file))
    }
    // Link Tailwind runtime dependencies inside node_modules so stock Node resolves them cleanly.
    mkdirSync(join(dir, 'node_modules/@tailwindcss'), { recursive: true })
    symlinkSync(resolve(packageRoot, 'node_modules/@tailwindcss/node'), join(dir, 'node_modules/@tailwindcss/node'))
    symlinkSync(resolve(packageRoot, 'node_modules/@tailwindcss/oxide'), join(dir, 'node_modules/@tailwindcss/oxide'))
    symlinkSync(resolve(packageRoot, 'node_modules/tailwindcss'), join(dir, 'node_modules/tailwindcss'))
    mkdirSync(join(dir, 'src'), { recursive: true })
    writeFileSync(join(dir, 'global.css'), '@import "@nucss/tailwind";\n')
    writeFileSync(join(dir, 'src/App.tsx'), 'export const App = () => <View className="flex p-4 gap-2" />;\n')

    const script = `
      const cjs = require('@nucss/tailwind/metro');
      const run = async () => {
        const esm = await import('@nucss/tailwind/metro');
        const proc = cjs.createMetroTailwind(${JSON.stringify(dir)});
        const res = await proc({ file: ${JSON.stringify(join(dir, 'global.css'))}, css: '@import "@nucss/tailwind";\\n' });
        console.log(JSON.stringify({
          same: cjs.createMetroTailwind === esm.createMetroTailwind,
          hasFlex: res.css.includes('.flex {'),
          hasPad: res.css.includes('.p-4 {'),
        }));
      };
      run().catch((err) => { console.error(err); process.exit(1); });
    `
    const res = spawnSync('node', ['-e', script], { cwd: dir, encoding: 'utf8' })
    expect(res.status, res.stderr).toBe(0)
    expect(JSON.parse(res.stdout.trim())).toEqual({ same: true, hasFlex: true, hasPad: true })
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('failed compile invalidates cached compiler so repeated bad input still fails', async () => {
  made = tailwindApp(
    {
      'global.css': entry,
      'src/App.tsx': `export const App = () => <View className="flex p-2" />\n`,
    },
    ['@nucss/nitro-ui'],
  )

  const preprocess = createMetroTailwind(made.root)
  const file = made.path('global.css')
  const first = await preprocess({ file, css: entry })
  expect(first.css).toContain('.p-2 {')

  const broken = '@import "./does-not-exist.css";\n'
  await expect(preprocess({ file, css: broken })).rejects.toThrow()
  // Second call with the exact same broken CSS must still recompile and fail (not reuse stale compiler).
  await expect(preprocess({ file, css: broken })).rejects.toThrow()

  // Subsequent valid CSS recovers cleanly.
  const recovered = await preprocess({ file, css: entry })
  expect(recovered.css).toContain('.p-2 {')
})

test('automatic scan ignores ios/Pods and android/build even without .gitignore', async () => {
  made = tailwindApp(
    {
      'global.css': entry,
      'src/App.tsx': `export const App = () => <View className="flex p-4" />\n`,
      'ios/Pods/React/React': 'NSLog(@"[tid:%@]", thread); [foo:bar]',
      'android/build/tmp/Cache': '[bad:prop]',
    },
    ['@nucss/nitro-ui'],
  )

  const preprocess = createMetroTailwind(made.root)
  const out = await preprocess({ file: made.path('global.css'), css: entry })
  expect(out.css).toContain('.p-4 {')
  expect(out.css).not.toContain('tid:')
  expect(out.css).not.toContain('bad:')
})

test('relative Metro roots behave like absolute roots', () => {
  made = tailwindApp({
    'global.css': entry,
    'src/App.tsx': '<View className="p-4" />',
    'node_modules/tailwindcss/package.json': JSON.stringify({ name: 'tailwindcss', version: '4.0.0' }),
  }, ['tailwindcss'])
  symlinkSync(made.root, made.path('node_modules/app-alias'))
  const script = `
    const { createMetroTailwind, checkVersions } = require('@nucss/tailwind/metro')
    const assert = require('node:assert/strict')
    const { resolve } = require('node:path')
    const warnings = []
    const warn = message => warnings.push(message)
    const input = { file: resolve('global.css'), css: ${JSON.stringify(entry)} }
    const expected = await createMetroTailwind(process.cwd(), { warn })(input)
    assert.match(expected.css, /[.]p-4 [{]/)
    assert.ok(expected.dependencies.includes(resolve('src/App.tsx')))
    assert.ok(expected.dependencies.includes(require.resolve('@nucss/nitro-ui/base.css')))
    const app = process.cwd()
    for (const root of ['.', app, './' + require('node:path').basename(app)]) {
      if (root.startsWith('./')) process.chdir('..')
      checkVersions(root, { warn })
      for (const checkVersions of [true, false]) {
        const result = await createMetroTailwind(root, { checkVersions, warn })(input)
        assert.equal(result.css, expected.css)
        assert.deepEqual(new Set(result.dependencies), new Set(expected.dependencies))
      }
    }
    process.chdir(app)
    checkVersions('./node_modules/app-alias', { warn })
    assert.equal(warnings.length, 1)
  `
  const result = spawnSync('node', ['-e', `(async () => {${script}})()`], { cwd: made.root, encoding: 'utf8' })
  expect(result.status, result.stderr).toBe(0)
})

test('diagnostic metadata preserves CSS, dependencies and rebased URLs', async () => {
  const css = entry + '@import "./kit/icons.css";'
  made = tailwindApp({
    'src/global.css': css,
    'src/kit/icons.css': '.icon { mask-image: url("../assets/icon.svg") }',
    'src/App.tsx': '<View className="md:block" />',
  })
  const input = { file: made.path('src/global.css'), css }
  const plain = await createMetroTailwind(made.root)(input)
  const mapped = createMetroTailwind(made.root, { diagnostics: true })
  const result = await mapped(input)
  expect(result.css).toContain('./assets/icon.svg')
  expect(result.css).toBe(plain.css)
  expect(new Set(result.dependencies)).toEqual(new Set(plain.dependencies))
  expect(plain.diagnostics).toBeUndefined()
  expect(result.diagnostics?.ranges.length).toBeGreaterThan(0)
  expect(structuredClone(result.diagnostics)).toEqual(result.diagnostics)
  const repeat = await mapped(input)
  expect(repeat.css).toBe(result.css)
  expect(repeat.diagnostics).toEqual(result.diagnostics)
  expect(new Set(repeat.dependencies)).toEqual(new Set(result.dependencies))
})

test('native scans isolate platform files, dependencies and incremental candidates without changing web', async () => {
  made = tailwindApp({
    'global.css': entry,
    'App.tsx': '<View className="p-2"/>',
    'card.web.tsx': '<View className="p-3"/>',
    'card.native.jsx': '<View className="p-4"/>',
    'card.ios.ts': 'cn("p-5")',
    'card.android.js': 'cn("p-6")',
    'kit.web.examples/App.tsx': 'cn("p-7")',
  }, ['@nucss/nitro-ui'])
  const input = { file: made.path('global.css'), css: entry }
  const ios = createMetroTailwind(made.root, { platform: 'ios', diagnostics: true })
  const android = createMetroTailwind(made.root, { platform: 'android', diagnostics: true })
  const [a, b, both, web, original] = await Promise.all([
    ios(input), android(input), createMetroTailwind(made.root, { platform: 'native' })(input),
    createMetroTailwind(made.root, { platform: 'web' })(input), createMetroTailwind(made.root)(input),
  ])
  expect(web.css).toBe(original.css)
  expect(web.css).toContain('.p-3 {')
  for (const out of [a, b, both, web]) {
    for (const n of [2, 4, 7]) expect(out.css).toContain(`.p-${n} {`)
    if (out !== web) {
      expect(out.css).not.toContain('.p-3 {')
      expect(out.dependencies).not.toContain(made.path('card.web.tsx'))
    }
    expect(out.css.includes('.p-5 {')).toBe(out !== b)
    expect(out.css.includes('.p-6 {')).toBe(out !== a)
  }
  expect(a.diagnostics!.usages.has('p-6')).toBe(false)
  expect(b.diagnostics!.usages.has('p-5')).toBe(false)
  made.write('card.android.js', 'cn("p-8")')
  expect((await ios(input)).css).toBe(a.css)
  const changed = await android(input)
  expect(changed.css).toContain('.p-8 {')
  expect(changed.css).not.toContain('.p-6 {')
})

test('diagnostics choose class strings before prose and rank before limiting locations', async () => {
  made = tailwindApp({
    'global.css': entry,
    'a.tsx': '// fixed\nconst note = "fixed"',
    'b.test.tsx': 'cn("fixed")',
    '__mocks__/c.ts': 'cva("fixed")',
    'd.pen': '"fixed"',
    'api/lib/Client.ts': '// @generated by OpenAPI\nconst status = "fixed"',
    'x.tsx': '// fixed\n<View className="fixed" />',
    'y.ts': 'cn(\n  active && "fixed"\n)',
    'z.ts': 'cva("p-4", { variants: { size: { lg: "fixed" } } })',
  }, ['@nucss/nitro-ui'])
  const run = createMetroTailwind(made.root, { diagnostics: true })
  const input = { file: made.path('global.css'), css: entry }
  const first = await run(input)
  const { sources, usages } = first.diagnostics!
  expect(usages.get('fixed')!.map(([id, pos]) => [sources[id]!.file, pos])).toEqual([
    [made.path('x.tsx'), 26], [made.path('y.ts'), 17], [made.path('z.ts'), 38],
  ])
  const retry = await run({ ...input, exclude: ['fixed'] })
  expect(retry.excluded![0]!.at.map(x => x.file).sort()).toEqual(['x.tsx', 'y.ts', 'z.ts'])
  made.write('x.tsx', 'const note = "fixed"')
  const moved = await run(input)
  expect(moved.css).toBe(first.css)
  const next = moved.diagnostics!
  expect(next.usages.get('fixed')!.map(([id]) => next.sources[id]!.file)).toEqual([
    made.path('y.ts'), made.path('z.ts'), made.path('a.tsx'),
  ])
})

test('diagnostics mark classes that a source only mentions in comments, and leave the CSS as Tailwind makes it', async () => {
  made = tailwindApp({
    'global.css': entry,
    'note.tsx': '// a fixed amount\n<View>{/* block */}</View>\n/**\n * sticky header\n */',
    'jsx.tsx': '<Text>// inline</Text>\nconst url = "https://x.com" // grid',
    'mixed.tsx': '// hidden\nconst shown = cond ? "hidden" : ""',
    'pattern.ts': 'const re = /https?:\\/\\//; const kind = "flex"',
  }, ['@nucss/core'])
  const input = { file: made.path('global.css'), css: entry }
  const plain = await createMetroTailwind(made.root)(input)
  const run = createMetroTailwind(made.root, { diagnostics: true })
  const first = await run(input)
  expect(first.css).toBe(plain.css)
  for (const rule of ['.fixed {', '.block {', '.sticky {', '.inline {', '.grid {', '.hidden {', '.flex {']) {
    expect(first.css).toContain(rule)
  }
  const { sources, usages } = first.diagnostics!
  const where = (name: string) => usages.get(name)!.map(([id]) => ({ ...sources[id]!, file: sources[id]!.file.slice(made!.root.length + 1) }))
  for (const name of ['fixed', 'block', 'sticky', 'grid']) {
    expect(where(name)).toEqual([expect.objectContaining({ auxiliary: true, comment: true })])
  }
  // JSX text and code are not comments, and code ranks before a comment.
  expect(where('inline')).toEqual([{ file: 'jsx.tsx', auxiliary: false }])
  expect(where('hidden')).toEqual([{ file: 'mixed.tsx', auxiliary: false }])
  expect(where('flex')).toEqual([{ file: 'pattern.ts', auxiliary: false }])
  const position = usages.get('hidden')![0]![1]
  expect(readFileSync(made.path('mixed.tsx'), 'utf8').slice(position, position + 6)).toBe('hidden')
  expect(position).toBeGreaterThan(10)

  // A class used in code elsewhere is not comment-only, and the code ranks first.
  made.write('card.tsx', '<View className="fixed" />')
  const next = (await run(input)).diagnostics!
  expect(next.usages.get('fixed')!.map(([id]) => next.sources[id])).toEqual([
    { file: made.path('card.tsx'), auxiliary: false },
    { file: made.path('note.tsx'), auxiliary: true, comment: true },
  ])
  const retry = await run({ ...input, exclude: ['sticky'] })
  expect(retry.excluded).toEqual([{ candidate: 'sticky', at: [{ file: 'note.tsx', line: 4, column: 4, auxiliary: true, comment: true }] }])
})

test('diagnostics distinguish JSX text, expressions and comments in templates', async () => {
  made = tailwindApp({
    'global.css': entry,
    'card.tsx': [
      'const Card = () => <>',
      '  <Text>Don\'t // fixed',
      '    /* sticky */</Text>',
      '  <View title="a > b" data={{ count: 1 }} />',
      '  {show && <Text>{/* hidden */} // grid</Text>}',
      '  <View className={`flex ${cond ? "p-4" : "" /* italic */}`} />',
      '</> // block',
    ].join('\n'),
    'lib.ts': 'const cast = <T>value // underline',
    'other.tsx': 'const wrap = <T,>(value: T) => <View /> // uppercase',
    'generic.tsx': 'const pick = <T extends object>(x: T) => x // lowercase',
    'index.jsx': 'export default <Text>Example // underline</Text>; const display = "inline"',
  })
  const input = { file: made.path('global.css'), css: entry }
  const plain = await createMetroTailwind(made.root)(input)
  const mapped = await createMetroTailwind(made.root, { diagnostics: true })(input)
  expect(mapped.css).toBe(plain.css)
  const { sources, usages } = mapped.diagnostics!
  const isComment = (name: string) => usages.get(name)?.map(([id]) => sources[id]?.comment ?? false)
  for (const name of ['fixed', 'sticky', 'grid', 'flex', 'p-4', 'inline']) expect(isComment(name)).toEqual([false])
  for (const name of ['hidden', 'italic', 'block', 'lowercase', 'uppercase']) expect(isComment(name)).toEqual([true])
  expect(isComment('underline')).toEqual([false, true])
})

test('diagnostics separate JSX type arguments, tag comments and generic function types', async () => {
  const files = {
    'list.tsx': 'const list = <List<Item>>Hello // fixed</List> // grid',
    'nested.tsx': 'const card = <List<Box<Item>> title="a > b" /> // sticky',
    'label.tsx': 'const label = <Text /* hidden */>// block</Text> // underline',
    'types.tsx': 'type Mapper = <T>(value: Box<T>) => T; // italic',
    'call.tsx': 'const items = <List<(x: T) => U> rows={rows}>// flex</List>',
    'callback.tsx': 'type Callback = <T>(f: (v: T) => T) => T; // lowercase',
    'record.tsx': 'type Example = <T>(arg: { name: T; a: T }) => T; // uppercase',
    'text.tsx': 'const msg = <Text>(hello) // inline</Text>',
    'interface.tsx': 'interface Foo { <T>(x: T): T; } // truncate',
    'constructor.tsx': 'type C = { new <T>(x: T): T } // invisible',
    'colon.tsx': 'interface Box<U> { <T>(x: T): U }\nconst a = <Text>(hello): world // relative </Text>',
    'children.tsx': 'type Child = { nested: { new <T>(x: T): T } }\nconst b = <View>{<Text>(hello): world // static </Text>}</View>',
    'inner.tsx': 'type Fn = <T>(f: <U>(name: ")", x: U /* ) */) => U) => T; // absolute',
  }
  made = tailwindApp({ 'global.css': entry, ...files })
  const input = { file: made.path('global.css'), css: entry }
  const plain = await createMetroTailwind(made.root)(input)
  const mapped = await createMetroTailwind(made.root, { diagnostics: true })(input)
  expect(mapped.css).toBe(plain.css)
  const { sources, usages } = mapped.diagnostics!
  const code = ['fixed', 'block', 'flex', 'inline', 'relative', 'static']
  const comments = ['grid', 'sticky', 'hidden', 'underline', 'italic', 'lowercase', 'uppercase', 'absolute', 'truncate', 'invisible']
  for (const name of [...code, ...comments]) {
    expect(mapped.css).toContain('.' + name + ' {')
    const [id, offset] = usages.get(name)![0]!
    const source = sources[id]!
    expect(readFileSync(source.file, 'utf8').slice(offset, offset + name.length)).toBe(name)
    expect(source.comment ?? false).toBe(comments.includes(name))
  }
})
