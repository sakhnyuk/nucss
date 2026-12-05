// The showcase's own bundler plugin (app.json `bundler.plugins`): `import code from './Example.tsx?source'` gives the
// file's text as a string, so a page shows the code that runs, in Debug and Release, and a saved edit reaches both
// the example and its code. When the file marks a region (`// #region example` … `// #endregion`, or the same as JSX
// comments, `{/* #region example */}` … `{/* #endregion */}`), only that region is shown, without its common
// indentation; otherwise the whole file.
import { readFileSync } from 'node:fs'
import { dirname, isAbsolute, resolve } from 'node:path'

const QUERY = '?source'
const REGION = /^\s*(?:\/\/ #region example|\{\/\* #region example \*\/\})\s*$/
const END = /^\s*(?:\/\/ #endregion|\{\/\* #endregion \*\/\})\s*$/

/** The text a page shows for a file's contents. */
export function excerpt(text: string): string {
  const lines = text.replace(/\r\n/g, '\n').split('\n')
  const start = lines.findIndex((line) => REGION.test(line))
  const picked = start < 0 ? lines : lines.slice(start + 1, lines.findIndex((line, i) => i > start && END.test(line)))
  while (picked.length > 0 && picked[0]!.trim() === '') picked.shift()
  while (picked.length > 0 && picked[picked.length - 1]!.trim() === '') picked.pop()
  const indents = picked.filter((line) => line.trim() !== '').map((line) => line.length - line.trimStart().length)
  const common = indents.length === 0 ? 0 : Math.min(...indents)
  return picked.map((line) => line.slice(common)).join('\n')
}

interface Context {
  addWatchFile(file: string): void
}

export default function sourcePlugin() {
  return {
    name: 'showcase-source',
    resolveId: {
      filter: { id: /\?source$/ },
      handler(id: string, importer: string | undefined) {
        const file = id.slice(0, -QUERY.length)
        const path = isAbsolute(file) ? file : resolve(importer === undefined ? process.cwd() : dirname(importer), file)
        return path + QUERY
      },
    },
    load: {
      filter: { id: /\?source$/ },
      handler(this: Context, id: string) {
        const file = id.slice(0, -QUERY.length)
        this.addWatchFile(file)
        const text = excerpt(readFileSync(file, 'utf8'))
        return { code: `export default ${JSON.stringify(text)}\n`, moduleType: 'js' as const }
      },
    },
  }
}
