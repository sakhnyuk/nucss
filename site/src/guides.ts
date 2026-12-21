import { Marked, Renderer } from 'marked'
import { highlight, type Focus } from './highlight'
import rn from '../../packages/rn/package.json'
import rnLite from '../../packages/rn-lite/package.json'
import tailwind from '../../packages/tailwind/package.json'
import nitro from '../../packages/nitro-ui/package.json'
import { groupFor, guideURL, legacyGuides } from './navigation'
import { posix } from 'node:path'
const sources = import.meta.glob('../../docs/*.md', {
  eager: true,
  query: '?raw',
  import: 'default',
}) as Record<string, string>
const pkgVersions = [rnLite, rn, nitro, tailwind]

function stampVersions(text: string) {
  if (!text.includes('@nucss/')) return text
  let out = text
  for (const pkg of pkgVersions) {
    out = out.replace(new RegExp(pkg.name + '@[^\\s`\'"]+', 'g'), pkg.name + '@' + pkg.version)
  }
  return out
}

function rnSearchAliases(raw: string) {
  const matches = raw.match(/@nucss\/rn-lite(?:\/[\w.-]+)?/g)
  if (!matches) return ''
  const unique = [...new Set(matches.map((m) => m.replace('@nucss/rn-lite', '@nucss/rn')))]
  return `<span data-for="search" aria-hidden="true"> ${unique.join(' ')}</span>`
}

function headingID(label: string) {
  return label
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, '')
    .trim()
    .replace(/\s/g, '-')
}

// In Markdown the include is a normal link. On the site, embed the linked H2.
function expand(md: string) {
  return md.replace(/^<!-- include -->\n\[.+?\]\(([\w-]+\.md)#([\w-]+)\)$/gm, (_, file, id) => {
    const source = sources['../../docs/' + file]
    const section = source
      ?.split(/(?=^## )/m)
      .find((part) => part.startsWith('## ') && headingID(part.split('\n')[0].slice(3)) === id)
    if (!section) throw Error('Missing shared section ' + file + '#' + id)
    return section.trim()
  })
}

export const guides = Object.entries(sources)
  .filter(([path]) => !path.endsWith('/README.md'))
  .map(([path, md]) => {
    const basename = posix.basename(path, '.md').toLowerCase()
    const slug = basename
      .replace(/^rn-(tailwind|hooks|styling|motion|setup-options|targets|web-and-tests)$/, 'react-native/$1')
      .replace(/^nitro-(tailwind|hooks|motion)$/, 'nitro-ui/$1')
    if (!groupFor(guideURL(slug)) && !legacyGuides.has(slug))
      throw Error('Guide missing from navigation: ' + slug)
    return {
      file: posix.basename(path),
      slug,
      title: md.split('\n')[0].replace(/^# /, '').replaceAll('`', ''),
      md: expand(md),
    }
  })

// Keep GitHub-style anchors so links in the repository and the site agree.
export function render(md: string) {
  const defaults = new Renderer()
  const rnImports = md.includes('<!-- rn-imports -->')
  const hostImports = md.includes('<!-- host-imports -->')
  const imports = (html: string) => {
    let out = html
    if (rnImports) out = out.replaceAll('@nucss/rn-lite', '<span data-rn-import>@nucss/rn-lite</span>')
    if (hostImports) out = out.replaceAll("'react-native'", "'<span data-host-import>react-native</span>'")
    return out
  }
  const ids = new Set<string>()
  const sections: string[][] = []
  let literal = false
  const parser = new Marked({
    renderer: {
      html(token) {
        if (token.raw.includes('<!-- literal-imports -->')) {
          literal = true
          return ''
        }
        if (token.raw.includes('<!-- /literal-imports -->')) {
          literal = false
          return ''
        }
        return defaults.html(token)
      },
      code(token) {
        if (!token.lang) return defaults.code(token)
        let text = token.text
        if (token.lang === 'sh') text = stampVersions(text)
        const lang = token.lang.match(/^\w+/)?.[0] ?? ''
        const focus = token.lang.match(/\{(\d+)(?:-(\d+))?\}/)
        const lines: Focus | undefined = focus ? [Number(focus[1]), Number(focus[2] ?? focus[1])] : undefined
        const rewrite = !literal
        const highlighted = highlight(text, lang, lines)
        const code = rewrite ? imports(highlighted) : highlighted
        const aliases = rnImports && rewrite ? rnSearchAliases(text) : ''
        return `<div class="block"><div class="codehead" data-pagefind-ignore>${lang}<button data-copy aria-live="polite">Copy</button></div>${code}</div>${aliases}`
      },
      codespan(token) {
        const stamped = stampVersions(token.text)
        const rawHtml = defaults.codespan(stamped === token.text ? token : { ...token, text: stamped })
        const rewrite = !literal
        const html = rewrite ? imports(rawHtml) : rawHtml
        return html + (rnImports && rewrite ? rnSearchAliases(stamped) : '')
      },
      // Keep the column heading beside its value when the row stacks on a narrow screen.
      table({ header, rows }) {
        const labels = header.map((cell) => this.parser.parseInline(cell.tokens))
        const headings = labels.map((label) => `<th scope="col">${label}</th>`).join('')
        const body = rows.map((row) => {
          const cells = row.map((cell, i) => {
            const label = labels[i]
              ? `<span class="column" aria-hidden="true" data-pagefind-ignore>${labels[i]}</span>`
              : ''
            return `<td>${label}${this.parser.parseInline(cell.tokens)}</td>`
          })
          return `<tr>${cells.join('')}</tr>`
        })
        return `<table><thead><tr>${headings}</tr></thead><tbody>${body.join('')}</tbody></table>`
      },
      heading({ tokens, depth, text }) {
        const label = text.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1').replaceAll('`', '')
        const base = headingID(label)
        let id = base
        for (let i = 1; ids.has(id); i++) id = base + '-' + i
        ids.add(id)
        if (depth === 2) sections.push([id, label])
        return `<h${depth} id="${id}">${this.parser.parseInline(tokens)}</h${depth}>`
      },
    },
    walkTokens(token) {
      if (!['link', 'image'].includes(token.type) || !('href' in token) || /^(?:#|\/|\w+:)/.test(token.href))
        return
      const [path, hash] = token.href.split('#')
      if (path === '../README.md' && hash === 'one-boarding-pass-two-apps') {
        token.href = '/showcase/#pass'
        return
      }
      if (path === '../README.md' && hash === 'a-gate-change') {
        token.href = '/reference/has/#example'
        return
      }
      const file = posix.normalize('docs/' + path)
      const guide = guides.find((g) => file === 'docs/' + g.file)
      const target = guide
        ? '/guides/' + guide.slug + '/'
        : file === 'docs/README.md' && !hash
          ? '/guides/'
          : 'https://github.com/sakhnyuk/nucss/blob/main/' + file
      token.href = target + (hash ? '#' + hash : '')
    },
  })
  const html = parser.parse(
    md
      .replace(/<!-- rn-imports -->[\s\S]*?<!-- \/rn-imports -->/g, '')
      .replace(/<!-- host-imports -->[\s\S]*?<!-- \/host-imports -->/g, ''),
    { async: false },
  )
  return { html, sections }
}
