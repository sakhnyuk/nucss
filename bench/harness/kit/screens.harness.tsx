// The showcase's screens (showcase/src/blocks), read back from the platform's views: what their CSS works out.
// Corners chosen by structure are read by pixels (iOS draws corners of different radii as a path, which the probe
// can't read as numbers; a 6px corner covers the point 2px in from it, a 20px one doesn't). Events placed from their
// times and narrowed by a container query, cards overlapping by a margin from their aspect ratio and ten-day bars
// that are windows onto one gradient are read as frames and sizes. Expected numbers are CSS's arithmetic for the
// classes written; the derivation is beside each.
import { describe, expect, it, render, waitFor } from 'nitro-ui-harness'
import { View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import type { ReactNode } from 'react'
import { nativeFrame, snappedFrame, type NativeView } from '../../../conformance/css/values'
import '../../src/kit.css'
import '../../src/kit-icons.css'
import { RunCell } from '../../../showcase/src/blocks/chat/Chat'
import { DayPlanner } from '../../../showcase/src/blocks/day/Day'
import { Wallet } from '../../../showcase/src/blocks/wallet/Wallet'
import { TenDays } from '../../../showcase/src/blocks/weather/Weather'

const probe = new CssProbe()

async function mount(node: ReactNode, className = 'w-[300px]'): Promise<NativeView> {
  let root: unknown
  await render(<View className={className} ref={(r: unknown) => { root = r }}>{node}</View>)
  await waitFor(() => expect(root).toBeDefined())
  await new Promise((r) => setTimeout(r, 150))
  return JSON.parse(probe.read(root as never)) as NativeView
}
const frame = (v: NativeView) => nativeFrame(v).map((n) => Math.round(n * 100) / 100)
const snap = (
  rect: readonly number[],
  scale: number,
  opts?: { parentAbs?: readonly [number, number]; text?: boolean },
) => snappedFrame(rect, scale, opts).map((n) => Math.round(n * 100) / 100)
const noVotes = { chosen: undefined, vote: () => {} }

describe('chat', () => {
  it('a run of three: the first rounds its top corner, the last its bottom one, the middle neither (sender side)', async () => {
    const run = {
      from: 'ana',
      messages: [
        { kind: 'text' as const, id: 'a', from: 'ana', text: 'One', time: '9:00' },
        { kind: 'text' as const, id: 'b', from: 'ana', text: 'Two', time: '9:00' },
        { kind: 'text' as const, id: 'c', from: 'ana', text: 'Three', time: '9:01' },
      ],
    }
    let cellRef: unknown
    await render(<View className="w-[300px]" ref={(r: unknown) => { cellRef = r }}><RunCell run={run} group votes={noVotes} /></View>)
    await waitFor(() => expect(cellRef).toBeDefined())
    await new Promise((r) => setTimeout(r, 200))
    const root = JSON.parse(probe.read(cellRef as never)) as NativeView
    // The cell: the name, the body (the avatar, the stack of messages), the time. Pixels are read in the whole
    // root's coordinates: each bubble's corners offset by where the bubble is.
    const cell = root.children![0]!
    const body = cell.children!.find((c) => (c.children?.length ?? 0) === 2)!
    const stack = body.children!.find((c) => (c.children?.length ?? 0) === 3)!
    const at = (v: NativeView, parents: NativeView[]) => parents.concat(v).reduce(([x, y], p) => [x + nativeFrame(p)[0]!, y + nativeFrame(p)[1]!], [0, 0])
    const corners = stack.children!.map((msg) => {
      const bubble = msg.children![0]!
      const [x, y] = at(bubble, [cell, body, stack, msg])
      const [, , w, h] = nativeFrame(bubble)
      const painted = (px: number, py: number) => (probe.sample(cellRef as never, x! + px, y! + py) >>> 24) > 128
      return [!painted(2, 2), !painted(2, h! - 2), !painted(w! - 2, 2), !painted(w! - 2, h! - 2)]
    })
    // .ch-bubble 20px; .ch-them .ch-bubble TL/BL 6px; :first-child TL 20px; :last-child BL 20px. [TL, BL, TR, BR]
    // round: true for a 20px corner.
    expect(corners).toEqual([
      [true, false, true, true],
      [false, false, true, true],
      [false, true, true, true],
    ])
  })

  it('my single message: every corner round (it is both the first and the last child)', async () => {
    const run = { from: 'me', messages: [{ kind: 'text' as const, id: 'a', from: 'me', text: 'Hello there', time: 'Now' }] }
    let cellRef: unknown
    await render(<View className="w-[300px]" ref={(r: unknown) => { cellRef = r }}><RunCell run={run} group votes={noVotes} /></View>)
    await waitFor(() => expect(cellRef).toBeDefined())
    await new Promise((r) => setTimeout(r, 200))
    const root = JSON.parse(probe.read(cellRef as never)) as NativeView
    const cell = root.children![0]!
    // No name and no avatar for mine: the body holds the stack only.
    const body = cell.children![0]!
    const stack = body.children![0]!
    const msg = stack.children![0]!
    const bubble = msg.children![0]!
    const [x, y] = [cell, body, stack, msg, bubble].reduce(([a, b], p) => [a + nativeFrame(p)[0]!, b + nativeFrame(p)[1]!], [0, 0])
    const [, , w, h] = nativeFrame(bubble)
    const painted = (px: number, py: number) => (probe.sample(cellRef as never, x! + px, y! + py) >>> 24) > 128
    expect([!painted(2, 2), !painted(2, h! - 2), !painted(w! - 2, 2), !painted(w! - 2, h! - 2)]).toEqual([true, true, true, true])
  })
})

describe('day', () => {
  it('events placed from their times, overlapping ones in columns; a narrow one has the smaller title (@container)', async () => {
    const root = await mount(<DayPlanner />, 'w-[360px]')
    const scale = root.pixelScale!
    const day = root.children![0]!
    // .dy: the head, the week, the all-day chips, the timeline (the gutter, the track).
    const track = day.children![3]!.children![1]!
    const t = frame(track)
    // The track: 360 - the 60px gutter - 12px padding = 288 wide, 15 hours of 64px.
    const tol = Number.isInteger(scale) ? 0 : 1 / scale
    expect(t[2]).toBe(snap([60, 0, 288, 0], scale)[2])
    expect(Math.abs(nativeFrame(track)[3] - 960)).toBeLessThanOrEqual(tol)
    const events = track.children!.slice(0, 11)
    const f = events.map(frame)
    // "Design review" 9:00-10:30, column 0 of 2: top (9 - 7) x 64 + 1, height 1.5 x 64 - 2.
    // Track sits at x = 60 (exact); its y follows measured header text, so event height snaps within 1 device pixel
    // at fractional densities (and exact at integer densities).
    expect(f[2]!.slice(0, 3)).toEqual(snap([0, 129, 144, 0], scale, { parentAbs: [60, 0] }).slice(0, 3))
    expect(Math.abs(nativeFrame(events[2]!)[3] - 94)).toBeLessThanOrEqual(tol)
    // "Stand-up" 9:00-9:30 beside it in column 1; "Call with Tomás" 9:45 in column 1 again.
    const col1 = snap([144, 0, 144, 0], scale, { parentAbs: [60, 0] })
    expect([f[1]![0], f[1]![2], f[3]![0]]).toEqual([col1[0], col1[2], col1[0]])
    // 15:30-17:00, 15:30-16:00, 15:45-16:15: three columns of 96.
    expect([f[7]![2], f[8]![2], f[9]![2]].map(Math.round)).toEqual([96, 96, 96])
    // The title's size: 13px in a wide event (Dentist, the whole width), 11px in a narrow one (1:1 with Marta, 96 -
    // 4px padding wide: under the container query's 110px).
    const title = (ev: NativeView) => ev.children![0]!.children![0]!.text!.pointSize
    expect([title(events[6]!), title(events[7]!)]).toEqual([13, 11])
  })
})

describe('wallet', () => {
  it('cards overlap by a margin worked out from their aspect ratio: each shows the 64px top of the one before', async () => {
    const wallet = (await mount(<Wallet />)).children![0]!
    // .wl: the balance, the actions, the cards section (its head, the stack).
    const stack = wallet.children![2]!.children![1]!
    const ys = stack.children!.map((c) => frame(c)[1]!)
    const height = frame(stack.children![0]!)[3]!
    // A card is 300 - 2 x 16px padding = 268 wide, aspect-ratio 1.586: 168.98 tall; margin-top calc(64px - 63.05%)
    // of the stack's 268px width.
    expect(Math.round(height)).toBe(169)
    expect(ys.map((y, i) => Math.round(y - (i === 0 ? 0 : ys[i - 1]!)))).toEqual([0, 64, 64, 64])
  })
})

describe('weather', () => {
  it('every ten-day bar is a window onto one gradient that spans the whole track', async () => {
    const card = (await mount(<TenDays />, 'w-[340px]')).children![0]!
    // The card: its head, then a row per day (name, icon, low, track, high).
    const rows = card.children!.slice(1)
    expect(rows.length).toBe(10)
    for (const row of rows) {
      // The track holds the window (which holds the strip); the platforms list a row's views in their own order.
      const track = row.children!.find((c) => c.children?.[0]?.children?.length === 1)!
      const range = track.children![0]!
      const fill = range.children![0]!
      const [tw] = [frame(track)[2]!]
      const [rx, , rw] = frame(range)
      const [fx, , fw] = frame(fill)
      // The fill starts where the track starts and is as wide: its left is minus the window's left.
      expect([Math.round(fx! + rx!), Math.round(fw!)]).toEqual([0, Math.round(tw)])
      expect(rw! > 0).toBe(true)
    }
  })
})
