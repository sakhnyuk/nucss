// The example app's Home screen list (third_party/nitro-ui/apps/example/src/App.tsx, HomeScreen and Item):
//   View { flex: 1, paddingTop/Right/Bottom/Left: safe-area insets }
//     ScrollView { flex: 1, overflow: 'scroll' }   (components/ScrollView.tsx merges its defaultLayout with { flex: 1 })
//       ScrollViewContent { flexGrow: 1 }
//         Item = Text { paddingHorizontal: 10, paddingVertical: 12, margin: 10, overflow: 'hidden' }  x 14
// On device (iPhone, system font 17 pt) a one-line label measures about 20.33 pt high; rows were observed 65 pt
// apart with Starlight and 64/64/65 pt with Yoga. The probes print the row pitch per provider.
import type { Scenario } from '../lib/types'
import { text, view, withIds } from './helpers'

const items = ['Images', 'Animations', 'Typography', 'Text Input', 'Linear gradients', 'Shadows', 'Colors', 'Appearance', 'Alpha masks', 'Native List', 'Platform select', 'Modal', 'Nested modal', 'Sheet options']
const itemLayout = { paddingHorizontal: 10, paddingVertical: 12, margin: 10, overflow: 'hidden' } as const
const ids = items.map((_, i) => `item${String(i).padStart(2, '0')}`)

function home(lineHeight: number, scroll: boolean) {
  const rows = items.map((label, i) => text(label.split(' ').length, itemLayout, ids[i]))
  const content = view({ flexGrow: 1 }, rows, 'content')
  const list = scroll ? view({ flex: 1, overflow: 'scroll' }, [content], 'scroll') : content
  return {
    root: withIds(view({ flex: 1, paddingTop: 62, paddingRight: 0, paddingBottom: 34, paddingLeft: 0 }, [list], 'screen')),
    text: { wordWidth: 70, lineHeight },
  }
}

const viewport = { width: 402, height: 874 }
const probes = [{ kind: 'pitch' as const, ids }]

export const homeScenarios: Scenario[] = [
  {
    name: 'home/example Home list, label height 61/3 (≈20.33, system font 17)',
    group: 'home-list',
    viewport,
    ...home(61 / 3, true),
    probes,
  },
  {
    name: 'home/same list, label height 20 (integer control)',
    group: 'home-list',
    viewport,
    ...home(20, true),
    probes,
  },
  {
    name: 'home/same list, label height 20.5',
    group: 'home-list',
    viewport,
    ...home(20.5, true),
    probes,
  },
  {
    name: 'home/list without the ScrollView, label height 61/3',
    group: 'home-list',
    viewport,
    ...home(61 / 3, false),
    probes,
  },
]
