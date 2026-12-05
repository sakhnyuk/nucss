import type { PageEntry } from '../shell/registry'
import { BlockPage } from './BlockPage'
import { BoxPage } from './BoxPage'
import { CascadePage } from './CascadePage'
import { ColorPage } from './ColorPage'
import { FlexPage } from './FlexPage'
import { FontsPage } from './FontsPage'
import { GridPage } from './GridPage'
import { MediaPage } from './MediaPage'
import { MotionPage } from './MotionPage'
import { PaintPage } from './PaintPage'
import { NativeSheetScreen } from './platform/NativeSheet'
import { PlatformPage } from './PlatformPage'
import { ScrollPage } from './ScrollPage'
import { StackingPage } from './StackingPage'
import { StatesPage } from './StatesPage'
import { TextPage } from './TextPage'
import { ThemingPage } from './ThemingPage'
import { TransformPage } from './TransformPage'
import { TypographyPage } from './TypographyPage'
import { ValuesPage } from './ValuesPage'

export const docPages: PageEntry[] = [
  { name: 'block', title: 'Block and position', summary: 'Block flow, absolute boxes, display: none', Page: BlockPage, group: 'Layout' },
  { name: 'stacking', title: 'Stacking and presses', summary: 'z-index, fixed, visibility, pointer-events, contents', Page: StackingPage, group: 'Layout' },
  { name: 'flex', title: 'Flexbox', summary: 'Rows, columns, grow, wrap, alignment', Page: FlexPage, group: 'Layout' },
  { name: 'grid', title: 'Grid', summary: 'Tracks, spans, minmax(), named areas', Page: GridPage, group: 'Layout' },
  { name: 'box', title: 'Box model and sizing', summary: 'box-sizing, fractions, units, calc(), margins', Page: BoxPage, group: 'Layout' },
  { name: 'scroll', title: 'Scrolling', summary: 'ScrollView: its axes, a box that stays, a border', Page: ScrollPage, group: 'Layout' },
  { name: 'type', title: 'Typography', summary: 'Sizes, weights, inheritance, decoration, roles', Page: TypographyPage, group: 'Text and color' },
  // Slots: each page is written by the work that adds its feature, which then drops `hidden`.
  { name: 'text', title: 'Nested text', summary: 'Styled parts and links inside a Text', Page: TextPage, group: 'Text and color' },
  { name: 'fonts', title: 'Fonts', summary: '@font-face: fonts the app ships', Page: FontsPage, group: 'Text and color' },
  { name: 'color', title: 'Colors', summary: 'Palette, color-mix(), light-dark(), platform colors', Page: ColorPage, group: 'Text and color' },
  { name: 'theming', title: 'Theming', summary: 'A scheme and a color theme for the app, or for one island', Page: ThemingPage, group: 'Text and color' },
  { name: 'paint', title: 'Borders, shadows, gradients', summary: 'Radii, border styles, rings, gradients, opacity', Page: PaintPage, group: 'Paint' },
  { name: 'transform', title: 'Transforms', summary: 'Rotate, scale, translate, skew, 3D', Page: TransformPage, group: 'Paint' },
  { name: 'motion', title: 'Transitions and animations', summary: 'transition-*, animate-*, @starting-style, @keyframes', Page: MotionPage, group: 'Motion' },
  { name: 'states', title: 'Selectors and states', summary: 'active:, group-*, :has(), structure, attributes', Page: StatesPage, group: 'Selectors and queries' },
  { name: 'media', title: 'Media and container queries', summary: 'Breakpoints, @container, user settings', Page: MediaPage, group: 'Selectors and queries' },
  { name: 'platform', title: 'Platform variants', summary: 'ios: and android:, @media (platform)', Page: PlatformPage, group: 'Selectors and queries' },
  { name: 'cascade', title: 'Cascade and layers', summary: 'Layers, !important, inline props', Page: CascadePage, group: 'Selectors and queries' },
  { name: 'values', title: 'Values in JS', summary: 'useCSSVariable, useColorScheme', Page: ValuesPage, group: 'JavaScript' },
  { name: 'native-sheet', title: 'Native sheet', summary: '', Page: NativeSheetScreen, group: 'Selectors and queries', hidden: true, options: { presentation: 'modal', sheetAllowedDetents: [0.4, 1], sheetGrabberVisible: true } },
]
