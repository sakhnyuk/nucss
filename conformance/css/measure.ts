// The text leaf's measure function for the engine, written to give what Chrome gives for a block whose content is
// `words` inline-block boxes of wordWidth x lineHeight with no spaces between them:
//
//   max-content width = words * wordWidth (one line), min-content width = wordWidth (one word per line);
//   at an available width w the box is fit-content wide: clamp(min-content, w, max-content), and the words wrap
//   to that width; height = lines * lineHeight.
//
// This differs from ../lib/text.ts on purpose: that one mirrors UILabel (width of the longest wrapped line);
// a CSS block with wrapped inline content is as wide as the space it is offered, not as its longest line.
// The engine's NitroUI measure contract has no min-content request: the engine asks the min-content width through
// `nuc_node_set_min_content` (engine.ts: one word), then the height at that width here (Exactly).
import { Mode } from '../lib/provider'

export function measureWords(
  words: number,
  wordWidth: number,
  lineHeight: number,
  width: number,
  widthMode: Mode,
  height: number,
  heightMode: Mode,
): [number, number] {
  const max = words * wordWidth
  const min = Math.min(wordWidth, max)
  let w: number
  if (widthMode === Mode.Exactly) w = width
  else if (widthMode === Mode.AtMost) w = Math.max(min, Math.min(max, width))
  else w = max
  // The slack keeps a line that fits exactly (in float32) from wrapping.
  const perLine = Math.max(1, Math.floor((w + 0.001) / wordWidth))
  const lines = words > 0 ? Math.ceil(words / perLine) : 0
  const h = heightMode === Mode.Exactly ? height : lines * lineHeight
  return [w, h]
}
