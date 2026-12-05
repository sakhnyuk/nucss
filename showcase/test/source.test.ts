import { expect, test } from 'bun:test'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import sourcePlugin, { excerpt } from '../bundler/source'

test('a whole file when it marks no region, without blank edges', () => {
  expect(excerpt('\nconst a = 1\n\n')).toBe('const a = 1')
})

test('only the marked region, dedented', () => {
  const text = ['import x', '', 'function A() {', '  return (', '    // #region example', '    <View className="flex">', '      <Text />', '    </View>', '    // #endregion', '  )', '}'].join('\n')
  expect(excerpt(text)).toBe('<View className="flex">\n  <Text />\n</View>')
})

test('a region marked with JSX comments', () => {
  const text = ['<View>', '  {/* #region example */}', '  <Tile />', '  {/* #endregion */}', '</View>'].join('\n')
  expect(excerpt(text)).toBe('<Tile />')
})

test('resolves beside the importer and loads the text as a module, watching the file', () => {
  const dir = mkdtempSync(join(tmpdir(), 'showcase-source-'))
  const file = join(dir, 'Example.tsx')
  writeFileSync(file, 'export const a = "b"\n')
  const plugin = sourcePlugin()
  const id = plugin.resolveId.handler('./Example.tsx?source', join(dir, 'Page.tsx'))
  expect(id).toBe(`${file}?source`)
  const watched: string[] = []
  const loaded = plugin.load.handler.call({ addWatchFile: (f: string) => watched.push(f) }, id)
  expect(watched).toEqual([file])
  expect(loaded.code).toBe('export default "export const a = \\"b\\""\n')
  // An edit is read at the next load.
  writeFileSync(file, 'changed\n')
  expect(plugin.load.handler.call({ addWatchFile: () => {} }, id).code).toBe('export default "changed"\n')
})
