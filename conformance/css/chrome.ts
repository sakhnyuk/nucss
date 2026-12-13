// The Chrome side: one HTML page per scenario, laid out in a long-lived headless Chrome over CDP (cdp.ts);
// a worker pool of pages evaluates every element's frame and hit-test points directly in the page.
//
// Page structure:
//   - the scenario CSS in a <style>, after a harness rule in the first-declared cascade layer
//     (`@layer nuc-harness { #nuc-root { width: Wpx; height: Hpx } }`), which loses to every rule of the scenario:
//     the root fills the viewport unless the scenario sizes it, as NLSolve(root, W, H) does in the engine;
//   - the root element inside an absolutely positioned flex wrapper at the page origin. The root is a flex item,
//     so it establishes a block formatting context: its children's margins do not collapse through it, as they
//     do not through the engine's layout root;
//   - `html { overflow: hidden }` (no scrollbars), body margin 0, viewport = scenario viewport (vw, vh, @media);
//   - text leaves: `font-size: 0; line-height: 0` on the element and `words` inline-block <i> of wordWidth x
//     lineHeight, vertical-align top, no spaces: wraps between words like the engine's measure function.
// A frame is getBoundingClientRect() minus the parent's (x, y relative to the parent's border box); an element
// that generates no box (display: none, or inside one) gets [0, 0, 0, 0], as in the engine.
import { Browser, type Page } from './cdp'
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

function measureExpression(hitPoints: [number, number][]): string {
  return `(() => {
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
const hits = ${JSON.stringify(hitPoints)}.map(([x, y]) => {
  const hit = document.elementFromPoint(x, y);
  const el = hit === null ? null : hit.closest('[data-id]');
  return el === null ? null : el.dataset.id;
});
const viewport = [document.documentElement.clientWidth, document.documentElement.clientHeight];
return { frames: out, viewport, hits };
})()`
}

export function scenarioHtml(sc: CssScenario, { script = true }: { script?: boolean } = {}): string {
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
  const inlineScript = script
    ? `\n<script>
const res = ${measureExpression((sc.hits ?? []).map((h) => h.at))};
const pre = document.createElement('pre');
pre.textContent = 'NUC' + 'BEGIN' + JSON.stringify(res) + 'NUC' + 'END';
document.body.appendChild(pre);
</script>`
    : ''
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
</head><body><div id="nuc-wrap">${node(sc.root, true)}</div>${inlineScript}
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

interface PageMeasurement {
  frames: Record<string, Frame>
  viewport: [number, number]
  hits: (string | null)[]
}

/** Lays out every scenario in a single headless Chrome browser over CDP, using `jobs` concurrent pages. */
export async function runChrome(
  scenarios: CssScenario[],
  _buildDir: string,
  jobs = 6,
): Promise<Record<string, ChromeResult>> {
  const results: Record<string, ChromeResult> = {}
  if (scenarios.length === 0) return results

  const browser = await Browser.launch()
  try {
    let next = 0
    let errors = 0
    let aborted = false
    const workerCount = Math.max(1, Math.min(jobs, scenarios.length))
    const worker = async () => {
      let page: Page | undefined
      let lastWidth = -1
      let lastHeight = -1
      try {
        while (next < scenarios.length) {
          const sc = scenarios[next++]!
          if (aborted) {
            results[sc.name] = { error: 'aborted after repeated Chrome CDP errors' }
            continue
          }
          const vp = sc.viewport ?? DEFAULT_VIEWPORT
          try {
            if (page === undefined) {
              page = await browser.newPage({ width: vp.width, height: vp.height })
              lastWidth = vp.width
              lastHeight = vp.height
            } else if (vp.width !== lastWidth || vp.height !== lastHeight) {
              await page.setEnvironment({ width: vp.width, height: vp.height })
              lastWidth = vp.width
              lastHeight = vp.height
            }
            const html = scenarioHtml(sc, { script: false })
            // Layout queries in measureExpression (getBoundingClientRect / elementFromPoint) force synchronous layout
            // without waiting for a composited animation frame, avoiding background-tab rAF throttling under headless CI.
            await page.setContent(html, { waitForFrame: false })
            const measured = await page.evaluate<PageMeasurement>(
              measureExpression((sc.hits ?? []).map((h) => h.at)),
            )
            results[sc.name] =
              measured.viewport[0] === vp.width && measured.viewport[1] === vp.height
                ? { frames: measured.frames, viewport: measured.viewport, hits: measured.hits }
                : {
                    viewport: measured.viewport,
                    error: `Chrome's viewport is ${measured.viewport.join('x')}, the scenario's ${vp.width}x${vp.height}`,
                  }
          } catch (error) {
            const message = error instanceof Error ? error.message : String(error)
            results[sc.name] = { error: message }
            console.error(`chrome: ${sc.name}: ${message}`)
            if (++errors >= 12) aborted = true
            // Recreate the page after an error so a wedged target cannot poison later scenarios.
            if (page !== undefined) {
              await page.close().catch(() => {})
              page = undefined
              lastWidth = -1
              lastHeight = -1
            }
          }
        }
      } finally {
        if (page !== undefined) await page.close().catch(() => {})
      }
    }
    await Promise.all(Array.from({ length: workerCount }, () => worker()))
  } finally {
    await browser.close()
  }
  return results
}
