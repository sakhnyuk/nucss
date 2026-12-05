// The showcase: nucss's features with live examples (Docs), a shadcn-like kit on Tailwind (Components), screens
// built from it (Blocks), and the app's theme (Theme). Native tabs, a native stack in each (nitro-ui-navigation).
import { LaunchArgs } from 'app-launchargs'
import { Platform } from 'nitro-ui-core'
import { createBottomTabNavigator, createStackNavigator, NavigationContainer } from 'nitro-ui-navigation'
import { View } from '@nucss/core'
import type { ComponentType } from 'react'
import './app.css'
import blocksIcon from './assets/icons/blocks.svg'
import componentsIcon from './assets/icons/components.svg'
import docsIcon from './assets/icons/docs.svg'
import themeIcon from './assets/icons/theme.svg'
import { blockPages } from './blocks'
import { componentPages } from './components'
import { docPages } from './docs'
import { PageList } from './shell/PageList'
import type { PageEntry } from './shell/registry'
import { ThemeProvider } from './theme/ThemeProvider'
import { ThemeScreen } from './theme/ThemeScreen'

const Tab = createBottomTabNavigator()

// The checks open a page by itself (scripts/capture-showcase.sh): `ShowcaseRoute <tab>/<page>` (`components/button`)
// and `ShowcaseScheme light|dark`, as launch arguments (iOS) or intent extras (Android).
const launch = new LaunchArgs()
const [launchTab = '', launchPage = ''] = launch.get('ShowcaseRoute').split('/')
const launchScheme = launch.get('ShowcaseScheme')
const tabNames: Record<string, string> = { docs: 'Docs', components: 'Components', blocks: 'Blocks', theme: 'Theme' }

/** A tab: the list of its pages, then each page on the same native stack. */
function stackOf(title: string, lead: string, pages: PageEntry[]): ComponentType {
  const initial = pages.some((p) => p.name === launchPage) ? launchPage : 'List'
  const Stack = createStackNavigator()
  const List = () => <PageList lead={lead} pages={pages} />
  return function TabStack() {
    return (
      <Stack.Navigator initialRouteName={initial}>
        <Stack.Screen name="List" component={List} options={{ title }} />
        {pages.map((p) => (
          <Stack.Screen key={p.name} name={p.name} component={p.Page} options={{ title: p.title, ...p.options }} />
        ))}
      </Stack.Navigator>
    )
  }
}

const DocsTab = stackOf('Docs', 'nucss runs CSS as written: each page shows a feature live, with the code that draws it.', docPages)
const ComponentsTab = stackOf('Components', 'A small kit in the manner of shadcn/ui, written with Tailwind: copy a component into your app and change it.', componentPages)
const BlocksTab = stackOf('Blocks', 'Whole screens made of the kit.', blockPages)

function ThemeTab() {
  const Stack = themeStack
  return (
    <Stack.Navigator>
      <Stack.Screen name="ThemeHome" component={ThemeScreen} options={{ title: 'Theme' }} />
    </Stack.Navigator>
  )
}
const themeStack = createStackNavigator()

export function App() {
  return (
    <ThemeProvider initialScheme={launchScheme === 'light' || launchScheme === 'dark' ? launchScheme : 'system'}>
      <View className="relative flex min-h-0 flex-1 flex-col bg-background text-foreground">
        <NavigationContainer>
          <Tab.Navigator initialRouteName={tabNames[launchTab] ?? 'Docs'}>
            <Tab.Screen name="Docs" component={DocsTab} options={{ tabBarIcon: Platform.select({ ios: { sfSymbol: 'book' }, android: docsIcon }) }} />
            <Tab.Screen name="Components" component={ComponentsTab} options={{ tabBarIcon: Platform.select({ ios: { sfSymbol: 'square.on.circle' }, android: componentsIcon }) }} />
            <Tab.Screen name="Blocks" component={BlocksTab} options={{ tabBarIcon: Platform.select({ ios: { sfSymbol: 'rectangle.3.group' }, android: blocksIcon }) }} />
            <Tab.Screen name="Theme" component={ThemeTab} options={{ tabBarIcon: Platform.select({ ios: { sfSymbol: 'paintpalette' }, android: themeIcon }) }} />
          </Tab.Navigator>
        </NavigationContainer>
      </View>
    </ThemeProvider>
  )
}
