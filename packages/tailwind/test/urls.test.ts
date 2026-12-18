// A `url()` in a stylesheet that the app's CSS `@import`s is relative to that stylesheet (CSS Values 4 §4.5.1). Tailwind
// inlines `@import`s; its Vite and PostCSS plugins rebase each URL onto the file that imports it (`shouldRewriteUrls`,
// their default), its CLI doesn't. Before the fix the plugin left the URL as written, so an image named by
// `src/kit/icons.css` as `../assets/kit/x.svg` was looked for beside the app folder (the showcase's icons).
import { afterEach, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { compile } from '@tailwindcss/node'
import type { App } from '../../nitro-ui/bundler/test/app'
import { generated, tailwindApp } from './fixture'

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

const files = {
  'src/index.ts': `import './app.css'\n`,
  'src/app.css': '@import "@nucss/tailwind";\n@import "./kit/icons.css";\n',
  'src/kit/icons.css': '.icon-x { mask-image: url("../assets/kit/x.svg"); }\n.icon-data { mask-image: url("data:image/svg+xml,%3Csvg%3E%3C/svg%3E"); }\n',
}

test("a url() in an @import'ed file is rebased onto the importing file, as Tailwind's Vite plugin rebases it", async () => {
  made = tailwindApp(files)
  const css = readFileSync(made.path('src/app.css'), 'utf8')
  const ours = await generated(made, 'src/app.css', css)
  expect(ours).toContain('mask-image: url("./assets/kit/x.svg")')
  // A data: URL is left as it is.
  expect(ours).toContain('url("data:image/svg+xml,%3Csvg%3E%3C/svg%3E")')
  const theirs = (await compile(css, { base: made.path('src'), shouldRewriteUrls: true, onDependency: () => {} })).build([])
  expect(ours.slice(ours.indexOf('.icon-x'))).toBe(theirs.slice(theirs.indexOf('.icon-x')))
})
