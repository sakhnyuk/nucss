// The 41 everyday React Native layout idioms of the X3 Yoga-vs-Taffy study, ported to NitroUI's `layout` prop.
// Source: x3-idioms/idioms.rs.txt (tree data) and x3-idioms/spec.rs.txt (St fields, text metrics: WORD_W 30, LINE_H 18,
// root 390 x 844), copies of the X3 study's files (x3-idioms/README.md).
//
// Porting notes:
// - X3's root node had an explicit width 390 / height 844 plus the idiom's style. Here that node is the single
//   child of NitroUI's root view (which has no layout props) and keeps width 390 / height 844; the root view is
//   solved with the same 390 x 844 viewport.
// - St fields map one to one: dir → flexDirection, justify → justifyContent, align_items / align_self, wrap →
//   flexWrap, flex: Some(n) → flex: n, grow / shrink → flexGrow / flexShrink, w / h / min* / max*, margin /
//   padding [left, top, right, bottom], gap [column, row] → columnGap / rowGap, absolute → position: 'absolute',
//   inset → left / top / right / bottom, aspect → aspectRatio, scroll → overflow: 'scroll'.
// - Not expressible through NitroUI's layout prop (none of the 41 idioms uses them, so nothing was dropped):
//   display: 'none' (only React's hideInstance → NLSetHidden), alignContent, flexBasis other than through the
//   `flex` shorthand, per-edge borders.
// - Text measurement: X3's Yoga measure returned the wrapped size without clamping to an AtMost width; this
//   harness clamps like NitroUI's HybridLabel (min(measured, available)), so a one-word text in a space narrower
//   than one word reports the available width here.
import type { LayoutStyleProps, Scenario } from '../lib/types'
import { box as bx, text as t, view as v, withIds, type Draft } from './helpers'

const ROOT_W = 390
const ROOT_H = 844
const root = (layout: LayoutStyleProps, kids: Draft[]) => v({ width: ROOT_W, height: ROOT_H, ...layout }, kids)
const d = {}

