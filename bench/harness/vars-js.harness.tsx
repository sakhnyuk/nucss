// End-to-end app harness for inline CSS custom properties (`style={{ '--p': ... }}`), `documentElement.style`,
// `useCSSVariable('--name', ref)`, `<CSSScope>`, and HMR `:active` state-tracker resynchronization.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import {
  CSSScope,
  documentElement,
  getCSSVariable,
  registerStyles,
  useCSSVariable,
  View,
} from '@nucss/nitro-ui'
import type { CssView } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { memo, useRef, useState } from 'react'
import { fromNative, nativeFrame, type NativeView } from '../../conformance/css/values'
import './vars-js-probe.css'

const probe = new CssProbe()

interface ProbeView extends NativeView {
  gestureRecognizers?: string[]
  children?: ProbeView[]
}

// Compiled stylesheet for `.vj-root` + `.vj-hmr-btn` WITH `.vj-hmr-btn:active { background-color: #00ff00; }`
// (used by the last test to exercise a hot CSS update adding `:active` to an already-mounted View).
const HMR_WITH_ACTIVE = new Uint8Array([
  3, 0, 0, 1, 7, 118, 106, 45, 114, 111, 111, 116, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 7, 13, 1, 0, 0, 160, 67, 0, 7, 20, 0,
  0, 0, 64, 65, 0, 7, 21, 0, 0, 0, 64, 65, 0, 7, 22, 0, 0, 0, 64, 65, 0, 7, 23, 0, 0, 0, 64, 65, 0, 0, 0, 0, 1, 10,
  118, 106, 45, 104, 109, 114, 45, 98, 116, 110, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 7, 13, 1, 0, 0, 160, 66, 0, 7, 14, 1, 0,
  0, 160, 66, 0, 6, 39, 0, 255, 0, 0, 255, 0, 0, 0, 1, 10, 118, 106, 45, 104, 109, 114, 45, 98, 116, 110, 1, 0, 0, 0,
  0, 0, 0, 0, 0, 1, 6, 39, 0, 0, 255, 0, 255, 0, 0, 0, 0, 0, 0,
])

function isGreen(argb: number): boolean {
  const r = (argb >>> 16) & 0xff
  const g = (argb >>> 8) & 0xff
  const b = argb & 0xff
  return g > 180 && r < 80 && b < 80
}

function isRed(argb: number): boolean {
  const r = (argb >>> 16) & 0xff
  const g = (argb >>> 8) & 0xff
  const b = argb & 0xff
  return r > 180 && g < 80 && b < 80
}

function isBlue(argb: number): boolean {
  const r = (argb >>> 16) & 0xff
  const g = (argb >>> 8) & 0xff
  const b = argb & 0xff
  return b > 180 && r < 80 && g < 80
}

it('updates width, transform, linear and conic gradients via inline --p on the same View', async () => {
  let setP: (p: number) => void = () => {}
  let barRef: CssView | null = null
  let ringRef: CssView | null = null

  function Demo() {
    const [p, set] = useState(0.2)
    setP = set
    return (
      <View className="vj-root">
        <View
          className="vj-bar"
          style={{ '--p': p }}
          ref={(v) => {
            barRef = v
          }}
        />
        <View
          className="vj-ring"
          style={{ '--p': p }}
          ref={(v) => {
            ringRef = v
          }}
        />
      </View>
    )
  }

  await render(<Demo />)
  await waitFor(() => expect(barRef).not.toBeNull())
  const ptrBefore = barRef!.layoutNodePtr
  const barMetrics = () => {
    const v = JSON.parse(probe.read(barRef as never)) as ProbeView
    const frame = nativeFrame(v)
    const tr = fromNative(v, false).transform
    const tx = tr !== undefined && tr.kind === 'matrix' ? (tr.m[12] ?? 0) : 0
    return { width: frame[2]!, tx }
  }
  await waitFor(() => {
    const m = barMetrics()
    expect(Math.abs(m.width - 60)).toBeLessThanOrEqual(2)
    expect(Math.abs(m.tx - 8)).toBeLessThanOrEqual(1)
  })

  // Sample right side of bar (at p=0.2, 80% of bar is blue) and ring left side (at p=0.2, left half is red).
  await waitFor(() => expect(isBlue(probe.sample(barRef as never, 48, 12))).toBe(true))
  await waitFor(() => expect(isRed(probe.sample(ringRef as never, 10, 30))).toBe(true))

  // Update `--p` to 0.8 on the exact same native view (no view recreation).
  setP(0.8)
  await waitFor(() => {
    const m = barMetrics()
    expect(Math.abs(m.width - 120)).toBeLessThanOrEqual(2)
    expect(Math.abs(m.tx - 32)).toBeLessThanOrEqual(1)
  })
  expect(barRef!.layoutNodePtr).toBe(ptrBefore)
  // At p=0.8, 50% into bar (x=60, stop at 80% = 96px) is red, and left side of ring (270deg < 288deg) is green.
  await waitFor(() => expect(isRed(probe.sample(barRef as never, 60, 12))).toBe(true))
  await waitFor(() => expect(isGreen(probe.sample(ringRef as never, 10, 30))).toBe(true))
})

