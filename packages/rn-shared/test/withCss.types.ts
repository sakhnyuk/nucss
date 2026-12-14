// Compile-only coverage for the public wrapper, alongside the RN type stubs.
import { Component, createElement, createRef, forwardRef, type Ref } from 'react'
import { withCss } from '../src/withCss.ts'

type Props = { name: string }
class Host extends Component<Props> {
  measure() {}
}

const Wrapped = withCss(Host)
const Forwarded = withCss(forwardRef<Host, Props>((props, ref) => createElement(Host, { ...props, ref })))
const Plain = withCss((_props: Props) => null)
const ref = createRef<Host>()

createElement(Wrapped, { name: 'one', className: 'sample', ref })
createElement(Forwarded, { name: 'two', className: 'sample', ref })
createElement(Forwarded, { name: 'three', ref: node => { node?.measure() } })
createElement(Plain, { name: 'four', className: 'sample' })

// @ts-expect-error A reference to another reference is not a host reference.
createElement(Wrapped, { name: 'nested', ref: createRef<Ref<Host>>() })
// @ts-expect-error The forwarded handle must match the wrapped component.
createElement(Forwarded, { name: 'wrong', ref: createRef<number>() })
// @ts-expect-error Required component props remain required.
createElement(Forwarded, { ref })
// @ts-expect-error A component that declares no ref cannot receive one.
createElement(Plain, { name: 'plain', ref })
