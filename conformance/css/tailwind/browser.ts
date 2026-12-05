// The browser side of the value checks: many fixtures on one page of headless Chrome, read in one go — every
// element's frame, as chrome.ts reads it, and the computed styles values.ts compares.
import type { Page } from '../cdp'
import { flatten, type CNode, type Frame } from '../types'
import { BROWSER_PROPERTIES, type BrowserNode } from '../values'

export interface Case {
  /** Unique on the page; a node's id is `<case id>/<node id>`. */
  id: string
  tree: CNode
}

export interface BrowserRead {
  frames: Record<string, Frame>
  nodes: Record<string, BrowserNode>
}

const escapeAttr = (s: string) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;')

function html(css: string, cases: Case[]): string {
  if (css.includes('</style')) throw new Error('the stylesheet contains </style')
  const element = (prefix: string, n: CNode): string => {
    const attrs = [`class="${escapeAttr(n.cls)}"`, `data-id="${escapeAttr(`${prefix}/${n.id!}`)}"`]
    if (n.states !== undefined && n.states.length > 0) attrs.push(`data-states="${n.states.join(' ')}"`)
    for (const [k, v] of Object.entries(n.attrs ?? {})) attrs.push(`${k}="${escapeAttr(v)}"`)
    if (n.inert === true) attrs.push('inert')
    if (n.styledText) return `<div ${attrs.join(' ')} data-text="1">Sample text</div>`
    return `<div ${attrs.join(' ')}>${(n.children ?? []).map((c) => element(prefix, c)).join('')}</div>`
  }
  const roots = cases.map((c) => {
    flatten(c.tree) // assigns ids
    return `<div class="nuc-wrap">${element(c.id, c.tree)}</div>`
  })
  // As chrome.ts: each root is a flex item of an absolutely positioned wrapper at the page's origin, so it is its
  // own block formatting context, as the engine's layout root is.
  return `<!doctype html>
<html><head><meta charset="utf-8">
<style>
/* A browser draws its own focus ring on a focused element; a native view has none. In the first layer, so that
   every outline the stylesheet declares still wins. */
@layer nuc-page { :focus, :focus-visible { outline: none; } }
html { overflow: hidden; }
body { margin: 0; }
.nuc-wrap { position: absolute; left: 0; top: 0; display: flex; align-items: flex-start; }
</style>
<style>
${css}
</style>
</head><body>${roots.join('\n')}</body></html>`
}

// Runs in the page. Styles first; then every transform is taken off and the frames are read, so a frame is the
// box layout gave the element, as the engine's is (`getBoundingClientRect` follows transforms).
const READ = `(() => {
  const properties = ${JSON.stringify(BROWSER_PROPERTIES)};
  const elements = [...document.querySelectorAll('[data-id]')];
  const out = {};
  for (const el of elements) {
    const cs = getComputedStyle(el);
    const style = {};
    for (const p of properties) style[p] = cs.getPropertyValue(p);
    out[el.dataset.id] = { style, text: el.dataset.text === '1' };
  }
  const flat = document.createElement('style');
  flat.textContent = '* { transform: none !important; translate: none !important; rotate: none !important; scale: none !important; zoom: 1 !important; }';
  document.head.appendChild(flat);
  for (const el of elements) {
    if (el.getClientRects().length === 0) { out[el.dataset.id].frame = [0, 0, 0, 0]; continue; }
    const r = el.getBoundingClientRect();
    const p = el.parentElement.getBoundingClientRect();
    out[el.dataset.id].frame = [r.left - p.left, r.top - p.top, r.width, r.height];
  }
  flat.remove();
  return JSON.stringify(out);
})()`

/** What `@media (hover)` and `(pointer)` say on the page: it must be a phone's, as the engine's environment is. */
export async function pointerOf(page: Page): Promise<{ hover: boolean; coarse: boolean }> {
  return page.evaluate<{ hover: boolean; coarse: boolean }>(`({ hover: matchMedia('(hover: hover)').matches, coarse: matchMedia('(pointer: coarse)').matches })`)
}

export async function readBrowser(page: Page, css: string, cases: Case[]): Promise<BrowserRead> {
  await page.setContent(html(css, cases))
  if (cases.some((c) => flatten(c.tree).some((n) => n.states !== undefined && n.states.length > 0))) {
    // The forced states, and `:focus-within` on everything around a focused element, as focus gives it.
    await page.forceStates([
      ['[data-states]', ['hover', 'active', 'focus', 'focus-visible', 'focus-within']],
      ['.nuc-wrap :has([data-states~="focus"])', ['focus-within']],
    ])
  }
  const read = JSON.parse(await page.evaluate<string>(READ)) as Record<string, { style: Record<string, string>; text: boolean; frame: Frame }>
  const frames: Record<string, Frame> = {}
  const nodes: Record<string, BrowserNode> = {}
  for (const [id, node] of Object.entries(read)) {
    frames[id] = node.frame
    nodes[id] = { style: node.style, width: node.frame[2], height: node.frame[3], text: node.text }
  }
  return { frames, nodes }
}

/** Whether Chrome takes each declaration (`CSS.supports`): what tells a valid arbitrary value from a typo. */
export async function supported(page: Page, declarations: [property: string, value: string][]): Promise<boolean[]> {
  return page.evaluate<boolean[]>(`${JSON.stringify(declarations)}.map(([p, v]) => CSS.supports(p, v))`)
}
