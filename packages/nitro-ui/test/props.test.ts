// The tables of `props.ts` against what is registered: every prop of a NitroUI component that a table says nucss
// applies has a setter in nucss's host, every prop NitroUI's own host has a setter for is in a table, and the
// setters nucss wrote itself do what NitroUI's do. NitroUI's renderer and nucss's components are loaded as they are,
// over a stand-in for the native layer (`native.ts`). `bun test test/` in packages/nitro-ui.
import { describe, expect, spyOn, test } from 'bun:test'
import { createElement, type ReactElement } from 'react'
import { fakeNative, type FakeNative } from './native'
import * as tables from './props'

const { viewRegistry } = await import('../node_modules/nitro-ui-renderer/src/ViewRegistry.ts')
const { createNitroRenderer } = await import('../node_modules/nitro-ui-renderer/src/NitroRendererHostConfig.ts')
const nitroStyles = await import('../node_modules/nitro-ui-renderer/src/StylePropSetters.ts')
// NitroUI's components register their hosts when their modules load, as nucss's do.
await import('../node_modules/nitro-ui-renderer/src/index.ts')
const nucss = await import('../src/index')

type Setter = (view: FakeNative, value: unknown, previous?: unknown) => void
const setters = (viewRegistry as unknown as { propSetters: Record<string, Record<string, Setter | undefined>> }).propSetters

/** The rows of a table with one handling. */
const rows = (table: Record<string, string>, handling: string) =>
  Object.keys(table).filter((key) => (handling === 'left out' ? table[key]!.startsWith('left out: ') : table[key] === handling))

/** nucss's hosts for each of NitroUI's, with the table of the component's props. */
const HOSTS: { nitro: string; ours: string[]; table: Record<string, string>; onlyFirst?: string[] }[] = [
  { nitro: 'View', ours: ['CssView'], table: tables.view },
  { nitro: 'Text', ours: ['CssText', 'CssRichText'], table: tables.text },
  { nitro: 'ScrollView', ours: ['CssScrollView'], table: tables.scrollView },
  { nitro: 'Image', ours: ['CssImage'], table: tables.image },
]

describe("NitroUI's props on nucss's components", () => {
  for (const { nitro, ours, table } of HOSTS) {
    test(`${nitro}: every prop NitroUI's host has a setter for is in the table`, () => {
      const known = new Set(Object.keys(table))
      expect(Object.keys(setters[nitro] ?? {}).filter((key) => !known.has(key))).toEqual([])
      expect(Object.keys(setters[nitro] ?? {}).length).toBeGreaterThan(3)
    })

    for (const host of ours) {
      test(`${host}: a prop the table says is applied has a setter, a prop left out has none`, () => {
        const own = setters[host]!
        expect(rows(table, 'setter').filter((key) => typeof own[key] !== 'function')).toEqual([])
        expect(rows(table, 'left out').filter((key) => own[key] !== undefined)).toEqual([])
      })
    }
  }

  for (const host of ['CssText', 'CssRichText']) {
    test(`${host}: explicit interaction wins over gestures in either setter order`, () => {
      const view = fakeNative()
      const props = setters[host]!
      props.isUserInteractionEnabled!(view, false)
      props.gestureRecognizers!(view, [{}])
      expect(view.isUserInteractionEnabled).toBe(false)
      props.isUserInteractionEnabled!(view, undefined)
      expect(view.isUserInteractionEnabled).toBe(true)
      props.gestureRecognizers!(view, [])
      expect(view.isUserInteractionEnabled).toBe(false)
      props.isUserInteractionEnabled!(view, true)
      props.gestureRecognizers!(view, undefined)
      expect(view.isUserInteractionEnabled).toBe(true)
    })
  }

  test("the style tables are NitroUI's style setters", () => {
    const keys = (map: ReadonlyMap<unknown, unknown>) => [...map.keys()].map(String).sort()
    expect(keys(nitroStyles.containerStylePropSetters)).toEqual(Object.keys(tables.viewStyle).sort())
    expect(keys(nitroStyles.imageStylePropSetters)).toEqual(Object.keys(tables.imageStyle).sort())
  })
})

/** The calls a setter made on a new stand-in view. */
function applied(host: string, prop: string, values: unknown[]): FakeNative['calls'] {
  const view = fakeNative()
  let previous: unknown
  for (const value of values) {
    setters[host]![prop]!(view, value, previous)
    previous = value
  }
  return view.calls
}

