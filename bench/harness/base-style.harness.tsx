// nucss's own `View` class draws its `style` prop itself: every prop NitroUI's
// `View` takes, read back from the native views — beside NitroUI's own `View` with the same style where NitroUI
// draws it in a form the probe reads, against Chrome's value of the same CSS where it doesn't (shadows, gradients) —
// and the inline style beating the view's CSS, the CSS back when the inline value goes.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { View as NitroView, type StyleProps } from 'nitro-ui-renderer'
import { useLayoutEffect, useState } from 'react'
import { differences, fromBrowser, fromNative, nativelyRead, type NativeView } from '../../conformance/css/values'
import './base-style.css'

const probe = new CssProbe()

type Layout = { borderWidth?: number; overflow?: 'hidden' | 'visible' }
type Case = { name: string; style: StyleProps; layout?: Layout }

/** What NitroUI's `View` draws in a form the probe reads (its layer's own values): ours must read the same. */
const plain: Case[] = [
  { name: 'background color', style: { background: '#ff0000' } },
  { name: 'translucent background', style: { background: 'rgba(0, 0, 255, 0.5)' } },
  { name: 'opacity', style: { opacity: 0.5 } },
  { name: 'corner radius', style: { cornerRadius: 10, background: '#00ff00' } },
  { name: 'corner radius clamped to half the shorter side', style: { cornerRadius: 100, background: '#00ff00' } },
  { name: 'masked corners', style: { cornerRadius: 10, maskedCorners: ['topLeft', 'bottomRight'], background: '#00ff00' } },
  { name: 'continuous corners', style: { cornerRadius: 10, cornerCurve: 'continuous', background: '#00ff00' } },
  { name: 'border', style: { borderColor: '#0000ff' }, layout: { borderWidth: 3 } },
  { name: 'border with radius', style: { borderColor: '#0000ff', cornerRadius: 8 }, layout: { borderWidth: 2 } },
  { name: 'translate', style: { translateX: 10, translateY: -4 } },
  { name: 'scale', style: { scaleX: 1.5, scaleY: 0.5 } },
  { name: 'rotate', style: { rotate: 30 } },
  { name: 'overflow hidden with radius', style: { cornerRadius: 12, background: '#ff00ff' }, layout: { overflow: 'hidden' } },
]

let root: unknown
let set: (c: { case: Case }) => void = () => {}
let committed: () => void = () => {}

/** Renders a case and resolves once React committed it (after NitroUI's layout and the paint). */
function setCase(c: Case): Promise<void> {
  return new Promise((resolve) => {
    committed = resolve
    // A new object each time: React renders even the case it shows.
    set({ case: c })
  })
}

function Pair() {
  const [state, setState] = useState<{ case: Case }>({ case: plain[0]! })
  set = setState
  useLayoutEffect(() => committed(), [state])
  const c = state.case
  return (
    <View className="bs-root" ref={(r: unknown) => { root = r }}>
      <View className="bs-box" style={c.style} layout={c.layout} />
      <NitroView layout={{ width: 100, height: 60, ...c.layout }} style={c.style} />
    </View>
  )
}

async function read(): Promise<[NativeView, NativeView]> {
  const tree = JSON.parse(probe.read(root as never)) as NativeView
  return tree.children as [NativeView, NativeView]
}

it("draws NitroUI's style props as NitroUI's View does", async () => {
  await render(<Pair />)
  await waitFor(() => expect(root).toBeDefined())
  for (const c of plain) {
    await setCase(c)
    const [ours, nitro] = await read()
    const theirs = fromNative(nitro, false)
    // Each case draws something NitroUI's View shows: a reading that saw nothing would compare equal. Android: the
    // probe reads of NitroUI's own drawing only its background and radius (not its border, `translationX`, …);
    // there every prop but the gradient and the shadows is `ViewState`'s for both views (HybridCssView.kt).
    if (nitro.android === undefined) {
      expect({ case: c.name, empty: Object.keys(theirs).length === 0 }).toEqual({ case: c.name, empty: false })
    }
    expect({ case: c.name, diff: differences(theirs, fromNative(ours, false)) }).toEqual({ case: c.name, diff: [] })
  }
})

it("draws a border without a color as NitroUI's View: black", async () => {
  await render(<Pair />)
  await waitFor(() => expect(root).toBeDefined())
  await setCase({ name: 'border without a color', style: { background: '#ff0000' }, layout: { borderWidth: 2 } })
  const [ours, nitro] = await read()
  // Android: a border is `ViewState`'s for both views, and the probe doesn't read NitroUI's (see above).
  if (nitro.android !== undefined) return
  const theirs = fromNative(nitro, false)
  expect(theirs['border-top-width']).toBeDefined()
  expect(differences(theirs, fromNative(ours, false))).toEqual([])
})

