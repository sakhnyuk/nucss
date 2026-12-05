// The showcase's own test: every listed page of the Docs and Components tabs mounts in the app and lays out (a page
// that throws fails). Values read back from the platform's views are the bench app's tests (bench/harness/kit).
import { describe, expect, it, render, waitFor } from 'nitro-ui-harness'
import { createStackNavigator, NavigationContainer } from 'nitro-ui-navigation'
import { View } from '@nucss/core'
import type { View as NitroView } from 'nitro-ui-renderer'
import '../src/app.css'
import { componentPages } from '../src/components'
import { docPages } from '../src/docs'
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
