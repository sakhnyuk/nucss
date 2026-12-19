import { Marked } from 'marked'
import { posix } from 'node:path'
const sources = import.meta.glob('../../docs/*.md', {
  eager: true,
  query: '?raw',
  import: 'default',
}) as Record<string, string>
export const guides = Object.entries(sources)
  .filter(([path]) => !path.endsWith('/README.md'))
  .map(([path, md]) => ({
    file: posix.basename(path),
    slug: posix.basename(path, '.md').toLowerCase(),
    title: md.split('\n')[0].replace(/^# /, '').replaceAll('`', ''),
    md,
  }))

// Keep GitHub-style anchors so links in the repository and the site agree.
export function render(md: string) {
  const ids = new Set<string>()
  const sections: string[][] = []
  const parser = new Marked({
    renderer: {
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
        const base = label
          .toLowerCase()
          .replace(/[^\p{L}\p{N}\s_-]/gu, '')
          .trim()
          .replace(/\s/g, '-')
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
  const html = parser.parse(md, { async: false })
  return { html, sections }
}
