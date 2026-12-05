// Deterministic stand-in for UILabel measurement, shared by every provider.
//
// Text is `words` words of `wordWidth` points; lines are `lineHeight` points tall. The available width wraps
// whole words (at least one word per line). The measured width is the longest line, the height is lines x
// lineHeight. The constraint handling mirrors HybridLabel.swift:17-41 in NitroUI: an Undefined dimension is
// unbounded (UIKit's greatestFiniteMagnitude), then Exactly returns the given size and AtMost clamps with min.
import { Mode } from './provider'
import type { TextSpec } from './types'

export const DEFAULT_WORD_WIDTH = 30
export const DEFAULT_LINE_HEIGHT = 20

export function measureText(
  spec: TextSpec,
  width: number,
  widthMode: Mode,
  height: number,
  heightMode: Mode,
): [number, number] {
  const wordWidth = spec.wordWidth ?? DEFAULT_WORD_WIDTH
  const lineHeight = spec.lineHeight ?? DEFAULT_LINE_HEIGHT
  const words = Math.max(0, Math.floor(spec.words))
  let measuredWidth = 0
  let measuredHeight = 0
  if (words > 0) {
    const available = widthMode === Mode.Undefined ? Number.MAX_VALUE : width
    // The 0.001 slack keeps a line that fits exactly from wrapping because of float rounding.
    const fit = Math.floor((available + 0.001) / wordWidth)
    const perLine = Math.min(words, Math.max(1, fit))
    const lines = Math.ceil(words / perLine)
    measuredWidth = perLine * wordWidth
    measuredHeight = lines * lineHeight
  }
  if (widthMode === Mode.Exactly) measuredWidth = width
  else if (widthMode === Mode.AtMost) measuredWidth = Math.min(measuredWidth, width)
  if (heightMode === Mode.Exactly) measuredHeight = height
  else if (heightMode === Mode.AtMost) measuredHeight = Math.min(measuredHeight, height)
  return [measuredWidth, measuredHeight]
}
