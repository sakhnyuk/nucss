// The clean-install proof's test, run inside the app by `nitro-ui test` (scripts/clean-install.sh). It reads what
// the platform's views hold through NitroUI's own API (`getFrame`), and a color as the engine computed it
// (`getCSSVariable`): no package of ours beyond the published ones is installed.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { expected, points } from './frames'
import { getCSSVariable, View } from '__MAIN__'
import './src/app.css'

interface Framed { getFrame(): { x: number; y: number; width: number; height: number } }

it('a grid from a .css file lays the views out, a custom property and a Tailwind class apply', async () => {
  const cells: (Framed | null)[] = []
  let board: Framed | null = null
  await render(
    <View className="board" ref={(view: unknown) => { board = view as Framed | null }}>
      <View className="cell" ref={(view: unknown) => { cells[0] = view as Framed | null }} />
      <View className="cell" ref={(view: unknown) => { cells[1] = view as Framed | null }} />
      <View className="cell h-20" ref={(view: unknown) => { cells[2] = view as Framed | null }} />
    </View>,
  )
  await waitFor(() => expect(cells[2]).toBeTruthy())
  // .board: 300 wide, padding 8, columns 100px and 1fr with a 10px gap: the second column is 284 - 100 - 10 = 174.
  const frame = (view: Framed | null) => {
    const { x, y, width, height } = view!.getFrame()
    return points([x, y, width, height])
  }
  await waitFor(() => expect(frame(cells[1])).toEqual(expected(118, 8, 174, 40)))
  expect(frame(cells[0])).toEqual(expected(8, 8, 100, 40))
  // The third cell is in the second row; Tailwind's h-20 (5rem = 80) wins over .cell's height (utilities layer).
  expect(frame(cells[2])).toEqual(expected(8, 58, 100, 80))
  expect(frame(board)).toEqual(expected(0, 0, 300, 8 + 40 + 10 + 80 + 8))
  expect(getCSSVariable('--brand')).toBe('#0a84ffff')
})
