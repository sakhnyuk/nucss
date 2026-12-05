// The app of the flavors `yoga` and `starlight` (bench/flavors.json: src/yoga.tsx, src/starlight.tsx): NitroUI's own
// layout providers, so nothing of nucss is in the build. The cards bench with NitroUI's `layout` / `style` props
// only, at the depth it has in the `css` flavor (tabs, a stack, the screen), so the three providers' times compare.
import { Platform } from 'nitro-ui-core'
import { createBottomTabNavigator, createStackNavigator, NavigationContainer } from 'nitro-ui-navigation'
import { registerApp } from 'nitro-ui-renderer'
import benchIcon from '../assets/icons/bench.svg'
import { BenchScreen, propsVariant, type BenchResults } from './BenchScreen'
import { benchAuto, benchDelay, benchMark, benchOnly, writeBench } from './run'

const Tab = createBottomTabNavigator()
const BenchStack = createStackNavigator()
let label = ''

/** Registers the app; `providerLabel` names the provider in the bench's results. */
export function startNitroOnly(providerLabel: string) {
  label = providerLabel
  registerApp(App)
}

function Bench() {
  const done = (results: BenchResults) => writeBench(label, results)
  return <BenchScreen variants={[propsVariant]} label={label} autoRun={benchAuto} only={benchOnly} delay={benchDelay} mark={benchMark} onDone={done} />
}

function BenchTab() {
  return (
    <BenchStack.Navigator>
      <BenchStack.Screen name="Bench" component={Bench} options={{ title: 'Bench' }} />
    </BenchStack.Navigator>
  )
}

function App() {
  return (
    <NavigationContainer>
      <Tab.Navigator>
        <Tab.Screen name="BenchTab" component={BenchTab} options={{ title: 'Bench', tabBarIcon: Platform.select({ ios: { sfSymbol: 'speedometer' }, android: benchIcon }) }} />
      </Tab.Navigator>
    </NavigationContainer>
  )
}
