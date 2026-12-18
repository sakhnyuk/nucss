// The app's screen inside a native stack (src/shell/Screen.tsx): the page's scroll view is as tall as the screen below
// the navigation bar, and its content is the page. Without `min-h-0` on the screen's root the scroll view was as tall
// as the page (a flex item's automatic minimum height is its content, CSS's rule) and the page scrolled ~190 pt.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { createStackNavigator, NavigationContainer } from 'nitro-ui-navigation'
import { View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { nativeFrame, type NativeView } from '../../../conformance/css/values'
import '../../src/kit.css'
import '../../src/kit-icons.css'
import { FlexPage } from '../../../showcase/src/docs/FlexPage'
import { ThemeProvider } from '../../../showcase/src/theme/ThemeProvider'

const probe = new CssProbe()
const Stack = createStackNavigator()

function scrollView(v: NativeView): NativeView | undefined {
  if (v.class === 'UIScrollView' || v.class === 'android.widget.ScrollView' || v.class.endsWith('ScrollView')) return v
  for (const c of v.children ?? []) {
    const found = scrollView(c)
    if (found !== undefined) return found
  }
  return undefined
}

it('a page scrolls inside the screen of a native stack', async () => {
  let root: unknown
  await render(
    <ThemeProvider>
      <View className="flex min-h-0 flex-1 flex-col" ref={(r: unknown) => { root = r }}>
        <NavigationContainer>
          <Stack.Navigator>
            <Stack.Screen name="Flex" component={FlexPage} />
          </Stack.Navigator>
        </NavigationContainer>
      </View>
    </ThemeProvider>,
  )
  await waitFor(() => expect(root).toBeDefined())
  let scroll: NativeView | undefined
  await waitFor(() => {
    scroll = scrollView(JSON.parse(probe.read(root as never)) as NativeView)
    expect(scroll).toBeDefined()
  })
  const screen = nativeFrame(JSON.parse(probe.read(root as never)) as NativeView)
  const [, top, , height] = nativeFrame(scroll!)
  const content = Math.max(...(scroll!.children ?? []).map((c) => nativeFrame(c)[3]))
  // The scroll view ends at the screen's bottom; its content is longer than it.
  expect(top + height).toBeCloseTo(screen[3], 0)
  expect(content).toBeGreaterThan(height + 500)
})
