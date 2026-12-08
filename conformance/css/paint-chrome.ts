// Chrome's answers for the paint checks that the frame and value harnesses can't ask: motion timing under
// a forced state, values in flight at a set time. Each check is a page, a probe in the page and the value the
// engine's own test asserts (named beside it): a check that differs from its expectation fails the run.
//
//   cd conformance/css && bun paint-chrome.ts [--filter <name>]
//
// Chrome over the DevTools protocol (cdp.ts), 500 x 300, light, no reduced motion.
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Browser, type ForcedState, type Page } from './cdp'
import { redExtent, underline } from './lines'
import { pixelAt, readPng } from './png'

interface Check {
  name: string
  /** Where the engine asserts the same value. */
  engine: string
  css: string
  body: string
  /** States forced on the elements a selector matches, before `probe`. */
  force?: [string, ForcedState[]][]
  /** A JavaScript expression (may be a promise) whose JSON value is compared with `expect`; none with `pixels`, `lines` or `red`. */
  probe?: string
  expect: unknown
  /** `prefers-color-scheme: dark`. */
  dark?: boolean
  /** Device pixels per CSS px (1 if absent): `pixels` reads the device pixel under each point, as on a phone's screen. */
  scale?: number
  /**
   * Pixels instead of `probe`: the element `selector`'s color at each point (CSS px from its top left), as
   * `0xAARRGGBB` drawn over white; `expect` lists them. The same points are read from the app's views
   * (bench/harness/paint.harness.tsx).
   */
  pixels?: { selector: string; points: [number, number][] }
  /** The underline of a text of red lines under black glyphs: `[thickness, gap below the glyphs]` in px (`lines.ts`). */
  lines?: { selector: string }
  /** The height of what is drawn red in the element, px (`lines.ts` `redExtent`), within 2px of `expect`. */
  red?: { selector: string }
}

const timing = (selector: string): string =>
  `document.querySelector(${JSON.stringify(selector)}).getAnimations().map((a) => [a.animationName, a.effect.getTiming().duration])`

/** The points read in a `.np-flat` pair of boxes (bench/harness/paint-probe.css), and the colors they take. */
const FLAT_POINTS: [number, number][] = [[70, 50], [70, 60], [70, 80], [70, 100], [70, 120], [70, 150], [123, 100], [5, 5]]
/** The points read after the tilted box of a `.np-flat-p` pair moved (`.np-flat-up`). */
const FLAT_MOVED_POINTS: [number, number][] = [[70, 13], [70, 17], [70, 60], [70, 100], [5, 5]]
const R = 0xffff0000
const B = 0xff0000ff
const W = 0xffffffff

