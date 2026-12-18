// nuc-bench layer 2: the Tailwind fixtures of nuc-bench (the classes bench/src/gallery/pages/TailwindPage.tsx uses) rendered by
// nucss's components in the app, every node's values read back from the platform's views (UIKit, Android) by the probe and compared with what
// Chrome computed (saved at export), in conformance/css/values.ts's form. Needs `bun conformance/bench/app-scenarios.ts`
// (writes gen/tailwind.gen.ts beside this file in the app). A node whose values differ from Chrome's as the engine's did at export is a
// known difference; one where UIKit differs and the engine didn't fails the test. A value UIKit holds in a form
// fromNative doesn't take apart (a dashed border's pieces) is counted as uncompared.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { registerStyles, ScrollView, Text, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { differences, fromNative, nativelyRead, type NativeView, type Values } from '../../conformance/css/values'
import { batches } from './gen/tailwind.gen'

interface CNode {
  cls: string
  id?: string
  words?: number
  scroll?: boolean
  styledText?: boolean
  children?: CNode[]
}

const probe = new CssProbe()
const refs = new Map<string, unknown>()
const words = (n: number) => Array.from({ length: n }, () => 'word').join(' ')

function Node({ node, path }: { node: CNode; path: string }) {
  const key = `${path}/${node.id}`
  const ref = (r: unknown) => {
    if (r) refs.set(key, r)
  }
  if (node.words !== undefined || node.styledText) {
    return <Text className={node.cls} ref={ref}>{words(node.words ?? 2)}</Text>
  }
  const children = (node.children ?? []).map((c) => <Node key={c.id} node={c} path={path} />)
  if (node.scroll) return <ScrollView className={node.cls} ref={ref}>{children}</ScrollView>
  return <View className={node.cls} ref={ref}>{children}</View>
}

const totals = { nodes: 0, ok: 0, known: 0, uikitOnly: 0, uncompared: 0 }
const uikitOnly: string[] = []

for (const batch of batches) {
  it(batch.name, async () => {
    refs.clear()
    registerStyles(new Uint8Array(batch.sheet))
    await render(
      <View>
        {batch.cases.map((c) => (
          <Node key={c.id} node={c.tree as CNode} path={c.id} />
        ))}
      </View>,
    )
    await waitFor(() => expect(refs.size).toBeGreaterThan(0))
    const failing: string[] = []
    for (const [label, want] of Object.entries(batch.expected as Record<string, { text: boolean; chrome: Values | null; engine: Values }>)) {
      const r = refs.get(label)
      if (r === undefined || want.chrome === null) continue
      const read = JSON.parse(probe.read(r as never)) as NativeView
      const actual = fromNative(read, want.text)
      const chrome = nativelyRead(want.chrome)
      const against = (expected: Values) => differences(expected, actual).filter((d) => d.verdict === 'differs')
      totals.nodes++
      totals.uncompared += differences(chrome, actual).filter((d) => d.verdict === 'uncompared').length
      if (against(chrome).length === 0) totals.ok++
      else {
        const engineDiffered = differences(chrome, nativelyRead(want.engine)).some((d) => d.verdict === 'differs')
        if (engineDiffered && against(nativelyRead(want.engine)).length === 0) totals.known++
        else {
          totals.uikitOnly++
          const d = against(chrome)[0]!
          const line = `${batch.name} ${label}: ${d.property} Chrome ${JSON.stringify(d.expected)} native ${JSON.stringify(d.actual)}`
          failing.push(line)
          uikitOnly.push(line)
        }
      }
    }
    probe.write('nuc-bench-tailwind-native.json', JSON.stringify({ totals, uikitOnly }))
    expect(failing).toEqual([])
  })
}
