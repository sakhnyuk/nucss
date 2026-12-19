import support from './support.json'

export const packages = { full: 'React Native Full', lite: 'React Native Lite', nitro: 'NitroUI' }
export type Profile = keyof typeof packages
export const profileKeys = Object.keys(packages) as Profile[]
export const topics = [
  {
    slug: 'display-grid',
    name: 'display: grid',
    group: 'Layout',
    aliases: 'grid grid-cols-3 grid-cols-2 CSS Grid Yoga',
    summary:
      'Arrange children in rows and columns. Use named areas to place a field across multiple columns.',
  },
  {
    slug: 'grid-template-areas',
    name: 'grid-template-areas',
    group: 'Layout',
    aliases: 'grid-area named areas spanning',
    summary: 'Give each cell a name. Repeat a name across adjoining cells to make one item span them.',
  },
  {
    slug: 'display-flex',
    name: 'display: flex',
    group: 'Layout',
    aliases: 'Flexbox Yoga row gap',
    summary:
      'Lay out items along one axis. Set the direction explicitly to keep the same row across runtimes.',
  },
  {
    slug: 'has',
    name: ':has()',
    group: 'Selectors',
    aliases: 'selectors parent gate',
    summary:
      'Select a parent when a relative selector matches. Here the gate changes color when a previous gate appears.',
  },
  {
    slug: 'container',
    name: '@container',
    group: 'At-rules',
    aliases: 'container queries size',
    summary:
      'Change a child’s styles based on the space in its container. The same component can adapt to a sidebar or a full screen.',
  },
  {
    slug: 'clip-path',
    name: 'clip-path',
    group: 'Paint',
    aliases: 'circle clipping android ios',
    summary: 'Clip a view to a shape. Check the platform before relying on the result.',
  },
  {
    slug: 'mask-image',
    name: 'mask-image',
    group: 'Paint',
    aliases: 'mask-composite notches',
    summary:
      'Use a gradient to make portions of a view transparent. Two masks cut the notches in the boarding pass.',
  },
  {
    slug: 'repeating-linear-gradient',
    name: 'repeating-linear-gradient()',
    group: 'Paint',
    aliases: 'barcode background-image stripes',
    summary:
      'Repeat a pattern of color stops along a line. Layer three different periods to draw the barcode.',
  },
] as const
export const reference = topics.map(({ slug, name, aliases, group }) => ({
  title: name,
  href: '/reference/' + slug + '/',
  section: group,
  keywords: [aliases, ...profileKeys.map((key) => support[name][key].message)].join(' '),
}))
export const mainNav = [
  { title: 'Get started', href: '/start/' },
  { title: 'Guides', href: '/guides/' },
  { title: 'CSS Reference', href: '/reference/' },
  { title: 'Showcase', href: '/showcase/' },
]

export const guideTopics = [
  {
    title: 'How NuCSS works',
    href: '/guides/how-it-works/',
    keywords: 'architecture internals compiler native engine fabric metro taffy yoga layout paint',
  },
  {
    title: 'Why a style can look different',
    href: '/guides/how-it-works/#why-a-style-can-look-different',
    keywords: 'troubleshooting differences quirks caveats hidden md:flex',
  },
  {
    title: 'The CSS cascade',
    href: '/guides/cascade/',
    keywords: 'cascade layers @layer inheritance specificity !important className order inline style',
  },
  {
    title: 'Tailwind platform variants',
    href: '/guides/tailwind/#platform-variants',
    keywords: 'ios: android: native: web: dark: ios:pt-4 android:pt-2 @nucss/tailwind',
  },
  {
    title: 'Hooks and CSS variables',
    href: '/guides/js-values/#hooks-and-packages',
    keywords: 'useCSSVariable useColorScheme CSSScope getCSSVariable setColorScheme theme',
  },
  {
    title: 'Tailwind hairline borders',
    href: '/guides/tailwind/#hairline-borders',
    keywords: 'border-hairline border-b-hairline density separator',
  },
  {
    title: 'Tailwind safe-area utilities',
    href: '/guides/tailwind/#safe-area-utilities',
    keywords: 'pt-safe pb-safe safe-area-inset offset',
  },
]
