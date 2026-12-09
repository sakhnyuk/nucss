// The Chrome side: one HTML page per scenario, laid out by headless Chrome (`--headless=new --dump-dom`); a script
// at the end of the page writes every element's frame into the DOM, which the dump carries back.
//
// Page structure:
//   - the scenario CSS in a <style>, after a harness rule in the first-declared cascade layer
//     (`@layer nuc-harness { #nuc-root { width: Wpx; height: Hpx } }`), which loses to every rule of the scenario:
//     the root fills the viewport unless the scenario sizes it, as NLSolve(root, W, H) does in the engine;
//   - the root element inside an absolutely positioned flex wrapper at the page origin. The root is a flex item,
//     so it establishes a block formatting context: its children's margins do not collapse through it, as they
//     do not through the engine's layout root;
//   - `html { overflow: hidden }` (no scrollbars), body margin 0, window size = viewport (vw, vh, @media);
//   - text leaves: `font-size: 0; line-height: 0` on the element and `words` inline-block <i> of wordWidth x
//     lineHeight, vertical-align top, no spaces: wraps between words like the engine's measure function.
// A frame is getBoundingClientRect() minus the parent's (x, y relative to the parent's border box); an element
// that generates no box (display: none, or inside one) gets [0, 0, 0, 0], as in the engine.
import { mkdirSync, rmSync } from 'node:fs'
import { resolve } from 'node:path'
import {
  DEFAULT_LINE_HEIGHT,
  DEFAULT_VIEWPORT,
  DEFAULT_WORD_WIDTH,
  type CNode,
  flatten,
  inlineStyle,
  type CssScenario,
  type Frame,
} from './types'

export const CHROME = process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'

const escapeAttr = (s: string) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;')

export function scenarioHtml(sc: CssScenario): string {
  flatten(sc.root) // assigns ids
  const vp = sc.viewport ?? DEFAULT_VIEWPORT
  const ww = sc.text?.wordWidth ?? DEFAULT_WORD_WIDTH
  const lh = sc.text?.lineHeight ?? DEFAULT_LINE_HEIGHT
  const word =
    `<i style="display:inline-block!important;width:${ww}px!important;height:${lh}px!important;` +
    `vertical-align:top!important;margin:0!important;padding:0!important;border:0!important"></i>`
  const node = (n: CNode, isRoot: boolean): string => {
    const attrs = [`class="${escapeAttr(n.cls)}"`, `data-id="${escapeAttr(n.id!)}"`]
    if (isRoot) attrs.push('id="nuc-root"')
    if (n.scroll) attrs.push('data-scroll="1"')
    for (const [k, v] of Object.entries(n.attrs ?? {})) attrs.push(`${k}="${escapeAttr(v)}"`)
    if (n.disabled === true) attrs.push('disabled')
    if (n.readOnly === true) attrs.push('readonly')
    if (n.inert === true) attrs.push('inert')
    const style = n.layout !== undefined ? inlineStyle(n.layout) : ''
    if (n.tag === 'input') return `<input ${attrs.join(' ')}${style ? ` style="${escapeAttr(style)}"` : ''}>`
    if (n.words !== undefined) {
      attrs.push(`style="${escapeAttr([style, 'font-size:0!important;line-height:0!important'].filter(Boolean).join(';'))}"`)
      return `<div ${attrs.join(' ')}>${word.repeat(n.words)}</div>`
    }
    const tag = n.tag ?? 'div'
    if (style) attrs.push(`style="${escapeAttr(style)}"`)
    return `<${tag} ${attrs.join(' ')}>${(n.children ?? []).map((c) => node(c, false)).join('')}</${tag}>`
  }
  if (sc.css.includes('</style')) throw new Error('scenario CSS contains </style')
  const doc = [
    ...(sc.document?.cls ? [`class="${escapeAttr(sc.document.cls)}"`] : []),
    ...Object.entries(sc.document?.attrs ?? {}).map(([k, v]) => `${k}="${escapeAttr(v)}"`),
  ].join(' ')
  return `<!doctype html>
<html${doc ? ` ${doc}` : ''}><head><meta charset="utf-8">
<style>
@layer nuc-harness { #nuc-root { width: ${vp.width}px; height: ${vp.height}px; } }
html { overflow: hidden; }
body { margin: 0; }
/* iOS scroll indicators take no room: neither do Chrome's scrollbars here. */
* { scrollbar-width: none; }
#nuc-wrap { position: absolute; left: 0; top: 0; display: flex; align-items: flex-start; }
</style>
<style>
${sc.css}
</style>
</head><body><div id="nuc-wrap">${node(sc.root, true)}</div>
<script>
const out = {};
for (const el of document.querySelectorAll('[data-id]')) {
  if (el.getClientRects().length === 0) { out[el.dataset.id] = [0, 0, 0, 0]; continue; }
  const r = el.getBoundingClientRect();
  // Relative to the nearest ancestor with a box: a \`display: contents\` parent has none (the engine's view of it spans
  // that ancestor's box from its corner).
  let parent = el.parentElement;
  while (parent.getClientRects().length === 0 && parent.parentElement) parent = parent.parentElement;
  const p = parent.getBoundingClientRect();
  out[el.dataset.id] = [r.left - p.left, r.top - p.top, r.width, r.height];
  // A scroll container's scrollable area, compared with the engine's content node: [border left, border top,
  // scrollWidth, scrollHeight].
  if (el.dataset.scroll) out[el.dataset.id + ':scroll'] = [el.clientLeft, el.clientTop, el.scrollWidth, el.scrollHeight];
}
// Where a press lands: the element hit at each point (its nearest element with an id), or null.
const hits = ${JSON.stringify((sc.hits ?? []).map((h) => h.at))}.map(([x, y]) => {
  const hit = document.elementFromPoint(x, y);
  const el = hit === null ? null : hit.closest('[data-id]');
  return el === null ? null : el.dataset.id;
});
const pre = document.createElement('pre');
const viewport = [document.documentElement.clientWidth, document.documentElement.clientHeight];
pre.textContent = 'NUC' + 'BEGIN' + JSON.stringify({ frames: out, viewport, hits }) + 'NUC' + 'END';
document.body.appendChild(pre);
</script>
</body></html>
`
}

