// `@font-face` against Chrome, by text widths: the test fonts' faces differ in advance width
// (scripts/gen-test-fonts.py), so the width of a text says which face drew it.
//
//   cd conformance/css && bun fonts.ts
//
// 1. Font matching. Every case of packages/nitro-ui/test/vectors/font-match.txt (what the Swift and Kotlin
//    matchers are tested against) is given to Chrome: each face of a case is an `@font-face` rule with the case's
//    descriptors and one of the stand-in fonts NucSlot-0…3 (advance 300, 500, 700, 900 of 1000), each `want` a text
//    with that weight, style and width. The face Chrome draws with (its advance) must be the one the vectors name.
//    What the vectors say about axes and synthesis is not read here (the stand-ins are static fonts).
// 2. The probe. bench/harness/fonts-probe.css — the stylesheet bench/harness/fonts.harness.tsx renders on iOS and
//    Android — with the texts of bench/harness/fonts/probe.json: Chrome's width of each must be the `em` the file
//    gives (0.05 px), and its line 1em high. The compiler must take the stylesheet without a warning and list its
//    faces.
//
// Exit status 1 when anything differs.
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { compile, stylesheetAssets } from '../../packages/nitro-ui/bundler/compiler'
import { Browser } from './cdp'

const slots = resolve(import.meta.dir, 'fonts')
const harness = resolve(import.meta.dir, '../../bench/harness')
const dataUrl = (file: string): string => `data:font/${file.endsWith('.otf') ? 'otf' : 'ttf'};base64,${readFileSync(file).toString('base64')}`
const SLOT_ADVANCES = [300, 500, 700, 900]
const SIZE = 100
const TEXT = 'aaaaaaaaaa'

interface Want { line: string; weight: string; style: string; stretch: string; index: number }
interface Case { name: string; faces: string[][]; wants: Want[] }

function vectors(): Case[] {
  const text = readFileSync(resolve(import.meta.dir, '../../packages/nitro-ui/test/vectors/font-match.txt'), 'utf8')
  const cases: Case[] = []
  for (const line of text.split('\n')) {
    const words = line.split(' ').filter((word) => word !== '')
    const current = cases.at(-1)
    if (words[0] === 'case') cases.push({ name: words.slice(1).join(' '), faces: [], wants: [] })
    else if (words[0] === 'face') current!.faces.push(words)
    else if (words[0] === 'want') current!.wants.push({ line, weight: words[1]!, style: words[2]!, stretch: words[3]!, index: Number(words[5]) })
  }
  return cases
}

/** `oblique:10:20` of the vectors as CSS. */
const faceStyle = (word: string): string => (word.startsWith('oblique') ? `oblique ${word.split(':').slice(1).map((angle) => `${angle}deg`).join(' ')}` : word)

