import { describe, expect, test } from 'bun:test'
import { evaluatePlatformQueryList, resolvePlatformMediaForWeb } from '../metro/webPlatform.js'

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
})