const CHECKS: Check[] = [
  {
    name: 'state-var/animation-duration',
    engine: 'crates/nucss-engine/tests/motion.rs an_animation_duration_from_a_state_rules_custom_property_follows_the_state',
    css: `@keyframes enter { from { opacity: 0 } }
.a:active { --d: 75ms; } .a { animation: enter var(--d, 150ms) infinite; }
.card { animation: enter var(--d, 150ms) infinite; }`,
    body: '<div class="a">a</div><div class="card">card</div>',
    probe: `[${timing('.a')}, ${timing('.card')}]`,
    expect: [[['enter', 150]], [['enter', 150]]],
  },
  {
    name: 'state-var/animation-duration-pressed',
    engine: 'crates/nucss-engine/tests/motion.rs an_animation_duration_from_a_state_rules_custom_property_follows_the_state',
    css: `@keyframes enter { from { opacity: 0 } }
.a:active { --d: 75ms; } .a { animation: enter var(--d, 150ms) infinite; }
.card { animation: enter var(--d, 150ms) infinite; }`,
    body: '<div class="a">a</div><div class="card">card</div>',
    force: [['.a', ['active']]],
    probe: `[${timing('.a')}, ${timing('.card')}]`,
    expect: [[['enter', 75]], [['enter', 150]]],
  },
  {
    name: 'state-var/layout',
    engine: 'crates/nucss-engine/tests/css.rs a_state_rules_custom_property_is_laid_out',
    css: `.btn { padding: var(--lift, 2px); } .btn:active { --lift: 6px; }
.bar { height: 4px; width: var(--w, 10px); } .card:active { --w: 90px; }`,
    body: '<div class="btn"></div><div class="card"><div class="bar"></div></div>',
    force: [['.btn', ['active']], ['.card', ['active']]],
    probe: `[getComputedStyle(document.querySelector('.btn')).paddingTop, document.querySelector('.bar').getBoundingClientRect().width]`,
    expect: ['6px', 90],
  },
  {
    name: 'light-dark/element-scheme',
    engine: 'crates/nucss-engine/tests/paint.rs light_dark_follows_the_elements_color_scheme',
    css: `.ld { color-scheme: dark; background-color: light-dark(#ffffff, #000000); --ink: light-dark(#ff0000, #0000ff); }
.c { background-color: light-dark(#ffffff, #000000); }
.v { background-color: var(--ink); }
.l { color-scheme: light; background-color: light-dark(#ffffff, #000000); }
.lv { color-scheme: light; background-color: var(--ink); }
.m { background-color: #00ff00; } @media (prefers-color-scheme: dark) { .m { background-color: #ff00ff; } }
.both { color-scheme: light dark; background-color: light-dark(#ffffff, #000000); }`,
    body: '<div class="ld"><div class="c"></div><div class="v"></div><div class="l"></div><div class="lv"></div><div class="m"></div><div class="both"></div></div>',
    probe: `['.ld', '.c', '.v', '.l', '.lv', '.m', '.both'].map((s) => getComputedStyle(document.querySelector(s)).backgroundColor)`,
    expect: ['rgb(0, 0, 0)', 'rgb(0, 0, 0)', 'rgb(0, 0, 255)', 'rgb(255, 255, 255)', 'rgb(255, 0, 0)', 'rgb(0, 255, 0)', 'rgb(255, 255, 255)'],
  },
  {
    name: 'light-dark/element-scheme-dark-app',
    engine: 'crates/nucss-engine/tests/paint.rs light_dark_follows_the_elements_color_scheme',
    dark: true,
    css: `.ld { color-scheme: dark; background-color: light-dark(#ffffff, #000000); }
.l { color-scheme: light; background-color: light-dark(#ffffff, #000000); }
.m { background-color: #00ff00; } @media (prefers-color-scheme: dark) { .m { background-color: #ff00ff; } }
.both { color-scheme: light dark; background-color: light-dark(#ffffff, #000000); }`,
    body: '<div class="ld"><div class="l"></div><div class="m"></div><div class="both"></div></div>',
    probe: `['.ld', '.l', '.m', '.both'].map((s) => getComputedStyle(document.querySelector(s)).backgroundColor)`,
    expect: ['rgb(0, 0, 0)', 'rgb(255, 255, 255)', 'rgb(255, 0, 255)', 'rgb(0, 0, 0)'],
  },
  {
    name: 'text-field/devolved-box',
    engine: 'crates/nucss-engine/tests/paint.rs a_text_field_takes_the_authors_box; bench/harness/paint.harness.tsx',
    css: `.np-input { width: 300px; height: 44px; border-radius: 6px; border: 2px solid rgb(239, 68, 68); background-color: rgb(254, 240, 138); padding: 0 12px; }`,
    body: '<input class="np-input" placeholder="x">',
    probe: `(() => { const s = getComputedStyle(document.querySelector('input')); return [s.backgroundColor, s.borderTopWidth, s.borderLeftWidth, s.borderTopColor, s.borderTopLeftRadius, s.borderBottomRightRadius, s.appearance] })()`,
    expect: ['rgb(254, 240, 138)', '2px', '2px', 'rgb(239, 68, 68)', '6px', '6px', 'auto'],
  },
  {
    name: 'interpolate-size/height-to-auto',
    engine: 'crates/nucss-engine/tests/motion.rs a_height_transitions_to_auto_with_allow_keywords',
    css: `.g { interpolate-size: allow-keywords; transition: height 1s linear; height: 0; overflow: hidden; }
.g.open { height: auto; } .c { height: 100px; } .c.big { height: 200px; }`,
    body: '<div class="g"><div class="c"></div></div>',
    // The transition starts, is held at 500 ms, then 750 ms after the content grew to 200 px.
    probe: `(async () => {
      const g = document.querySelector('.g'), c = document.querySelector('.c')
      g.getBoundingClientRect()
      g.classList.add('open')
      const at = (ms) => { for (const a of document.getAnimations()) { a.pause(); a.currentTime = ms } return g.getBoundingClientRect().height }
      const half = at(500)
      c.classList.add('big')
      const late = at(750)
      return [half, late]
    })()`,
    expect: [50, 150],
  },
  {
    name: 'interpolate-size/numeric-only-jumps',
    engine: 'crates/nucss-engine/tests/motion.rs without_allow_keywords_auto_jumps',
    css: `.k { transition: height 1s linear; height: 0; overflow: hidden; } .k.open { height: auto; } .c { height: 100px; }`,
    body: '<div class="k"><div class="c"></div></div>',
    probe: `(() => { const k = document.querySelector('.k'); k.getBoundingClientRect(); k.classList.add('open'); return [document.getAnimations().length, k.getBoundingClientRect().height] })()`,
    expect: [0, 100],
  },
  {
    name: 'interpolate-size/height-to-auto-in-auto-parent',
    engine: 'crates/nucss-engine/tests/motion.rs a_height_transitions_to_auto_inside_a_block_parent_without_a_height (and _flex_column_, _nested_twice)',
    css: `.g { interpolate-size: allow-keywords; transition: height 1s linear; height: 0; overflow: hidden; }
.g.open { height: auto; } .c { height: 100px; } .block { display: block; } .flex { display: flex; flex-direction: column; }
.row { display: flex; align-items: flex-start; }`,
    // Each box inside wrappers without a height: a block, a flex column, a block in a flex column, a flex row in a block.
    body: `<div class="block"><div class="g"><div class="c"></div></div></div>
<div class="flex"><div class="g"><div class="c"></div></div></div>
<div class="block"><div class="flex"><div class="g"><div class="c"></div></div></div></div>
<div class="row"><div class="block"><div class="g"><div class="c"></div></div></div></div>`,
    // The height of each box and of its parent at 0, 250, 500, 750 and 1000 ms of an opening, then of a closing.
    probe: `(() => {
      const gs = [...document.querySelectorAll('.g')]
      const sample = () => [0, 250, 500, 750, 1000].map((ms) => {
        for (const a of document.getAnimations()) { a.pause(); a.currentTime = ms }
        return gs.map((g) => [g.getBoundingClientRect().height, g.parentElement.getBoundingClientRect().height])
      })
      gs.forEach((g) => g.getBoundingClientRect())
      gs.forEach((g) => g.classList.add('open'))
      const opening = sample()
      for (const a of document.getAnimations()) a.finish()
      gs.forEach((g) => g.getBoundingClientRect())
      gs.forEach((g) => g.classList.remove('open'))
      const closing = sample()
      return [opening, closing]
    })()`,
    expect: [
      [0, 25, 50, 75, 100].map((h) => [[h, h], [h, h], [h, h], [h, h]]),
      [100, 75, 50, 25, 0].map((h) => [[h, h], [h, h], [h, h], [h, h]]),
    ],
  },
  {
    name: 'calc-size/in-auto-parent',
    engine: 'crates/nucss-engine/tests/motion.rs calc_size_in_a_parent_without_a_height',
    css: `.half { height: calc-size(auto, size / 2); } .pct { height: calc-size(auto, size + 10%); } .p { height: 50%; } .c { height: 100px; }`,
    body: '<div><div class="half"><div class="c"></div></div></div><div><div class="pct"><div class="c"></div></div></div><div><div class="p"><div class="c"></div></div></div>',
    // [the box's height, its parent's, the computed height]
    probe: `['.half', '.pct', '.p'].map((s) => { const e = document.querySelector(s); return [e.getBoundingClientRect().height, e.parentElement.getBoundingClientRect().height, getComputedStyle(e).height] })`,
    expect: [[50, 50, '50px'], [100, 100, '100px'], [100, 100, '100px']],
  },
  {
    name: 'calc-size/static',
    engine: 'crates/nucss-engine/tests/motion.rs calc_size_of_auto_and_fit_content',
    css: `.s { height: calc-size(auto, size + 10px); } .c { height: 100px; width: 30px; }
.w { width: calc-size(fit-content, size * 2 + 4px); height: 10px; }
.h { height: calc-size(calc-size(auto, size / 2), size + 1px); }`,
    body: '<div class="s"><div class="c"></div></div><div class="w"><div class="c"></div></div><div class="h"><div class="c"></div></div>',
    probe: `[document.querySelector('.s').getBoundingClientRect().height, document.querySelector('.w').getBoundingClientRect().width, document.querySelector('.h').getBoundingClientRect().height]`,
    expect: [110, 64, 51],
  },
  {
    name: 'interpolate-size/key-frames',
    engine: 'crates/nucss-engine/tests/motion.rs key_frames_from_a_length_to_auto',
    css: `@keyframes open { from { height: 0; } }
.g { interpolate-size: allow-keywords; overflow: hidden; } .g.run { animation: open 1s linear; } .c { height: 100px; }`,
    body: '<div class="g"><div class="c"></div></div>',
    probe: `(() => { const g = document.querySelector('.g'); g.classList.add('run'); for (const a of document.getAnimations()) { a.pause(); a.currentTime = 500 } return g.getBoundingClientRect().height })()`,
    expect: 50,
  },
  {
    name: 'images/mask-icon',
    engine: 'bench/harness/paint.harness.tsx (the kit\'s icon: bg-current mask-[url(check.svg)])',
    // A mask image is fetched in CORS mode, which a file URL fails: the same SVG as a data: URL here.
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8').replaceAll(
      'url("../src/gallery/css/check.svg")',
      `url("data:image/svg+xml;base64,${readFileSync(resolve(import.meta.dir, '../../bench/src/gallery/css/check.svg')).toString('base64')}")`,
    ),
    body: '<div class="np-icon-big"></div>',
    pixels: { selector: '.np-icon-big', points: [[24, 45], [38, 30], [5, 5], [60, 60]] },
    expect: [0xffff0000, 0xffff0000, 0xffffffff, 0xffffffff],
  },
  {
    name: 'images/background-data-svg-repeated',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-bg"></div>',
    pixels: { selector: '.np-bg', points: [[6, 6], [1, 1], [18, 6], [6, 18], [11, 11]] },
    expect: [0xffff9f0a, 0xffffffff, 0xffff9f0a, 0xffff9f0a, 0xffffffff],
  },
  {
    name: 'gradients/linear-hard-edge',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-grad-linear"></div>',
    pixels: { selector: '.np-grad-linear', points: [[5, 10], [25, 10], [35, 10], [55, 10]] },
    expect: [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff],
  },
  {
    name: 'gradients/radial-disc',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-grad-radial"></div>',
    pixels: { selector: '.np-grad-radial', points: [[30, 20], [34, 24], [30, 5], [5, 5], [55, 35]] },
    expect: [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xff0000ff],
  },
  {
    name: 'gradients/conic-quarter',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-grad-conic"></div>',
    pixels: { selector: '.np-grad-conic', points: [[30, 10], [10, 10], [10, 30], [30, 30]] },
    expect: [0xffff0000, 0xff0000ff, 0xff0000ff, 0xff0000ff],
  },
  // Chrome 158: the later box covers wherever the two overlap, the tilted one's 3D shape shows where nothing covers it.
  ...([
    ['under', '<div class="np-flat-box np-flat-red np-flat-tilt"></div><div class="np-flat-box np-flat-blue"></div>', '', [R, R, B, B, B, B, R, W]],
    ['over', '<div class="np-flat-box np-flat-blue"></div><div class="np-flat-box np-flat-red np-flat-tilt"></div>', '', [B, B, B, R, R, R, W, W]],
    ['parent-perspective', '<div class="np-flat-box np-flat-red np-flat-tilt-p"></div><div class="np-flat-box np-flat-blue"></div>', ' np-flat-p', [R, R, B, B, B, B, R, W]],
  ] as const).map(([name, boxes, parent, expect]): Check => ({
    name: `flat-3d/${name}`,
    engine: 'bench/harness/paint.harness.tsx (a box turned in 3D among overlapping siblings)',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: `<div class="np-flat${parent}">${boxes}</div>`,
    pixels: { selector: '.np-flat', points: FLAT_POINTS },
    expect: [...expect],
  })),
  {
    // The tilted box moved 30px up under its parent's perspective (the app test moves it after the first paint): it
    // is seen from the parent's perspective origin, further below it now, so its top edge is at y 15. Drawn as it was
    // before the move and shifted, the edge would be at y 11.
    name: 'flat-3d/parent-perspective-moved',
    engine: 'bench/harness/paint.harness.tsx (a box turned in 3D among overlapping siblings)',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-flat np-flat-p"><div class="np-flat-box np-flat-red np-flat-tilt-p np-flat-up"></div><div class="np-flat-box np-flat-blue"></div></div>',
    pixels: { selector: '.np-flat', points: FLAT_MOVED_POINTS },
    expect: [W, R, R, B, W],
  },
  {
    name: 'gradients/linear-angle-wide',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-grad-angle"></div>',
    // The edge runs through the middle (168, 24) down to the right at 45deg: red left of it, blue right.
    pixels: { selector: '.np-grad-angle', points: [[100, 10], [20, 40], [150, 24], [236, 38], [316, 8], [186, 24]] },
    expect: [0xffff0000, 0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xff0000ff],
  },
  {
    name: 'gradients/linear-angle-oklab',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-grad-angle-oklab"></div>',
    // Sky to emerald along the 45deg line: it changes along the middle row, and less from top to bottom.
    pixels: { selector: '.np-grad-angle-oklab', points: [[10, 24], [90, 24], [168, 24], [246, 24], [326, 24], [168, 4], [168, 44]] },
    expect: [0xff00bef7, 0xff00c4e1, 0xff00c9cc, 0xff00ceb5, 0xff00d29d, 0xff00cbc6, 0xff00c8d1],
  },
  {
    name: 'gradients/repeating-tall',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-tall"></div>',
    // A line at 0, 64, 128 … 896; white between and right under each.
    pixels: { selector: '.np-rep-tall', points: [[20, 0], [20, 1], [20, 30], [20, 64], [20, 65], [20, 128], [20, 256], [20, 704], [20, 896], [20, 950]] },
    expect: [0xffff0000, 0xffffffff, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffff0000, 0xffff0000, 0xffff0000, 0xffffffff],
  },
  {
    name: 'gradients/repeating-short',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-short"></div>',
    pixels: { selector: '.np-rep-short', points: [[0, 5], [1, 5], [2, 5], [3, 5], [36, 5], [38, 5], [39, 5]] },
    expect: [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xff0000ff],
  },
  {
    name: 'gradients/repeating-fractional',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-frac"></div>',
    // Period 5px: red over 0–2.5, blue over 2.5–5; whole pixels away from the edges.
    pixels: { selector: '.np-rep-frac', points: [[0, 5], [1, 5], [3, 5], [4, 5], [35, 5], [36, 5], [38, 5], [39, 5]] },
    expect: [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff],
  },
  {
    name: 'gradients/repeating-angle',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-angle"></div>',
    // 45deg stripes of 4px: points at least 1.4px from an edge, red then blue.
    pixels: { selector: '.np-rep-angle', points: [[20, 22], [12, 4], [26, 30], [22, 20], [35, 32], [4, 36]] },
    expect: [0xffff0000, 0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xff0000ff],
  },
  {
    name: 'gradients/repeating-rings',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-rings"></div>',
    // A 1px ring every 16px around the top left: r of each pixel's centre on the top row.
    pixels: { selector: '.np-rep-rings', points: [[0, 0], [16, 0], [8, 0], [160, 0], [176, 0], [170, 0]] },
    expect: [0xffff0000, 0xffff0000, 0xffffffff, 0xffff0000, 0xffff0000, 0xffffffff],
  },
  {
    name: 'gradients/repeating-rings-short',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-rings-short"></div>',
    pixels: { selector: '.np-rep-rings-short', points: [[0, 0], [1, 0], [2, 0], [3, 0], [36, 0], [38, 0]] },
    expect: [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xff0000ff],
  },
  {
    name: 'gradients/repeating-rings-fractional',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-rings-frac"></div>',
    pixels: { selector: '.np-rep-rings-frac', points: [[0, 0], [1, 0], [3, 0], [4, 0], [35, 0], [36, 0], [38, 0], [39, 0]] },
    expect: [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff],
  },
  {
    name: 'gradients/repeating-rays',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-rays"></div>',
    // A 2deg ray every 10deg around the middle, 90px out: inside rays at 1, 11, 181, 351deg; between at 5, 355deg.
    pixels: { selector: '.np-rep-rays', points: [[101, 9], [117, 11], [107, 10], [98, 189], [85, 11], [92, 10]] },
    expect: [0xffff0000, 0xffff0000, 0xffffffff, 0xffff0000, 0xffff0000, 0xffffffff],
  },
  {
    name: 'gradients/repeating-rays-short',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-rays-short"></div>',
    // 10deg red, 10deg blue: at 5, 15, 185, 195deg.
    pixels: { selector: '.np-rep-rays-short', points: [[107, 10], [123, 13], [92, 189], [76, 186]] },
    expect: [0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff],
  },
  {
    name: 'gradients/repeating-rays-fractional',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-rays-frac"></div>',
    // 7.5deg red, 7.5deg blue: at 3.75, 11.25, 183.75, 191.25deg.
    pixels: { selector: '.np-rep-rays-frac', points: [[105, 10], [117, 11], [94, 189], [82, 188]] },
    expect: [0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff],
  },
  {
    name: 'gradients/repeating-tile-edges-stripes',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-row"><div class="np-rep-cell np-rep-stripes"></div><div class="np-rep-cell"></div><div class="np-rep-cell"></div></div>',
    // The last device pixel (at 3 a px) along the right edge, then along the bottom: each point at least 1.5px from
    // a stripe's edge, in this box and in one of 106 or 107px (a box whose frame is snapped to whole pixels).
    scale: 3,
    pixels: { selector: '.np-rep-stripes', points: [[106.5, 10.5], [106.5, 19.5], [106.5, 30.5], [106.5, 41.5], [106.5, 53.5], [106.5, 64.5], [106.5, 75.5], [106.5, 87.5], [10.5, 106.5], [19.5, 106.5], [30.5, 106.5], [41.5, 106.5], [53.5, 106.5], [64.5, 106.5], [75.5, 106.5], [87.5, 106.5]] },
    expect: [0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff],
  },
  {
    name: 'gradients/repeating-tile-edges-wedges',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-row"><div class="np-rep-cell np-rep-wedges"></div><div class="np-rep-cell"></div><div class="np-rep-cell"></div></div>',
    // As the stripes: each point at least 1.5px from a wedge's edge.
    scale: 3,
    pixels: { selector: '.np-rep-wedges', points: [[106.5, 10.5], [106.5, 19.5], [106.5, 28.5], [106.5, 41.5], [106.5, 50.5], [106.5, 59.5], [106.5, 69.5], [106.5, 78.5], [106.5, 87.5], [10.5, 106.5], [19.5, 106.5], [28.5, 106.5], [41.5, 106.5], [50.5, 106.5], [59.5, 106.5], [69.5, 106.5], [78.5, 106.5], [87.5, 106.5]] },
    expect: [0xff0000ff, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xffff0000, 0xffff0000, 0xff0000ff, 0xffff0000, 0xffff0000, 0xff0000ff, 0xffff0000, 0xffff0000, 0xff0000ff],
  },
  {
    name: 'gradients/repeating-many-ticks',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-ticks"></div>',
    // 170px out from the middle: inside a tick (red) and between two (white) all around, at least 1.1px from an edge.
    pixels: { selector: '.np-rep-ticks', points: [[181.5, 10.5], [185.5, 10.5], [242.5, 21.5], [246.5, 23.5], [323.5, 88.5], [325.5, 92.5], [349.5, 190.5], [349.5, 194.5], [305.5, 294.5], [302.5, 298.5], [196.5, 349.5], [191.5, 349.5], [86.5, 321.5], [82.5, 319.5], [13.5, 213.5], [12.5, 209.5], [29.5, 101.5], [31.5, 97.5], [120.5, 20.5], [124.5, 19.5], [172.5, 10.5], [177.5, 10.5]] },
    expect: [0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff],
  },
  {
    name: 'gradients/repeating-many-ticks-oklab',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-ticks-oklab"></div>',
    // The same ticks and points, the colors written in oklch(): the gradient interpolates in Oklab.
    pixels: { selector: '.np-rep-ticks-oklab', points: [[181.5, 10.5], [185.5, 10.5], [242.5, 21.5], [246.5, 23.5], [323.5, 88.5], [325.5, 92.5], [349.5, 190.5], [349.5, 194.5], [305.5, 294.5], [302.5, 298.5], [196.5, 349.5], [191.5, 349.5], [86.5, 321.5], [82.5, 319.5], [13.5, 213.5], [12.5, 209.5], [29.5, 101.5], [31.5, 97.5], [120.5, 20.5], [124.5, 19.5], [172.5, 10.5], [177.5, 10.5]] },
    expect: [0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff],
  },
  {
    name: 'gradients/repeating-many-lines',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-comb"></div>',
    pixels: { selector: '.np-rep-comb', points: [[0.5, 10], [1.5, 10], [2.5, 10], [3.5, 10], [56.5, 10], [57.5, 10], [148.5, 10], [149.5, 10], [262.5, 10], [263.5, 10], [298.5, 10], [299.5, 10]] },
    expect: [0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff],
  },
  {
    name: 'gradients/repeating-conic-nondiv',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-conic-nondiv"></div>',
    // 22deg period with from 35deg: mid red (40.5deg), mid blue (51.5deg), red near end of turn (31deg = 356deg), blue before it (21.5deg = 346.5deg).
    pixels: { selector: '.np-rep-conic-nondiv', points: [[152, 39], [163, 50], [141, 31], [129, 26]] },
    expect: [0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff],
  },
  {
    name: 'gradients/repeating-conic-oklab-smooth',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-conic-oklab-smooth"></div>',
    // Smooth 30deg period in Oklab: 5deg, 15deg (period 0), 45deg (period 1, same as 15deg), 25deg.
    pixels: { selector: '.np-rep-conic-oklab-smooth', points: [[107, 20], [121, 23], [157, 43], [134, 27]] },
    expect: [0xffd58685, 0xffa996b4, 0xffaa96b3, 0xff75a0de],
  },
  {
    name: 'gradients/repeating-conic-alpha',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-conic-alpha"></div>',
    // 50% red over green = #808000, transparent over green = #00ff00, across opposite quadrants.
    pixels: { selector: '.np-rep-conic-alpha', points: [[110, 21], [131, 26], [90, 179], [69, 174]] },
    expect: [0xff808000, 0xff00ff00, 0xff808000, 0xff00ff00],
  },
  {
    name: 'gradients/repeating-conic-titanium',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-rep-conic-titanium"></div>',
    // 720 bands (0.5deg each) from (455, 110): at x = 50 (r = 405), alternating light and dark bands.
    pixels: { selector: '.np-rep-conic-titanium', points: [[50, 108], [50, 105], [50, 101], [50, 98]] },
    expect: [0xffbbbec1, 0xffa2a5a8, 0xffbbbec1, 0xffa1a4a8],
  },
  {
    name: 'mask/notches-intersect',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-mask-stage"><div class="np-mask-notches"></div></div>',
    // Left notch (5, 50) white, right notch (115, 50) white, center (60, 50) red, top-left (10, 10) red.
    pixels: { selector: '.np-mask-stage', points: [[5, 50], [115, 50], [60, 50], [10, 10]] },
    expect: [0xffffffff, 0xffffffff, 0xffff0000, 0xffff0000],
  },
  {
    name: 'mask/composite-subtract',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-mask-stage"><div class="np-mask-subtract"></div></div>',
    // CSS Masking 1: first layer (left 0..60) minus second layer (top 0..60): top-left (30, 30) cut (white), bottom-left (30, 80) blue, top-right (80, 30) white, bottom-right (80, 80) white.
    pixels: { selector: '.np-mask-stage', points: [[30, 30], [30, 80], [80, 30], [80, 80]] },
    expect: [0xffffffff, 0xff0000ff, 0xffffffff, 0xffffffff],
  },
  {
    name: 'mask/composite-exclude',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-mask-stage"><div class="np-mask-exclude"></div></div>',
    // XOR of left 0..60 and top 0..60: overlap (30, 30) white, left-only (30, 80) green, top-only (80, 30) green, outside (80, 80) white.
    pixels: { selector: '.np-mask-stage', points: [[30, 30], [30, 80], [80, 30], [80, 80]] },
    expect: [0xffffffff, 0xff008000, 0xff008000, 0xffffffff],
  },
  {
    name: 'mask/mode-luminance',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-mask-stage"><div class="np-mask-luminance"></div></div>',
    // White band (15, 20) keeps red, black band (50, 20) clears to white, transparent band (85, 20) clears to white.
    pixels: { selector: '.np-mask-stage', points: [[15, 20], [50, 20], [85, 20]] },
    expect: [0xffff0000, 0xffffffff, 0xffffffff],
  },
  {
    name: 'drop-shadow/masked-notches',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-ds-stage"><div class="np-ds-wrap"><div class="np-ds-card"></div></div></div>',
    // Stage padding is (20, 20); card is (20..120, 20..100); shadow is shifted down 12px to (20..120, 32..112).
    // (24, 60) is inside left notch (r=16 at (20,60)): card is cut out, and shadow from y=48 is ALSO inside the notch (dist=12.6 < 16) -> white!
    // (24, 52): inside left notch (dist=8.9 < 16), shadow samples card at (24, 40) which is dist=20.4 > 17 -> BLACK shadow visible inside the notch!
    // (70, 106): 6px below bottom of card -> BLACK shadow!
    // (70, 125): below shadow -> WHITE!
    pixels: { selector: '.np-ds-stage', points: [[24, 60], [24, 52], [70, 106], [70, 125]] },
    expect: [0xffffffff, 0xff000000, 0xff000000, 0xffffffff],
  },
  {
    name: 'drop-shadow/same-element-mask',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-ds-stage"><div class="np-ds-same-mask"></div></div>',
    // Mask covers only x=0..50 of the 100x80 box (stage x=20..70, y=20..100). Mask clips BOTH the element and its drop-shadow!
    pixels: { selector: '.np-ds-stage', points: [[40, 50], [90, 50], [40, 106], [90, 106]] },
    expect: [0xffff0000, 0xffffffff, 0xffffffff, 0xffffffff],
  },
  {
    name: 'drop-shadow/transform-and-scheme',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-ds-stage"><div class="np-ds-scheme np-ds-scheme-dark"></div></div>',
    // Box shifted up by 6px -> (20..100, 14..74); green dark-scheme shadow at (20..100, 28..88).
    pixels: { selector: '.np-ds-stage', points: [[50, 40], [50, 80], [50, 100]] },
    expect: [0xffff0000, 0xff00ff00, 0xffffffff],
  },
  {
    name: 'overflow/clip-padding-box',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-clip"><div class="np-clip-child"></div></div>',
    // (5, 5): between the inner arc (r 12) and the outer one (r 16): the border's. (30, 20): the child.
    pixels: { selector: '.np-clip', points: [[5, 5], [30, 20], [2, 20]] },
    expect: [0xff0000ff, 0xffff0000, 0xff0000ff],
  },
  {
    name: 'overflow/clip-padding-box-sides',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<div class="np-clip np-sides"><div class="np-clip-child"></div></div>',
    pixels: { selector: '.np-clip', points: [[5, 5], [30, 20], [30, 48]] },
    expect: [0xff0000ff, 0xffff0000, 0xff0000ff],
  },
  {
    name: 'decoration/thickness-and-offset',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<span class="np-deco" style="display:inline-block">mmmm</span>',
    // [the underline's thickness, its top below the glyphs' bottom (the baseline of "mmmm")], px.
    lines: { selector: '.np-deco' },
    probe: '',
    expect: [3, 4],
  },
  {
    name: 'placeholder/color-and-size',
    engine: 'crates/nucss-engine/tests/paint.rs a_placeholder_is_a_record_of_the_parts_styles; bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<input class="np-field" placeholder="Search">',
    probe: `(() => { const s = getComputedStyle(document.querySelector('input'), '::placeholder'); return [s.color, s.fontSize] })()`,
    expect: ['rgb(255, 0, 0)', '20px'],
  },
  {
    name: 'placeholder/drawn-red-at-its-size',
    engine: 'bench/harness/paint.harness.tsx',
    css: readFileSync(resolve(import.meta.dir, '../../bench/harness/paint-probe.css'), 'utf8'),
    body: '<input class="np-field" placeholder="Search" style="border:0;padding:0;outline:0">',
    // The height of the red glyphs ("Search": S and h): 20px text, not the field's 14px. Compared within 2px.
    red: { selector: 'input' },
    probe: '',
    expect: 15,
  },
  {
    name: 'light-dark/system-color-by-element-scheme',
    engine: 'bench/harness/paint.harness.tsx (a role color in a forced-dark box)',
    css: `.d { color-scheme: dark; background-color: Canvas; } .l { color-scheme: light; background-color: Canvas; }`,
    body: '<div class="d"></div><div class="l"></div>',
    probe: `['.d', '.l'].map((s) => getComputedStyle(document.querySelector(s)).backgroundColor)`,
    expect: ['rgb(18, 18, 18)', 'rgb(255, 255, 255)'],
  },
]

