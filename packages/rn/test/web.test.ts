import { afterEach, describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, readdirSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { createRef } from 'react'
import * as nativeExports from '../src/index.ts'
import * as webExports from '../web/index.js'
import * as webBootstrap from '../web/bootstrap.js'
import * as webSheet from '../web/sheet.js'

const packageRoot = resolve(import.meta.dir, '..')
const sharedRoot = resolve(packageRoot, '../rn-shared')
const tempDirs: string[] = []

afterEach(() => {
  for (const dir of tempDirs.splice(0)) {
    rmSync(dir, { recursive: true, force: true })
  }
})

describe('@nucss/rn/web pass-through', () => {
  test('exports match @nucss/rn native public API 1-for-1', () => {
    expect(Object.keys(webExports).sort()).toEqual(Object.keys(nativeExports).sort())
    expect(webBootstrap.bootstrapRn()).toBe(false)
    expect(webSheet.registerEncodedStyles('SGVsbG8=')).toBe(false)
  })

  test('CssView on Web renders RN/RNW View (not div fallback) when react-native is available and adapts className/data-*', () => {
    const projectDir = mkdtempSync(join(tmpdir(), 'nucss-rn-web-rnw-'))
    tempDirs.push(projectDir)

    const sharedDst = join(projectDir, 'node_modules/@nucss/rn-shared')
    mkdirSync(join(sharedDst, 'web'), { recursive: true })
    cpSync(resolve(sharedRoot, 'package.json'), join(sharedDst, 'package.json'))
    for (const f of readdirSync(resolve(sharedRoot, 'web'))) {
      cpSync(resolve(sharedRoot, 'web', f), join(sharedDst, 'web', f))
    }

    const rnDst = join(projectDir, 'node_modules/@nucss/rn')
    mkdirSync(join(rnDst, 'web'), { recursive: true })
    cpSync(resolve(packageRoot, 'package.json'), join(rnDst, 'package.json'))
    for (const f of readdirSync(resolve(packageRoot, 'web'))) {
      cpSync(resolve(packageRoot, 'web', f), join(rnDst, 'web', f))
    }
    symlinkSync(resolve(packageRoot, 'node_modules/react'), join(projectDir, 'node_modules/react'))

    // Provide a react-native-web-shaped View in `node_modules/react-native` (as Metro Web aliases).
    const rnwDir = join(projectDir, 'node_modules/react-native')
    mkdirSync(rnwDir, { recursive: true })
    writeFileSync(
      join(rnwDir, 'package.json'),
      JSON.stringify({ name: 'react-native', version: '0.88.2', main: 'index.cjs' }),
    )
    writeFileSync(
      join(rnwDir, 'index.cjs'),
      `const React = require('react');
const View = React.forwardRef(function View(props, ref) {
  const _marker = props.onStartShouldSetResponder;
  return React.createElement('div', { ...props, ref, _marker });
});
View.displayName = 'View';
module.exports = { View };
`,
    )

    // Verify in a runtime with CJS `require` in ESM (matching Metro Web's `__d(require)` module
    // wrapper) that literal `require('react-native')` resolves RNW's `View`, not the `'div'` fallback.
    const script = `
      const React = require('react');
      const { View } = require('react-native');
      const mod = require('@nucss/rn');
      const ref = React.createRef();
      const el = mod.CssView.render({ className: 'grid p-4', 'data-state': 'open', style: { opacity: 0.8 } }, ref);
      console.log(JSON.stringify({
        isRnwView: el.type === View,
        notDiv: el.type !== 'div',
        hasRef: el.props.ref === ref,
        hasCssStyle: Array.isArray(el.props.style) && el.props.style[0]?.$$css === true && el.props.style[0]?.['$$nuc:grid'] === 'grid',
        keptInlineStyle: Array.isArray(el.props.style) && el.props.style[1]?.opacity === 0.8,
        dataSet: el.props.dataSet,
      }));
    `
    const run = spawnSync('bun', ['-e', script], { cwd: projectDir, encoding: 'utf8' })
    expect(run.status, run.stderr).toBe(0)
    expect(JSON.parse(run.stdout.trim())).toEqual({
      isRnwView: true,
      notDiv: true,
      hasRef: true,
      hasCssStyle: true,
      keptInlineStyle: true,
      dataSet: { state: 'open' },
    })
  })

  test('CssView on Web forwards ref and renders RN View in bun test runtime', () => {
    const ref = createRef<unknown>()
    const rendered = (
      webExports.CssView as unknown as {
        render: (p: Record<string, unknown>, r: unknown) => { type: unknown; props: Record<string, unknown> }
      }
    ).render({ className: 'grid p-4', 'data-card': '1', children: 'hi' }, ref)

    expect(webExports.CssView.displayName).toBe('CssView')
    expect(rendered.type).not.toBe('div')
    expect(rendered.props.ref).toBe(ref)
    expect(rendered.props.children).toBe('hi')
  })

  test('stock Node.js imports @nucss/rn web entrypoints from physical node_modules/ without react-native', () => {
    const projectDir = mkdtempSync(join(tmpdir(), 'nucss-rn-web-nm-'))
    tempDirs.push(projectDir)

    const sharedDst = join(projectDir, 'node_modules/@nucss/rn-shared')
    mkdirSync(join(sharedDst, 'web'), { recursive: true })
    cpSync(resolve(sharedRoot, 'package.json'), join(sharedDst, 'package.json'))
    for (const f of readdirSync(resolve(sharedRoot, 'web'))) {
      cpSync(resolve(sharedRoot, 'web', f), join(sharedDst, 'web', f))
    }

    const rnDst = join(projectDir, 'node_modules/@nucss/rn')
    mkdirSync(join(rnDst, 'web'), { recursive: true })
    cpSync(resolve(packageRoot, 'package.json'), join(rnDst, 'package.json'))
    for (const f of readdirSync(resolve(packageRoot, 'web'))) {
      cpSync(resolve(packageRoot, 'web', f), join(rnDst, 'web', f))
    }
    symlinkSync(resolve(packageRoot, 'node_modules/react'), join(projectDir, 'node_modules/react'))

    const script = `
      (async () => {
        const mod = await import('@nucss/rn');
        const jsxRt = await import('@nucss/rn/web/jsx-runtime');
        const boot = await import('@nucss/rn/bootstrap');
        const sheet = await import('@nucss/rn/sheet');
        const el = mod.CssView.render({ className: 'grid gap-4', 'data-state': 'open' }, null);
        console.log(JSON.stringify({
          exportCount: Object.keys(mod).length,
          bootFalse: boot.bootstrapRn() === false,
          sheetFalse: sheet.registerStyles('SGVsbG8=') === false,
          hasJsx: typeof jsxRt.jsx === 'function',
          divType: el.type,
          divClass: el.props.className,
        }));
      })().catch((err) => { console.error(err); process.exit(1); });
    `
    const run = spawnSync('node', ['-e', script], { cwd: projectDir, encoding: 'utf8' })
    expect(run.status, run.stderr).toBe(0)
    expect(JSON.parse(run.stdout.trim())).toEqual({
      exportCount: Object.keys(nativeExports).length,
      bootFalse: true,
      sheetFalse: true,
      hasJsx: true,
      divType: 'div',
      divClass: 'grid gap-4',
    })
  })

  test('CssView on Web caches a missing react-native require so SSR renders attempt lookup only once', () => {
    const projectDir = mkdtempSync(join(tmpdir(), 'nucss-rn-web-miss-'))
    tempDirs.push(projectDir)

    const sharedDst = join(projectDir, 'node_modules/@nucss/rn-shared')
    mkdirSync(join(sharedDst, 'web'), { recursive: true })
    cpSync(resolve(sharedRoot, 'package.json'), join(sharedDst, 'package.json'))
    for (const f of readdirSync(resolve(sharedRoot, 'web'))) {
      cpSync(resolve(sharedRoot, 'web', f), join(sharedDst, 'web', f))
    }

    const rnDst = join(projectDir, 'node_modules/@nucss/rn')
    mkdirSync(join(rnDst, 'web'), { recursive: true })
    cpSync(resolve(packageRoot, 'package.json'), join(rnDst, 'package.json'))
    for (const f of readdirSync(resolve(packageRoot, 'web'))) {
      cpSync(resolve(packageRoot, 'web', f), join(rnDst, 'web', f))
    }
    symlinkSync(resolve(packageRoot, 'node_modules/react'), join(projectDir, 'node_modules/react'))

    const script = `
      const Module = require('node:module');
      let rnLookups = 0;
      const origLoad = Module._load;
      Module._load = function (request, parent, isMain) {
        if (request === 'react-native') {
          rnLookups += 1;
          throw new Error('Cannot find module react-native');
        }
        return origLoad.apply(this, arguments);
      };
      const mod = require('@nucss/rn');
      const a = mod.CssView.render({ className: 'p-2' }, null);
      const b = mod.CssView.render({ className: 'p-4' }, null);
      const c = mod.CssView.render({ className: 'p-6' }, null);
      console.log(JSON.stringify({ rnLookups, types: [a.type, b.type, c.type] }));
    `
    const run = spawnSync('node', ['-e', script], { cwd: projectDir, encoding: 'utf8' })
    expect(run.status, run.stderr).toBe(0)
    expect(JSON.parse(run.stdout.trim())).toEqual({
      rnLookups: 1,
      types: ['div', 'div', 'div'],
    })
  })
})
