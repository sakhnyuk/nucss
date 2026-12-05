// The list of cards every speed check of this repository uses (conformance/bench.ts, bench/src/bench/BenchScreen.tsx):
// per card a row (padding 12, gap 10, centred) with a 40 x 40 avatar, a column (flex 1, gap 2) holding a title of
// 3 words and a subtitle of 8, and on every third card a 24 x 24 badge. Here as scenarios of the two harnesses, for
// nuc-bench's recordings (export.ts):
//
// - `cardsProps`: NitroUI's `layout` prop on every node (an M1 scenario, run.ts, laid out by NitroUI's own
//   applyLayoutProps), expected from Yoga;
// - `cardsCss`: the same tree with classes and `BENCH_CSS` (a scenario of the Chrome harness, css/engine.ts),
//   expected from Chrome; `cardsCss(n, EXAMPLE_CSS…)` puts the bench app's gallery stylesheet around it.
import { el, text, type CNode, type CssScenario } from '../css/types'
import type { Scenario } from '../lib/types'
import { text as label, view, withIds, type Draft } from '../scenarios/helpers'

/** bench.ts's stylesheet (it imports it from here). `.selected` and `.roomy` are what its changes toggle. */
export const BENCH_CSS = `
:root { --gap: 8px; --pad: 12px; }
.list { display: flex; flex-direction: column; gap: var(--gap); padding: 12px; }
.card { display: flex; flex-direction: row; align-items: center; padding: var(--pad); gap: 10px; }
.card:nth-child(odd) { padding-left: 16px; }
.card:has(.badge) { padding-right: 20px; }
.avatar { width: 40px; height: 40px; flex-shrink: 0; }
.col { display: flex; flex-direction: column; flex: 1; min-width: 0; gap: 2px; }
.title { font-size: 16px; }
.subtitle { font-size: 13px; }
.badge { width: 24px; height: 24px; flex-shrink: 0; }
.selected { padding: 20px; }
.roomy { --gap: 16px; --pad: 20px; }
`

/** bench.ts's window. */
export const PROPS_VIEWPORT = { width: 430, height: 932 }
/** Headless Chrome's viewport is never narrower than 500. */
export const CSS_VIEWPORT = { width: 500, height: 932 }

export function cardsProps(n: number): Scenario {
  const cards: Draft[] = Array.from({ length: n }, (_, i) =>
    view(
      { flexDirection: 'row', alignItems: 'center', padding: 12, columnGap: 10 },
      [
        view({ width: 40, height: 40, flexShrink: 0 }, [], `avatar${i}`),
        view({ flexDirection: 'column', flexGrow: 1, flexShrink: 1, rowGap: 2 }, [label(3, undefined, `title${i}`), label(8, undefined, `subtitle${i}`)], `col${i}`),
        ...(i % 3 === 0 ? [view({ width: 24, height: 24, flexShrink: 0 }, [], `badge${i}`)] : []),
      ],
      `card${i}`,
    ),
  )
  return {
    name: `cards-props/${n}`,
    group: 'cards',
    viewport: PROPS_VIEWPORT,
    root: withIds(view({ flexDirection: 'column', padding: 12, rowGap: 8 }, cards, 'list')),
  }
}

/** The class of each part of a card. */
export interface CardClasses {
  list: string
  card: string
  avatar: string
  col: string
  title: string
  subtitle: string
  badge: string
}
export const BENCH_CLASSES: CardClasses = { list: 'list', card: 'card', avatar: 'avatar', col: 'col', title: 'title', subtitle: 'subtitle', badge: 'badge' }
/** The gallery's classes for the same list (bench/src/gallery/css/12-bench.css, bench/src/gallery/BenchCss.tsx). */
export const EXAMPLE_CLASSES: CardClasses = { list: 'bn-list', card: 'bn-card', avatar: 'bn-avatar', col: 'bn-col', title: 'bn-title', subtitle: 'bn-sub', badge: 'bn-badge' }

export function cardsTree(n: number, c: CardClasses = BENCH_CLASSES): CNode {
  const card = (i: number): CNode => ({
    ...el(
      c.card,
      { ...el(c.avatar), id: `avatar${i}` },
      { ...el(c.col, { ...text(c.title, 3), id: `title${i}` }, { ...text(c.subtitle, 8), id: `subtitle${i}` }), id: `col${i}` },
      ...(i % 3 === 0 ? [{ ...el(c.badge), id: `badge${i}` }] : []),
    ),
    id: `card${i}`,
  })
  return { ...el('root', { ...el(c.list, ...Array.from({ length: n }, (_, i) => card(i))), id: 'list' }), id: 'root' }
}

export function cardsCss(n: number, name = `cards-css/${n}`, css = BENCH_CSS, classes = BENCH_CLASSES): CssScenario {
  return { name, css, viewport: CSS_VIEWPORT, root: cardsTree(n, classes) }
}