async function run(page: Page, check: Check): Promise<unknown> {
  // `url()`s of the stylesheet resolve against bench/harness/ (file URLs: the page is set with a base).
  const base = `<base href="file://${resolve(import.meta.dir, '../../bench/harness')}/">`
  await page.setContent(`<!doctype html><html><head>${base}<style>${check.css}</style></head><body style="margin:0;background:#fff">${check.body}</body></html>`)
  if (check.red !== undefined) {
    const box = await page.evaluate<{ x: number; y: number; width: number; height: number }>(
      `(() => { const r = document.querySelector(${JSON.stringify(check.red.selector)}).getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height } })()`,
    )
    const shot = readPng(await page.screenshot(box))
    return redExtent((x, y) => pixelAt(shot, x, y), box.width, box.height, 1)
  }
  if (check.lines !== undefined) {
    const box = await page.evaluate<{ x: number; y: number; width: number; height: number }>(
      `(() => { const r = document.querySelector(${JSON.stringify(check.lines.selector)}).getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height + 10 } })()`,
    )
    const shot = readPng(await page.screenshot(box))
    return underline((x, y) => pixelAt(shot, x, y), box.width, box.height, 1)
  }
  if (check.pixels !== undefined) {
    const { selector, points } = check.pixels
    // Images load asynchronously.
    await page.evaluate('new Promise((done) => setTimeout(done, 300))')
    const box = await page.evaluate<{ x: number; y: number; width: number; height: number }>(
      `(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height } })()`,
    )
    const shot = readPng(await page.screenshot(box))
    const s = check.scale ?? 1
    return points.map(([x, y]) => pixelAt(shot, x * s, y * s))
  }
  if (check.force !== undefined) {
    await page.forceStates(check.force)
    await page.evaluate('new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(true))))')
  }
  return page.evaluate(check.probe ?? 'null')
}

