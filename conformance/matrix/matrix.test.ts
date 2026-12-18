import { expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { height, scenes, width } from '../../bench/harness/pixels/scenes'
import { checkFrames, checkSamples, checkStamp, checkVersion, unpack, verify } from './check'
import { configure } from './config'
import { compare, decode, encode } from './diff'

function image(w = 9, h = 5) {
  return { width: w, height: h, data: new Uint8Array(w * h * 4).fill(255) }
}

test('a missing one-pixel stripe and a one-pixel edge shift both fail', () => {
  for (const end of [4, 9]) {
    const ref = image()
    const actual = image()
    for (let y = 0; y < 5; y++) {
      for (let x = 3; x < end; x++) {
        const offset = (y * 9 + x) * 4
        ref.data[offset] = 0
        if (x > 3) actual.data[offset] = 0
      }
    }
    const { stats, diff } = compare(ref, actual, 'flat')
    expect(stats.count).toBe(5)
    expect(stats.first[0]).toEqual([3, 0, 255])
    expect(diff.data[12]).toBe(255)
  }
})

test('alpha-only differences are visible in the opaque amplified diff', () => {
  const actual = image(2, 1)
  actual.data[3] = 240
  const { stats, diff } = compare(image(2, 1), actual, 'flat')
  expect(stats.count).toBe(1)
  expect(Array.from(diff.data)).toEqual([60, 60, 60, 255, 0, 0, 0, 255])
})

test('a sharp edge cannot move by one pixel inside a blur block', () => {
  // Averaging adjacent columns turns the 40-level shift into a 20-level difference.
  const reference = image(4, 2)
  const actual = image(4, 2)
  for (let y = 0; y < 2; y++) {
    reference.data[y * 16] = actual.data[y * 16] = 215
    reference.data[y * 16 + 4] = 215
  }
  expect(compare(reference, actual, 'blur').stats.count).toBeGreaterThan(0)
  // Moving a thin stripe within a 2x2 block leaves its average unchanged.
  reference.data[0] = reference.data[16] = 255
  expect(compare(reference, actual, 'blur').stats.count).toBeGreaterThan(0)
})

test('inclusive channel thresholds and partial blur blocks', () => {
  for (const [kind, limit] of [['flat', 4], ['smooth', 6], ['blur', 24]] as const) {
    const actual = image()
    actual.data[actual.data.length - 2] = 255 - limit
    expect(compare(image(), actual, kind).stats.count).toBe(0)
    actual.data[actual.data.length - 2] = 254 - limit
    expect(compare(image(), actual, kind).stats.count).toBe(1)
  }
  const actual = image(2, 2)
  actual.data[0] = actual.data[8] = 225
  actual.data[4] = actual.data[12] = 237
  expect(compare(image(2, 2), actual, 'blur').stats.peak).toBe(24)
  expect(compare(image(2, 2), actual, 'smooth').stats.count).toBe(4)
  const spike = image()
  spike.data[0] = 159
  expect(compare(image(), spike, 'blur').stats.count).toBe(1)
  expect(() => compare(image(), image(8), 'flat')).toThrow('dimensions')
})

test('PNG round trip, damaged payloads and incorrect dimensions', () => {
  const original = image()
  original.data[5] = 88
  const bytes = encode(original)
  expect(decode(bytes, 9, 5)).toEqual(original)
  expect(() => decode(bytes, 9, 4)).toThrow('dimensions')
  expect(() => decode(bytes.subarray(0, -12), 9, 5)).toThrow('Incomplete')
  bytes[45] ^= 1
  expect(() => decode(bytes, 9, 5)).toThrow('Broken')
})

test('capture identity, physical dimensions and independent 420 dpi layout checks', () => {
  const scale = 2.625
  const w = width * scale
  const h = height * scale
  const pixels = image(w, h)
  const input = { id: 'overlap', run: 'a', platform: 'android', scale, pixelScale: scale, window: [0, 80, w, h],
    frames: [], points: [], png: encode(pixels).toString('base64') }
  expect(unpack(input, 'a', 'android').pixels.width).toBe(w)
  expect(() => unpack(input, 'old', 'android')).toThrow('run')
  expect(() => unpack({ ...input, png: '' }, 'a', 'android')).toThrow('PNG')
  expect(() => unpack({ ...input, scale: 3 }, 'a', 'android')).toThrow('scale')
  expect(() => unpack({ ...input, scale: 3, pixelScale: 3 }, 'a', 'android')).toThrow('dimensions')
  const frames = [[0, 0, width, height], [8, 8, 16, 16]]
  checkFrames(frames, frames, scale)
  expect(() => checkFrames([frames[0]!, [8 + 1 / scale, 8, 16, 16]], frames, scale)).toThrow('Geometry')
  expect(() => checkFrames(frames.slice(1), frames, scale)).toThrow('Missing')
  checkStamp(pixels, scale, '#ffffff')
  expect(() => checkStamp(pixels, scale, '#00ff00')).toThrow('Stale')
  checkSamples(pixels, scale, Array(4).fill(0xffffffff))
  expect(() => checkSamples(pixels, scale, [-1, 0, 0, 0])).toThrow('disagree')
})

test('missing or mismatched Chrome version cannot pass', () => {
  checkVersion('Chrome/123', '123')
  for (const actual of ['', 'Chrome/122']) expect(() => checkVersion(actual, '123')).toThrow('Expected Chrome')
})

test('an empty scene list cannot pass an empty run', () => {
  const saved = scenes.splice(0)
  try {
    expect(() => verify('', 'new', 'ios')).toThrow('No pixel scenes')
  } finally {
    scenes.push(...saved)
  }
})

test('an omitted scene, stale report, failed comparison or lost PNG fails the run', () => {
  const dir = mkdtempSync(join(tmpdir(), 'pixel-test-'))
  try {
    const valid = encode(image(width, height))
    const report = (id: string, run = 'new', passed = true, scale = 1) =>
      writeFileSync(join(dir, id + '.json'), JSON.stringify({ id, run, passed, platform: 'ios', scale }))
    const check = () => verify(dir, 'new', 'ios')
    for (const { id } of scenes) {
      expect(check).toThrow()
      report(id)
      for (const name of ['chrome', 'device', 'diff']) writeFileSync(join(dir, id + '.' + name + '.png'), valid)
    }
    check()
    const id = scenes[0]!.id
    report(id, 'old')
    expect(check).toThrow('stale')
    report(id, 'new', false)
    expect(check).toThrow('failed')
    report(id, 'new', true, 0)
    expect(check).toThrow('scale')
    report(id, 'new', true, 2)
    expect(check).toThrow('dimensions')
    report(id)
    for (const name of ['chrome', 'device', 'diff']) {
      const file = join(dir, id + '.' + name + '.png')
      for (const invalid of ['bad', valid.subarray(0, -12), encode(image(width, height - 1))]) {
        writeFileSync(file, invalid)
        expect(check).toThrow('PNG')
      }
      writeFileSync(file, valid)
    }
    rmSync(join(dir, id + '.device.png'))
    expect(check).toThrow()
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('the pixel server belongs to a private test root and cleanup preserves concurrent bench edits', () => {
  const dir = mkdtempSync(join(tmpdir(), 'pixel-config-'))
  try {
    const bench = join(dir, 'bench')
    const config = join(bench, 'app.json')
    const root = join(dir, '.app')
    mkdirSync(bench)
    mkdirSync(join(bench, '.nitro'))
    mkdirSync(join(bench, 'node_modules'))
    const original = JSON.stringify({ layoutEngine: '@nucss/nitro-ui/layout', entry: 'src/index.tsx' })
    writeFileSync(config, original)
    configure(bench, dir, ['run', 'ios', 'simulator', 'pin'])
    const isolated = JSON.parse(readFileSync(join(root, 'app.json'), 'utf8'))
    expect(isolated.harness.servers[0].command.slice(-5)).toEqual([dir, 'run', 'ios', 'simulator', 'pin'])
    expect(isolated.ios.project).toBe(join(bench, 'ios/NitroUI.xcodeproj'))
    expect(isolated.android.project).toBe(join(bench, 'android'))
    expect(readFileSync(config, 'utf8')).toBe(original)
    writeFileSync(config, '{"entry":"edited.tsx"}')
    rmSync(root, { recursive: true })
    expect(readFileSync(config, 'utf8')).toBe('{"entry":"edited.tsx"}')
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('round clips accept partial coverage only on the arc and preserve one-pixel edge errors', () => {
  const clip = { x: 2, y: 2, width: 8, height: 8, radius: 3 }
  const ref = image(12, 12)
  const paint = (target: typeof ref, x: number, y: number, gray: number) =>
    target.data.set([gray, gray, gray, 255], 4 * (y * target.width + x))
  paint(ref, 6, 6, 0)
  paint(ref, 3, 2, 128)
  const actual = { ...ref, data: ref.data.slice() }
  paint(actual, 3, 2, 64)
  const check = () => compare(ref, actual, 'flat', clip).stats
  expect(check().count).toBe(0)
  expect(check().aa?.count).toBe(1)
  actual.data[4 * (2 * 12 + 3)] = 80
  expect(check().count).toBe(1) // Off the foreground/background color line.
  paint(actual, 3, 2, 0)
  expect(check().count).toBe(1) // At least half a pixel of coverage changed.
  paint(actual, 3, 2, 255)
  paint(actual, 4, 2, 128)
  expect(check().count).toBeGreaterThan(0)
  paint(actual, 3, 2, 128)
  paint(actual, 4, 2, 255)
  paint(actual, 6, 2, 239)
  expect(check().count).toBe(1) // Straight edge.
})
