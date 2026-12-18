// nucss gallery: one screen, a row of tabs, one page per CSS feature group (the bench app's reference pages,
// docs/internals/BENCH.md). The app's stylesheet is the `.css` files imported below, in this order (the bundler
// plugin compiles them into one): `base.css` first, and 00-gallery.css declares the layer order for all the files
// after it. `tailwind.css` is the Tailwind page's: the plugin the app lists, `@nucss/tailwind/bundler`, runs
// Tailwind's compiler on it (and passes the plain files on as they are).
import { useSafeAreaInsets } from 'nitro-ui-renderer'
import { ScrollView, Text, View } from '@nucss/nitro-ui'
import { useState, type ComponentType } from 'react'
import '@nucss/nitro-ui/base.css'
import './css/00-gallery.css'
import './css/01-overview.css'
import './css/02-grid.css'
import './css/03-flex.css'
import './css/04-selectors.css'
import './css/05-cascade.css'
import './css/06-theme.css'
import './css/07-units.css'
import './css/08-states.css'
import './tailwind.css'
import './css/10-paint.css'
import './css/11-screen.css'
import './css/12-bench.css'
import './css/13-motion.css'
import './css/14-motion-frozen.css'
import './css/15-platform.css'
import { Tap } from './ui'
import { OverviewPage } from './pages/OverviewPage'
import { GridPage } from './pages/GridPage'
import { FlexPage } from './pages/FlexPage'
import { SelectorsPage } from './pages/SelectorsPage'
import { CascadePage } from './pages/CascadePage'
import { ThemePage } from './pages/ThemePage'
import { UnitsPage } from './pages/UnitsPage'
import { StatesPage } from './pages/StatesPage'
import { TailwindPage } from './pages/TailwindPage'
import { PaintPage } from './pages/PaintPage'
import { ScreenPage } from './pages/ScreenPage'
import { MotionPage } from './pages/MotionPage'
import { MotionFrozenPage } from './pages/MotionFrozenPage'
import { PlatformPage } from './pages/PlatformPage'

const pages: { title: string; Page: ComponentType }[] = [
  { title: 'Overview', Page: OverviewPage },
  { title: 'Grid', Page: GridPage },
  { title: 'Flexbox', Page: FlexPage },
  { title: 'Selectors', Page: SelectorsPage },
  { title: 'Cascade', Page: CascadePage },
  { title: 'Variables', Page: ThemePage },
  { title: 'Units', Page: UnitsPage },
  { title: 'States', Page: StatesPage },
  { title: 'Tailwind', Page: TailwindPage },
  { title: 'Paint', Page: PaintPage },
  { title: 'Screen', Page: ScreenPage },
  { title: 'Motion', Page: MotionPage },
  { title: 'Frozen', Page: MotionFrozenPage },
  { title: 'Platform', Page: PlatformPage },
]

function Tab({ title, current, onTap }: { title: string; current: boolean; onTap: () => void }) {
  return (
    <Tap
      className={current ? 'tab current' : 'tab'}
      onTap={onTap}
    >
      <Text>{title}</Text>
    </Tap>
  )
}

export function CssDemoScreen() {
  const [index, setIndex] = useState(0)
  const { Page } = pages[index]!
  // The screen lies under the translucent navigation bar: start below it, as NitroUI's own screens do.
  const insets = useSafeAreaInsets()
  return (
    <View className="gallery" layout={{ flex: 1, paddingTop: insets.top }}>
      <View className="tabs">
        {pages.map((p, i) => (
          <Tab key={p.title} title={p.title} current={i === index} onTap={() => setIndex(i)} />
        ))}
      </View>
      <ScrollView className="gallery-scroll">
        <Page key={String(index)} />
      </ScrollView>
    </View>
  )
}
