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
      topic(
        'The CSS cascade',
        'cascade',
        'layers @layer inheritance specificity !important className order inline style',
      ),
      topic(
        'How NuCSS works',
        'how-it-works',
        'architecture internals compiler native engine fabric metro taffy yoga layout paint',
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
      topic('Profile overview', 'rn-full', 'Fabric compatibility layout defaults', 'rn-lite'),
      topic('Installation', 'rn-full#setup', 'Bare Expo Metro TypeScript', 'rn-lite#setup'),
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

function storedProfile(): Profile | null {
  try {
    const value = localStorage.getItem('nucss-package')
    return value === 'full' || value === 'lite' || value === 'nitro' ? value : null
  } catch {
    return null
  }
}

export function linkContext(href: string, selection: Profile, lastRN: Profile) {
  const url = new URL(href, location.href)
  const group = groupFor(url.pathname)
  const target = profileFor(url.pathname, selection, lastRN)
  const saved = storedProfile()
  if (
    target !== 'full' ||
    target !== document.documentElement.dataset.profile ||
    new URLSearchParams(location.search).has('package') ||
    (saved !== null && saved !== target)
  ) {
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

// A framework change follows the same task. Only carry fragments known on both pages.
const paired: [string, string, string[]][] = [
  [
    'react-native/tailwind',
    'nitro-ui/tailwind',
    [
      'install',
      'import-your-stylesheet',
      'platform-variants',
      'screen-size-and-control-states',
      'hairline-borders',
      'safe-area-utilities',
      'platform-colors-in-the-theme',
      'warnings-and-errors',
      'limits',
    ],
  ],
  ['react-native/hooks', 'nitro-ui/hooks', []],
  ['react-native/styling', 'components', []],
  ['react-native/targets', 'third-party-views', []],
  ['react-native/motion', 'nitro-ui/motion', ['events', 'limits']],
]

export function destination(current: URL, selection: Profile) {
  const path = current.pathname
  const hash = current.hash.slice(1)
  const group = groupFor(path)
  if (!group || group.audience === 'shared') return current
  const toNitro = selection === 'nitro'
  const profilePage = /^\/guides\/rn-(full|lite)\/$/.test(path)
  if (profilePage && !toNitro) {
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
    )
      next.hash = hash
    else if (hash.startsWith('supported-'))
      next.hash =
        selection === 'full'
          ? 'supported-css-targetprofilernfull'
          : 'supported-and-dropped-css-targetprofilernlite'
    return next
  }
  if ((group.audience === 'nitro') === toNitro) return current
  if (path === guideURL('react-native/styling') && hash === 'fonts-and-images')
    return new URL(guideURL('fonts-and-images'), current)
  if (path === guideURL('fonts-and-images'))
    return new URL(guideURL('react-native/styling#fonts-and-images'), current)
  if (profilePage && hash === 'troubleshooting') return new URL(guideURL('troubleshooting'), current)
  if (path === guideURL('troubleshooting'))
    return new URL(guideURL('rn-' + selection + '#troubleshooting'), current)
  if (profilePage && hash === 'setup') return new URL(guideURL('getting-started'), current)
  if (path === guideURL('getting-started')) return new URL(guideURL('rn-' + selection + '#setup'), current)
  for (const [rn, nitro, anchors] of paired) {
    if (guideURL(toNitro ? rn : nitro).split('#')[0] !== path) continue
    const next = new URL(guideURL(toNitro ? nitro : rn), current)
    if (anchors.includes(hash)) next.hash = hash
    return next
  }
  return new URL('/guides/#' + (toNitro ? 'nitro-ui' : 'react-native'), current)
}
