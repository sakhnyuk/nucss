import { describe, expect, test } from 'bun:test'
import { evaluatePlatformQueryList, resolvePlatformMediaForWeb } from '@nucss/rn-shared/metro/webPlatform'

describe('the platform media feature on web', () => {
  test('a query list holds, never holds, or is left to the browser', () => {
    expect(evaluatePlatformQueryList('(platform: web)')).toBe(true)
    expect(evaluatePlatformQueryList('(platform: ios)')).toBe(false)
    expect(evaluatePlatformQueryList('(platform: ios), (platform: android)')).toBe(false)
    expect(evaluatePlatformQueryList('(platform: ios), (platform: web)')).toBe(true)
    expect(evaluatePlatformQueryList('(platform: web) and (width >= 48rem)')).toBe('(width >= 48rem)')
    expect(evaluatePlatformQueryList('(platform: ios) and (width >= 48rem), (hover: hover)')).toBe('(hover: hover)')
    expect(evaluatePlatformQueryList('(width >= 48rem)')).toBeNull()
  })

  test('Tailwind output for web:, native:, ios: and a responsive native: class', () => {
    const css = [
      '.web\\:hidden { @media (platform: web) { display: none; } }',
      '.native\\:flex { @media (platform: ios), (platform: android) { display: flex; } }',
      '.ios\\:pt-4 { @media (platform: ios) { padding-top: 1rem; } }',
      '.native\\:md\\:flex { @media (platform: ios), (platform: android) { @media (width >= 48rem) { display: flex; } } }',
      '.md\\:block { @media (width >= 48rem) { display: block; } }',
      '.a::after { content: "@media (platform: ios) {"; }',
    ].join('\n')
    expect(resolvePlatformMediaForWeb(css)).toBe(
      [
        '.web\\:hidden {  display: none;  }',
        '.native\\:flex {  }',
        '.ios\\:pt-4 {  }',
        '.native\\:md\\:flex {  }',
        '.md\\:block { @media (width >= 48rem) { display: block; } }',
        '.a::after { content: "@media (platform: ios) {"; }',
      ].join('\n'),
    )
  })

  test('a platform query inside another media rule, and one combined with other features', () => {
    const css =
      '@media (width >= 40rem) { @media (platform: web) { .a { color: red; } } }\n' +
      '@media (platform: web) and (hover: hover) { .b:hover { color: blue; } }'
    expect(resolvePlatformMediaForWeb(css)).toBe(
      '@media (width >= 40rem) {  .a { color: red; }  }\n@media (hover: hover) { .b:hover { color: blue; } }',
    )
  })

  test('CSS without the feature is returned as it is', () => {
    const css = '@media (prefers-color-scheme: dark) { .a { color: white; } }'
    expect(resolvePlatformMediaForWeb(css)).toBe(css)
  })

  test('full Media Queries 4 boolean conditions, media types, and nested parens', () => {
    expect(evaluatePlatformQueryList('not (platform: ios)')).toBe(true)
    expect(evaluatePlatformQueryList('not (platform: web)')).toBe(false)
    expect(evaluatePlatformQueryList('(not (platform: ios))')).toBe(true)
    expect(evaluatePlatformQueryList('(not (platform: web))')).toBe(false)
    expect(evaluatePlatformQueryList('screen and (platform: web)')).toBe('screen')
    expect(evaluatePlatformQueryList('screen and (platform: ios)')).toBe(false)
    expect(evaluatePlatformQueryList('only screen and (platform: web)')).toBe('only screen')
    expect(evaluatePlatformQueryList('not screen and (platform: web)')).toBe('not screen')
    expect(evaluatePlatformQueryList('not screen and (platform: ios)')).toBe(true)
    expect(evaluatePlatformQueryList('(min-width: 600px) and (platform: web)')).toBe('(min-width: 600px)')
    expect(evaluatePlatformQueryList('(platform: web) and (min-width: 600px)')).toBe('(min-width: 600px)')
    expect(evaluatePlatformQueryList('(min-width: 600px) and (platform: ios)')).toBe(false)
    expect(evaluatePlatformQueryList('(platform: web) or (hover: hover)')).toBe(true)
    expect(evaluatePlatformQueryList('(platform: ios) or (hover: hover)')).toBe('(hover: hover)')
    expect(evaluatePlatformQueryList('((platform: web) and (min-width: 600px))')).toBe('(min-width: 600px)')
    expect(evaluatePlatformQueryList('not ((platform: web) and (min-width: 600px))')).toBe('not (min-width: 600px)')
    expect(
      evaluatePlatformQueryList('((platform: ios) or (hover: hover) or (pointer: fine)) and (min-width: 600px)'),
    ).toBe('((hover: hover) or (pointer: fine)) and (min-width: 600px)')
    expect(evaluatePlatformQueryList('screen and (platform: web) and (min-width: 600px)')).toBe(
      'screen and (min-width: 600px)',
    )
    expect(evaluatePlatformQueryList('(custom-platform: web)')).toBeNull()
    expect(evaluatePlatformQueryList('/* (platform: ios) */ (min-width: 600px)')).toBeNull()
  })

  test('skips @media inside comments and strings, and survives unclosed blocks', () => {
    const css = [
      '/* @media (platform: ios) { .in-comment { color: red; } } */',
      '.a::after { content: "@media (platform: ios) {}"; }',
      ".b::after { content: '@media (platform: web) { .str { color: blue; } }'; }",
      '.c::after { content: "quote \\" @media (platform: ios) {}"; }',
      '@media not (platform: ios) { .web-only { display: block; } }',
      '@media (min-width: 600px) and (platform: web) { .wide { padding: 8px; } }',
    ].join('\n')
    expect(resolvePlatformMediaForWeb(css)).toBe(
      [
        '/* @media (platform: ios) { .in-comment { color: red; } } */',
        '.a::after { content: "@media (platform: ios) {}"; }',
        ".b::after { content: '@media (platform: web) { .str { color: blue; } }'; }",
        '.c::after { content: "quote \\" @media (platform: ios) {}"; }',
        ' .web-only { display: block; } ',
        '@media (min-width: 600px) { .wide { padding: 8px; } }',
      ].join('\n'),
    )

    const withUnclosed =
      '@media (platform: ios) { .unclosed { color: red; }\n@media (platform: web) { .kept { color: green; } }'
    expect(resolvePlatformMediaForWeb(withUnclosed)).toBe(
      '@media (platform: ios) { .unclosed { color: red; }\n .kept { color: green; } ',
    )
  })
})
