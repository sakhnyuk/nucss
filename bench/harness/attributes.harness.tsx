// Attributes and form states in the real app (docs/SELECTORS.md): data-* / aria-* props, `disabled` on a View and a
// TextInput, `readOnly` / `editable={false}`, set and changed through React, read back from the native views' frames.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { TextInput, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { useState } from 'react'
import { nativeFrame, snappedFrame, type NativeView } from '../../conformance/css/values'
import './attributes-probe.css'

const probe = new CssProbe()

interface Props {
  state?: string
  checked?: boolean
  disabled?: boolean
  readOnly?: boolean
  editable?: boolean
  fieldDisabled?: boolean
}

let setProps: (p: Props) => void = () => {}

function Tree() {
  const [p, set] = useState<Props>({})
  setProps = set
  return (
    <>
      <View className="ap-n" data-state={p.state} aria-checked={p.checked} />
      <View className="ap-c" disabled={p.disabled} />
      <View className="ap-group" data-state={p.state}>
        <View className="ap-k" />
      </View>
      <TextInput className="ap-f" readOnly={p.readOnly} editable={p.editable} disabled={p.fieldDisabled} />
    </>
  )
}

let root: unknown

async function sizes(): Promise<number[][]> {
  const read = JSON.parse(probe.read(root as never)) as NativeView
  const [n, c, group, field] = read.children as NativeView[]
  const k = (group!.children as NativeView[])[0]!
  return [n!, c!, k, field!].map((v) => nativeFrame(v).slice(2))
}

/**
 * The sizes as laid out (`.ap-root` is a column at the root's top left: each box below the ones before it), on the
 * device's pixel grid: a fractional density makes a size depend on where its box is (values.ts `snappedFrame`).
 */
function onGrid(want: number[][]): number[][] {
  const scale = (JSON.parse(probe.read(root as never)) as NativeView).pixelScale!
  let y = 0
  // The last is the text field: a measured view, whose size the engine rounds up instead.
  return want.map(([w, h], i) => {
    const frame = snappedFrame([0, y, w!, h!], scale, { text: i === want.length - 1 })
    y += h!
    return frame.slice(2)
  })
}

async function expectSizes(want: number[][]) {
  await waitFor(async () => expect(await sizes()).toEqual(onGrid(want)))
}

it('matches attributes and form states, and follows their changes', async () => {
  await render(
    <View className="ap-root" ref={(r: unknown) => { root = r }}>
      <Tree />
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  // Nothing set: a View without `disabled` is no control; the field is enabled and read-write.
  await expectSizes([[10, 10], [10, 10], [10, 10], [60, 10]])
  setProps({ state: 'open', checked: true, disabled: false })
  await expectSizes([[20, 20], [30, 10], [50, 10], [60, 10]])
  setProps({ state: 'closed', checked: false, disabled: true, readOnly: true })
  await expectSizes([[10, 10], [40, 10], [10, 10], [70, 10]])
  setProps({ editable: false })
  await expectSizes([[10, 10], [10, 10], [10, 10], [70, 10]])
  setProps({ fieldDisabled: true })
  await expectSizes([[10, 10], [10, 10], [10, 10], [70, 20]])
})
