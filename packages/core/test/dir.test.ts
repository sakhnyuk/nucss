import { describe, expect, test } from 'bun:test'
import { createElement, type ReactNode } from 'react'
import { fakeNative, type FakeNative } from './native'

const { createNitroRenderer } = await import('../node_modules/nitro-ui-renderer/src/NitroRendererHostConfig.ts')
const { RootLayoutContext } = await import('../node_modules/nitro-ui-renderer/src/contexts/RootLayoutContext.ts')
const { Application } = await import('../node_modules/nitro-ui-renderer/src/hybrids.ts')
const { Flag, isAttribute } = await import('../src/attributes')
const { firstStrongRtl, textDirAutoRtl } = await import('../src/dir')
const { documentElement } = await import('../src/document')
const { engine } = await import('../src/engine')
const { Text } = await import('../src/components')
const { TextInput } = await import('../src/TextInput')
const { accessibility } = await import('../src/accessibility')

const engineMock = engine as unknown as FakeNative

function mount() {
  const root = fakeNative()
  const renderer = createNitroRenderer(root as never)
  const container = renderer.reconciler.createContainer(
    { rootView: root }, 1, null, false, false, 'dir-', console.error, console.error, console.error, () => {}, null,
  )
  return {
    render(el: ReactNode) {
      renderer.flushSync(() =>
        renderer.reconciler.updateContainer(createElement(RootLayoutContext.Provider, { value: () => {} }, el), container),
      )
    },
  }
}

describe('firstStrongRtl (UAX #9 P2/P3)', () => {
  test('detects Hebrew, Arabic, Syriac, Thaana, Adlam and skips weak/neutral prefixes', () => {
    expect(firstStrongRtl('مرحبا')).toBe(true)
    expect(firstStrongRtl('שלום')).toBe(true)
    expect(firstStrongRtl('12345 — !!! 👋 مرحبا hello')).toBe(true)
    expect(firstStrongRtl('٠١٢٣٤٥ سلام')).toBe(true) // Arabic-Indic digits are weak (AN)
    expect(firstStrongRtl('\u05B0שלום')).toBe(true) // Hebrew combining mark skipped
    expect(firstStrongRtl('\u200F123')).toBe(true) // RLM
    expect(firstStrongRtl('\u061C123')).toBe(true) // ALM
    expect(firstStrongRtl('ܐܪܡܝܐ')).toBe(true) // Syriac
    expect(firstStrongRtl('ދިވެހި')).toBe(true) // Thaana
    expect(firstStrongRtl('𞤀𞤣𞤤𞤢𞤥')).toBe(true) // Adlam (supplementary plane)
  })

  test('detects LTR scripts and neutral-only strings as LTR (false)', () => {
    expect(firstStrongRtl('')).toBe(false)
    expect(firstStrongRtl('1234567890')).toBe(false)
    expect(firstStrongRtl('   --- !!! 👋🚀')).toBe(false)
    expect(firstStrongRtl('Hello مرحبا')).toBe(false)
    expect(firstStrongRtl('123 Привет مرحبا')).toBe(false)
    expect(firstStrongRtl('123 Ελληνικά שלום')).toBe(false)
    expect(firstStrongRtl('123 日本語 مرحبا')).toBe(false)
    expect(firstStrongRtl('123 한글 שלום')).toBe(false)
    expect(firstStrongRtl('\u200Eمرحبا')).toBe(false) // LRM
  })

  test('skips explicit isolate sequences (LRI/RLI/FSI..PDI) per UAX #9 P2', () => {
    expect(firstStrongRtl('\u2067مرحبا\u2069 Hello')).toBe(false)
    expect(firstStrongRtl('\u2066Hello\u2069 مرحبا')).toBe(true)
  })

  test('classifies regional indicators, Braille, letterlike, Roman numerals, U+08E2, NKo symbols, and math digits per UCD', () => {
    // Regional indicator flag emoji (1F1E6–1F1FF) are strong L.
    expect(firstStrongRtl('🇺🇸 مرحبا')).toBe(false)
    expect(firstStrongRtl('🇮🇱 שלום')).toBe(false)
    // Braille (2800–28FF), letterlike L (ℂ U+2102), Roman numerals (Ⅳ U+2163), CJK marks (々 U+3005, 〇 U+3007) are strong L.
    expect(firstStrongRtl('⠁⠃⠉ مرحبا')).toBe(false)
    expect(firstStrongRtl('\u2102 مرحبا')).toBe(false)
    expect(firstStrongRtl('\u2163 مرحبا')).toBe(false)
    expect(firstStrongRtl('\u3005 مرحبا')).toBe(false)
    expect(firstStrongRtl('\u3007 مرحبا')).toBe(false)
    // Trademark ™ (U+2122) is ON (neutral), NOT strong L.
    expect(firstStrongRtl('\u2122 مرحبا')).toBe(true)
    // U+08E2 (Arabic Disputed End of Ayah, AN) and NKo U+07F6–0x07F9 (ON) are NOT strong R.
    expect(firstStrongRtl('\u08e2 Hello')).toBe(false)
    expect(firstStrongRtl('\u07f6\u07f9 Hello')).toBe(false)
    // Mathematical bold digits (1D7CE–1D7FF) are EN (weak), NOT strong L.
    expect(firstStrongRtl('𝟎𝟏𝟐 مرحبا')).toBe(true)
    // Hanifi Rohingya digits (10D30–10D39, AN) and Rumi numerals (10E60–10E7E, AN) are NOT strong R.
    expect(firstStrongRtl('\u{10D30} Hello')).toBe(false)
    expect(firstStrongRtl('\u{10E60} Hello')).toBe(false)
  })
})

