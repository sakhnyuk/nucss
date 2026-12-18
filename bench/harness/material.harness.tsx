// Android: the color roles are Material 3's (packages/nitro-ui/android/.../paint/MaterialRoles.kt). Each role JS
// reads equals the system's own Material role color (`android.R.color.system_*`, API 34+), light and dark; and how
// close the API 31–33 path (a tone of the dynamic palettes, CIELAB between steps) comes to them is measured and
// written to nuc-bench-material.json. iOS has no such resources: the test says so and stops.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Appearance } from 'nitro-ui-renderer'
import { getCSSVariable, useColorScheme } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import './material-probe.css'

const probe = new CssProbe()

/** Role → (Material role resource stem, alpha), as MaterialRoles.ROLES has it. Hue-named roles are not Material's. */
const MATERIAL: [role: string, m3: string, palette: string, light: number, dark: number, alpha: number][] = [
  ['label', 'on_surface', 'neutral1', 10, 90, 1],
  ['secondary-label', 'on_surface_variant', 'neutral2', 30, 80, 1],
  ['tertiary-label', 'on_surface', 'neutral1', 10, 90, 0.38],
  ['quaternary-label', 'on_surface', 'neutral1', 10, 90, 0.12],
  ['placeholder', 'on_surface_variant', 'neutral2', 30, 80, 1],
  ['link', 'primary', 'accent1', 40, 80, 1],
  ['accent', 'primary', 'accent1', 40, 80, 1],
  ['separator', 'outline_variant', 'neutral2', 80, 30, 1],
  ['background', 'surface', 'neutral1', 98, 6, 1],
  ['secondary-background', 'surface_container', 'neutral1', 94, 12, 1],
  ['tertiary-background', 'surface_container_high', 'neutral1', 92, 17, 1],
  ['grouped-background', 'surface_container', 'neutral1', 94, 12, 1],
  ['secondary-grouped-background', 'surface_bright', 'neutral1', 98, 24, 1],
  ['fill', 'surface_container_highest', 'neutral1', 90, 22, 1],
  ['secondary-fill', 'surface_container_high', 'neutral1', 92, 17, 1],
  ['system-gray', 'outline', 'neutral2', 50, 60, 1],
  ['on-accent', 'on_primary', 'accent1', 100, 20, 1],
]

function hex(argb: number, alpha: number): string {
  const a = Math.round(((argb >>> 24) & 255) * alpha)
  return '#' + [(argb >>> 16) & 255, (argb >>> 8) & 255, argb & 255, a].map((v) => v.toString(16).padStart(2, '0')).join('')
}

// CIELAB (D65), as MaterialRoles.Lab: for the API 31–33 path measured against the system's roles.
const lin = (c: number) => (c / 255 <= 0.04045 ? c / 255 / 12.92 : ((c / 255 + 0.055) / 1.055) ** 2.4)
const enc = (v: number) => Math.round(Math.min(Math.max(v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055, 0), 1) * 255)
const f = (t: number) => (t > 216 / 24389 ? Math.cbrt(t) : (24389 / 27 * t + 16) / 116)
const fi = (t: number) => (t ** 3 > 216 / 24389 ? t ** 3 : (116 * t - 16) / (24389 / 27))
function lab(argb: number): number[] {
  const [r, g, b] = [(argb >>> 16) & 255, (argb >>> 8) & 255, argb & 255].map(lin) as [number, number, number]
  const x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047
  const y = 0.2126729 * r + 0.7151522 * g + 0.072175 * b
  const z = (0.0193339 * r + 0.119192 * g + 0.9503041 * b) / 1.08883
  return [116 * f(y) - 16, 500 * (f(x) - f(y)), 200 * (f(y) - f(z))]
}
function argbOf(l: number[]): number {
  const fy = (l[0]! + 16) / 116
  const [x, y, z] = [0.95047 * fi(fy + l[1]! / 500), fi(fy), 1.08883 * fi(fy - l[2]! / 200)]
  const r = 3.2404542 * x - 1.5371385 * y - 0.4985314 * z
  const g = -0.969266 * x + 1.8760108 * y + 0.041556 * z
  const b = 0.0556434 * x - 0.2040259 * y + 1.0572252 * z
  return (0xff000000 | (enc(r) << 16) | (enc(g) << 8) | enc(b)) >>> 0
}
const STEPS: [tone: number, step: number][] = [[100, 0], [99, 10], [95, 50], [90, 100], [80, 200], [70, 300], [60, 400], [50, 500], [40, 600], [30, 700], [20, 800], [10, 900], [0, 1000]]
function tone(palette: string, t: number): number {
  const at = STEPS.find(([s]) => s === t)
  if (at) return probe.systemColor(`system_${palette}_${at[1]}`)
  const above = [...STEPS].reverse().find(([s]) => s > t)!
  const below = STEPS.find(([s]) => s < t)!
  const a = lab(probe.systemColor(`system_${palette}_${above[1]}`))
  const b = lab(probe.systemColor(`system_${palette}_${below[1]}`))
  const k = (above[0] - t) / (above[0] - below[0])
  return argbOf(a.map((v, i) => v + (b[i]! - v) * k))
}
const deltaE = (a: number, b: number) => Math.hypot(...lab(a).map((v, i) => v - lab(b)[i]!))

const seen: { scheme?: string } = {}
function Scheme() {
  seen.scheme = useColorScheme()
  return null
}

it("reads the roles as the system's Material 3 colors (Android 14+)", async () => {
  if (probe.systemColor('system_primary_light') < 0) {
    console.log('no Material role colors on this platform: nothing to check')
    return
  }
  await render(<Scheme />)
  const report: Record<string, unknown>[] = []
  for (const scheme of ['light', 'dark'] as const) {
    Appearance.setColorScheme(scheme)
    await waitFor(() => expect(seen.scheme).toBe(scheme))
    for (const [role, m3, palette, light, dark, alpha] of MATERIAL) {
      const system = probe.systemColor(`system_${m3}_${scheme}`)
      expect([role, getCSSVariable(`--nm-${role}`)]).toEqual([role, hex(system, alpha)])
      const approx = tone(palette, scheme === 'dark' ? dark : light)
      report.push({ scheme, role, m3, system: hex(system, 1), tonePath: hex(approx, 1), deltaE: Number(deltaE(system, approx).toFixed(2)) })
    }
    // system-red is Material's error (no dynamic palette for it before the error palette resources).
    expect(['system-red', getCSSVariable('--nm-system-red')]).toEqual(['system-red', hex(probe.systemColor(`system_error_${scheme}`), 1)])
  }
  Appearance.setColorScheme('auto')
  const path = probe.write('nuc-bench-material.json', JSON.stringify(report, null, 1))
  console.log(`API 31–33 path against the system's roles: max ΔE ${Math.max(...report.map((r) => r.deltaE as number))} (${path})`)
})
