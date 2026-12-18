import { CssProbe } from '@nucss/bench'
import { View } from '@nucss/nitro-ui'
import { Platform } from 'nitro-ui-core'
import { it, render } from 'nitro-ui-harness'
import { type NativeView } from '../../../conformance/css/values'
import { type Box, port, samples, scenes } from './scenes'
import './scenes.css'

const probe = new CssProbe()
const server = 'http://127.0.0.1:' + port
const nextFrame = () => new Promise<void>((done) => requestAnimationFrame(() => done()))

function box({ name, children }: Box) {
  return <View key={name} className={'mx-' + name}>{children?.map(box)}</View>
}

function frames(node: NativeView): number[][] {
  return [node.frame, ...(node.children ?? []).flatMap(frames)]
}

for (const { id, boxes } of scenes) {
  it('compares Chrome pixels for ' + id, async () => {
    const url = server + '/' + id
    const config = await fetch(url)
    if (!config.ok) throw new Error(await config.text())
    const { run, stamp } = JSON.parse(await config.text())
    let root: unknown
    await render(
      <View className="mx-stage">
        <View ref={(v: unknown) => { root = v }} className="mx-scene">
          <View className="mx-marker" style={{ '--stamp': stamp }} />
          {boxes.map(box)}
        </View>
      </View>,
    )
    // Allow a presentation between committing the tree and reading the window's surface.
    await nextFrame()
    await nextFrame()
    if (!root) throw new Error('Scene did not mount')
    const tree: NativeView = JSON.parse(probe.read(root as never))
    const capture = JSON.parse(await probe.capture(root as never))
    const points = id === 'overlap' && Platform.OS === 'android'
      ? samples.map(([x, y]) => probe.sample(root as never, x, y)) : []
    const result = await fetch(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        run, id, platform: Platform.OS, ...capture, points, pixelScale: tree.pixelScale, frames: frames(tree),
      }),
    })
    const message = await result.text()
    if (!result.ok) throw new Error(message)
    console.log(message)
  })
}
