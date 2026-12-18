// Android: a live color scheme switch repaints the backgrounds nucss drew. NitroUI's Appearance.setColorScheme
// recreates the Activity (as a system switch does when the app doesn't handle the configuration change itself); the
// views live on in the new one and must be painted for its scheme. Read as pixels (CssProbe.sample): Android's probe
// doesn't read painted backgrounds as values. iOS: UIKit resolves dynamic colors itself; the test says so and stops.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Appearance } from 'nitro-ui-renderer'
import { useColorScheme, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import './scheme-probe.css'

const probe = new CssProbe()
const hex = (argb: number) => '#' + (argb >>> 0).toString(16).padStart(8, '0').slice(2)

const seen: { scheme?: string } = {}
function Scheme() {
  seen.scheme = useColorScheme()
  return null
}

it('repaints scheme-dependent backgrounds when the scheme switches, both ways', async () => {
  let lightDark: unknown
  let role: unknown
  await render(
    <View className="ns-root">
      <View className="ns-light-dark" ref={(r: unknown) => { lightDark = r }} />
      <View className="ns-role" ref={(r: unknown) => { role = r }} />
      <Scheme />
    </View>,
  )
  await waitFor(() => expect(lightDark).toBeDefined())
  if (probe.sample(lightDark as never, 20, 20) < 0) {
    console.log('no pixel reading on this platform: nothing to check')
    return
  }
  const surface = (scheme: 'light' | 'dark') => {
    const material = probe.systemColor(`system_surface_${scheme}`)
    // Before Material roles (the iOS 17 copy): white and black.
    return material >= 0 ? hex(material) : scheme === 'dark' ? '#000000' : '#ffffff'
  }
  for (const scheme of ['light', 'dark', 'light', 'dark', 'light'] as const) {
    Appearance.setColorScheme(scheme)
    await waitFor(() => expect(seen.scheme).toBe(scheme))
    await waitFor(() => expect([scheme, hex(probe.sample(lightDark as never, 20, 20))]).toEqual([scheme, scheme === 'dark' ? '#8e4ec6' : '#ffd60a']), { timeout: 3000 })
    await waitFor(() => expect([scheme, hex(probe.sample(role as never, 20, 20))]).toEqual([scheme, surface(scheme)]), { timeout: 3000 })
  }
  Appearance.setColorScheme('auto')
})
