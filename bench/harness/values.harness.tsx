// The values JS reads (docs/JS-VALUES.md) in the real app: useCSSVariable's value of a platform role equals the color
// UIKit resolved for a view painted with the same role, in light and in dark; the other kinds as the engine computes
// them; useColorScheme follows NitroUI's Appearance.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Appearance } from 'nitro-ui-renderer'
import { getCSSVariable, useColorScheme, useCSSVariable, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import './values-probe.css'

const probe = new CssProbe()

interface Read {
  layer?: { background?: { rgba: number[] } }
  children?: Read[]
}

/** A color the probe read (extended sRGB, 0–1) as `#rrggbbaa`, clipped as the hook's colors are. */
function hex(rgba: number[] | undefined): string {
  if (rgba === undefined) return 'none'
  return '#' + rgba.map((v) => Math.round(Math.min(Math.max(v, 0), 1) * 255).toString(16).padStart(2, '0')).join('')
}

const seen: { scheme?: string; fg?: unknown } = {}

function Probe() {
  seen.scheme = useColorScheme()
  seen.fg = useCSSVariable('--nv-fg')
  return null
}

async function painted(): Promise<{ fg: string; bg: string; on: string }> {
  let root: unknown
  await render(
    <View className="nv-root" ref={(r: unknown) => { root = r }}>
      <View className="nv-fg" />
      <View className="nv-bg" />
      <View className="nv-on" />
      <Probe />
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  const read = JSON.parse(probe.read(root as never)) as Read
  const [fg, bg, on] = read.children!.map((c) => hex(c.layer?.background?.rgba))
  return { fg: fg!, bg: bg!, on: on! }
}

it('gives each kind of value as the engine computed it', async () => {
  await painted()
  expect(getCSSVariable('--nv-brand')).toBe('#5b8defff')
  expect(getCSSVariable('--nv-gap')).toBe(16)
  expect(getCSSVariable('--nv-weight')).toBe('bold')
  expect(getCSSVariable('--nv-missing')).toBe(undefined)
  // The CSS way to a breakpoint: a variable set inside @media (every phone is wider than 300 pt).
  expect(getCSSVariable('--nv-columns')).toBe(2)
})

it('resolves a role as UIKit does, and follows the color scheme', async () => {
  // Android's probe doesn't read nucss's painted backgrounds yet (docs/internals/BENCH.md): material.harness.tsx checks
  // the roles there against the system's own colors.
  if (probe.systemColor('system_primary_light') >= 0) return
  // Mount our own subscriber before waiting for the first scheme change.
  await painted()
  try {
    for (const scheme of ['light', 'dark'] as const) {
      Appearance.setColorScheme(scheme)
      await waitFor(() => expect(seen.scheme).toBe(scheme))
      const p = await painted()
      expect(getCSSVariable('--nv-fg')).toBe(p.fg)
      expect(getCSSVariable('--nv-bg')).toBe(p.bg)
      expect(getCSSVariable('--nv-accent-text')).toBe(p.on)
      await waitFor(() => expect(seen.fg).toBe(p.fg))
      expect(getCSSVariable('--nv-ink')).toBe(scheme === 'dark' ? '#ffffffff' : '#000000ff')
    }
  } finally {
    Appearance.setColorScheme('auto')
  }
})