const cases = vectors()
let differ = 0
let compared = 0
const browser = await Browser.launch()
try {
  console.log(await browser.version())
  // 1. Matching.
  const rules: string[] = []
  const spans: string[] = []
  cases.forEach((c, k) => {
    if (c.faces.length > SLOT_ADVANCES.length) throw new Error(`${c.name}: more faces than stand-in fonts`)
    c.faces.forEach((face, i) => {
      rules.push(`@font-face { font-family: "case${k}"; src: url("${dataUrl(resolve(slots, `NucSlot-${i}.ttf`))}"); font-weight: ${face[1]} ${face[2]}; font-style: ${faceStyle(face[3]!)}; font-stretch: ${face[4]}% ${face[5]}%; }`)
    })
    c.wants.forEach((want, w) => {
      spans.push(`<span id="m${k}_${w}" style="position:absolute;white-space:nowrap;font-size:${SIZE}px;font-synthesis:none;font-family:'case${k}';font-weight:${want.weight};font-style:${want.style};font-stretch:${want.stretch}%">${TEXT}</span>`)
    })
  })
  const page = await browser.newPage({ width: 800, height: 600 })
  await page.setContent(`<!doctype html><html><head><style>${rules.join('\n')}</style></head><body>${spans.join('')}</body></html>`)
  await page.evaluate('document.fonts.ready.then(() => true)')
  const widths = await page.evaluate<Record<string, number>>(
    `Object.fromEntries([...document.querySelectorAll('span')].map((s) => [s.id, s.getBoundingClientRect().width]))`,
  )
  cases.forEach((c, k) => {
    c.wants.forEach((want, w) => {
      compared++
      const advance = (widths[`m${k}_${w}`]! / TEXT.length / SIZE) * 1000
      const drawn = SLOT_ADVANCES.findIndex((a) => Math.abs(a - advance) < 1)
      if (drawn !== want.index) {
        differ++
        console.log(`DIFFERS matching, ${c.name}: \`${want.line}\`: Chrome drew face ${drawn} (advance ${advance.toFixed(1)})`)
      }
    })
  })
  console.log(`matching: ${compared} requests of ${cases.length} cases`)
  await page.close()

  // 2. The probe stylesheet.
  const css = readFileSync(resolve(harness, 'fonts-probe.css'), 'utf8')
  const probe: { cases: { name: string; className: string; text: string; em: number; size: number; inherit?: boolean }[] } = JSON.parse(readFileSync(resolve(harness, 'fonts/probe.json'), 'utf8'))
  const source = [{ name: 'harness/fonts-probe.css', css }]
  const compiled = compile(source, { locate: (_, url) => url, load: () => { throw new Error('no imports') } })
  if (!compiled.ok || compiled.warnings.length > 0) {
    differ++
    console.log(`DIFFERS the compiler on fonts-probe.css:\n${[...compiled.errors, ...compiled.warnings].map((d) => d.text).join('\n')}`)
  }
  const faces = stylesheetAssets(source, { locate: (_, url) => url, load: () => { throw new Error('no imports') } }).fonts
  const declared = (css.replace(/\/\*[\s\S]*?\*\//g, '').match(/@font-face/g) ?? []).length
  if (faces.length !== declared) {
    differ++
    console.log(`DIFFERS the compiler lists ${faces.length} faces of fonts-probe.css's ${declared}`)
  }
  // Chrome gets the files as data: URLs; the one that doesn't exist stays a URL that fails to load.
  const inlined = css.replace(/url\("\.\/([^"]+)"\)/g, (whole, file: string) => (file.includes('missing') ? whole : `url("${dataUrl(resolve(harness, file))}")`))
  const texts = probe.cases
    .map((c, i) => (c.inherit === true
      ? `<div class="ff ${c.className}" style="position:absolute"><span id="p${i}" style="white-space:nowrap">${c.text}</span></div>`
      : `<span id="p${i}" class="ff ${c.className}" style="position:absolute;white-space:nowrap">${c.text}</span>`))
    .join('')
  const second = await browser.newPage({ width: 800, height: 600 })
  await second.setContent(`<!doctype html><html><head><style>${inlined}</style></head><body>${texts}</body></html>`)
  await second.evaluate('document.fonts.ready.then(() => true)')
  const boxes = await second.evaluate<Record<string, [number, number]>>(
    `Object.fromEntries([...document.querySelectorAll('span')].map((s) => { const r = s.getBoundingClientRect(); return [s.id, [r.width, r.height]] }))`,
  )
  probe.cases.forEach((c, i) => {
    compared++
    const [width, height] = boxes[`p${i}`]!
    if (Math.abs(width - c.em * c.size) > 0.05 || Math.abs(height - c.size) > 0.05) {
      differ++
      console.log(`DIFFERS probe, ${c.name} (.${c.className}): Chrome ${width.toFixed(2)} × ${height.toFixed(2)}, the file says ${(c.em * c.size).toFixed(2)} × ${c.size}`)
    }
  })
  console.log(`probe: ${probe.cases.length} texts, ${faces.length} faces`)
  await second.close()
} finally {
  await browser.close()
}
console.log(differ === 0 ? `${compared} of ${compared} the same` : `${differ} of ${compared} differ`)
process.exit(differ === 0 ? 0 : 1)
