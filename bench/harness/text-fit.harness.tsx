// A text that wraps shows all its lines: its frame is as tall as its text laid out at the width it is drawn at.
// Swept over column widths a device pixel apart, so that some width makes a nearly full line (the case where a
// measurement at one width and drawing at another disagree by a sub-pixel).
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { nativeFrame, type NativeView } from '../../conformance/css/values'
import './text-fit-probe.css'

const probe = new CssProbe()
const SENTENCE = 'Previews show the text of a message on the lock screen.'

async function sweep(className: string) {
  const bad: string[] = []
  for (let px = 0; px <= 90; px++) {
    let text: unknown
    let root: unknown
    const read = () => JSON.parse(probe.read(root as never)) as NativeView
    const scaleOf = () => read().pixelScale ?? 1
    // Widths a device pixel apart (1/3 pt at 3x), from 330 pt.
    const width = 330 + px / 3
    await render(
      <View className="tf-col" layout={{ width }} ref={(r: unknown) => { root = r }}>
        <Text className={className} ref={(r: unknown) => { text = r }}>{SENTENCE}</Text>
      </View>,
    )
    await waitFor(() => expect(text).toBeDefined())
    const scale = scaleOf()
    const [, , w, h] = nativeFrame(read().children![0]!)
    // The label's own measure function (NitroUI's: `sizeThatFits` / TextView measure) at the width it is drawn at.
    const [, fits] = probe.measure(text as never, w! - 32, 1, 0, 0) as [number, number]
    if (fits > h! + 0.5 / scale) bad.push(`${width.toFixed(2)}: frame ${w}x${h}, text ${fits} tall at ${w! - 32}`)
  }
  return bad
}

it('a padded footnote-role text shows all its lines at every column width', async () => {
  expect(await sweep('tf-text')).toEqual([])
})

it('a padded 13 px text shows all its lines at every column width', async () => {
  expect(await sweep('tf-plain')).toEqual([])
})
