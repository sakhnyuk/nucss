import type { Profile } from './catalog'

export type Audience = 'shared' | 'rn' | 'nitro'
export interface Topic {
  title: string
  slug: string
  lite?: string
  keywords: string
}
function topic(title: string, slug: string, keywords = '', lite?: string): Topic {
  return { title, slug, keywords, lite }
}

export const groups = [
  {
    title: 'Learn CSS',
    id: 'learn-css',
    audience: 'shared',
    topics: [
      topic(
        'What CSS brings to native apps',
        'css-for-native-apps',
        'inherit font typography color View Text',
      ),
      topic('How NuCSS works', 'how-it-works', 'how it works architecture internals compiler native engine layout paint'),
      topic(
        'The CSS cascade',
        'cascade',
        'layers @layer inheritance specificity !important className order inline style',
      ),
      topic('CSS variables and themes', 'js-values', 'platform colors'),
      topic('Transitions and animations', 'motion', 'keyframes reduced motion'),
      topic('iOS and Android', 'platforms', 'platform differences clip-path mix-blend-mode'),
    ],
  },
  {
    title: 'React Native',
    id: 'react-native',
    audience: 'rn',
    topics: [
      topic('Overview', 'react-native/overview', 'React Native Fabric compatibility'),
      topic('How it works', 'react-native/how-it-works', 'architecture Fabric commit hook JSX Yoga Taffy'),
      topic('Installation', 'rn-full#setup', 'Bare Expo Metro TypeScript', 'rn-lite#setup'),
      topic('Full vs Lite', 'react-native/overview#full-vs-lite', 'profiles compare packages'),
      topic('Styling components', 'react-native/styling', 'className JSX hot reload foreign CSS'),
      topic('Inheritance and selectors', 'react-native/styling#inheritance-and-selectors', 'View Text'),
      topic('Interactive states', 'react-native/styling#interactive-states', 'checked invalid focus active'),
      topic(
        'Targets and composite props',
        'react-native/targets',
        'registerCssTarget contentContainerClassName imageClassName Modal TouchableOpacity',
      ),
      topic('Tailwind CSS', 'react-native/tailwind', 'Metro utilities'),
      topic('Hooks and theming', 'react-native/hooks', 'CSSScope documentElement navigation'),
      topic(
        'Layout and painting',
        'rn-full#supported-css-targetprofilernfull',
        'supported css limits',
        'rn-lite#supported-and-dropped-css-targetprofilernlite',
      ),
      topic('Fonts and images', 'react-native/styling#fonts-and-images', 'TTF OTF @font-face'),
      topic('Motion', 'react-native/motion', 'animations'),
      topic(
        'Metro and Expo options',
        'react-native/setup-options',
        'withNucss jsxInclude Expo config plugin iOS 27 scene',
      ),
      topic('Web, Expo Web and Jest', 'react-native/web-and-tests', 'Vite SSR Jest react-native-web'),
      topic('Troubleshooting', 'rn-full#troubleshooting', 'warnings errors', 'rn-lite#troubleshooting'),
      topic(
        'Switching from Lite to Full',
        'react-native/setup-options#switching-from-lite-to-full',
        'migration upgrade updating lite',
      ),
    ],
  },
  {
    title: 'NitroUI',
    id: 'nitro-ui',
    audience: 'nitro',
    topics: [
      topic('Overview', 'nitro-ui/overview', 'NitroUI components'),
      topic('How it works', 'nitro-ui/how-it-works', 'architecture layout provider Taffy layoutEngine'),
      topic('Installation', 'getting-started', 'setup new app'),
      topic('Components', 'components'),
      topic('Third-party views', 'third-party-views'),
      topic('Loading CSS', 'css-loading', 'bundler hot reload'),
      topic('Tailwind CSS', 'nitro-ui/tailwind', 'bundler utilities'),
      topic('Hooks and theming', 'nitro-ui/hooks', 'CSSScope documentElement'),
      topic('Layout', 'layout'),
      topic('Selectors and states', 'selectors', 'attributes'),
      topic('Fonts and images', 'fonts-and-images'),
      topic('Scrolling', 'scroll'),
      topic('Stacking and presses', 'stacking', 'z-index truncation'),
      topic('Nested text', 'text'),
      topic('Motion', 'nitro-ui/motion', 'animations events'),
      topic('Troubleshooting', 'troubleshooting', 'warnings errors'),
      topic('Migration', 'migrating-nitro-ui'),
      topic('Coming from React Native', 'from-react-native'),
    ],
  },
  {
    title: 'Reports',
    id: 'reports',
    audience: 'shared',
    topics: [
      topic('Compiler results', 'css-support', 'CSS support'),
      topic('Tailwind parity', 'tailwind-parity', 'Chrome'),
    ],
  },
] satisfies { title: string; id: string; audience: Audience; topics: Topic[] }[]