describe("the setters nucss has for NitroUI's props", () => {
  test('ScrollView: onScroll goes to setOnScroll, and a removed handler removes it', () => {
    const a = () => {}
    const b = () => {}
    expect(applied('CssScrollView', 'onScroll', [a, b, undefined])).toEqual([
      ['setOnScroll', a],
      ['setOnScroll', b],
      ['setOnScroll', undefined],
    ])
  })

  for (const host of ['Image', 'CssImage']) {
    test(host + ': SF Symbols resolve once for equal sources and clear on removal', async () => {
      const { ImageFactory } = await import('../node_modules/nitro-ui-renderer/src/specs/Image/ImageFactory.nitro.ts')
      const image = fakeNative()
      // The native stand-in only provides a constructor. Supply the factory for this test.
      const descriptor = Object.getOwnPropertyDescriptor(ImageFactory, 'loadFromSymbol')
      Object.defineProperty(ImageFactory, 'loadFromSymbol', { configurable: true, value: () => image })
      try {
        const source = { sfSymbol: host === 'Image' ? 'star.fill' : 'heart.fill' }
        const calls = applied(host, 'image', [source, { ...source }, undefined])
        expect(calls.map(([key]) => key)).toEqual(['set image', 'set image'])
        expect(calls[0]![1]).toBe(image)
        expect(calls[1]![1]).toBeUndefined()
      } finally {
        if (descriptor) Object.defineProperty(ImageFactory, 'loadFromSymbol', descriptor)
        else Reflect.deleteProperty(ImageFactory, 'loadFromSymbol')
      }
    })

    test(host + ': an unbundled Material Symbol reports the missing plugin', () => {
      expect(() => applied(host, 'image', [{ materialSymbol: 'star' }])).toThrow('nitro-ui-material-symbols/bundler')
    })
  }

  test('Image: androidEnableHardwareBitmap is set on the image view', () => {
    expect(applied('CssImage', 'androidEnableHardwareBitmap', [true, undefined])).toEqual([
      ['set androidEnableHardwareBitmap', true],
      ['set androidEnableHardwareBitmap', undefined],
    ])
  })

  test('Image: a filter with the same values is not sent again; a changed or removed one is', () => {
    const shadow = (offsetY: number) => ({ filter: [{ dropShadow: { offsetX: 0, offsetY, color: 0x000000ff } }] })
    const calls = applied('CssImage', 'style', [shadow(2), shadow(2), shadow(3), {}])
    expect(calls.filter(([name]) => name === 'setDropShadows')).toEqual([
      ['setDropShadows', [{ offsetX: 0, offsetY: 2, standardDeviation: 0, color: 0x000000ff }]],
      ['setDropShadows', [{ offsetX: 0, offsetY: 3, standardDeviation: 0, color: 0x000000ff }]],
      ['setDropShadows', []],
    ])
  })

  test("View: box shadows go to nucss's own setBoxShadows, whatever androidBoxShadowRenderer says", () => {
    const boxShadow = [{ offsetX: 0, offsetY: 1, color: 0x000000ff }]
    const warn = spyOn(console, 'warn').mockImplementation(() => {})
    const calls = applied('CssView', 'style', [{ boxShadow, androidBoxShadowRenderer: 'renderEffect' }])
    warn.mockRestore()
    expect(calls.filter(([name]) => name === 'setBoxShadows')).toEqual([
      ['setBoxShadows', [{ offsetX: 0, offsetY: 1, blurRadius: 0, spreadDistance: 0, color: 0x000000ff, inset: false }]],
    ])
  })
})

/** The names of the props NitroUI's renderer asks a host's setters for when it mounts an element. */
function propsAtHost(host: string, element: ReactElement): string[] {
  const asked: string[] = []
  const own = setters[host]!
  setters[host] = new Proxy(own, {
    get(target, key, receiver) {
      if (typeof key === 'string') asked.push(key)
      return Reflect.get(target, key, receiver)
    },
  })
  try {
    const root = fakeNative()
    const renderer = createNitroRenderer(root as never)
    const container = renderer.reconciler.createContainer({ rootView: root }, 1, null, false, false, 'test-', console.error, console.error, console.error, () => {}, null)
    renderer.flushSync(() => renderer.reconciler.updateContainer(element, container))
  } finally {
    setters[host] = own
  }
  return asked
}

