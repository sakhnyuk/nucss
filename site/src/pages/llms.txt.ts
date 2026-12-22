import type { APIRoute } from 'astro'
import { mainNav, packages, topics } from '../catalog'
import { groups, guideURL } from '../navigation'
import { showcaseScreens } from '../showcase'
import rn from '../../../packages/rn/package.json'
import lite from '../../../packages/rn-lite/package.json'
import nitro from '../../../packages/nitro-ui/package.json'
import tailwind from '../../../packages/tailwind/package.json'

export const GET: APIRoute = ({ site }) => {
  const abs = (path: string) => new URL(path, site).href

  const lines: string[] = [
    '# NuCSS',
    '',
    '> Native Universal CSS — write CSS and Tailwind CSS 4 for React Native Fabric (Full & Lite) and NitroUI on iOS and Android. Stylesheets compile to binary at build time via WebAssembly (no Rust toolchain required); prebuilt native libraries evaluate selectors, cascade, layout, painting, and motion at runtime.',
    '',
    '## Packages and profiles',
    '',
    `Choose one runtime package per app. All three ship the build-time compiler and work with \`${tailwind.name}@${tailwind.version}\` (Tailwind CSS 4):`,
    '',
    `- **${packages.full} (\`${rn.name}@${rn.version}\`)**: Stock React Native Fabric (${rn.peerDependencies['react-native']}), iOS 16.0+, Android API 24+. Adds Taffy CSS Grid, Block layout, \`@container\` queries, native painting (gradients, masks, inset/multi-layer shadows, iOS \`clip-path\`), and motion alongside Yoga passthrough. Setup: ${abs('/start/?package=full#react-native')}`,
    `- **${packages.lite} (\`${lite.name}@${lite.version}\`)**: Stock React Native Fabric (${lite.peerDependencies['react-native']}), iOS 15.1+, Android API 24+. Uses Yoga layout and stock React Native views; keeps selectors (\`:has()\`, \`:nth-child()\`), cascade, variables, themes, motion, and Yoga-compatible Tailwind utilities. Setup: ${abs('/start/?package=lite#react-native')}`,
    `- **${packages.nitro} (\`${nitro.name}@${nitro.version}\`)**: NitroUI (${nitro.peerDependencies['nitro-ui-renderer']}), iOS 16.0+, Android API 26+. CSS components, Taffy layout provider (\`@nucss/nitro-ui/layout\`), native painters, and bundler plugin. Setup: ${abs('/start/?package=nitro#nitro')}`,
    `- **Tailwind CSS 4 (\`${tailwind.name}@${tailwind.version}\`)**: Shared across React Native Full, React Native Lite, and NitroUI. Supports \`ios:\`, \`android:\`, \`dark:\`, \`pt-safe\`, and \`border-hairline\`.`,
    '',
    '## Start and overview',
    '',
    ...mainNav.map((item) => `- [${item.title}](${abs(item.href)})`),
    '',
    '## Guides',
  ]

  for (const group of groups) {
    lines.push('', `### ${group.title}`, '')
    for (const item of group.topics) {
      const primaryUrl = abs(guideURL(item.slug))
      if (item.lite) {
        const liteUrl = abs(guideURL(item.lite))
        lines.push(`- ${item.title}: [Full](${primaryUrl}) · [Lite](${liteUrl})`)
      } else {
        lines.push(`- [${item.title}](${primaryUrl})`)
      }
    }
  }

  lines.push('', '## Showcase', '')
  for (const screen of showcaseScreens) {
    lines.push(`- [${screen.title}](${abs(screen.href)}): ${screen.summary}`)
  }

  lines.push('', '## CSS Reference')
  const topicGroups = [...new Set(topics.map((t) => t.group))]
  for (const topicGroup of topicGroups) {
    lines.push('', `### ${topicGroup}`, '')
    for (const topic of topics.filter((t) => t.group === topicGroup)) {
      lines.push(`- [\`${topic.name}\`](${abs(`/reference/${topic.slug}/`)}): ${topic.summary}`)
    }
  }

  lines.push('')
  return new Response(lines.join('\n'), {
    headers: { 'Content-Type': 'text/plain; charset=utf-8' },
  })
}
