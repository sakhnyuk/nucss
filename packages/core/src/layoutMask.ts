import type { SharedViewProps } from 'nitro-ui-renderer'

type LayoutProps = NonNullable<SharedViewProps['layout']>

// Bit numbers of the engine's `style::field` (crates/nucss-engine/src/style.rs).
const W = 0, H = 1, AR = 2, MINW = 3, MAXW = 4, MINH = 5, MAXH = 6, GROW = 7, SHRINK = 8, BASIS = 9
const DIR = 10, WRAP = 11, ROWGAP = 12, COLGAP = 13, JUSTIFY = 14, ITEMS = 15, SELF = 16, POS = 17
const IL = 18, IR = 19, IT = 20, IB = 21, ML = 22, MR = 23, MT = 24, MB = 25
const PL = 26, PR = 27, PT = 28, PB = 29, BORDER = 30, OVERFLOW = 31

const bits: Record<keyof LayoutProps, number[]> = {
  width: [W],
  height: [H],
  aspectRatio: [AR],
  minWidth: [MINW],
  maxWidth: [MAXW],
  minHeight: [MINH],
  maxHeight: [MAXH],
  flex: [GROW, SHRINK, BASIS],
  flexGrow: [GROW],
  flexShrink: [SHRINK],
  flexDirection: [DIR],
  flexWrap: [WRAP],
  gap: [ROWGAP, COLGAP],
  rowGap: [ROWGAP],
  columnGap: [COLGAP],
  justifyContent: [JUSTIFY],
  alignItems: [ITEMS],
  alignSelf: [SELF],
  position: [POS],
  left: [IL],
  right: [IR],
  top: [IT],
  bottom: [IB],
  margin: [ML, MR, MT, MB],
  marginHorizontal: [ML, MR],
  marginVertical: [MT, MB],
  marginLeft: [ML],
  marginRight: [MR],
  marginTop: [MT],
  marginBottom: [MB],
  padding: [PL, PR, PT, PB],
  paddingHorizontal: [PL, PR],
  paddingVertical: [PT, PB],
  paddingLeft: [PL],
  paddingRight: [PR],
  paddingTop: [PT],
  paddingBottom: [PB],
  borderWidth: [BORDER],
  overflow: [OVERFLOW],
}

/** The engine's field bits of the props a `layout` object has (an `undefined` value is absent). */
export function layoutMask(layout: LayoutProps | undefined): number {
  if (layout == null) return 0
  let mask = 0
  let key: keyof LayoutProps
  for (key in layout) {
    if (layout[key] === undefined) continue
    for (const bit of bits[key] ?? []) mask += mask % 2 ** (bit + 1) >= 2 ** bit ? 0 : 2 ** bit
  }
  return mask
}
