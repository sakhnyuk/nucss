// The showcase: nucss's features with live examples (Docs), a shadcn-like kit on Tailwind (Components), screens
// built from it (Blocks), and the app's theme (Theme). Native tabs, a native stack in each (nitro-ui-navigation).
import { LaunchArgs } from 'app-launchargs'
import { Platform } from 'nitro-ui-core'
import { createBottomTabNavigator, createStackNavigator, NavigationContainer, type StackNavigationOptions } from 'nitro-ui-navigation'
import { useCSSVariable, View } from '@nucss/nitro-ui'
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
import { ThemeButton } from './shell/ThemeButton'
import { screenOptions, type PageEntry } from './shell/registry'
import { ThemeProvider } from './theme/ThemeProvider'
import { ThemeScreen } from './theme/ThemeScreen'

const Tab = createBottomTabNavigator()

// The checks open a page by itself (scripts/capture-showcase.sh): `ShowcaseRoute <tab>/<page>` (`components/button`)
// and `ShowcaseScheme light|dark`, as launch arguments (iOS) or intent extras (Android).
const launch = new LaunchArgs()
const [launchTab = '', launchPage = ''] = launch.get('ShowcaseRoute').split('/')
const launchScheme = launch.get('ShowcaseScheme')
const tabNames: Record<string, string> = { docs: 'Docs', components: 'Components', blocks: 'Blocks', theme: 'Theme' }

/** A screen with the shell's theme button over it (src/shell/ThemeButton.tsx). */
function withThemeButton(Page: ComponentType): ComponentType {
  return function Shell() {
    return (
      <View className="relative flex min-h-0 flex-1 flex-col">
        <Page />
        <ThemeButton />
      </View>
    )
  }
}

/**
 * The navigation bar's options every screen shares. Android: the title and the back arrow in the theme's text color
 * (`--foreground`, src/theme.css), read in JS as a bar takes no class. Without it NitroUI leaves the title the
 * platform toolbar's own color, which on Samsung's One UI does not follow a scheme the app sets itself (the Theme
 * tab, the button over a page). iOS takes none: its title follows the scheme, and a tint gives the bar a background.
 */
function useHeaderOptions(): StackNavigationOptions {
  const foreground = useCSSVariable('--foreground')
  return Platform.OS === 'android' && typeof foreground === 'string' ? { headerTintColor: foreground } : {}
}

/** A tab: the list of its pages, then each page on the same native stack. */
function stackOf(title: string, lead: string, pages: PageEntry[]): ComponentType {
  const initial = pages.some((p) => p.name === launchPage) ? launchPage : 'List'
  const Stack = createStackNavigator()
  const List = withThemeButton(() => <PageList lead={lead} pages={pages} />)
  // A screen another page opens (the native sheet) is a few views: no button there.
  const screens = pages.map((p) => ({ ...p, Screen: p.hidden === true ? p.Page : withThemeButton(p.Page) }))
  return function TabStack() {
    const header = useHeaderOptions()
    return (
      <Stack.Navigator initialRouteName={initial}>
        <Stack.Screen name="List" component={List} options={{ title, ...header }} />
        {screens.map((p) => (
          <Stack.Screen key={p.name} name={p.name} component={p.Screen} options={screenOptions(p, header)} />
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
  const header = useHeaderOptions()
  return (
    <Stack.Navigator>
      <Stack.Screen name="ThemeHome" component={ThemeHome} options={{ title: 'Theme', ...header }} />
    </Stack.Navigator>
  )
}
const themeStack = createStackNavigator()
const ThemeHome = withThemeButton(ThemeScreen)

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