it('documentElement.style updates CSS painting and useCSSVariable', async () => {
  let seenRoot: string | number | undefined
  let swatchRef: CssView | null = null

  function Demo() {
    seenRoot = useCSSVariable('--vj-root')
    return (
      <View className="vj-root">
        <View
          className="vj-root-swatch"
          ref={(v) => {
            swatchRef = v
          }}
        />
      </View>
    )
  }

  await render(<Demo />)
  await waitFor(() => expect(seenRoot).toBe('#112233ff'))

  documentElement.style.setProperty('--vj-root', '#00ff00')
  expect(documentElement.style.getPropertyValue('--vj-root')).toBe('#00ff00')
  expect(getCSSVariable('--vj-root')).toBe('#00ff00ff')
  await waitFor(() => expect(seenRoot).toBe('#00ff00ff'))
  await waitFor(() => expect(isGreen(probe.sample(swatchRef as never, 20, 20))).toBe(true))

  documentElement.style.removeProperty('--vj-root')
  expect(documentElement.style.getPropertyValue('--vj-root')).toBe('')
  await waitFor(() => expect(seenRoot).toBe('#112233ff'))
})

it('useCSSVariable(name, ref) and <CSSScope> react to ancestor classes and inline vars without unrelated re-renders', async () => {
  let setTheme: (t: string) => void = () => {}
  let setInlineAccent: (v: string | undefined) => void = () => {}
  let setOther: (v: string) => void = () => {}
  let scopeVal: string | number | undefined
  let refVal: string | number | undefined
  let scopeRenders = 0
  let refRenders = 0

  const ScopeReader = memo(function ScopeReader() {
    scopeRenders++
    scopeVal = useCSSVariable('--vj-accent')
    return <View className="vj-card" />
  })

  function Demo() {
    const [theme, _setTheme] = useState('vj-theme-ocean')
    const [inlineAccent, _setInline] = useState<string | undefined>(undefined)
    const [other, _setOther] = useState('10px')
    setTheme = _setTheme
    setInlineAccent = _setInline
    setOther = _setOther

    const cardRef = useRef<CssView | null>(null)
    refVal = useCSSVariable('--vj-accent', cardRef)
    refRenders++

    return (
      <View className={`vj-root ${theme}`}>
        <CSSScope style={{ '--vj-accent': inlineAccent, '--vj-other': other }}>
          <ScopeReader />
        </CSSScope>
        <View className="vj-card" ref={cardRef} style={{ '--vj-other': other }} />
      </View>
    )
  }

  await render(<Demo />)
  await waitFor(() => expect(scopeVal).toBe('#00aaccff'))
  await waitFor(() => expect(refVal).toBe('#00aaccff'))

  // Changing ancestor class updates both `<CSSScope>` and `ref` readers.
  setTheme('vj-theme-sunset')
  await waitFor(() => expect(scopeVal).toBe('#ff6600ff'))
  await waitFor(() => expect(refVal).toBe('#ff6600ff'))

  // Inline custom property overrides class inside `<CSSScope>` only.
  setInlineAccent('#00ff00')
  await waitFor(() => expect(scopeVal).toBe('#00ff00ff'))
  expect(refVal).toBe('#ff6600ff')

  // Changing an unrelated custom property `--vj-other` does not trigger ScopeReader re-renders.
  const scopeBefore = scopeRenders
  setOther('24px')
  await new Promise((r) => setTimeout(r, 50))
  expect(scopeRenders).toBe(scopeBefore)
  expect(refRenders).toBeGreaterThan(0)
})

it('hot stylesheet update adding :active attaches state trackers to already-mounted views', async () => {
  let rootRef: CssView | null = null
  let btnRef: CssView | null = null

  await render(
    <View
      className="vj-root"
      ref={(v) => {
        rootRef = v
      }}
    >
      <View
        className="vj-hmr-btn"
        ref={(v) => {
          btnRef = v
        }}
      />
    </View>,
  )
  await waitFor(() => expect(btnRef).not.toBeNull())
  await waitFor(() => expect(isRed(probe.sample(btnRef as never, 40, 40))).toBe(true))

  const beforeRead = JSON.parse(probe.read(btnRef as never)) as ProbeView
  const isAndroid = beforeRead.android !== undefined
  if (!isAndroid) {
    // iOS: no PressObserver before hot update because initial sheet has no `.vj-hmr-btn:active`.
    expect(beforeRead.gestureRecognizers ?? []).not.toContain('PressObserver')
  }

  // Hot update replaces stylesheet with one that adds `.vj-hmr-btn:active { background-color: #00ff00; }`.
  registerStyles(HMR_WITH_ACTIVE)

  if (isAndroid) {
    // Android: press through the activity window's touch path — :active must turn the button green.
    await waitFor(() => {
      const pressed = probe.press(rootRef as never, 52, 52, true)
      expect(pressed).toBe(true)
      const color = probe.sample(btnRef as never, 40, 40)
      probe.press(rootRef as never, 52, 52, false)
      expect(isGreen(color)).toBe(true)
    })
  } else {
    // iOS: engine state-tracker hook attaches PressObserver to the already-mounted UIView.
    await waitFor(() => {
      const afterRead = JSON.parse(probe.read(btnRef as never)) as ProbeView
      expect(afterRead.gestureRecognizers ?? []).toContain('PressObserver')
    })
  }
})
