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
    slug: 'media-platform',
    name: '@media (platform:)',
    group: 'At-rules',
    aliases: 'platform ios android native web media query',
    summary:
      'Target iOS, Android, or web directly in CSS. Metro drops unreachable platform rules in React Native; NitroUI evaluates them natively.',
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
  {
    slug: 'box-shadow',
    name: 'box-shadow',
    group: 'Paint',
    aliases: 'shadow elevation inset drop-shadow',
    summary:
      'Draw one or more outer shadows across all three packages (Android API 28+ in Lite), and inset shadows in React Native Full and NitroUI.',
  },
  {
    slug: 'border-radius',
    name: 'border-radius',
    group: 'Paint',
    aliases: 'rounded corners pill rounded-full elliptical corner-shape',
    summary:
      'Round corners with lengths or percentages in every package, or use elliptical radii and corner-shape in Full and NitroUI.',
  },
  {
    slug: 'transition',
    name: 'transition',
    group: 'Motion',
    aliases: 'animate animation duration easing timing-function spring reduced-motion',
    summary:
      'Interpolate visual and layout properties natively on state changes. Put the transition on the resting rule so it runs both ways.',
  },
  {
    slug: 'keyframes',
    name: '@keyframes',
    group: 'Motion',
    aliases: 'animation keyframes pulse spin infinite onAnimationEnd',
    summary:
      'Define multi-step animations driven natively on iOS and Android, with standard React animation events.',
  },
  {
    slug: 'var',
    name: 'var()',
    group: 'Values',
    aliases: 'custom properties variables tokens fallback --label',
    summary:
      'Inherit custom properties down the view tree, provide fallbacks, and read the same tokens in JavaScript with useCSSVariable.',
  },
  {
    slug: 'env-safe-area',
    name: 'env(safe-area-inset-*)',
    group: 'Values',
    aliases: 'safe area notch status bar insets safe-area-inset',
    summary:
      'Read system bar and display cutout insets directly in CSS, including inside calc() and max().',
  },
  {
    slug: 'light-dark',
    name: 'light-dark()',
    group: 'Values',
    aliases: 'dark mode color-scheme theme prefers-color-scheme',
    summary:
      'Pick a color per color scheme inline. Follows the element’s own color-scheme and overrides from setColorScheme.',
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