/** Chrome's computed values of the CSS the inline style stands for, on a 100 x 60 box. */
function chrome(style: Record<string, string>) {
  return nativelyRead(fromBrowser({ style, width: 100, height: 60, text: false }))
}

type OwnProps = { className: string; style?: StyleProps }
let setOwnState: (p: OwnProps) => void = () => {}

/** Renders the props and resolves once React committed them. */
function setOwn(p: OwnProps): Promise<void> {
  return new Promise((resolve) => {
    committed = resolve
    setOwnState({ ...p })
  })
}

function Own() {
  const [p, set] = useState<OwnProps>({ className: 'bs-box' })
  setOwnState = set
  useLayoutEffect(() => committed(), [p])
  return (
    <View className="bs-root" ref={(r: unknown) => { root = r }}>
      <View className={p.className} style={p.style} />
    </View>
  )
}

async function ownValues() {
  const tree = JSON.parse(probe.read(root as never)) as NativeView
  return fromNative((tree.children as NativeView[])[0]!, false)
}

it('draws box shadows, and the inline style beats CSS until it goes', async () => {
  await render(<Own />)
  await waitFor(() => expect(root).toBeDefined())
  const shadow = { offsetX: 2, offsetY: 4, blurRadius: 6, spreadDistance: 1, color: 'rgba(0, 0, 0, 0.5)' }
  await setOwn({ className: 'bs-box', style: { boxShadow: [shadow], background: '#ffffff' } })
  await waitFor(async () =>
    expect(differences(chrome({ 'box-shadow': 'rgba(0, 0, 0, 0.5) 2px 4px 6px 1px', 'background-color': 'rgb(255, 255, 255)' }), await ownValues())).toEqual([]),
  )
  // The CSS's shadow, radius and background lose to the inline ones.
  await setOwn({ className: 'bs-box bs-css', style: { boxShadow: [shadow], background: '#ffffff', cornerRadius: 0 } })
  await waitFor(async () =>
    expect(differences(chrome({ 'box-shadow': 'rgba(0, 0, 0, 0.5) 2px 4px 6px 1px', 'background-color': 'rgb(255, 255, 255)' }), await ownValues())).toEqual([]),
  )
  // The inline values go: the CSS ones come back.
  await setOwn({ className: 'bs-box bs-css' })
  await waitFor(async () =>
    expect(
      differences(
        chrome({
          'box-shadow': 'rgb(255, 0, 0) 0px 0px 4px 0px',
          'background-color': 'rgb(0, 128, 0)',
          ...Object.fromEntries(['top-left', 'top-right', 'bottom-right', 'bottom-left'].map((c) => [`border-${c}-radius`, '6px'])),
        }),
        await ownValues(),
      ),
    ).toEqual([]),
  )
})

it('draws a linear gradient background, replaced by a color', async () => {
  await render(<Own />)
  await waitFor(() => expect(root).toBeDefined())
  await setOwn({
    className: 'bs-box',
    style: { background: { type: 'linear-gradient', colors: ['#ff0000', '#0000ff'], start: { x: 0, y: 0 }, end: { x: 1, y: 0 } } },
  })
  await waitFor(async () => {
    const tree = JSON.parse(probe.read(root as never)) as NativeView
    const view = (tree.children as NativeView[])[0]!
    if (view.android !== undefined) {
      expect(view.android.box?.layers).toBe(1)
    } else {
      const gradients = JSON.stringify(view.layer).match(/"colors":\[[^\]]*\]/g) ?? []
      expect(gradients.length).toBe(1)
      const g = JSON.stringify(view.layer)
      expect(g.includes('"start":[0,0') && g.includes('"end":[1,0')).toBe(true)
    }
    // A gradient replaces the background color.
    expect(fromNative(view, false)['background-color']).toBeUndefined()
  })
  await setOwn({ className: 'bs-box', style: { background: '#00ff00' } })
  await waitFor(async () => {
    const tree = JSON.parse(probe.read(root as never)) as NativeView
    const view = (tree.children as NativeView[])[0]!
    if (view.android !== undefined) expect(view.android.box?.layers ?? 0).toBe(0)
    else expect((JSON.stringify(view.layer).match(/"colors":\[/g) ?? []).length).toBe(0)
    expect(differences(chrome({ 'background-color': 'rgb(0, 255, 0)' }), fromNative(view, false))).toEqual([])
  })
})
