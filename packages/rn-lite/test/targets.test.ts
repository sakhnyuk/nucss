import { afterEach, describe, expect, test } from 'bun:test'
import {
  NUC_ENTRY_SEP,
  NUC_RECORD_SEP,
  NUC_RN_JSI_ABI_VERSION,
  type NucRnRuntime,
} from '@nucss/rn-shared/native/nativeRuntime'
import { NUC_INLINE_KEYS_PROP, transformNucProps } from '@nucss/rn-shared/native/props'
import {
  flushPendingCssTargets,
  registerCssTarget,
  resetCssTargetsForTest,
  TARGET_FLAG_INVALIDATE_SVG_ON_COLOR,
  TARGET_FLAG_SKIP_BACKGROUND_COLOR,
  TARGET_FLAG_SKIP_LAYOUT,
  TARGET_FLAG_SKIP_OPACITY,
  TARGET_FLAG_SKIP_STANDARD_VISUALS,
} from '@nucss/rn-shared/native/targets'

interface TargetCall {
  componentName: string
  componentKind: number
  flags: number
  mappingsEncoded: string
}

function createTargetRuntime(): { runtime: NucRnRuntime; calls: TargetCall[] } {
  const calls: TargetCall[] = []
  const runtime: NucRnRuntime = {
    abiVersion: NUC_RN_JSI_ABI_VERSION,
    registerStyles: () => true,
    setNodeMeta: () => {},
    setRootAttr: () => {},
    setEnvironment: () => {},
    setSafeAreaInsets: () => {},
    getMetrics: () => ({
      abiVersion: NUC_RN_JSI_ABI_VERSION,
      ruleCount: 0,
      surfaceCount: 0,
      nodeCount: 0,
      metaCount: 0,
      lastCommits: [],
    }),
    registerTarget: (componentName, componentKind, flags, mappingsEncoded) => {
      calls.push({ componentName, componentKind, flags, mappingsEncoded })
      return true
    },
  }
  return { runtime, calls }
}

afterEach(() => {
  delete (globalThis as { __nucRn?: NucRnRuntime }).__nucRn
  resetCssTargetsForTest()
})

describe('registerCssTarget & flushPendingCssTargets', () => {
  test('buffers registrations made before global.__nucRn exists and flushes them in order', () => {
    registerCssTarget('CustomLottieView', {
      props: {
        tintColor: {
          prop: 'accentTint',
          fallbackChannel: 'color',
          inlineKey: 'accentTint',
        },
        opacity: 'alpha',
      },
      skipBackgroundColor: true,
      skipOpacity: true,
    })

    const { runtime, calls } = createTargetRuntime()
    expect(calls.length).toBe(0)

    globalThis.__nucRn = runtime
    expect(flushPendingCssTargets()).toBe(1)
    expect(flushPendingCssTargets()).toBe(0)

    expect(calls.length).toBe(1)
    expect(calls[0]!.componentName).toBe('CustomLottieView')
    // Inferred kind for tintColor mapping is symbol (7).
    expect(calls[0]!.componentKind).toBe(7)
    expect(calls[0]!.flags).toBe(TARGET_FLAG_SKIP_BACKGROUND_COLOR | TARGET_FLAG_SKIP_OPACITY)
    expect(calls[0]!.mappingsEncoded).toBe(
      [
        `2${NUC_RECORD_SEP}accentTint${NUC_RECORD_SEP}1${NUC_RECORD_SEP}accentTint${NUC_RECORD_SEP}1${NUC_RECORD_SEP}1`,
        `5${NUC_RECORD_SEP}alpha${NUC_RECORD_SEP}1${NUC_RECORD_SEP}alpha${NUC_RECORD_SEP}0${NUC_RECORD_SEP}1`,
      ].join(NUC_ENTRY_SEP),
    )
  })

  test('supports array of component names, immediate dispatch when runtime is installed, and kind inference', () => {
    const { runtime, calls } = createTargetRuntime()
    globalThis.__nucRn = runtime

    registerCssTarget(['CustomIconIOS', 'CustomIconAndroid'], {
      props: {
        color: { prop: 'iconColor', resetWithNull: false },
      },
      skipStandardVisuals: true,
      skipLayout: true,
      invalidateSvgOnColorChange: true,
    })

    expect(calls.length).toBe(2)
    expect(calls[0]!.componentName).toBe('CustomIconIOS')
    expect(calls[1]!.componentName).toBe('CustomIconAndroid')
    // Inferred kind for color-only target is svg (5).
    expect(calls[0]!.componentKind).toBe(5)
    expect(calls[0]!.flags).toBe(
      TARGET_FLAG_SKIP_STANDARD_VISUALS |
        TARGET_FLAG_SKIP_LAYOUT |
        TARGET_FLAG_INVALIDATE_SVG_ON_COLOR,
    )
    expect(calls[0]!.mappingsEncoded).toBe(
      `1${NUC_RECORD_SEP}iconColor${NUC_RECORD_SEP}1${NUC_RECORD_SEP}iconColor${NUC_RECORD_SEP}0${NUC_RECORD_SEP}0`,
    )

    // Registered inline prop key is automatically tracked in __nucInlineKeys by props.ts.
    const props = transformNucProps({
      className: 'text-red-500',
      iconColor: '#00ff00',
    }) as Record<string, unknown>
    expect(props[NUC_INLINE_KEYS_PROP]).toBe('iconColor')
  })

  test('respects explicit componentKind and default respectInlineProp=false', () => {
    const { runtime, calls } = createTargetRuntime()
    globalThis.__nucRn = runtime

    registerCssTarget('CustomBadge', {
      componentKind: 'text',
      respectInlineProp: false,
      props: {
        fontSize: 'labelSize',
      },
    })

    expect(calls.length).toBe(1)
    expect(calls[0]!.componentKind).toBe(1)
    expect(calls[0]!.mappingsEncoded).toBe(
      `6${NUC_RECORD_SEP}labelSize${NUC_RECORD_SEP}0${NUC_RECORD_SEP}labelSize${NUC_RECORD_SEP}0${NUC_RECORD_SEP}1`,
    )

    // With respectInlineProp: false, labelSize is NOT added to inline prop tracking.
    const plain = { labelSize: 18 }
    expect(transformNucProps(plain)).toBe(plain)
  })
})
