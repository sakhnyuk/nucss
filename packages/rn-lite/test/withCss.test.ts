import { describe, expect, test } from 'bun:test'
import { createRef, forwardRef } from 'react'
import { decodeFlatMap, NucInlineFlag } from '@nucss/rn-shared/native/nativeRuntime'
import {
  NUC_ATTRS_PROP,
  NUC_INLINE_FLAGS_PROP,
  NUC_INLINE_KEYS_PROP,
  NUC_VARS_PROP,
} from '@nucss/rn-shared/native/props'
import { withCss } from '@nucss/rn-shared/native/withCss'

describe('withCss()', () => {
  test('wraps a component, preserves displayName, forwards ref, and normalizes CSS props', () => {
    let receivedProps: Record<string, unknown> | undefined
    let receivedRef: unknown

    const BaseCard = forwardRef<string, Record<string, unknown>>((props, ref) => {
      receivedProps = props
      receivedRef = ref
      return null
    })
    BaseCard.displayName = 'BaseCard'

    const StyledCard = withCss(BaseCard)
    expect(StyledCard.displayName).toBe('withCss(BaseCard)')

    const ref = createRef<string>()
    const render = (StyledCard as unknown as { render: (p: Record<string, unknown>, r: unknown) => { props: Record<string, unknown> } }).render
    const rendered = render(
      {
        className: 'p-4 rounded-xl',
        'data-state': 'open',
        style: { backgroundColor: '#222', '--accent': '#0a84ff' },
      },
      ref,
    )

    expect(rendered.props.ref).toBe(ref)
    expect(rendered.props.className).toBe('p-4 rounded-xl')
    expect(rendered.props.style).toEqual({ backgroundColor: '#222' })
    expect(decodeFlatMap(rendered.props[NUC_ATTRS_PROP] as string)).toEqual({
      'data-state': 'open',
    })
    expect(decodeFlatMap(rendered.props[NUC_VARS_PROP] as string)).toEqual({
      '--accent': '#0a84ff',
    })
    expect(rendered.props[NUC_INLINE_KEYS_PROP]).toBe('backgroundColor')
    expect((rendered.props[NUC_INLINE_FLAGS_PROP] as number) & NucInlineFlag.HasInlineStyle).not.toBe(0)

    // Avoid unused local warnings
    expect(receivedProps).toBeUndefined()
    expect(receivedRef).toBeUndefined()

    // Forwarded __nucAttrs / __nucInlineFlags reset cleanly when overridden through withCss().
    const resetRendered = render(
      {
        ...rendered.props,
        'data-state': null,
        style: { '--accent': '' },
      },
      null,
    )
    expect(NUC_ATTRS_PROP in resetRendered.props).toBe(false)
    expect(NUC_VARS_PROP in resetRendered.props).toBe(false)
  })
})
