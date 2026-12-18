// The stylesheets the timing scripts use: one small file, the gallery, the gallery ten times over.
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import type { Source } from '../compiler'
import { gallerySources } from '../test/app'

export const repo = resolve(import.meta.dir, '../../../..')

export function sheets(): { name: string; sources: Source[] }[] {
  const gallery = gallerySources()
  const small = ['packages/nitro-ui/base.css', 'bench/src/gallery/css/01-overview.css'].map((name) => ({ name, css: readFileSync(resolve(repo, name), 'utf8') }))
  // Ten copies as ten times the files: the same rules again, under other file names.
  const large = Array.from({ length: 10 }, (_, copy) => gallery.map((source) => ({ name: source.name.replace(/\.css$/, `.${copy}.css`), css: source.css }))).flat()
  return [{ name: 'small (base + overview)', sources: small }, { name: 'gallery', sources: gallery }, { name: 'gallery x10', sources: large }]
}

export function summary(times: number[]): string {
  const sorted = [...times].sort((a, b) => a - b)
  const median = sorted[Math.floor(sorted.length / 2)]!
  return `${median.toFixed(2)} (${sorted[0]!.toFixed(2)}–${sorted.at(-1)!.toFixed(2)})`
}