export async function chromeVersion(): Promise<string> {
  return (await Bun.$`${CHROME} --version`.quiet().text()).trim()
}

export interface ChromeResult {
  frames?: Record<string, Frame>
  /** The page's viewport (documentElement client size): must equal the scenario's viewport. */
  viewport?: [number, number]
  /** The element hit at each of the scenario's `hits` points. */
  hits?: (string | null)[]
  error?: string
}

const chromeArgs = (profile: string, width: number, height: number, url: string) => [
  CHROME,
  '--headless=new',
  '--disable-gpu',
  '--no-first-run',
  '--no-default-browser-check',
  '--disable-extensions',
  '--use-mock-keychain',
  '--hide-scrollbars',
  '--force-device-scale-factor=1',
  `--user-data-dir=${profile}`,
  `--window-size=${width},${height}`,
  '--dump-dom',
  url,
]

async function dumpDom(args: string[]): Promise<string> {
  const proc = Bun.spawn(args, { stdout: 'pipe', stderr: 'pipe' })
  const timer = setTimeout(() => proc.kill(), 60_000)
  const dom = await new Response(proc.stdout).text()
  await proc.exited
  clearTimeout(timer)
  return dom
}

/**
 * Headless Chrome's --window-size is the window's outer size: on this machine the page's viewport came out
 * 87 px shorter and never narrower than 500 px. Measure the height difference once; scenarios must be at least
 * 500 wide (checked per page: a viewport mismatch is reported as an error).
 */
async function calibrate(buildDir: string): Promise<number> {
  const file = resolve(buildDir, 'html', 'calibrate.html')
  await Bun.write(file, '<!doctype html><script>document.write("VP" + innerHeight + "VP")</script>')
  const profile = resolve(buildDir, 'chrome-profile-calibrate')
  const dom = await dumpDom(chromeArgs(profile, 600, 600, `file://${file}`))
  rmSync(profile, { recursive: true, force: true })
  const m = dom.match(/VP(\d+)VP/)
  if (!m) throw new Error('Chrome calibration page gave no viewport')
  return 600 - Number(m[1])
}

/** Lays out every scenario in Chrome, `jobs` processes at a time, each with its own profile directory. */
export async function runChrome(
  scenarios: CssScenario[],
  buildDir: string,
  jobs = 6,
): Promise<Record<string, ChromeResult>> {
  const htmlDir = resolve(buildDir, 'html')
  mkdirSync(htmlDir, { recursive: true })
  const extraHeight = await calibrate(buildDir)
  const results: Record<string, ChromeResult> = {}
  let next = 0
  const worker = async (slot: number) => {
    const profile = resolve(buildDir, `chrome-profile-${slot}`)
    while (next < scenarios.length) {
      const sc = scenarios[next++]
      const vp = sc.viewport ?? DEFAULT_VIEWPORT
      const file = resolve(htmlDir, sc.name.replace(/[^a-z0-9]+/gi, '_') + '.html')
      await Bun.write(file, scenarioHtml(sc))
      const dom = await dumpDom(chromeArgs(profile, vp.width, vp.height + extraHeight, `file://${file}`))
      const m = dom.match(/NUCBEGIN(.*?)NUCEND/s)
      if (!m) {
        results[sc.name] = { error: 'no frames in the dumped DOM' }
        continue
      }
      const { frames, viewport, hits } = JSON.parse(m[1]) as {
        frames: Record<string, Frame>
        viewport: [number, number]
        hits: (string | null)[]
      }
      results[sc.name] =
        viewport[0] === vp.width && viewport[1] === vp.height
          ? { frames, viewport, hits }
          : { viewport, error: `Chrome's viewport is ${viewport.join('x')}, the scenario's ${vp.width}x${vp.height}` }
    }
    rmSync(profile, { recursive: true, force: true })
  }
  await Promise.all(Array.from({ length: Math.min(jobs, scenarios.length) }, (_, i) => worker(i)))
  return results
}
