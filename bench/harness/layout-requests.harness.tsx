// Android: no view is left asking for a layout. NitroUI's splash screen holds a new Activity's window while any view
// under it has a layout request (HybridWindow.shouldKeepSplashScreen), so a request no layout pass answers leaves the
// window black after the Activity is made again (a color scheme switch: docs/internals/ANDROID.md).
// The tree is the gallery's tab bar: buttons with labels in a wrapping row, under a container whose position changes
// in a second commit before the platform's first layout pass (a layout effect setting state, as a safe area inset
// arriving does). iOS has no layout requests: `pendingLayout` is always empty there.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/core'
import { CssProbe } from '@nucss/bench'
import { useLayoutEffect, useState } from 'react'
import './layout-requests-probe.css'

const probe = new CssProbe()
const TITLES = ['Overview', 'Grid', 'Flexbox', 'Selectors', 'Cascade', 'Variables', 'Units', 'States', 'Tailwind', 'Paint']

let root: unknown
const pending = () => JSON.parse(probe.pendingLayout(root as never)) as { class: string; text?: string }[]

function Tabs({ moveTo }: { moveTo: number }) {
  const [top, setTop] = useState(0)
  useLayoutEffect(() => setTop(moveTo), [moveTo])
  return (
    <View className="lr-root" layout={{ paddingTop: top }} ref={(r: unknown) => { root = r }}>
      <View className="lr-tabs">
        {TITLES.map((t) => (
          <View key={t} className="lr-tab">
            <Text>{t}</Text>
          </View>
        ))}
      </View>
    </View>
  )
}

it('a container moved by a second commit before the first layout pass leaves no view asking for a layout', async () => {
  await render(<Tabs moveTo={24} />)
  await waitFor(() => expect(root).toBeDefined())
  // Several frames: every request a layout pass can answer is answered by then.
  await waitFor(() => expect(pending()).toEqual([]), { timeout: 1500 })
})

it('a container moved again later leaves no view asking for a layout', async () => {
  const r = await render(<Tabs moveTo={24} />)
  await waitFor(() => expect(pending()).toEqual([]), { timeout: 1500 })
  await r.rerender(<Tabs moveTo={40} />)
  await waitFor(() => expect(pending()).toEqual([]), { timeout: 1500 })
})
