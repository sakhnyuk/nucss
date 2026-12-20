import { createHighlighter, type DecorationItem } from 'shiki'

// Only the build loads the grammars. CSS variables keep one copy of each example
// in the page, even when the reader switches between light and dark.
function rule(color: string, ...scope: string[]) {
  return { scope, settings: { foreground: `var(--syntax-${color})` } }
}

const highlighter = await createHighlighter({
  langs: ['css', 'tsx', 'ts', 'js', 'json', 'sh'],
  themes: [
    {
      name: 'cascade',
      type: 'light',
      colors: { 'editor.foreground': 'var(--ink)', 'editor.background': 'var(--slab)' },
      tokenColors: [
        rule('comment', 'comment'),
        rule(
          'tag',
          'entity.name.tag',
          'support.class.component',
          'entity.other.attribute-name.class.css',
          'entity.other.attribute-name.id.css',
          'entity.other.attribute-name.pseudo-class.css',
          'entity.other.attribute-name.pseudo-element.css',
          'keyword.control.at-rule',
          'entity.name.command',
        ),
        rule(
          'key',
          'support.type.property-name',
          'entity.other.attribute-name.tsx',
          'entity.name.function',
          'support.function',
          'variable.css',
          'variable.other.property',
          'constant.other.option',
        ),
        rule(
          'value',
          'string',
          'constant.numeric',
          'constant.other.color',
          'support.constant',
          'variable.argument.css',
          'keyword.other.unit',
        ),
        rule(
          'keyword',
          'storage',
          'keyword.control',
          'constant.language',
          'entity.name.type',
          'support.type.primitive',
        ),
        rule('expression', 'variable.other.readwrite', 'variable.other.constant', 'variable.parameter'),
      ],
    },
  ],
})

// Restrict the extra color to variant prefixes in quoted JSX class names.
// Match stacked variants together and leave arbitrary values such as URLs intact.
function variants(code: string) {
  const ranges: DecorationItem[] = []
  for (const attr of code.matchAll(/\bclassName\s*=\s*(["'])(.*?)\1/gs)) {
    const offset = attr.index + attr[0].length - attr[2].length - 1
    for (const prefix of attr[2].matchAll(/(?<!\S)(?:@?[\w-]+:)+(?=\S)/g)) {
      const start = offset + prefix.index
      ranges.push({ start, end: start + prefix[0].length, properties: { class: 'variant' } })
    }
  }
  return ranges
}

export type Focus = [first: number, last?: number]

export function highlight(code: string, language: string, focus?: Focus) {
  const lang = highlighter.getLoadedLanguages().includes(language) ? language : 'text'
  const [first, last = first] = focus ?? [0]
  if (focus && (first < 1 || first > last || last > code.split('\n').length)) {
    throw new Error(`Invalid focus lines ${first}-${last} in ${language} example`)
  }
  return highlighter.codeToHtml(code, {
    lang,
    theme: 'cascade',
    decorations: lang === 'tsx' ? variants(code) : [],
    transformers: [
      {
        pre(node) {
          delete node.properties.tabindex
          delete node.properties.style
          if (focus) this.addClassToHast(node, 'with-focus')
        },
        line(node, line) {
          if (focus && line >= first && line <= last) this.addClassToHast(node, 'focused')
        },
      },
    ],
  })
}
