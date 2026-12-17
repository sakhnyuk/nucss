// Started by NitroUI's harness.servers for the explicit pixel suite only.
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { Browser } from '../css/cdp'
import { type Box, height, port, scenes, type Scene, width } from '../../bench/harness/pixels/scenes'
import { type Capture, checkFrames, checkSamples, checkStamp, checkVersion, unpack } from './check'
import { compare, encode, type RoundClip } from './diff'
import { readPng } from '../css/png'

if (process.argv.length !== 7) throw new Error('Run scripts/test-pixels.sh')
const [dir, run, platform, device, nitro] = process.argv.slice(2) as [string, string, string, string, string]
const css = readFileSync(join(import.meta.dir, '../../bench/harness/pixels/scenes.css'), 'utf8')
const pin = readFileSync(join(import.meta.dir, '../../scripts/ci/chrome-version'), 'utf8').trim()
const browser = await Browser.launch()
const chrome = await browser.version().catch(async (error) => { await browser.close(); throw error })

function html(box: Box): string {
  return '<div class="mx-' + box.name + '">' + (box.children ?? []).map(html).join('') + '</div>'
}

async function reference(scene: Scene, scale: number, stamp: string) {
  const page = await browser.newPage({ width, height, scale })
  try {
    await page.setContent(`<!doctype html><style>body{margin:0}${css}</style>
      <div class="mx-scene"><div class="mx-marker" style="--stamp:${stamp}"></div>${scene.boxes.map(html).join('')}</div>`)
    const frames = await page.evaluate<number[][]>(`Array.from(document.querySelectorAll("div"), el => {
      const r = el.getBoundingClientRect(), p = el.parentElement.getBoundingClientRect()
      return [r.x - p.x, r.y - p.y, r.width, r.height]
    })`)
    const clip = await page.evaluate<RoundClip | null>(`(() => {
      const node = document.querySelector('.mx-round')
      if (!node) return null
      const { x, y, width, height } = node.getBoundingClientRect()
      const radius = parseFloat(getComputedStyle(node).borderTopLeftRadius)
      const s = devicePixelRatio
      return { x: x*s, y: y*s, width: width*s, height: height*s, radius: radius*s }
    })()`)
    const png = await page.screenshot({ x: 0, y: 0, width, height })
    return { frames, png, clip: clip ?? undefined }
  } finally {
    await page.close()
  }
}

async function evaluate(scene: Scene, stamp: string, input: Capture) {
  const { id, kind } = scene
  const base = join(dir, id)
  const { bytes, pixels } = unpack(input, run, platform)
  writeFileSync(base + '.device.png', bytes)
  const { scale, window, frames, points } = input
  const ref = await reference(scene, scale, stamp)
  writeFileSync(base + '.chrome.png', ref.png)
  const expected = readPng(ref.png)
  const { diff, stats } = compare(expected, pixels, kind, ref.clip)
  writeFileSync(base + '.diff.png', encode(diff))
  const errors: string[] = []
  try {
    checkStamp(pixels, scale, stamp)
    checkStamp(expected, scale, stamp)
    checkFrames(frames, ref.frames, scale)
    if (id === 'overlap' && platform === 'android') checkSamples(pixels, scale, points)
  } catch (error) {
    errors.push(String(error))
  }
  if (stats.count) errors.push(stats.count + ' differences, peak ' + stats.peak + ' at tolerance ' + stats.limit)
  const report = { run, id, platform, device, nitro, chrome, scale, window, stamp, frames, chromeFrames: ref.frames, clip: ref.clip,
    points, stats, errors, passed: !errors.length }
  writeFileSync(base + '.json', JSON.stringify(report, null, 2) + '\n')
  if (errors.length) throw new Error(id + ': ' + errors.join(', ') + ' (' + base + '.json)')
  return new Response(id + ': peak ' + stats.peak + ', tolerance ' + stats.limit)
}

const stamps = new Map<string, string>()
const received = new Set<string>()
try {
  checkVersion(chrome, pin)
  const server = Bun.serve({
    hostname: '127.0.0.1', port, maxRequestBodySize: 8 << 20, idleTimeout: 60,
    async fetch(request) {
      const id = new URL(request.url).pathname.slice(1)
      const scene = scenes.find((item) => item.id === id)
      if (!scene) return new Response('Unknown scene', { status: 404 })
      try {
        if (request.method === 'GET') {
          if (stamps.has(id)) throw new Error('Duplicate scene ' + id)
          // Separate consecutive scenes even if their random channels happen to coincide.
          const red = (32 + 32 * scenes.indexOf(scene)).toString(16)
          const stamp = '#' + red + crypto.randomUUID().slice(0, 4)
          stamps.set(id, stamp)
          return Response.json({ run, stamp })
        }
        const stamp = stamps.get(id)
        if (!stamp || request.method !== 'POST' || received.has(id)) throw new Error('Unexpected capture ' + id)
        received.add(id)
        const input = await request.json() as Capture
        if (input.id !== id) throw new Error('Wrong scene')
        return await evaluate(scene, stamp, input)
      } catch (error) {
        console.error(error)
        return new Response(String(error), { status: 400 })
      }
    },
  })
  const stop = async () => {
    await server.stop(true)
    await browser.close()
    process.exit()
  }
  process.once('SIGTERM', stop)
  process.once('SIGINT', stop)
} catch (error) {
  await browser.close()
  throw error
}
