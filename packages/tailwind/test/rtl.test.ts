// Tailwind 4 RTL variants and logical utilities: `rtl:*`, `ltr:*`, `ps-*`/`pe-*`, `ms-*`/`me-*`,
// `start-*`/`end-*`, `rounded-s-*`/`rounded-e-*`/`rounded-ss-*`, `border-s-*`/`border-e-*`,
// `text-start`/`text-end`, `space-x-*`, `divide-x-*`, and arbitrary `[direction:rtl]`.
import { afterEach, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { type App } from '../../nitro-ui/bundler/test/app'
import { generated, sheetOf, tailwindApp } from './fixture'

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

test('Tailwind 4 RTL variants and logical inline/corner utilities compile with zero errors', async () => {
  const classes = [
    'rtl:flex-row-reverse',
    'ltr:flex-row',
    'rtl:text-right',
    'ltr:text-left',
    'rtl:bg-red-500',
    'ps-4',
    'pe-2',
    'ms-6',
    'me-3',
    'start-2',
    'end-4',
    'rounded-s-lg',
    'rounded-e-md',
    'rounded-ss-xl',
    'rounded-se-sm',
    'rounded-es-2xl',
    'rounded-ee-none',
    'border-s-2',
    'border-e-4',
    'border-s-blue-500',
    'border-e-emerald-500',
    'text-start',
    'text-end',
    'space-x-4',
    'divide-x-2',
    '[direction:rtl]',
    '[direction:ltr]',
  ].join(' ')

  made = tailwindApp({
    'src/index.ts': `import './app.css'\nexport const c = '${classes}'\n`,
    'src/app.css': '@import "@nucss/tailwind";\n',
  })

  const css = await generated(made, 'src/app.css', readFileSync(made.path('src/app.css'), 'utf8'))
  expect(css).toContain(':where(:dir(rtl)')
  expect(css).toContain(':where(:dir(ltr)')
  expect(css).toContain('padding-inline-start')
  expect(css).toContain('margin-inline-end')
  expect(css).toContain('inset-inline-start')
  expect(css).toContain('border-start-start-radius')
  expect(css).toContain('border-inline-start-width')

  const sheet = sheetOf(made, [['src/app.css', css]])
  expect(sheet.errors.map((e) => e.text)).toEqual([])
  expect(sheet.bytes.length).toBeGreaterThan(0)
})
