import { crc32, deflateSync } from 'node:zlib'
import { readPng, type Pixels } from '../css/png'

export const tolerance = { flat: 4, smooth: 6, blur: 24 }
export type Kind = keyof typeof tolerance

const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])

function chunk(type: string, data: Uint8Array) {
  const bytes = Buffer.alloc(data.length + 12)
  bytes.writeUInt32BE(data.length)
  bytes.write(type, 4)
  bytes.set(data, 8)
  bytes.writeUInt32BE(crc32(bytes.subarray(4, -4)), bytes.length - 4)
  return bytes
}

/** An unfiltered 8-bit RGBA image for the amplified difference. */
export function encode({ width, height, data }: Pixels) {
  const header = Buffer.alloc(13)
  header.writeUInt32BE(width)
  header.writeUInt32BE(height, 4)
  header.set([8, 6], 8)
  const stride = width * 4
  const rows = Buffer.alloc((stride + 1) * height)
  for (let y = 0; y < height; y++) rows.set(data.subarray(y * stride, (y + 1) * stride), y * (stride + 1) + 1)
  return Buffer.concat([signature, chunk('IHDR', header), chunk('IDAT', deflateSync(rows)), chunk('IEND', Buffer.alloc(0))])
}

/** Validate the PNG envelope and dimensions before decoding the pixel data. */
export function decode(bytes: Buffer, width: number, height: number) {
  if (!bytes.subarray(0, 8).equals(signature)) throw new Error('Missing PNG signature')
  let offset = 8
  while (offset < bytes.length) {
    const length = bytes.readUInt32BE(offset)
    const end = offset + 8 + length
    const type = bytes.toString('ascii', offset + 4, offset + 8)
    if (end + 4 > bytes.length || crc32(bytes.subarray(offset + 4, end)) !== bytes.readUInt32BE(end))
      throw new Error('Broken PNG chunk: ' + type)
    if (offset === 8 && type !== 'IHDR') throw new Error('Missing PNG header')
    if (type === 'IHDR' && (offset !== 8 || end !== 29 || bytes.readUInt32BE(16) !== width || bytes.readUInt32BE(20) !== height))
      throw new Error('Wrong PNG dimensions')
    offset = end + 4
    if (type === 'IEND') {
      if (offset !== bytes.length || length !== 0) throw new Error('Broken PNG end')
      return readPng(bytes)
    }
  }
  throw new Error('Incomplete PNG')
}

// If neighboring pixels already differ by more than the blur tolerance, a one-pixel shift
// across that boundary must not disappear into the average, even within a single block.
function sharp(image: Pixels, x: number, y: number, k: number) {
  const { width, height, data } = image
  const value = data[k]!
  return (x > 0 && Math.abs(value - data[k - 4]!) > tolerance.blur)
    || (x + 1 < width && Math.abs(value - data[k + 4]!) > tolerance.blur)
    || (y > 0 && Math.abs(value - data[k - 4 * width]!) > tolerance.blur)
    || (y + 1 < height && Math.abs(value - data[k + 4 * width]!) > tolerance.blur)
}

/** Chrome geometry in physical pixels, for a solid fill clipped to a circular radius. */
export interface RoundClip {
  x: number
  y: number
  width: number
  height: number
  radius: number
}

// Only the pixel squares cut by an arc can have partial coverage. Both renderings must be
// mixtures of the same two opaque colors and agree within one third of a pixel of coverage.
function coverageDelta(ref: Pixels, actual: Pixels, clip: RoundClip, x: number, y: number) {
  const { width, height, radius: r } = clip
  const dx = Math.abs(x + 0.5 - clip.x - width / 2) - width / 2 + r
  const dy = Math.abs(y + 0.5 - clip.y - height / 2) - height / 2 + r
  if (dx <= 0 || dy <= 0 || Math.hypot(dx - 0.5, dy - 0.5) > r || Math.hypot(dx + 0.5, dy + 0.5) < r)
    return Infinity
  const fg = 4 * (Math.floor(clip.y + height / 2) * ref.width + Math.floor(clip.x + width / 2))
  const bg = 4 * (ref.width - 1)
  const k = 4 * (y * ref.width + x)
  const span = [0, 1, 2].map((c) => ref.data[fg + c]! - ref.data[bg + c]!)
  const axis = span.reduce((best, v, i) => Math.abs(v) > Math.abs(span[best]!) ? i : best, 0)
  if (!span[axis]) return Infinity
  function coverage(image: Pixels) {
    const t = (image.data[k + axis]! - ref.data[bg + axis]!) / span[axis]!
    if (image.data[k + 3] !== 255 || t < 0 || t > 1) return NaN
    return span.every((v, c) => Math.abs(ref.data[bg + c]! + v * t - image.data[k + c]!) <= tolerance.flat) ? t : NaN
  }
  return Math.abs(coverage(ref) - coverage(actual))
}

/** Compare physical pixels. Only blur uses 2x2 averages, including partial blocks at odd edges. */
export function compare(reference: Pixels, actual: Pixels, kind: Kind, clip?: RoundClip) {
  const { width, height } = reference
  if (actual.width !== width || actual.height !== height) throw new Error('Different image dimensions')
  const data = new Uint8Array(width * height * 4)
  const step = kind === 'blur' ? 2 : 1
  const limit = tolerance[kind]
  const aa = { count: 0, peak: 0, coverageLimit: 1 / 3 }
  let count = 0
  let peak = 0
  const first: number[][] = []
  for (let y = 0; y < height; y += step) {
    for (let x = 0; x < width; x += step) {
      const right = Math.min(x + step, width)
      const bottom = Math.min(y + step, height)
      let delta = 0
      for (let c = 0; c < 4; c++) {
        let sum = 0
        for (let j = y; j < bottom; j++) {
          for (let i = x; i < right; i++) {
            const k = 4 * (j * width + i) + c
            const difference = actual.data[k]! - reference.data[k]!
            sum += difference
            const magnitude = Math.abs(difference)
            if (step === 2 && magnitude > limit && (sharp(reference, i, j, k) || sharp(actual, i, j, k)))
              delta = Math.max(delta, magnitude)
            const amplified = Math.min(255, 4 * magnitude)
            if (c < 3) data[k] = amplified
            else {
              // The diff is opaque. Show alpha error as a grayscale floor on all three channels.
              data[k] = 255
              for (let rgb = k - 3; rgb < k; rgb++) data[rgb] = Math.max(data[rgb]!, amplified)
            }
          }
        }
        delta = Math.max(delta, Math.abs(sum) / ((right - x) * (bottom - y)))
      }
      if (clip && kind === 'flat' && delta > limit) {
        const coverage = coverageDelta(reference, actual, clip, x, y)
        if (coverage < aa.coverageLimit) {
          aa.count++
          aa.peak = Math.max(aa.peak, coverage)
          continue
        }
      }
      peak = Math.max(peak, delta)
      if (delta > limit) {
        count++
        if (first.length < 20) first.push([x, y, delta])
      }
    }
  }
  return { diff: { width, height, data }, stats: { kind, limit, step, peak, count, first, aa: clip ? aa : undefined } }
}
