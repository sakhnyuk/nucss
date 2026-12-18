// CSS inside a native sheet (NitroUI's `presentation: 'modal'`): a page sheet on iOS, a bottom sheet on Android, which
// is a dialog with a window of its own. The views in it are painted as on any screen, nucss's own view and one of
// NitroUI's (its scroll view), painted again when their style changes while the sheet is up (a tap on a chip), and a
// view made while it is up is painted too.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { useState } from 'react'
import { createStackNavigator, NavigationContainer } from 'nitro-ui-navigation'
import { ScrollView, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { differences, fromBrowser, fromNative, nativelyRead, type NativeView } from '../../../conformance/css/values'
import '../../src/kit.css'
import '../../src/kit-icons.css'

const probe = new CssProbe()
const Stack = createStackNavigator()
const RED_500 = 'oklch(0.637 0.237 25.331)'
const BLUE_500 = 'oklch(0.623 0.214 259.815)'
const GREEN_500 = 'oklch(0.723 0.219 149.579)'

function expectBackground(v: NativeView, color: string) {
  const expected = fromBrowser({ style: { 'background-color': color }, width: 0, height: 0, text: false })
  const only = Object.fromEntries(Object.entries(nativelyRead(expected)).filter(([k]) => k === 'background-color'))
  const actual = Object.fromEntries(Object.entries(fromNative(v, false)).filter(([k]) => k === 'background-color'))
  expect(differences(only, actual)).toEqual([])
}

it('a sheet: its views are painted, nucss\'s own and NitroUI\'s, and again after a change', async () => {
  const refs: { box?: unknown; scroll?: unknown; added?: unknown; select?: (on: boolean) => void } = {}
  function Sheet() {
    const [on, setOn] = useState(false)
    refs.select = setOn
    return (
      <View className="flex flex-1 flex-col gap-2 p-4">
        <View data-state={on ? 'on' : 'off'} className="h-16 bg-red-500 data-[state=on]:bg-blue-500" ref={(r: unknown) => { refs.box = r }} />
        <ScrollView className="h-16 bg-blue-500" ref={(r: unknown) => { refs.scroll = r }} />
        {on ? <View className="h-16 bg-green-500" ref={(r: unknown) => { refs.added = r }} /> : null}
      </View>
    )
  }
  const navigation: { current: { navigate(name: string): void } | null } = { current: null }
  await render(
    <View className="flex min-h-0 flex-1 flex-col">
      <NavigationContainer ref={navigation as never}>
        <Stack.Navigator>
          <Stack.Screen name="First" component={First} />
          <Stack.Screen name="Sheet" component={Sheet} options={{ presentation: 'modal', sheetAllowedDetents: [0.5] }} />
        </Stack.Navigator>
      </NavigationContainer>
    </View>,
  )
  await waitFor(() => expect(navigation.current).not.toBeNull())
  navigation.current!.navigate('Sheet')
  await waitFor(() => expect(refs.scroll).toBeDefined())
  const read = (ref: unknown) => JSON.parse(probe.read(ref as never)) as NativeView
  await waitFor(() => expectBackground(read(refs.box), RED_500))
  refs.select!(true)
  await waitFor(() => expectBackground(read(refs.box), BLUE_500))
  // A view made while the sheet is up: it is in the sheet's window from the start.
  await waitFor(() => expect(refs.added).toBeDefined())
  await waitFor(() => expectBackground(read(refs.added), GREEN_500))
  await waitFor(() => expectBackground(read(refs.scroll), BLUE_500))
})

function First() {
  return <View className="flex-1" />
}
