// The platform roles as Tailwind theme entries (index.css's `@theme inline`): the classes read the role itself, and
// nucss compiles them with no mistake and no warning.
import { afterEach, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import type { App } from '../../nitro-ui/bundler/test/app'
import { generated, sheetOf, tailwindApp } from './fixture'

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

test('role classes read the role where they are used', async () => {
  const classes = 'text-label bg-background/50 border-separator bg-accent text-on-accent text-body text-large-title bg-system-red divide-separator'
  made = tailwindApp({
    'src/index.ts': `import './app.css'\nexport const c = '${classes}'\n`,
    'src/app.css': '@import "@nucss/tailwind";\n',
  })
  const css = await generated(made, 'src/app.css', readFileSync(made.path('src/app.css'), 'utf8'))
  const rule = (name: string) => css.slice(css.indexOf(`.${name} {`), css.indexOf('}', css.indexOf(`.${name} {`)))
  expect(rule('text-label')).toContain('color: var(--label)')
  expect(rule('bg-accent')).toContain('background-color: var(--accent)')
  expect(rule('text-on-accent')).toContain('color: var(--on-accent)')
  expect(rule('bg-system-red')).toContain('background-color: var(--system-red)')
  expect(css).toContain('var(--background) 50%')
  expect(rule('text-body')).toContain('font-size: var(--font-body)')
  // Tailwind's own form: a `font-*` class beside it wins (`--tw-font-weight`).
  expect(rule('text-body')).toContain('font-weight: var(--tw-font-weight, var(--font-body))')
  // Nothing is declared at :root for them (`inline`).
  expect(css).not.toContain('--color-label:')
  const sheet = sheetOf(made, [['src/app.css', css]])
  expect(sheet.errors.map((e) => e.text)).toEqual([])
  expect(sheet.warnings.map((w) => w.text)).toEqual([])
})
