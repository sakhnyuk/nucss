// The bench app (docs/internals/BENCH.md, "The bench app"), flavor `css`: two native tabs, each a native stack — the gallery
// of reference pages (src/gallery) and the cards bench (src/bench) with NitroUI's `layout` prop and with
// nucss's classes. Launched with `NucBench` (src/bench/run.ts) it opens the bench tab and runs it by itself.
// The bench sits at the depth it had in NitroUI's example app (tabs, a stack, the screen), so its times compare.
import { Platform } from 'nitro-ui-core'
import { createBottomTabNavigator, createStackNavigator, NavigationContainer } from 'nitro-ui-navigation'
import benchIcon from './assets/icons/bench.svg'
import galleryIcon from './assets/icons/gallery.svg'
import { BenchScreen, propsVariant, type BenchResults } from './bench/BenchScreen'
import { FramesBench } from './bench/FramesBench'
import { benchAuto, benchDelay, benchFrames, benchMark, benchOnly, writeBench } from './bench/run'
import { nestedVariant } from './bench/NestedTexts'
import { cssVariant } from './gallery/BenchCss'
import { CssDemoScreen } from './gallery/CssDemoScreen'

const LABEL = 'nucss provider'
const Tab = createBottomTabNavigator()
const GalleryStack = createStackNavigator()
const BenchStack = createStackNavigator()

function Bench() {
  const done = (results: BenchResults) => writeBench(LABEL, results)
  return (
    <BenchScreen
      // The nested-text variant runs only when asked for by name (`--only nested`): the default run stays as it was.
      variants={benchOnly.includes('nested') ? [nestedVariant] : [propsVariant, cssVariant]}
      label={LABEL}
      autoRun={benchAuto}
      only={benchOnly}
      delay={benchDelay}
      mark={benchMark}
      onDone={done}
    />
  )
}

function GalleryTab() {
  return (
    <GalleryStack.Navigator>
      <GalleryStack.Screen name="Gallery" component={CssDemoScreen} options={{ title: 'nucss' }} />
    </GalleryStack.Navigator>
  )
}

function BenchTab() {
  return (
    <BenchStack.Navigator>
      <BenchStack.Screen name="Bench" component={Bench} options={{ title: 'Bench' }} />
    </BenchStack.Navigator>
  )
}

export function App() {
  if (benchFrames !== '') return <FramesBench scenario={benchFrames} />
  return (
    <NavigationContainer>
      <Tab.Navigator initialRouteName={benchAuto ? 'BenchTab' : 'GalleryTab'}>
        <Tab.Screen name="GalleryTab" component={GalleryTab} options={{ title: 'Gallery', tabBarIcon: Platform.select({ ios: { sfSymbol: 'square.grid.2x2' }, android: galleryIcon }) }} />
        <Tab.Screen name="BenchTab" component={BenchTab} options={{ title: 'Bench', tabBarIcon: Platform.select({ ios: { sfSymbol: 'speedometer' }, android: benchIcon }) }} />
      </Tab.Navigator>
    </NavigationContainer>
  )
}