export const legacyGuides = new Set(['tailwind'])

export function guideURL(slug: string) {
  const [page, hash] = slug.split('#')
  return '/guides/' + page + '/' + (hash ? '#' + hash : '')
}

export function topicURL(item: Topic, profile: Profile) {
  return guideURL(profile === 'lite' && item.lite ? item.lite : item.slug)
}

const byPath = new Map<string, (typeof groups)[number]>()
for (const group of groups) {
  for (const item of group.topics) {
    for (const slug of [item.slug, item.lite]) {
      if (slug) byPath.set(guideURL(slug.split('#')[0]), group)
    }
  }
}

export function groupFor(path: string) {
  return byPath.get(path)
}

export function profileFor(path: string, selection: Profile, lastRN: Profile): Profile {
  if (path === '/guides/rn-lite/') return 'lite'
  if (path === '/guides/rn-full/') return 'full'
  const audience = groupFor(path)?.audience
  if (audience === 'nitro') return 'nitro'
  if (audience === 'rn' && selection === 'nitro') return lastRN
  return selection
}

export function usesProfile(path: string) {
  return (
    groupFor(path)?.audience === 'rn' &&
    !['overview', 'how-it-works', 'motion'].some((slug) => path === guideURL('react-native/' + slug))
  )
}

export function linkContext(href: string, selection: Profile, lastRN: Profile) {
  const url = new URL(href, location.href)
  const group = groupFor(url.pathname)
  const target = profileFor(url.pathname, selection, lastRN)
  const packagePage = url.pathname === '/start/' || url.pathname.startsWith('/reference/')
  if (usesProfile(url.pathname) || packagePage) {
    // Carry explicit choices, including Full when it overrides a saved Lite preference.
    if (
      target !== 'full' ||
      new URLSearchParams(location.search).has('package') ||
      location.pathname === '/guides/rn-full/' ||
      target !== document.documentElement.dataset.profile ||
      (packagePage && document.documentElement.dataset.audience === 'rn')
    )
      url.searchParams.set('package', target)
  }
  return { href: url.pathname + url.search + url.hash, target, group }
}

export const quickLinks = [
  topic(
    'Why a style can look different',
    'how-it-works#why-a-style-can-look-different',
    'troubleshooting differences quirks caveats hidden md:flex',
  ),
  topic(
    'Hooks and CSS variables',
    'js-values#hooks-and-packages',
    'useCSSVariable useColorScheme CSSScope getCSSVariable setColorScheme theme',
  ),
  ...['react-native', 'nitro-ui'].flatMap((host) => [
    topic(
      'Tailwind platform variants',
      host + '/tailwind#platform-variants',
      'ios: android: native: dark: ios:pt-4 android:pt-2 @nucss/tailwind' +
        (host === 'react-native' ? ' web:' : ''),
    ),
    topic(
      'Tailwind hairline borders',
      host + '/tailwind#hairline-borders',
      'border-hairline border-b-hairline density separator',
    ),
    topic(
      'Tailwind safe-area utilities',
      host + '/tailwind#safe-area-utilities',
      'pt-safe pb-safe safe-area-inset offset',
    ),
  ]),
]

// Only the two package manuals have separate URLs for the same React Native topic.
export function destination(current: URL, selection: Profile) {
  if (selection === 'nitro' || !/^\/guides\/rn-(full|lite)\/$/.test(current.pathname)) return current
  const hash = current.hash.slice(1)
  const next = new URL(guideURL('rn-' + selection), current)
  if (
    [
      'architecture',
      'setup',
      'compatibility',
      'bare-react-native',
      'typescript-and-a-first-stylesheet',
      'expo-development-builds',
      'troubleshooting',
    ].includes(hash)
  ) {
    next.hash = hash
  } else if (hash.startsWith('supported-')) {
    next.hash =
      selection === 'full'
        ? 'supported-css-targetprofilernfull'
        : 'supported-and-dropped-css-targetprofilernlite'
  }
  return next
}
