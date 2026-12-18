// The plugin stops a build whose layout engine is not nucss's, with a sentence that names `app.json` and the fix:
// without it the first sign is a linker error in the native build.
import { afterEach, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import factory, { checkLayoutEngine, cssPlugin } from '../index'
import { app, type App } from './app'

const version = (JSON.parse(readFileSync(resolve(import.meta.dir, '../../package.json'), 'utf8')) as { version: string }).version

let made: App | undefined
afterEach(() => {
  made?.remove()
  made = undefined
})

/** An installed package `name` in the fixture app; `engine` makes it nucss's layout provider. */
function installed(name: string, packageVersion: string, engine: boolean): Record<string, string> {
  const files: Record<string, string> = { [`node_modules/${name}/package.json`]: JSON.stringify({ name, version: packageVersion }) }
  if (engine && name.endsWith('/layout') && name.split('/').length === 3) {
    files[`node_modules/${name}/package.json`] = JSON.stringify({ name: 'nucss-layout-provider', version: packageVersion })
    const parent = name.slice(0, -'/layout'.length)
    files[`node_modules/${parent}/package.json`] = JSON.stringify({ name: parent, exports: { './layout/package.json': './layout/package.json' } })
  }
  if (engine) files[`node_modules/${name}/include/NitroLayoutCss.h`] = '#pragma once\n'
  return files
}

test('the app\'s own engine at this package\'s version passes, under any package name', () => {
  made = app({ 'app.json': '{ "name": "App", "layoutEngine": "@nucss/nitro-ui/layout" }', ...installed('@nucss/nitro-ui/layout', version, true) })
  expect(() => checkLayoutEngine(made!.root)).not.toThrow()
  made.remove()
  made = app({ 'app.json': '{ "name": "App", "layoutEngine": "@other-scope/module/layout" }', ...installed('@other-scope/module/layout', version, true) })
  expect(() => checkLayoutEngine(made!.root)).not.toThrow()
})

test('the private manifest alone is not an engine', () => {
  const files = installed('@nucss/nitro-ui/layout', version, true)
  delete files['node_modules/@nucss/nitro-ui/layout/include/NitroLayoutCss.h']
  made = app({ 'app.json': '{ "layoutEngine": "@nucss/nitro-ui/layout" }', ...files })
  expect(() => checkLayoutEngine(made!.root)).toThrow('not the bundled CSS provider')
})

test('a leftover standalone engine cannot mask an incomplete migration', () => {
  made = app({ 'app.json': '{ "name": "App", "layoutEngine": "@nucss/layout" }', ...installed('@nucss/layout', version, true) })
  expect(() => checkLayoutEngine(made!.root)).toThrow('Set "layoutEngine": "@nucss/nitro-ui/layout"')
})

test('no layoutEngine: the default engine is named, with the fix', () => {
  made = app({ 'app.json': '{ "name": "App" }', ...installed('@nucss/nitro-ui/layout', version, true) })
  expect(() => checkLayoutEngine(made!.root)).toThrow('app.json has no "layoutEngine", so the app is built with NitroUI\'s default layout engine, which is not the bundled CSS provider. Set "layoutEngine": "@nucss/nitro-ui/layout", then run `nitro-ui prepare` and build the app again.')
})

test('another provider: named, with the fix', () => {
  made = app({ 'app.json': '{ "name": "App", "layoutEngine": "nitro-ui-layout-yoga" }', ...installed('nitro-ui-layout-yoga', '0.4.0', false) })
  expect(() => checkLayoutEngine(made!.root)).toThrow('app.json\'s "layoutEngine" is "nitro-ui-layout-yoga", which is not the bundled CSS provider. Set "layoutEngine": "@nucss/nitro-ui/layout"')
})

test('the engine is named and is not among the app\'s own packages (an isolated install)', () => {
  made = app({ 'app.json': '{ "name": "App", "layoutEngine": "@nucss/nitro-ui/layout" }' })
  expect(() => checkLayoutEngine(made!.root)).toThrow(`the app cannot resolve this provider. Install @nucss/nitro-ui@${version} in the app.`)
})

test('the engine of another version than this package is two builds', () => {
  made = app({ 'app.json': '{ "name": "App", "layoutEngine": "@nucss/nitro-ui/layout" }', ...installed('@nucss/nitro-ui/layout', '0.0.1', true) })
  expect(() => checkLayoutEngine(made!.root)).toThrow(`the layout engine "@nucss/nitro-ui/layout" is 0.0.1 and @nucss/nitro-ui is ${version}. They are one build`)
})

test('the plugin checks when it is made: as app.json lists it, and wrapped by another package', () => {
  made = app({ 'app.json': '{ "name": "App" }' })
  const context = { root: made.root, platform: 'ios', mode: 'development' } as const
  expect(() => factory(context)).toThrow('app.json has no "layoutEngine"')
  expect(() => cssPlugin(context, { preprocess: (input) => ({ css: input.css }) })).toThrow('app.json has no "layoutEngine"')
})

test('a folder without app.json is not an app of NitroUI\'s CLI: nothing is checked', () => {
  made = app({})
  expect(() => checkLayoutEngine(made!.root)).not.toThrow()
})
