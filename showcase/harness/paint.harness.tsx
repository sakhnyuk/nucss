// Docs → Paint's repeating gradients (src/docs/paint/): each example mounts and lays out at the size its CSS gives
// it, in a column 336 points wide (a phone's page). What they draw is compared with Chrome by eye and in the bench
// app's paint tests (bench/harness/paint.harness.tsx).
import { describe, expect, it, render, waitFor } from 'nitro-ui-harness'
import { View } from '@nucss/nitro-ui'
import type { View as NitroView } from 'nitro-ui-renderer'
import type { ComponentType } from 'react'
import '../src/app.css'
import { Lines } from '../src/docs/paint/Lines'
import { Periods } from '../src/docs/paint/Periods'
import { Repeating } from '../src/docs/paint/Repeating'

const cases: [string, ComponentType, number][] = [
  // Three square tiles in a row: (336 - 2 gaps of 8) / 3.
  ['stripes, rings, rays', Repeating, (336 - 16) / 3],
  // The dial (192), the hairlines (48) and the graph paper (96), 8 apart.
  ['many thin periods', Periods, 192 + 8 + 48 + 8 + 96],
  ['a tall box', Lines, 960],
]

describe('repeating gradients lay out', () => {
  for (const [name, Example, height] of cases) {
    it(name, async () => {
      let root: unknown
      await render(
        <View className="flex w-[336px] flex-col" ref={(r: unknown) => { root = r }}>
          <Example />
        </View>,
      )
      await waitFor(() => expect(root).toBeDefined())
      await waitFor(() => expect(Math.abs((root as NitroView).getFrame().height - height)).toBeLessThan(0.5))
    })
  }
})
