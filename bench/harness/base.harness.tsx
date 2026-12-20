// nucss's own `View` class: where a press lands with the painter's hit modes
// (`CssHitTarget.cssHitMode`: 0 a target, 1 not itself but its children, 3 not its subtree), and NitroUI's
// `isUserInteractionEnabled` winning over them. iOS: UIKit's hit test (what touches are delivered by; UIKit has no
// public way to make a touch). Android: a real press through the window, recognized by NitroUI's tap recognizers.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { TapGestureRecognizer } from 'nitro-ui-renderer'
import { useState } from 'react'
import './base-probe.css'

const probe = new CssProbe()

type Ref = unknown
const refs: { root?: Ref; parent?: Ref; child?: Ref } = {}
const tapped = new Set<string>()
let setEnabled: (enabled: boolean) => void = () => {}

function tap(name: string, simultaneous = true) {
  const t = new TapGestureRecognizer()
  // Observe the entire hit path, including ancestors, even when a child wins the tap.
  if (simultaneous) t.shouldRecognizeSimultaneouslyWith = () => true
  t.onTap = () => {
    tapped.add(name)
  }
  return t
}
const taps = { root: tap('root'), parent: tap('parent'), child: tap('child') }

const exclusive = { root: tap('root', false), parent: tap('parent', false), child: tap('child', false) }

function Tree({ gestures = taps }: { gestures?: typeof taps }) {
  const [enabled, set] = useState(true)
  setEnabled = set
  return (
    <View className="bp-root" ref={(r: Ref) => { refs.root = r }} gestureRecognizers={[gestures.root]}>
      <View
        className="bp-parent"
        ref={(r: Ref) => { refs.parent = r }}
        gestureRecognizers={[gestures.parent]}
        isUserInteractionEnabled={enabled}
      >
        <View className="bp-child" ref={(r: Ref) => { refs.child = r }} gestureRecognizers={[gestures.child]} />
      </View>
    </View>
  )
}

/** A point on the child, on the parent's own area, on the root's own area. */
const points = { child: [25, 25], parent: [150, 50], root: [150, 150] } as const
const names = ['root', 'parent', 'child'] as const

/** Where a press at each point lands: iOS the index UIKit's hit test gives; Android the tap recognizers that fired. */
async function landings(): Promise<Record<string, string>> {
  const out: Record<string, string> = {}
  for (const [at, [x, y]] of Object.entries(points)) {
    if (probe.press(refs.root as never, x, y, true)) {
      tapped.clear()
      probe.press(refs.root as never, x, y, false)
      await waitFor(() => expect(tapped.size).toBeGreaterThan(0))
      out[at] = [...tapped].sort().join(' ')
    } else {
      const i = probe.hit(refs.root as never, x, y, [refs.root, refs.parent, refs.child] as never)
      out[at] = names[i] ?? 'none'
    }
  }
  return out
}

it('our View is our own class and takes hit modes', async () => {
  await render(<Tree />)
  await waitFor(() => expect(refs.child).toBeDefined())
  for (const r of [refs.root, refs.parent, refs.child]) expect(probe.setHitMode(r as never, 0)).toBe(true)
})

it('the deepest target wins a default tap even through a non-target parent', async () => {
  await render(<Tree gestures={exclusive} />)
  await waitFor(() => expect(refs.child).toBeDefined())
  expect(await landings()).toEqual({ child: 'child', parent: 'parent', root: 'root' })
  probe.setHitMode(refs.parent as never, 1)
  expect(await landings()).toEqual({ child: 'child', parent: 'root', root: 'root' })
})

it('lands a press by the hit modes, with isUserInteractionEnabled winning', async () => {
  await render(<Tree />)
  await waitFor(() => expect(refs.child).toBeDefined())
  const pressAndroid = probe.press(refs.root as never, -1000, -1000, false)
  // Android: all simultaneous recognizers on the stream's path; iOS: the deepest view hit.
  const want = (android: string, ios: string) => (pressAndroid ? android : ios)

  probe.setHitMode(refs.parent as never, 0)
  expect(await landings()).toEqual({
    child: want('child parent root', 'child'),
    parent: want('parent root', 'parent'),
    root: 'root',
  })

  // Not a target itself: its own area goes to what is behind it; its child still is one, and the parent's own
  // recognizer still sees the child's stream (an event bubbles through a `pointer-events: none` parent on the web).
  probe.setHitMode(refs.parent as never, 1)
  expect(await landings()).toEqual({ child: want('child parent root', 'child'), parent: 'root', root: 'root' })

  // The whole subtree off.
  probe.setHitMode(refs.parent as never, 3)
  expect(await landings()).toEqual({ child: 'root', parent: 'root', root: 'root' })

  // NitroUI's own switch wins over a mode that makes the view a target.
  probe.setHitMode(refs.parent as never, 0)
  setEnabled(false)
  await waitFor(async () => expect((await landings()).parent).toBe('root'))
  expect(await landings()).toEqual({ child: 'root', parent: 'root', root: 'root' })
  setEnabled(true)
})
