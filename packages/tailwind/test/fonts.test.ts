// `@font-face` through Tailwind: the font families of a theme (`--font-*`) and the arbitrary forms
// (`font-[family-name:…]`) name the families `@font-face` declares, and the font files reach the app as with
// nucss's own plugin. A face declared in an `@import`ed file has its `url()` rebased onto the importing file
// (test/urls.test.ts), so the file is found where the author put it.
import { afterEach, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { bundle } from 'nitro-ui-bundler'
import { run, type App } from '../../nitro-ui/bundler/test/app'
import { entries, generated, sheetOf, tailwindApp } from './fixture'

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

const files = {
  'src/index.ts': `import './app.css'\nimport { comp } from './comp'\nglobalThis.__ran = comp\n`,
  'src/comp.tsx': `export const comp = 'font-brand font-sans font-[family-name:Brand] font-(family-name:--display) font-bold italic'\n`,
  'src/app.css':
    '@import "@nucss/tailwind";\n@import "./type/faces.css";\n' +
    '@theme { --font-brand: "Brand", system-ui; --font-sans: "Brand", ui-sans-serif, sans-serif; }\n:root { --display: "Brand"; }\n',
  'src/type/faces.css':
    '@font-face { font-family: "Brand"; src: url("../fonts/Brand-Regular.ttf"); }\n' +
    '@font-face { font-family: "Brand"; src: url("../fonts/Brand-Bold.ttf"); font-weight: 700; }\n',
  'src/fonts/Brand-Regular.ttf': 'regular bytes',
  'src/fonts/Brand-Bold.ttf': 'bold bytes',
}

test('theme font families and font-[family-name:…] name the faces of @font-face, and the files are shipped', async () => {
  made = tailwindApp(files)
  const css = await generated(made, 'src/app.css', readFileSync(made.path('src/app.css'), 'utf8'))
  // Tailwind's rules for the classes: each a `font-family` our compiler reads as any other.
  expect(css).toMatch(/\.font-brand \{\s*font-family: var\(--font-brand\)/)
  expect(css).toMatch(/\.font-sans \{\s*font-family: var\(--font-sans\)/)
  expect(css).toMatch(/\.font-\\\[family-name\\:Brand\\\] \{\s*font-family: Brand/)
  expect(css).toMatch(/\.font-\\\(family-name\\:--display\\\) \{\s*font-family: var\(--display\)/)
  // The faces kept, their files named from the importing file's folder.
  expect(css).toContain('src: url("./fonts/Brand-Regular.ttf")')
  const sheet = sheetOf(made, [['src/app.css', css]])
  expect(sheet.errors.map((error) => error.text)).toEqual([])
  expect(sheet.warnings.map((warning) => warning.text)).toEqual([])

  const catalog = made.path('build/Assets.xcassets')
  const result = await bundle(made.entry, undefined, { platform: 'ios', mode: 'production', reactCompiler: false, assetCatalog: catalog, appPlugins: { root: made.root, entries } })
  const { fonts } = run(result.output.map((output) => (output.type === 'chunk' ? output.code : '')).join('\n'))
  const call = fonts[0]
  if (call === undefined || !('faces' in call)) throw new Error('no faces were registered')
  expect(call.file).toBe('src/app.css')
  expect(call.faces.map((face) => [face.family, face.weight])).toEqual([['Brand', [400, 400]], ['Brand', [700, 700]]])
  for (const face of call.faces) expect((face.src as { asset: string }[])[0]!.asset).toMatch(/^nitro_font_[0-9a-f]{64}$/)
})
