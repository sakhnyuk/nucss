// Android: no view is left asking for a layout. NitroUI's splash screen holds a new Activity's window while any view
// under it has a layout request (HybridWindow.shouldKeepSplashScreen), so a request no layout pass answers leaves the
// window black after the Activity is made again (a color scheme switch: docs/internals/ANDROID.md).
// The tree is the gallery's tab bar: buttons with labels in a wrapping row, under a container whose position changes
// in a second commit before the platform's first layout pass (a layout effect setting state, as a safe area inset
// arriving does). iOS has no layout requests: `pendingLayout` is always empty there.
// The last tests are the same trees with NitroUI's own components: what NitroUI itself leaves (gap 32).
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/core'
import { CssProbe } from '@nucss/bench'
import { Platform } from 'nitro-ui-core'
import { Text as NitroText, View as NitroView } from 'nitro-ui-renderer'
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

/** Two tabs whose labels have a fixed size: a new title changes no box. */
function Relabel({ top, title }: { top: number; title: string }) {
  return (
    <View className="lr-root" layout={{ paddingTop: top }} ref={(r: unknown) => { root = r }}>
      <View className="lr-tabs">
        {[title, 'fixed'].map((t, i) => (
          <View key={i} className="lr-tab">
            <Text layout={{ width: 80, height: 20 }}>{t}</Text>
          </View>
        ))}
      </View>
    </View>
  )
}

// The label asks for a layout itself (its text changed) and its box, and its tab's, stay as they are, while the
// container above them moves in the same commit.
it('a label that changes its text in the commit that moves its container leaves no view asking for a layout', async () => {
  const r = await render(<Relabel top={0} title="one" />)
  await waitFor(() => expect(pending()).toEqual([]), { timeout: 1500 })
  await r.rerender(<Relabel top={24} title="two" />)
  await waitFor(() => expect(pending()).toEqual([]), { timeout: 1500 })
})

const NITRO_TABS = { flexDirection: 'row', flexWrap: 'wrap', rowGap: 6, columnGap: 6, padding: 8 } as const
/** Long enough for every request a layout pass can answer. */
const passes = () => new Promise<void>((resolve) => setTimeout(resolve, 700))

function NitroTabs({ moveTo }: { moveTo: number }) {
  const [top, setTop] = useState(0)
  useLayoutEffect(() => setTop(moveTo), [moveTo])
  return (
    <NitroView layout={{ flexDirection: 'column', paddingTop: top }} ref={(r: unknown) => { root = r }}>
      <NitroView layout={NITRO_TABS}>
        {TITLES.map((t) => (
          <NitroView key={t} layout={{ padding: 6 }}>
            <NitroText>{t}</NitroText>
          </NitroView>
        ))}
      </NitroView>
    </NitroView>
  )
}

function NitroRelabel({ top, title }: { top: number; title: string }) {
  return (
    <NitroView layout={{ flexDirection: 'column', paddingTop: top }} ref={(r: unknown) => { root = r }}>
      <NitroView layout={NITRO_TABS}>
        {[title, 'fixed'].map((t, i) => (
          <NitroView key={i} layout={{ padding: 6 }}>
            <NitroText layout={{ width: 80, height: 20 }}>{t}</NitroText>
          </NitroView>
        ))}
      </NitroView>
    </NitroView>
  )
}

it("NitroUI's own views: a container moved by a second commit before the first layout pass leaves none asking", async () => {
  await render(<NitroTabs moveTo={24} />)
  await waitFor(() => expect(root).toBeDefined())
  await waitFor(() => expect(pending()).toEqual([]), { timeout: 1500 })
})

// What is left of gap 32 in NitroUI itself (docs/internals/NITRO-UI.md): `ViewState.setFrame` lays the moved container
// out, which clears the unchanged tab's request without laying it out, and the label under it keeps its own. When
// this fails on Android NitroUI answers that request, and nucss's `View` may not need its workaround (CssViewGroup.kt).
it("NitroUI's own views: a label that changes its text under a moving container keeps asking (Android)", async () => {
  const r = await render(<NitroRelabel top={0} title="one" />)
  await waitFor(() => expect(root).toBeDefined())
  await waitFor(() => expect(pending()).toEqual([]), { timeout: 1500 })
  await r.rerender(<NitroRelabel top={24} title="two" />)
  await passes()
  expect(pending().map((p) => p.text)).toEqual(Platform.OS === 'android' ? ['two'] : [])
})
