// A scheme switched while the app runs (`.dark` on a view, as a preview has it): a text that takes its color by
// inheritance (a ghost / outline Button's label, a Label) follows it, as one with its own text-* class does.
// Read back from the platform's views, against Chrome's values of shadcn's neutral tokens.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, useCSSVariable, View } from '@nucss/core'
import { CssProbe } from '@nucss/bench'
import { useEffect, useState } from 'react'
import { differences, fromBrowser, fromNative, nativelyRead, type NativeView } from '../../../conformance/css/values'
import '../../src/kit.css'
import '../../src/kit-icons.css'
import { Button } from '../../../showcase/src/kit/button'
import { Label } from '../../../showcase/src/kit/label'
import { Example } from '../../../showcase/src/shell/doc'
import { ThemeProvider, useTheme } from '../../../showcase/src/theme/ThemeProvider'

const probe = new CssProbe()

function Switching({ onRoot }: { onRoot(r: unknown): void }) {
  const [dark, setDark] = useState(false)
  useEffect(() => {
    const t = setTimeout(() => setDark(true), 200)
    return () => clearTimeout(t)
  }, [])
  return (
    <View className={dark ? 'dark flex flex-col bg-background text-foreground' : 'flex flex-col bg-background text-foreground'} ref={onRoot as never}>
      <View className="flex flex-col">
        <Label>Inherited</Label>
        <Button variant="ghost">Ghost</Button>
        <Button variant="outline">Outline</Button>
        <Text className="text-foreground">Own class</Text>
      </View>
    </View>
  )
}

function BlueTheme({ onPrimary }: { onPrimary(value: unknown): void }) {
  const theme = useTheme()
  const primary = useCSSVariable('--primary')
  onPrimary(primary)
  useEffect(() => {
    const t = setTimeout(() => theme.setColor('blue'), 200)
    return () => clearTimeout(t)
  }, [])
  return <View className="h-4 bg-primary" />
}

function textColor(v: NativeView) {
  return Object.fromEntries(Object.entries(fromNative(v, true)).filter(([k]) => k === 'color'))
}
const expected = (color: string) =>
  Object.fromEntries(Object.entries(nativelyRead(fromBrowser({ style: { color }, width: 0, height: 0, text: true }))).filter(([k]) => k === 'color'))

it('inherited text colors follow a scheme switched at run time', async () => {
  let root: unknown
  await render(<Switching onRoot={(r) => { root = r }} />)
  await waitFor(() => expect(root).toBeDefined())
  const DARK_FG = 'oklch(0.985 0 0)'
  await waitFor(() => {
    const inner = (JSON.parse(probe.read(root as never)) as NativeView).children![0]!
    const [label, ghost, outline, own] = inner.children!
    expect(differences(expected(DARK_FG), textColor(own!))).toEqual([])
    expect(differences(expected(DARK_FG), textColor(label!))).toEqual([])
    expect(differences(expected(DARK_FG), textColor(ghost!.children![0]!))).toEqual([])
    expect(differences(expected(DARK_FG), textColor(outline!.children![0]!))).toEqual([])
  })
})

it("a preview forced dark in a light app: inherited text (a ghost Button, a Label) takes the dark foreground", async () => {
  let root: unknown
  await render(
    <ThemeProvider>
      <View className="flex flex-col bg-background text-foreground" ref={(r: unknown) => { root = r }}>
        <Example code="" initialScheme="dark">
          <Label>Inherited</Label>
          <Button variant="ghost">Ghost</Button>
        </Example>
      </View>
    </ThemeProvider>,
  )
  await waitFor(() => expect(root).toBeDefined())
  const DARK_FG = 'oklch(0.985 0 0)'
  await waitFor(() => {
    // Example > card > preview (scheme classes) > inner > [Label, Button]
    const card = (JSON.parse(probe.read(root as never)) as NativeView).children![0]!.children![0]!
    const inner = card.children![0]!.children![0]!
    const [label, ghost] = inner.children!
    // The preview is color-scheme: dark (.dark): bg-background takes the dark branch of the token's light-dark().
    const previewBg = Object.fromEntries(Object.entries(fromNative(card.children![0]!, false)).filter(([k]) => k === 'backgroundColor'))
    const darkBg = Object.fromEntries(
      Object.entries(nativelyRead(fromBrowser({ style: { backgroundColor: 'oklch(0.145 0 0)' }, width: 0, height: 0, text: false }))).filter(([k]) => k === 'backgroundColor'),
    )
    expect(differences(darkBg, previewBg)).toEqual([])
    expect(differences(expected(DARK_FG), textColor(label!))).toEqual([])
    expect(differences(expected(DARK_FG), textColor(ghost!.children![0]!))).toEqual([])
  })
})

it('a color theme on the document root (documentElement): the views and useCSSVariable both take it', async () => {
  let root: unknown
  const seen: unknown[] = []
  await render(
    <ThemeProvider initialScheme="light">
      <View className="flex flex-col" ref={(r: unknown) => { root = r }}>
        <BlueTheme onPrimary={(v) => seen.push(v)} />
      </View>
    </ThemeProvider>,
  )
  await waitFor(() => expect(root).toBeDefined())
  const BLUE_600 = 'oklch(0.546 0.245 262.881)' // Tailwind 4.3.5's --color-blue-600, .theme-blue's light --primary
  const bg = (color: string) =>
    Object.fromEntries(Object.entries(nativelyRead(fromBrowser({ style: { backgroundColor: color }, width: 0, height: 0, text: false }))).filter(([k]) => k === 'backgroundColor'))
  await waitFor(() => {
    const bar = (JSON.parse(probe.read(root as never)) as NativeView).children![0]!
    const own = Object.fromEntries(Object.entries(fromNative(bar, false)).filter(([k]) => k === 'backgroundColor'))
    expect(differences(bg(BLUE_600), own)).toEqual([])
    // useCSSVariable: '#rrggbbaa' in sRGB; neutral's primary (oklch(0.205 0 0)) is gray, blue-600 is blue.
    const last = String(seen[seen.length - 1])
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(last.slice(i, i + 2), 16))
    expect([String(seen[0]).slice(1, 3) === String(seen[0]).slice(5, 7), b! > 200 && r! < 80 && g! < 140]).toEqual([true, true])
  })
})
