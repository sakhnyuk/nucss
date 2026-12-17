import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { height, samples, scenes, width } from '../../bench/harness/pixels/scenes'
import { pixelAt, type Pixels } from '../css/png'
import { decode } from './diff'

export interface Capture {
  run: string
  id: string
  platform: string
  scale: number
  pixelScale: number
  window: number[]
  frames: number[][]
  points: number[]
  png: string
}

export function checkVersion(version: string, pin: string) {
  if (version.split('/').at(-1) !== pin) throw new Error('Expected Chrome ' + pin + ', got ' + version)
}

function dimensions(scale: number) {
  const w = Math.round(width * scale)
  const h = Math.round(height * scale)
  if (!Number.isFinite(scale) || scale > 8 || w < 1 || h < 1) throw new Error('Wrong scale')
  return { w, h }
}

export function unpack(input: Capture, run: string, platform: string) {
  if (input.run !== run || input.platform !== platform) throw new Error('Wrong run or platform')
  const { scale, window, pixelScale, png } = input
  if (scale !== pixelScale) throw new Error('Wrong scale')
  const { w, h } = dimensions(scale)
  if (window.length !== 4 || !window.every(Number.isFinite) || window[2] !== w || window[3] !== h)
    throw new Error('Wrong window dimensions for scale ' + scale)
  if (!png || typeof png !== 'string') throw new Error('Missing PNG')
  const bytes = Buffer.from(png, 'base64')
  return { bytes, pixels: decode(bytes, w, h) }
}

export function checkFrames(native: number[][], chrome: number[][], scale: number) {
  if (native.length !== chrome.length || !chrome.length) throw new Error('Missing layout boxes')
  for (let i = 0; i < chrome.length; i++) {
    // The outer container may start below system insets. Children have parent-relative frames.
    const box = native[i]!
    if (box.length !== 4 || !box.every(Number.isFinite)) throw new Error('Invalid frame ' + i)
    for (let j = i === 0 ? 2 : 0; j < 4; j++) {
      if (Math.round(box[j]! * scale) !== Math.round(chrome[i]![j]! * scale))
        throw new Error('Geometry mismatch at box ' + i + ': ' + box + ' vs ' + chrome[i])
    }
  }
}

function matches(color: number, expected: number) {
  return [0, 8, 16, 24].every((shift) => Math.abs(((color >>> shift) & 255) - ((expected >>> shift) & 255)) <= 4)
}

export function checkStamp(image: Pixels, scale: number, stamp: string) {
  const expected = Number('0xff' + stamp.slice(1))
  if (!matches(pixelAt(image, 4 * scale, 4 * scale), expected)) throw new Error('Stale or wrong scene marker')
}

export function checkSamples(image: Pixels, scale: number, points: number[]) {
  if (points.length !== samples.length) throw new Error('Missing Android samples')
  samples.forEach(([x, y], i) => {
    const color = pixelAt(image, Math.round(x * scale), Math.round(y * scale))
    if (!Number.isInteger(points[i]) || points[i]! < 0 || !matches(color, points[i]!))
      throw new Error('PixelCopy and sample disagree at ' + [x, y])
  })
}

// Verify artifacts independently of the CLI's exit status, even when discovery found zero test files.
export function verify(dir: string, run: string, platform: string) {
  if (!scenes.length) throw new Error('No pixel scenes registered')
  for (const { id } of scenes) {
    const base = join(dir, id)
    const report = JSON.parse(readFileSync(base + '.json', 'utf8'))
    if (report.run !== run || report.platform !== platform || report.id !== id || report.passed !== true)
      throw new Error('Missing, stale or failed result for ' + id)
    const { w, h } = dimensions(report.scale)
    for (const name of ['chrome', 'device', 'diff']) {
      const file = base + '.' + name + '.png'
      try {
        decode(readFileSync(file), w, h)
      } catch (error) {
        throw new Error('Invalid PNG ' + file + ': ' + error)
      }
    }
  }
}

if (import.meta.main) verify(process.argv[2]!, process.argv[3]!, process.argv[4]!)