export const idioms: [string, Draft][] = [
  ['list item: icon + Text(flex:1) + chevron, row, alignItems center', root(d, [v({ flexDirection: 'row', alignItems: 'center', padding: 12, columnGap: 12 }, [bx(24, 24), t(20, { flex: 1 }), bx(16, 16)])])],
  ['row with a single long Text (no flex)', root(d, [v({ flexDirection: 'row', padding: 12 }, [t(20)])])],
  ['row: icon + long Text without flex (the classic RN overflow)', root(d, [v({ flexDirection: 'row', padding: 12 }, [bx(24, 24), t(20)])])],
  ['row: icon + long Text with flexShrink:1 (the usual RN fix)', root(d, [v({ flexDirection: 'row', padding: 12 }, [bx(24, 24), t(20, { flexShrink: 1 })])])],
  ['centered screen: flex:1 + justify/align center + Text', root(d, [v({ flex: 1, justifyContent: 'center', alignItems: 'center' }, [t(3), t(30, { marginTop: 8 })])])],
  ['card: image width 100% + aspectRatio 16/9, then text', root({ padding: 16 }, [v(d, [v({ width: '100%', aspectRatio: 16 / 9 }), t(12, { marginTop: 8 })])])],
  ['avatar: height 48 + aspectRatio 1 in a column (stretch)', root({ padding: 16 }, [v({ height: 48, aspectRatio: 1 }), t(3)])],
  ['avatar: width 48 + aspectRatio 1 in a row', root({ padding: 16 }, [v({ flexDirection: 'row' }, [v({ width: 48, aspectRatio: 1 }), t(3)])])],
  ['absolute badge without insets inside a padded parent', root(d, [v({ padding: 16, height: 100 }, [bx(40, 40), v({ position: 'absolute', width: 12, height: 12 })])])],
  ['absolute fill (top/left/right/bottom 0) inside a padded parent', root(d, [v({ padding: 16, height: 100 }, [v({ position: 'absolute', left: 0, top: 0, right: 0, bottom: 0 })])])],
  ['absolute badge top:-4 right:-4', root(d, [v({ width: 48, height: 48, margin: 16 }, [v({ position: 'absolute', width: 12, height: 12, top: -4, right: -4 })])])],
  ['chat bubble: alignSelf flex-start, maxWidth 80%, long text, list has padding 16', root({ padding: 16 }, [v({ alignSelf: 'flex-start', maxWidth: '80%', paddingHorizontal: 12, paddingVertical: 8 }, [t(25)])])],
  ['chat bubble: short text', root({ padding: 16 }, [v({ alignSelf: 'flex-end', maxWidth: '80%', paddingHorizontal: 12, paddingVertical: 8 }, [t(3)])])],
  ['2-column tile grid: row wrap, tiles width 50%', root(d, [v({ flexDirection: 'row', flexWrap: 'wrap' }, Array.from({ length: 6 }, () => v({ width: '50%', padding: 8 }, [v({ height: 80 }), t(4)])))])],
  ['tag cloud: row wrap + gap 8, padded tags with text', root({ padding: 16 }, [v({ flexDirection: 'row', flexWrap: 'wrap', columnGap: 8, rowGap: 8 }, Array.from({ length: 12 }, (_, i) => v({ paddingHorizontal: 10, paddingVertical: 4 }, [t(1 + (i % 3))])))])],
  ['flex:1 child inside an auto-height parent (e.g. ScrollView content)', root(d, [v({ flex: 1, overflow: 'scroll' }, [v(d, [v({ flex: 1 }, [t(40), bx(100, 200)])])])])],
  ['header: row space-between, back, centered title flex:1, action', root(d, [v({ flexDirection: 'row', height: 56, alignItems: 'center', justifyContent: 'space-between', paddingHorizontal: 16, paddingVertical: 0 }, [bx(24, 24), v({ flex: 1, alignItems: 'center' }, [t(2)]), bx(24, 24)])])],
  ['button: alignSelf center, padding, text', root({ padding: 16 }, [v({ alignSelf: 'center', paddingHorizontal: 16, paddingVertical: 8 }, [t(2)])])],
  ['form row: label width 100 + input flex:1, alignItems center', root({ padding: 16 }, [v({ flexDirection: 'row', alignItems: 'center', columnGap: 8 }, [t(2, { width: 100 }), v({ flex: 1, height: 40 })])])],
  ['footer pinned to bottom: flex:1 spacer + button', root({ padding: 16 }, [t(10), v({ flex: 1 }), v({ height: 48 })])],
  ['two equal columns: row, flex:1 each, gap 12', root({ padding: 16 }, [v({ flexDirection: 'row', columnGap: 12 }, [v({ flex: 1 }, [t(15)]), v({ flex: 1 }, [t(6)])])])],
  ['percent height inside an auto-height parent', root(d, [v(d, [v({ height: '50%' })])])],
  ['width 100% child inside an alignItems:center parent', root({ alignItems: 'center' }, [v({ width: '100%', padding: 16 }, [t(10)])])],
  ['width 100% child inside a non-stretched auto-width wrapper', root({ alignItems: 'center' }, [v(d, [v({ width: '100%', height: 40 })])])],
  ['centered column wrapper whose child has flexGrow (errata StretchFlexBasis)', root({ alignItems: 'center' }, [v(d, [v({ flexGrow: 1 }, [t(3)])])])],
  ['margin auto: push last item to the right in a row', root(d, [v({ flexDirection: 'row', padding: 12 }, [bx(24, 24), v({ width: 24, height: 24, marginLeft: 'auto' })])])],
  ['minHeight card with centered content', root({ padding: 16 }, [v({ minHeight: 120, justifyContent: 'center', alignItems: 'center' }, [t(4)])])],
  ['text column with maxWidth 300 centered', root({ alignItems: 'center' }, [t(30, { maxWidth: 300 })])],
  ['row: Text(flex:1) + fixed button, long text wraps', root({ padding: 16 }, [v({ flexDirection: 'row', alignItems: 'center', columnGap: 8 }, [t(30, { flex: 1 }), bx(80, 36)])])],
  ['row: two Texts without flex, both long', root(d, [v({ flexDirection: 'row' }, [t(8), t(8)])])],
  ['padded row (not root): child minWidth 50% (main axis)', root(d, [v({ flexDirection: 'row', padding: 16 }, [v({ minWidth: '50%', height: 20 })])])],
  ['padded row (not root): long Text maxWidth 50% (main axis)', root(d, [v({ flexDirection: 'row', padding: 16 }, [t(30, { maxWidth: '50%' })])])],
  ['padded column height 300: child maxHeight 50% with taller content', root(d, [v({ height: 300, padding: 16 }, [v({ maxHeight: '50%' }, [bx(50, 400)])])])],
  ['flex:1 child with height inside an auto-height wrapper (no ScrollView)', root(d, [v(d, [v({ flex: 1, height: 48 })])])],
  ['flex:1 child with content inside an auto-height wrapper (no ScrollView)', root(d, [v(d, [v({ flex: 1 }, [t(40)])]), t(3)])],
  ['row of square thumbnails: flex:1 + aspectRatio 1, gap 8', root({ padding: 16 }, [v({ flexDirection: 'row', columnGap: 8 }, Array.from({ length: 3 }, () => v({ flex: 1, aspectRatio: 1 })))])],
  ['width 50% + aspectRatio 1 in a column', root({ padding: 16 }, [v({ width: '50%', aspectRatio: 1 })])],
  ['row wrap with three long Texts', root({ padding: 16 }, [v({ flexDirection: 'row', flexWrap: 'wrap' }, [t(8), t(20), t(5)])])],
  ['column space-between with three items in a fixed height', root(d, [v({ height: 300, justifyContent: 'space-between', padding: 16 }, [t(2), bx(40, 40), t(2)])])],
  ['image: flexGrow 1 + aspectRatio in a column (hero image)', root(d, [v({ flexGrow: 1, aspectRatio: 1.5 }), t(10)])],
  ['row alignItems center: Text flexShrink 1 + badge, inside a card with margin', root(d, [v({ margin: 16, padding: 12 }, [v({ flexDirection: 'row', alignItems: 'center' }, [t(25, { flexShrink: 1 }), v({ paddingHorizontal: 6, paddingVertical: 2, marginLeft: 8 }, [t(1)])])])])],
]

export const x3Scenarios: Scenario[] = idioms.map(([name, tree], i) => ({
  name: `x3/${String(i + 1).padStart(2, '0')} ${name}`,
  group: 'x3-idioms',
  viewport: { width: ROOT_W, height: ROOT_H },
  root: withIds(tree),
  text: { wordWidth: 30, lineHeight: 18 },
}))
