// Layout transitions and what the painter draws again (docs/internals/MOTION.md, "Layout per frame"): a box that only
// moves while a layout value is in flight keeps its size, so its layers are not drawn again.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Platform } from 'nitro-ui-core'
import { CssProbe } from '@nucss/bench'
import type { NativeLayer, NativeView } from '../../conformance/css/values'
import './motion-redraw-probe.css'

const probe = new CssProbe()
const read = (view: unknown): NativeView => JSON.parse(probe.read(view as never)) as NativeView

/** The addresses of the layers the painter draws a view's background images with (`css.box.layers` and below). */
function backgroundLayers(v: NativeView): string {
  const out: string[] = []
  const walk = (l: NativeLayer, inside: boolean): void => {
    const here = inside || l.name === 'css.box.layers'
    if (here && l.address !== undefined) out.push(l.address)
    for (const c of l.layers ?? []) walk(c, here)
  }
  walk(v.layer, false)
  return out.join(' ')
}

/**
 * Runs `change` and reads the stack's cards every 40 ms until the transition (1,200 ms) has ended: for each card, the
 * distinct sets of background layers it had, in order.
 */
async function layerSets(root: () => unknown, change: () => void): Promise<string[][]> {
  const seen: string[][] = read(root()).children!.map((c) => [backgroundLayers(c)])
  change()
  const end = Date.now() + 1500
  while (Date.now() < end) {
    await new Promise((r) => setTimeout(r, 40))
    read(root()).children!.forEach((c, i) => {
      const set = backgroundLayers(c)
      if (seen[i]![seen[i]!.length - 1] !== set) seen[i]!.push(set)
    })
  }
  return seen
}

function Stack({ open, onRoot }: { open: number | undefined; onRoot: (r: unknown) => void }) {
  return (
    <View className="nm-stack" ref={onRoot}>
      {[0, 1, 2, 3].map((i) => (
        <View key={i} className={`nm-card${open === i ? (i === 1 ? ' nm-open-2' : ' nm-open') : ''}`} />
      ))}
    </View>
  )
}

// The boxes after the opened one move by a margin `calc(10px - 50%)` → `7px`; each is 63.68 pt tall. Frames are
// snapped by the rule of edges, so a box at a fractional position can get a size one grid step larger or smaller,
// which the painter takes as a resize and draws its gradients again. On the grid in flight, a box that only moves is
// resized at most once in the run (the start is exact CSS, the frames after it a whole number of steps from the end).
if (Platform.OS === 'ios') {
  it('boxes that only move while a margin with a percentage is in flight are not drawn again', async () => {
    let root: unknown
    let set: (n: number | undefined) => void = () => {}
    function Host() {
      const [open, setOpen] = useState<number | undefined>(undefined)
      set = setOpen
      return <Stack open={open} onRoot={(r) => { root = r }} />
    }
    await render(<Host />)
    await waitFor(() => expect(root).toBeDefined())
    await new Promise((r) => setTimeout(r, 300))
    const sets = await layerSets(() => root, () => set(0))
    const drawn = sets.map((s) => s.length - 1)
    console.log(`open: background layers drawn again per box ${drawn.join(', ')}`)
    // The opened box doesn't move; the two last only move (the second one's margin is the one in flight).
    expect(drawn[0]).toBe(0)
    expect(drawn[2]).toBeLessThanOrEqual(1)
    expect(drawn[3]).toBeLessThanOrEqual(1)
  })

  it('what follows two margins moving the other way at once is not moved or drawn again', async () => {
    let root: unknown
    let set: (n: number | undefined) => void = () => {}
    function Host() {
      const [open, setOpen] = useState<number | undefined>(0)
      set = setOpen
      return <Stack open={open} onRoot={(r) => { root = r }} />
    }
    await render(<Host />)
    await waitFor(() => expect(root).toBeDefined())
    await new Promise((r) => setTimeout(r, 1600))
    const frames: string[] = []
    const last = () => {
      return read(root).children![3]!.frame.join(' ')
    }
    frames.push(last())
    const sets = await layerSets(() => root, () => {
      set(1)
      const watch = setInterval(() => {
        const f = last()
        if (frames[frames.length - 1] !== f) frames.push(f)
      }, 20)
      setTimeout(() => clearInterval(watch), 1450)
    })
    console.log(`switch: the last box's frames ${frames.join(' | ')}; layers drawn again ${sets[3]!.length - 1}`)
    expect(frames).toHaveLength(1)
    expect(sets[3]!.length - 1).toBe(0)
  })
}

// A view is styled and drawn before its screen is in the window; then its container adds traits of its own (a
// navigation controller's floating bar does, on iOS 27), which UIKit counts as changing how colours look, although no
// colour the painter resolves changed. The end of a transition draws the box again: its background, drawn from the
// same values under the same colour traits, keeps its layers (the Wallet block's 720-band card took 160 ms of the main
// thread at its first press otherwise).
if (Platform.OS === 'ios') {
  it('a trait that changes no colour of the painter’s leaves the background’s layers as they are', async () => {
    let box: unknown
    let turn: () => void = () => {}
    function Box() {
      const [on, setOn] = useState(false)
      turn = () => setOn(true)
      return <View className={`nm-traits${on ? ' nm-traits-on' : ''}`} ref={(r: unknown) => { box = r }} />
    }
    await render(<Box />)
    await waitFor(() => expect(box).toBeDefined())
    await new Promise((r) => setTimeout(r, 300))
    const before = backgroundLayers(read(box))
    expect(probe.addColorAppearanceTrait(box as never)).toBe(true)
    turn()
    await new Promise((r) => setTimeout(r, 500))
    const after = read(box)
    expect(before.length).toBeGreaterThan(0)
    expect(after.layer.transform).not.toEqual([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1])
    expect(backgroundLayers(after)).toBe(before)
  })
}