describe('textDirAutoRtl', () => {
  test('walks nested children and skips descendants with explicit dir', () => {
    expect(textDirAutoRtl(['123 ', createElement('span', null, 'مرحبا')])).toBe(true)
    expect(textDirAutoRtl(['123 ', createElement('span', { dir: 'rtl' }, 'مرحبا'), ' Hello'])).toBe(false)
    expect(textDirAutoRtl(['123 ', createElement('span', { dir: 'ltr' }, 'Hello'), ' مرحبا'])).toBe(true)
    expect(textDirAutoRtl(undefined, 'שלום')).toBe(true)
    expect(textDirAutoRtl(undefined, 'Hello')).toBe(false)
  })
})

describe('dir attribute and documentElement.dir', () => {
  test('isAttribute accepts dir and documentElement.dir reflects HTML DOM semantics', () => {
    expect(isAttribute('dir')).toBe(true)
    documentElement.removeAttribute('dir')
    expect(documentElement.dir).toBe('')
    expect(documentElement.getAttribute('dir')).toBeNull()

    engineMock.calls.length = 0
    documentElement.dir = 'RTL'
    expect(documentElement.dir).toBe('rtl')
    expect(documentElement.getAttribute('dir')).toBe('RTL')
    expect(engineMock.calls.some((c) => c[0] === 'setAttribute' && c[2] === 'dir' && c[3] === 'RTL')).toBe(true)

    documentElement.dir = 'invalid'
    expect(documentElement.dir).toBe('')
    expect(documentElement.getAttribute('dir')).toBe('invalid')

    documentElement.dir = 'auto'
    expect(documentElement.dir).toBe('auto')

    documentElement.dir = ''
    expect(documentElement.dir).toBe('')
    expect(documentElement.getAttribute('dir')).toBe('')
    expect(documentElement.hasAttribute('dir')).toBe(true)

    documentElement.setAttribute('dir', 'ltr')
    expect(documentElement.dir).toBe('ltr')

    documentElement.setAttribute('dir', 'bogus')
    expect(documentElement.dir).toBe('')
    documentElement.removeAttribute('dir')
    expect(documentElement.getAttribute('dir')).toBeNull()
  })

  test('Text (plain, rich, nested run) with dir="auto" sets and clears Flag.AutoDirRtl without touching a11y or inert', () => {
    const a11yCalls: [number, string | undefined][] = []
    const origSet = accessibility.set
    accessibility.set = (_view, key, value) => {
      a11yCalls.push([key, value])
    }
    try {
      const tree = mount()
      engineMock.calls.length = 0

      tree.render(createElement(Text, { dir: 'auto', inert: true }, '123 مرحبا'))
      expect(engineMock.calls.some((c) => c[0] === 'setAttribute' && c[2] === 'dir' && c[3] === 'auto')).toBe(true)
      const flagCalls1 = engineMock.calls.filter((c) => c[0] === 'setFlags')
      expect(flagCalls1[flagCalls1.length - 1]?.[2]).toBe(Flag.Inert | Flag.AutoDirRtl)
      // Only inert touched accessibility, never dir.
      expect(a11yCalls.length).toBe(1)

      engineMock.calls.length = 0
      tree.render(createElement(Text, { dir: 'auto', inert: true }, 'Hello'))
      const flagCalls2 = engineMock.calls.filter((c) => c[0] === 'setFlags')
      expect(flagCalls2).toEqual([[flagCalls2[0]![0], flagCalls2[0]![1], Flag.Inert]])

      // Rich text (nested Text inside Text) with dir="auto" sets Flag.AutoDirRtl on outer and nested run.
      engineMock.calls.length = 0
      tree.render(createElement(Text, { dir: 'auto' }, '123 ', createElement(Text, { dir: 'auto' }, 'שלום')))
      const flagCalls3 = engineMock.calls.filter((c) => c[0] === 'setFlags')
      expect(flagCalls3.some((c) => ((c[2] as number) & Flag.AutoDirRtl) !== 0)).toBe(true)
    } finally {
      accessibility.set = origSet
    }
  })

  test('TextInput with dir="auto" tracks defaultValue and live text edits via Flag.AutoDirRtl', () => {
    const listeners: ((change: { text: string }) => void)[] = []
    const app = Application as unknown as { createTextInput?: () => FakeNative }
    const prevCreate = app.createTextInput
    app.createTextInput = () => {
      const input = fakeNative()
      input.text = 'مرحبا'
      input.addOnTextChangedListener = (fn: (change: { text: string }) => void) => {
        listeners.push(fn)
        return { remove() {} }
      }
      input.addOnLayoutInvalidatedListener = () => ({ remove() {} })
      input.addOnSelectionChangedListener = () => ({ remove() {} })
      return input
    }

    try {
      const tree = mount()
      engineMock.calls.length = 0
      tree.render(createElement(TextInput, { dir: 'auto', defaultValue: 'مرحبا' }))
      const initialFlags = engineMock.calls.filter((c) => c[0] === 'setFlags').map((c) => c[2])
      expect(initialFlags[initialFlags.length - 1]).toBe(Flag.Control | Flag.AutoDirRtl)

      engineMock.calls.length = 0
      for (const fn of listeners) fn({ text: 'Hello' })
      expect(engineMock.calls.filter((c) => c[0] === 'setFlags').map((c) => c[2])).toEqual([Flag.Control])

      engineMock.calls.length = 0
      for (const fn of listeners) fn({ text: '42 שלום' })
      expect(engineMock.calls.filter((c) => c[0] === 'setFlags').map((c) => c[2])).toEqual([Flag.Control | Flag.AutoDirRtl])
    } finally {
      app.createTextInput = prevCreate
    }
  })
})
