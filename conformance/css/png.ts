// A PNG reader for the pixel checks (`paint-chrome.ts`): 8-bit RGB / RGBA, not interlaced — what Chrome's
// `Page.captureScreenshot` writes. Gives straight RGBA rows.
import { inflateSync } from 'node:zlib'

export interface Pixels {
  width: number
  height: number
  /** RGBA, row after row. */
  data: Uint8Array
}

export function readPng(png: Uint8Array): Pixels {
  const view = new DataView(png.buffer, png.byteOffset, png.byteLength)
  let at = 8
  let width = 0
  let height = 0
  let channels = 0
  const idat: Uint8Array[] = []
  while (at < png.length) {
    const length = view.getUint32(at)
    const type = String.fromCharCode(...png.subarray(at + 4, at + 8))
    const body = png.subarray(at + 8, at + 8 + length)
    if (type === 'IHDR') {
      width = view.getUint32(at + 8)
      height = view.getUint32(at + 12)
      const depth = body[8]
      const color = body[9]
      if (depth !== 8 || body[12] !== 0 || (color !== 2 && color !== 6)) throw new Error(`a PNG this reader doesn't take (depth ${depth}, color ${color})`)
      channels = color === 6 ? 4 : 3
    } else if (type === 'IDAT') {
      idat.push(body)
    }
    at += 12 + length
  }
  const raw = inflateSync(Buffer.concat(idat))
  const stride = width * channels
  const out = new Uint8Array(width * height * 4)
  const prev = new Uint8Array(stride)
  const row = new Uint8Array(stride)
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)]!
    const line = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1))
    for (let i = 0; i < stride; i++) {
      const a = i >= channels ? row[i - channels]! : 0
      const b = prev[i]!
      const c = i >= channels ? prev[i - channels]! : 0
      const x = line[i]!
      let v: number
      switch (filter) {
        case 0: v = x; break
        case 1: v = x + a; break
        case 2: v = x + b; break
        case 3: v = x + ((a + b) >> 1); break
        default: {
          const p = a + b - c
          const pa = Math.abs(p - a)
          const pb = Math.abs(p - b)
          const pc = Math.abs(p - c)
          v = x + (pa <= pb && pa <= pc ? a : pb <= pc ? b : c)
        }
      }
      row[i] = v & 0xff
    }
    for (let px = 0; px < width; px++) {
      const o = (y * width + px) * 4
      out[o] = row[px * channels]!
      out[o + 1] = row[px * channels + 1]!
      out[o + 2] = row[px * channels + 2]!
      out[o + 3] = channels === 4 ? row[px * channels + 3]! : 255
    }
    prev.set(row)
  }
  return { width, height, data: out }
}

/** The pixel at (`x`, `y`) as `0xAARRGGBB`. */
export function pixelAt(p: Pixels, x: number, y: number): number {
  const o = (Math.floor(y) * p.width + Math.floor(x)) * 4
  return ((p.data[o + 3]! << 24) | (p.data[o]! << 16) | (p.data[o + 1]! << 8) | p.data[o + 2]!) >>> 0
}