describe("NitroUI's props that nucss's components leave out", () => {
  const dev = (run: () => void): unknown[][] => {
    const globals = globalThis as Record<string, unknown>
    const warn = spyOn(console, 'warn').mockImplementation(() => {})
    globals.__DEV__ = true
    try {
      run()
      return warn.mock.calls.map((call) => [...call])
    } finally {
      globals.__DEV__ = false
      warn.mockRestore()
    }
  }

  test('Text: iosRenderer never reaches a host, and a development build says so once', () => {
    const text = () => createElement(nucss.Text, { iosRenderer: 'core-text', numberOfLines: 1 } as never, 'a')
    const warnings = dev(() => {
      expect(propsAtHost('CssText', text())).toEqual(['numberOfLines', 'text', 'inlinePaint'])
      propsAtHost('CssText', text())
    })
    expect(warnings.length).toBe(1)
    expect(String(warnings[0]![0])).toContain('iosRenderer')
    // Nothing is said in a release build, and the prop is dropped there too.
    expect(propsAtHost('CssText', text())).toEqual(['numberOfLines', 'text', 'inlinePaint'])
  })

  test('View: androidBoxShadowRenderer is reported once in a development build', () => {
    const style = { androidBoxShadowRenderer: 'renderEffect' }
    const warnings = dev(() => {
      applied('CssView', 'style', [style, { ...style }])
    })
    expect(warnings.length).toBe(1)
    expect(String(warnings[0]![0])).toContain('androidBoxShadowRenderer')
  })
})

describe('paintMask and inlinePaint fast-path', () => {
  test('Text without inline paint props does not set inlinePaint on mount', () => {
    expect(propsAtHost('CssText', createElement(nucss.Text, { className: 'title' }, 'hello'))).toEqual(['className', 'text'])
    expect(propsAtHost('CssImage', createElement(nucss.Image, { className: 'pic' } as never))).toEqual(['className'])
  })

  test('Text removing an inline text prop clears inlinePaint on update', () => {
    const inlinePaintCalls: Array<string | undefined> = []
    const own = setters.CssText!
    const origInlinePaint = own.inlinePaint!
    setters.CssText = {
      ...own,
      inlinePaint(view, value, previous) {
        inlinePaintCalls.push(value as string | undefined)
        origInlinePaint(view, value, previous)
      },
    }
    try {
      const root = fakeNative()
      const renderer = createNitroRenderer(root as never)
      const container = renderer.reconciler.createContainer(
        { rootView: root },
        1,
        null,
        false,
        false,
        'test-',
        console.error,
        console.error,
        console.error,
        () => {},
        null,
      )
      renderer.flushSync(() =>
        renderer.reconciler.updateContainer(createElement(nucss.Text, { color: 0xff0000ff }, 'hi'), container),
      )
      expect(inlinePaintCalls).toEqual(['color'])
      renderer.flushSync(() =>
        renderer.reconciler.updateContainer(createElement(nucss.Text, {}, 'hi'), container),
      )
      expect(inlinePaintCalls).toEqual(['color', undefined])
    } finally {
      setters.CssText = own
    }
  })

  test('paintMask, textPaintMask and imagePaintMask match and ignore prototype properties', async () => {
    const { paintMask, textPaintMask, imagePaintMask } = await import('../src/paintMask')
    expect(paintMask(undefined)).toBe('')
    expect(paintMask({ background: undefined })).toBe('')
    expect(textPaintMask({})).toBe('')
    expect(textPaintMask({ color: 0xff0000ff })).toBe('color')
    expect(textPaintMask({ color: 0xff0000ff, numberOfLines: 2 })).toBe('color,line-clamp')
    expect(textPaintMask({ style: { opacity: 0.5, scale: 2, scaleX: 2 }, fontSize: 14 })).toBe('opacity,transform,scale,font-size')
    expect(imagePaintMask(undefined, undefined)).toBe('')
    expect(imagePaintMask(undefined, 'cover')).toBe('object-fit')
    expect(imagePaintMask({ opacity: 0.5, filter: [] }, 'contain')).toBe('opacity,object-fit,filter')
    const proto = { background: 0xffffffff, color: 0xffffffff }
    const emptyChild = Object.create(proto)
    expect(paintMask(emptyChild, emptyChild)).toBe('')
    expect(textPaintMask({ style: emptyChild })).toBe('')
    expect(imagePaintMask(emptyChild, undefined)).toBe('')
  })
})
