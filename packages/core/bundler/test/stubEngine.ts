// A bundler plugin for the tests, listed after the CSS plugin: the sheet module's runtime (src/sheet.ts) is bundled
// as it is, but its `./engine` (the native engine object) is replaced by one that records what would be registered
// in `globalThis.__sheets`. It also records the `.css` modules of each chunk, in the order Rolldown runs them.
import type { Plugin } from 'rolldown'

export const chunks: string[][] = []

export default function stubEngine(): Plugin {
  return {
    name: 'stub-engine',
    resolveId(source, importer) {
      // The painters' face registry (a native object): what would be registered is recorded in `globalThis.__fonts`.
      if (source === './CssFonts.nitro' && importer !== undefined && importer.endsWith('/src/fonts.ts')) return '\0stub-fonts'
      return source === './engine' && importer !== undefined && importer.endsWith('/src/sheet.ts') ? '\0stub-engine' : null
    },
    load(id) {
      // The module NitroUI's bundler makes of an imported image makes a native `ImageLoader`: a plain object here.
      if (/nitro-ui-renderer\/src\/hybrids\.ts$/.test(id)) {
        return { code: 'export class ImageLoader { constructor(load) { this.load = load } }', moduleType: 'js' }
      }
      if (id === '\0stub-fonts') {
        const code =
          'export class CssFonts {\n' +
          '  setFaces(file, faces) { (globalThis.__fonts ??= []).push({ file, faces: JSON.parse(faces) }) }\n' +
          '  registerData(name, base64) { (globalThis.__fonts ??= []).push({ name, base64 }) }\n' +
          '}\n'
        return { code, moduleType: 'js' }
      }
      if (id !== '\0stub-engine') return null
      return { code: 'export function registerStyles(bytes) { globalThis.__sheets.push(Array.from(bytes)) }', moduleType: 'js' }
    },
    renderChunk(_code, chunk) {
      chunks.push(chunk.moduleIds.filter((id) => id.endsWith('.css')))
      return null
    },
  }
}
