export interface ShowcaseScreen {
  slug: string
  title: string
  href: string
  summary: string
  tags: string[]
  rnPath: string
  nitroPath?: string
  componentFile: string
  cssFile: string
}

export const githubRoot = 'https://github.com/sakhnyuk/nucss/blob/main/'

export const showcaseScreens: ShowcaseScreen[] = [
  {
    slug: 'radio',
    title: 'FM radio',
    href: '/showcase/',
    summary: 'Switch stations to recolor the case and spinning vinyl label with :has() and @font-face.',
    tags: [':has()', '@font-face', '@keyframes', 'Tailwind Grid'],
    rnPath: 'apps/rn-showcase/src/screens/blocks/radio/',
    componentFile: 'Radio.tsx',
    cssFile: 'radio.css',
  },
  {
    slug: 'boarding-pass',
    title: 'Boarding pass',
    href: '/showcase/boarding-pass/',
    summary: 'Radial mask notches, repeating-gradient barcode, named grid areas, and a 3-card stack.',
    tags: ['mask-composite', 'grid-template-areas', 'repeating-linear-gradient()', '@keyframes'],
    rnPath: 'apps/rn-showcase/src/screens/blocks/boarding-pass/',
    nitroPath: 'showcase/src/blocks/boarding-pass/',
    componentFile: 'BoardingPass.tsx',
    cssFile: 'boarding-pass.css',
  },
  {
    slug: 'weather',
    title: 'Weather',
    href: '/showcase/weather/',
    summary: 'Crossfading oklch skies, day and night themes, masked rain, 10-day bars, and conic dials.',
    tags: ['in oklch', 'light-dark()', 'mask-composite', 'repeating-conic-gradient()'],
    rnPath: 'apps/rn-showcase/src/screens/blocks/weather/',
    nitroPath: 'showcase/src/blocks/weather/',
    componentFile: 'Weather.tsx',
    cssFile: 'weather.css',
  },
  {
    slug: 'chat',
    title: 'Chat',
    href: '/showcase/chat/',
    summary: 'Grouped bubble corners, :has() reactions and polls, @starting-style entry, and typing dots.',
    tags: [':has()', ':first-child / :last-child', '@starting-style', '@keyframes'],
    rnPath: 'apps/rn-showcase/src/screens/blocks/chat/',
    nitroPath: 'showcase/src/blocks/chat/',
    componentFile: 'Chat.tsx',
    cssFile: 'chat.css',
  },
  {
    slug: 'wallet',
    title: 'Wallet',
    href: '/showcase/wallet/',
    summary: 'Pure-CSS titanium, weave, aurora, and guilloche cards, calc() stack overlap, and 3D press.',
    tags: ['repeating-conic-gradient()', 'background-blend-mode', 'calc()', 'perspective()'],
    rnPath: 'apps/rn-showcase/src/screens/blocks/wallet/',
    nitroPath: 'showcase/src/blocks/wallet/',
    componentFile: 'Wallet.tsx',
    cssFile: 'wallet.css',
  },
  {
    slug: 'day',
    title: 'Day planner',
    href: '/showcase/day/',
    summary: 'Overlapping timeline columns, @container narrow/short rules, color-mix() tints, and hatching.',
    tags: ['@container', 'color-mix()', 'repeating-linear-gradient()', 'light-dark()'],
    rnPath: 'apps/rn-showcase/src/screens/blocks/day/',
    nitroPath: 'showcase/src/blocks/day/',
    componentFile: 'Day.tsx',
    cssFile: 'day.css',
  },
  {
    slug: 'training',
    title: 'Training',
    href: '/showcase/training/',
    summary: 'Conic arcs masked into rings with round caps, @starting-style sweep, zones, and stats grid.',
    tags: ['conic-gradient()', 'mask-image', '@starting-style', 'display: grid'],
    rnPath: 'apps/rn-showcase/src/screens/blocks/training/',
    nitroPath: 'showcase/src/blocks/training/',
    componentFile: 'Training.tsx',
    cssFile: 'training.css',
  },
]

export function getShowcaseScreen(slug: string): ShowcaseScreen {
  const screen = showcaseScreens.find((item) => item.slug === slug)
  if (!screen) throw new Error(`Unknown showcase screen: ${slug}`)
  return screen
}

export function adjacentScreens(slug: string) {
  const index = showcaseScreens.findIndex((item) => item.slug === slug)
  return {
    prev: index > 0 ? showcaseScreens[index - 1] : undefined,
    next: index >= 0 && index < showcaseScreens.length - 1 ? showcaseScreens[index + 1] : undefined,
  }
}

export function excerpt(css: string, pattern: RegExp, label?: string): string {
  const match = css.match(pattern)
  if (!match) throw new Error(`Missing CSS excerpt${label ? ` (${label})` : ''} for ${pattern}`)
  return match[0].trim()
}
