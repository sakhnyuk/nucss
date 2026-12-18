// The showcase's own test: every listed page of the Docs and Components tabs mounts in the app and lays out (a page
// that throws fails), and every page of Blocks, listed or not, mounts when pushed as the app pushes it. Values read
// back from the platform's views are the bench app's tests (bench/harness/kit).
import { describe, expect, it, render, waitFor } from 'nitro-ui-harness'
import { createStackNavigator, NavigationContainer } from 'nitro-ui-navigation'
import { View } from '@nucss/nitro-ui'
import type { View as NitroView } from 'nitro-ui-renderer'
import { useEffect } from 'react'
import '../src/app.css'
import { blockPages } from '../src/blocks'
import { componentPages } from '../src/components'
import { docPages } from '../src/docs'
import { screenOptions } from '../src/shell/registry'
import { ThemeProvider } from '../src/theme/ThemeProvider'

const Stack = createStackNavigator()

describe('pages mount', () => {
  // Screens another page opens (the native sheet) are a few views: listed pages only.
  for (const { name, Page } of [...docPages, ...componentPages].filter((p) => p.hidden !== true)) {
    it(name, async () => {
      let root: unknown
      await render(
        <ThemeProvider>
          <View className="relative flex h-[800px] min-h-0 flex-col" ref={(r: unknown) => { root = r }}>
            <NavigationContainer>
              <Stack.Navigator>
                <Stack.Screen name={name} component={Page} />
              </Stack.Navigator>
            </NavigationContainer>
          </View>
        </ThemeProvider>,
      )
      await waitFor(() => expect(root).toBeDefined())
      // Laid out: the page's frame is the 800 points it was given (NitroUI's own view API).
      await waitFor(() => expect((root as NitroView).getFrame().height).toBe(800))
    })
  }
})

// A block app's screens are routes of the Blocks stack (src/blocks/app.tsx): each is pushed above a first screen with
// the options the shell gives it (a sheet's presentation, options read from the route), as a tap in the app pushes it.
describe('blocks mount when pushed', () => {
  for (const page of blockPages) {
    it(page.name, async () => {
      let mounted = false
      function Pushed() {
        useEffect(() => { mounted = true }, [])
        return <page.Page />
      }
      const navigation: { current: { navigate(name: string): void } | null } = { current: null }
      await render(
        <ThemeProvider>
          <View className="relative flex h-[800px] min-h-0 flex-col">
            <NavigationContainer ref={navigation as never}>
              <Stack.Navigator>
                <Stack.Screen name="List" component={Empty} />
                <Stack.Screen name={page.name} component={Pushed} options={screenOptions(page)} />
              </Stack.Navigator>
            </NavigationContainer>
          </View>
        </ThemeProvider>,
      )
      await waitFor(() => expect(navigation.current).not.toBeNull())
      navigation.current!.navigate(page.name)
      await waitFor(() => expect(mounted).toBe(true))
    })
  }
})

function Empty() {
  return <View className="flex-1 bg-background" />
}