/** Two `0xAARRGGBB` pixels within 16 of 255 per channel (anti-aliasing, color management). */
function samePixel(a: number, b: number): boolean {
  return [24, 16, 8, 0].every((s) => Math.abs(((a >>> s) & 0xff) - ((b >>> s) & 0xff)) <= 16)
}

const filter = process.argv.includes('--filter') ? process.argv[process.argv.indexOf('--filter') + 1] : undefined
const browser = await Browser.launch()
let failed = 0
try {
  console.log(await browser.version())
  for (const check of CHECKS) {
    if (filter !== undefined && !check.name.includes(filter)) continue
    const page = await browser.newPage({ width: 500, height: 300, dark: check.dark, scale: check.scale })
    try {
      const got = await run(page, check)
      const same = check.red !== undefined
        ? Math.abs((got as number) - (check.expect as number)) <= 2
        : check.pixels !== undefined
        ? (got as number[]).every((c, i) => samePixel(c, (check.expect as number[])[i]!))
        : JSON.stringify(got) === JSON.stringify(check.expect)
      if (!same) failed++
      console.log(`${same ? 'same   ' : 'DIFFERS'} ${check.name}: ${check.pixels !== undefined ? (got as number[]).map((c) => c.toString(16)).join(' ') : JSON.stringify(got)}${same ? '' : ` (engine: ${JSON.stringify(check.expect)}, ${check.engine})`}`)
    } finally {
      await page.close()
    }
  }
} finally {
  await browser.close()
}
process.exit(failed === 0 ? 0 : 1)
