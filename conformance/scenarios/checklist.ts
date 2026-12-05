// The provider checklist from NitroUI's docs (third_party/nitro-ui/docs/content/docs/layout-engine.mdx, step 4):
// "check a measured text node, a child insertion and removal, a change to one leaf, and an intrinsically sized
// portal. Check both the resulting frames and the insets after a padding change."
// Plus the other renderer paths that reach the provider: a Label text change (NLMarkDirty), hideInstance
// (NLSetHidden), removing layout props (setter defaults), and a root resize.
import type { Scenario } from '../lib/types'
import { box, text, view, withIds } from './helpers'

const W = 390
const H = 844

export const checklistScenarios: Scenario[] = [
  {
    name: 'checklist/measured text: wraps in a padded column, shrinks in a row',
    group: 'checklist',
    viewport: { width: W, height: H },
    root: withIds(
      view({ flex: 1, padding: 16 }, [
        text(17, undefined, 'para'),
        view({ flexDirection: 'row', marginTop: 8 }, [box(40, 40, 'icon'), text(14, { flexShrink: 1 }, 'label')], 'row'),
        text(3, { alignSelf: 'center' }, 'short'),
      ]),
    ),
  },
  {
    name: 'checklist/insert and remove children, re-solve after each',
    group: 'checklist',
    viewport: { width: W, height: H },
    root: withIds(
      view({ padding: 10, rowGap: 4 }, [box(100, 30, 'a'), box(100, 30, 'b'), text(5, undefined, 'c')], 'list'),
    ),
    steps: [
      { label: 'insert x before b', step: { op: 'insertBefore', parent: 'list', before: 'b', node: withIds(box(100, 50), 'x') } },
      { label: 'append y (text)', step: { op: 'append', parent: 'list', node: withIds(text(20), 'y') } },
      { label: 'remove a', step: { op: 'remove', parent: 'list', id: 'a' } },
      { label: 'move c before x', step: { op: 'move', parent: 'list', id: 'c', before: 'x' } },
      { label: 'remove x and y', step: [{ op: 'remove', parent: 'list', id: 'x' }, { op: 'remove', parent: 'list', id: 'y' }] },
    ],
  },
  {
    name: 'checklist/change one leaf width in a grid of rows (re-delivery check)',
    group: 'checklist',
    viewport: { width: W, height: H },
    root: withIds(
      view(
        { padding: 8 },
        Array.from({ length: 4 }, (_, r) =>
          view(
            { flexDirection: 'row', columnGap: 4, marginBottom: 4 },
            Array.from({ length: 4 }, (_, c) => box(40, 40, `cell${r}${c}`)),
            `row${r}`,
          ),
        ),
      ),
    ),
    steps: [
      { label: 'cell11 width 40 → 80', step: { op: 'setLayout', id: 'cell11', layout: { width: 80, height: 40 } } },
      { label: 'cell11 height 40 → 60', step: { op: 'setLayout', id: 'cell11', layout: { width: 80, height: 60 } } },
      { label: 'no change (same values, new object)', step: { op: 'setLayout', id: 'cell11', layout: { width: 80, height: 60 } } },
    ],
  },
  {
    name: 'checklist/text change marks the label dirty and re-solves',
    group: 'checklist',
    viewport: { width: W, height: H },
    root: withIds(
      view({ padding: 16 }, [
        view({ flexDirection: 'row', alignItems: 'center', columnGap: 8 }, [box(24, 24, 'icon'), text(3, { flexShrink: 1 }, 'title'), box(16, 16, 'chevron')], 'row'),
        text(2, { marginTop: 8 }, 'below'),
      ]),
    ),
    steps: [
      { label: 'title 3 → 25 words', step: { op: 'setText', id: 'title', text: { words: 25 } } },
      { label: 'title 25 → 1 word', step: { op: 'setText', id: 'title', text: { words: 1 } } },
      { label: 'below same text (dirty only)', step: { op: 'setText', id: 'below', text: { words: 2 } } },
    ],
  },
  {
    name: 'checklist/intrinsically sized portal root (NaN, NaN)',
    group: 'checklist',
    viewport: { width: NaN, height: NaN },
    root: withIds(
      view({ padding: 12, alignItems: 'flex-start' }, [text(6, undefined, 'msg'), box(120, 20, 'bar')], 'sheet'),
    ),
    steps: [
      { label: 'append a wider box', step: { op: 'append', parent: 'sheet', node: withIds(box(200, 10), 'wide') } },
      { label: 'message grows to 30 words', step: { op: 'setText', id: 'msg', text: { words: 30 } } },
    ],
  },
  {
    name: 'checklist/insets after a padding change (fixed-size node, frame unchanged)',
    group: 'checklist',
    viewport: { width: W, height: H },
    root: withIds(
      view(undefined, [view({ width: 200, height: 100, padding: 10 }, [text(4, undefined, 'label')], 'card')]),
    ),
    steps: [
      { label: 'padding 10 → 20', step: { op: 'setLayout', id: 'card', layout: { width: 200, height: 100, padding: 20 } } },
      { label: 'paddingLeft 30 only', step: { op: 'setLayout', id: 'card', layout: { width: 200, height: 100, padding: 20, paddingLeft: 30 } } },
      { label: 'borderWidth 2', step: { op: 'setLayout', id: 'card', layout: { width: 200, height: 100, padding: 20, paddingLeft: 30, borderWidth: 2 } } },
    ],
  },
  {
    name: 'checklist/percent padding changes with the root width',
    group: 'checklist',
    viewport: { width: W, height: H },
    root: withIds(view({ padding: '5%' }, [text(10, undefined, 'label')], 'card')),
    steps: [{ label: 'resize root to 844 x 390', step: { op: 'resize', width: H, height: W } }],
  },
  {
    name: 'checklist/hide and unhide a child (NLSetHidden)',
    group: 'checklist',
    viewport: { width: W, height: H },
    root: withIds(view({ padding: 10 }, [box(100, 30, 'a'), box(100, 30, 'b'), box(100, 30, 'c')], 'list')),
    steps: [
      { label: 'hide b', step: { op: 'setHidden', id: 'b', hidden: true } },
      { label: 'unhide b', step: { op: 'setHidden', id: 'b', hidden: false } },
    ],
  },
  {
    name: 'checklist/removing layout props restores defaults',
    group: 'checklist',
    viewport: { width: W, height: H },
    root: withIds(
      view({ flexDirection: 'row' }, [
        view({ width: 100, height: 50, margin: 10, flex: 1, position: 'absolute', left: 5, top: 5, maxWidth: 80 }, [], 'node'),
        box(50, 50, 'sibling'),
      ]),
    ),
    steps: [
      { label: 'drop all props', step: { op: 'setLayout', id: 'node', layout: undefined } },
      { label: 'set height 20 only', step: { op: 'setLayout', id: 'node', layout: { height: 20 } } },
    ],
  },
]
