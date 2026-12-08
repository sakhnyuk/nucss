// End-to-end native accessibility tests on iOS (UIAccessibility) and Android (AccessibilityNodeInfo / ViewCompat).
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Image, ScrollView, Text, TextInput, View } from '@nucss/core'
import { CssProbe } from '@nucss/bench'
import { createListDataSource, List, type ListRenderers, type TextInputRef } from 'nitro-ui-renderer'
import { useState } from 'react'
import { nativeFrame, snappedFrame, type NativeView } from '../../conformance/css/values'
import './a11y-probe.css'

const probe = new CssProbe()

interface IosAnnouncement {
  text: string
  live: 'polite' | 'assertive'
  queued: boolean
}

interface IosA11y {
  platform: 'ios'
  isElement: boolean
  label: string | null
  hint: string | null
  value: string | null
  traits: string[]
  rawTraits: string
  elementsHidden: boolean
  viewIsModal: boolean
  containerType: string
  isUserInteractionEnabled: boolean
  hasFirstResponder: boolean
  frame: number[]
  viewAddress: string
  lastAnnouncement: IosAnnouncement | null
}

interface AndroidA11y {
  platform: 'android'
  className: string | null
  roleDescription: string | null
  contentDescription: string | null
  stateDescription: string | null
  hintText: string | null
  isHeading: boolean
  isEnabled: boolean
  isClickable: boolean
  hasClickAction: boolean
  isCheckable: boolean
  isChecked: boolean
  isSelected: boolean
  hasExpandAction: boolean
  hasCollapseAction: boolean
  range: number[] | null
  isContentInvalid: boolean
  isEditable: boolean
  paneTitle: string | null
  importantForAccessibility: number
  isImportantForAccessibility: boolean
  liveRegion: number
  screenReaderFocusable: boolean
  hasDelegate: boolean
  hasFocus: boolean
  isVisibleToUser: boolean
  width: number
  height: number
  viewId: number
  viewEnabled: boolean
}

type A11yInfo = IosA11y | AndroidA11y

const readA11y = (view: unknown): A11yInfo => JSON.parse(probe.accessibility(view as never)) as A11yInfo

it('maps roles, ARIA states, ranges, and labels across all 5 components', async () => {
  const refs: Record<string, unknown> = {}
  const bind = (k: string) => (r: unknown) => { refs[k] = r }

  await render(
    <View className="a11y-root">
      <View className="a11y-box" ref={bind('btn')} role="button" aria-label="Submit" aria-description="Sends form" disabled />
      <View className="a11y-box" ref={bind('link')} role="link" aria-label="Docs" aria-roledescription="external link" />
      <Text ref={bind('heading')} role="heading" aria-level={2}>Section</Text>
      <Text ref={bind('rich')} role="status" aria-live="polite">
        Hello <Text role="link" aria-label="ignored-run">World</Text>
      </Text>
      <View className="a11y-box" ref={bind('cb')} role="checkbox" aria-checked="mixed" aria-label="Select all" />
      <View className="a11y-box" ref={bind('sw')} role="switch" aria-checked={true} aria-label="Dark mode" />
      <View className="a11y-box" ref={bind('slider')} role="slider" aria-valuemin={0} aria-valuemax={100} aria-valuenow={50} aria-label="Volume" />
      <View className="a11y-box" ref={bind('accordion')} role="button" aria-expanded={true} aria-busy={true} aria-current="page" aria-label="Details" />
      <View className="a11y-box" ref={bind('modal')} role="dialog" aria-modal={true} aria-label="Confirm" />
      <View className="a11y-box" ref={bind('none')} role="none">
        <Text ref={bind('noneChild')}>Visible child</Text>
      </View>
      <Text ref={bind('noneText')} role="none">Plain text</Text>
      <ScrollView className="a11y-scroll" ref={bind('scroll')} aria-label="Feed">
        <Text>Item</Text>
      </ScrollView>
      <Image className="a11y-img" ref={bind('img')} aria-label="Profile photo" />
      <TextInput className="a11y-input" ref={bind('input')} role="searchbox" aria-label="Query" aria-invalid={true} aria-required={true} readOnly />
    </View>,
  )

  await waitFor(() => expect(refs.input).toBeDefined())
  // Wait for TextInput's useLayoutEffect to sync its a11y props.
  await waitFor(() => {
    const info = readA11y(refs.input)
    if (info.platform === 'ios') expect(info.label).toBe('Query')
    else expect(info.contentDescription).toBe('Query')
  })

  const btn = readA11y(refs.btn)
  const link = readA11y(refs.link)
  const heading = readA11y(refs.heading)
  const rich = readA11y(refs.rich)
  const cb = readA11y(refs.cb)
  const sw = readA11y(refs.sw)
  const slider = readA11y(refs.slider)
  const accordion = readA11y(refs.accordion)
  const modal = readA11y(refs.modal)
  const none = readA11y(refs.none)
  const noneChild = readA11y(refs.noneChild)
  const noneText = readA11y(refs.noneText)
  const scroll = readA11y(refs.scroll)
  const img = readA11y(refs.img)
  const input = readA11y(refs.input)

  if (btn.platform === 'ios') {
    expect(btn.isElement).toBe(true)
    expect(btn.label).toBe('Submit')
    expect(btn.hint).toBe('Sends form')
    expect(btn.traits).toEqual(['button', 'notEnabled'])

    expect((link as IosA11y).traits).toEqual(['link'])
    expect((link as IosA11y).hint).toBe('external link')

    expect((heading as IosA11y).traits).toEqual(['header'])
    expect((rich as IosA11y).isElement).toBe(true)

    expect((cb as IosA11y).value).toBe('mixed')
    expect((sw as IosA11y).value).toBe('1')

    expect((slider as IosA11y).traits).toEqual(['adjustable'])
    expect((slider as IosA11y).value).toBe('50%')

    expect((accordion as IosA11y).traits).toEqual(['button', 'selected', 'updatesFrequently'])
    expect((accordion as IosA11y).value).toBe('expanded, busy')

    expect((modal as IosA11y).viewIsModal).toBe(true)
    expect((modal as IosA11y).containerType).toBe('semanticGroup')

    expect((none as IosA11y).isElement).toBe(false)
    expect((none as IosA11y).elementsHidden).toBe(false)
    expect((noneChild as IosA11y).isElement).toBe(true)
    expect((noneText as IosA11y).isElement).toBe(true)
    expect((noneText as IosA11y).label).toBe('Plain text')

    expect((scroll as IosA11y).isElement).toBe(false)
    expect((scroll as IosA11y).containerType).toBe('semanticGroup')

    expect((img as IosA11y).isElement).toBe(true)
    expect((img as IosA11y).traits).toEqual(['image'])
    expect((img as IosA11y).label).toBe('Profile photo')

    expect((input as IosA11y).traits).toEqual(['searchField'])
    expect((input as IosA11y).hint).toBe('invalid, required, read-only')
  } else {
    expect(btn.className).toBe('android.widget.Button')
    expect(btn.contentDescription).toBe('Submit')
    expect(btn.hintText).toBe('Sends form')
    expect(btn.isEnabled).toBe(false)
    expect(btn.hasClickAction).toBe(false)

    expect((link as AndroidA11y).roleDescription).toBe('external link')
    expect((heading as AndroidA11y).isHeading).toBe(true)
    expect((heading as AndroidA11y).roleDescription).toBe('Heading level 2')

    expect((rich as AndroidA11y).liveRegion).toBe(1) // ACCESSIBILITY_LIVE_REGION_POLITE

    expect((cb as AndroidA11y).className).toBe('android.widget.CheckBox')
    expect((cb as AndroidA11y).isCheckable).toBe(true)
    expect((cb as AndroidA11y).isChecked).toBe(false)
    expect((cb as AndroidA11y).stateDescription).toBe('partially checked')

    expect((sw as AndroidA11y).className).toBe('android.widget.Switch')
    expect((sw as AndroidA11y).isChecked).toBe(true)

    expect((slider as AndroidA11y).className).toBe('android.widget.SeekBar')
    expect((slider as AndroidA11y).range).toEqual([0, 100, 50])

    expect((accordion as AndroidA11y).isSelected).toBe(true)
    expect((accordion as AndroidA11y).hasCollapseAction).toBe(false)
    expect((accordion as AndroidA11y).hasExpandAction).toBe(false)
    expect((accordion as AndroidA11y).stateDescription).toBe('current page, expanded, busy')

    expect((modal as AndroidA11y).paneTitle).toBe('Confirm')

    expect((none as AndroidA11y).importantForAccessibility).toBe(2) // NO
    expect((noneChild as AndroidA11y).importantForAccessibility).not.toBe(4)
    expect((noneText as AndroidA11y).importantForAccessibility).toBe(1) // YES (TextView default preserved, text stays readable)
    expect((noneText as AndroidA11y).isImportantForAccessibility).toBe(true)
    expect((noneText as AndroidA11y).hasDelegate).toBe(false)

    expect((scroll as AndroidA11y).contentDescription).toBe('Feed')
    expect((img as AndroidA11y).contentDescription).toBe('Profile photo')

    expect((input as AndroidA11y).roleDescription).toBe('search')
    expect((input as AndroidA11y).isContentInvalid).toBe(true)
    expect((input as AndroidA11y).isEditable).toBe(false)
    expect((input as AndroidA11y).hintText).toBe('required')
  }
})

it('aggregates child text for composite widgets on iOS (skipping display: none) and keeps button semantics on Android', async () => {
  let btnRef: unknown
  let toolbarRef: unknown
  let toolbarBtnRef: unknown
  let leafLabeledRef: unknown
  await render(
    <View className="a11y-root">
      <View className="a11y-box" ref={(r: unknown) => { btnRef = r }} role="button">
        <Text>Save</Text>
        <Text className="a11y-none">Hidden</Text>
      </View>
      <View className="a11y-box" ref={(r: unknown) => { toolbarRef = r }} aria-label="Toolbar">
        <View className="a11y-box" ref={(r: unknown) => { toolbarBtnRef = r }} role="button" aria-label="Edit" />
      </View>
      <View className="a11y-box" ref={(r: unknown) => { leafLabeledRef = r }} aria-label="Badge" />
    </View>,
  )
  await waitFor(() => expect(btnRef && toolbarRef && toolbarBtnRef && leafLabeledRef).toBeTruthy())
  await waitFor(() => {
    const info = readA11y(btnRef)
    if (info.platform === 'ios') {
      expect(info.isElement).toBe(true)
      expect(info.label).toBe('Save')
      expect(info.traits).toEqual(['button'])

      const toolbar = readA11y(toolbarRef) as IosA11y
      const toolbarBtn = readA11y(toolbarBtnRef) as IosA11y
      const leaf = readA11y(leafLabeledRef) as IosA11y
      expect(toolbar.isElement).toBe(false)
      expect(toolbar.containerType).toBe('semanticGroup')
      expect(toolbar.label).toBe('Toolbar')
      expect(toolbarBtn.isElement).toBe(true)
      expect(toolbarBtn.label).toBe('Edit')
      expect(toolbarBtn.traits).toEqual(['button'])
      expect(leaf.isElement).toBe(true)
      expect(leaf.label).toBe('Badge')
    } else {
      expect(info.className).toBe('android.widget.Button')
      expect(info.screenReaderFocusable).toBe(true)
      const toolbar = readA11y(toolbarRef) as AndroidA11y
      expect(toolbar.contentDescription).toBe('Toolbar')
    }
  })
})

it('preserves dynamic Text label and TextInput value/traits on iOS without freezing mount snapshots', async () => {
  let textRef: unknown
  let plainInputRef: TextInputRef | null = null
  let labeledInputRef: TextInputRef | null = null
  let setState: (s: { label?: string; text: string; disabled: boolean }) => void = () => {}

  function Harness() {
    const [s, set] = useState<{ label?: string; text: string; disabled: boolean }>({
      label: 'Custom',
      text: 'Initial',
      disabled: false,
    })
    setState = set
    return (
      <View className="a11y-root">
        <Text ref={(r: unknown) => { textRef = r }} role="heading" aria-label={s.label}>{s.text}</Text>
        <TextInput className="a11y-input" ref={(r) => { plainInputRef = r }} />
        <TextInput className="a11y-input" ref={(r) => { labeledInputRef = r }} aria-label="Username" disabled={s.disabled} />
      </View>
    )
  }

  await render(<Harness />)
  await waitFor(() => expect(textRef && plainInputRef && labeledInputRef).toBeTruthy())
  await waitFor(() => {
    const info = readA11y(labeledInputRef)
    expect(info.platform === 'ios' ? info.label : info.contentDescription).toBe('Username')
  })

  // (a) Text: remove aria-label, then change text -> VoiceOver reads the updated text dynamically.
  setState({ label: undefined, text: 'Initial', disabled: false })
  await waitFor(() => {
    const t = readA11y(textRef)
    if (t.platform === 'ios') expect(t.label).toBe('Initial')
    else expect(t.contentDescription).toBeNull()
  })
  setState({ label: undefined, text: 'Updated', disabled: false })
  await waitFor(() => {
    const t = readA11y(textRef)
    if (t.platform === 'ios') expect(t.label).toBe('Updated')
  })

  // (b) TextInput with aria-label: live text updates accessibilityValue and native traits are preserved.
  labeledInputRef!.setText('alice')
  await waitFor(() => {
    const plain = readA11y(plainInputRef)
    const labeled = readA11y(labeledInputRef)
    if (labeled.platform === 'ios' && plain.platform === 'ios') {
      expect(labeled.value).toBe('alice')
      expect(labeled.rawTraits).toBe(plain.rawTraits)
    }
  })

  // Adding disabled preserves private UIKit traits while adding notEnabled.
  setState({ label: undefined, text: 'Updated', disabled: true })
  await waitFor(() => {
    const plain = readA11y(plainInputRef)
    const labeled = readA11y(labeledInputRef)
    if (labeled.platform === 'ios' && plain.platform === 'ios') {
      expect(labeled.traits).toContain('notEnabled')
      expect((BigInt(labeled.rawTraits) & BigInt(plain.rawTraits))).toBe(BigInt(plain.rawTraits))
    } else if (labeled.platform === 'android') {
      expect(labeled.isEnabled).toBe(false)
    }
  })
})

it('announces live-region ancestor, labeled container, inserted child, and Text updates on iOS without stale snapshots', async () => {
  let containerLiveRef: unknown
  let labeledLiveRef: unknown
  let dynamicLiveRef: unknown
  let atomicLiveRef: unknown
  let textLiveRef: unknown
  let setState: (s: {
    childMsg: string
    labeledMsg: string
    showError: boolean
    atomicMsg: string
    textMsg: string
    desc: string
  }) => void = () => {}

  function Harness() {
    const [s, set] = useState({
      childMsg: 'Idle',
      labeledMsg: 'No alerts',
      showError: false,
      atomicMsg: 'Ready',
      textMsg: 'First',
      desc: 'd1',
    })
    setState = set
    return (
      <View className="a11y-root">
        <View className="a11y-box" ref={(r: unknown) => { containerLiveRef = r }} aria-live="polite">
          <Text>{s.childMsg}</Text>
        </View>
        <View className="a11y-box" ref={(r: unknown) => { labeledLiveRef = r }} aria-live="polite" aria-label="Notifications">
          <Text>{s.labeledMsg}</Text>
        </View>
        <View className="a11y-box" ref={(r: unknown) => { dynamicLiveRef = r }} aria-live="assertive">
          {s.showError && <Text>Network error</Text>}
        </View>
        <View className="a11y-box" ref={(r: unknown) => { atomicLiveRef = r }} aria-live="polite" aria-atomic={true}>
          <Text>Status:</Text>
          <Text>{s.atomicMsg}</Text>
        </View>
        <Text ref={(r: unknown) => { textLiveRef = r }} aria-live="polite" aria-description={s.desc}>
          {s.textMsg}
        </Text>
      </View>
    )
  }

  await render(<Harness />)
  await waitFor(() => expect(containerLiveRef && labeledLiveRef && dynamicLiveRef && atomicLiveRef && textLiveRef).toBeTruthy())

  const initial = readA11y(containerLiveRef)
  if (initial.platform === 'ios') {
    expect(initial.lastAnnouncement).toBeNull()
    expect((readA11y(labeledLiveRef) as IosA11y).lastAnnouncement).toBeNull()
    expect((readA11y(dynamicLiveRef) as IosA11y).lastAnnouncement).toBeNull()
    expect((readA11y(textLiveRef) as IosA11y).lastAnnouncement).toBeNull()

    // Change child text (including inside a labeled live container), insert a new child into a live container,
    // and change another a11y prop on the live Text first.
    setState({ childMsg: 'Saved', labeledMsg: '3 unread', showError: true, atomicMsg: 'Done', textMsg: 'First', desc: 'd2' })
    await waitFor(() => {
      const c = readA11y(containerLiveRef) as IosA11y
      const l = readA11y(labeledLiveRef) as IosA11y
      const d = readA11y(dynamicLiveRef) as IosA11y
      const a = readA11y(atomicLiveRef) as IosA11y
      expect(c.lastAnnouncement).toEqual({ text: 'Saved', live: 'polite', queued: true })
      expect(l.lastAnnouncement).toEqual({ text: '3 unread', live: 'polite', queued: true })
      expect(d.lastAnnouncement).toEqual({ text: 'Network error', live: 'assertive', queued: false })
      expect(a.lastAnnouncement).toEqual({ text: 'Status:, Done', live: 'polite', queued: true })
    })

    setState({ childMsg: 'Saved', labeledMsg: '3 unread', showError: true, atomicMsg: 'Done', textMsg: 'Second', desc: 'd2' })
    await waitFor(() => {
      const t = readA11y(textLiveRef) as IosA11y
      expect(t.lastAnnouncement).toEqual({ text: 'Second', live: 'polite', queued: true })
    })
  } else {
    expect(initial.liveRegion).toBe(1) // POLITE
    expect((readA11y(labeledLiveRef) as AndroidA11y).liveRegion).toBe(1)
    expect((readA11y(dynamicLiveRef) as AndroidA11y).liveRegion).toBe(2) // ASSERTIVE
    expect((readA11y(textLiveRef) as AndroidA11y).liveRegion).toBe(1)
  }
})

it('coordinates inert, disabled, and pointer-events: none without restoring stale interaction state', async () => {
  let rootRef: unknown
  let scrollRef: unknown
  let scrollChildRef: unknown
  let imgRef: unknown
  let inputRef: TextInputRef | null = null
  let setState: (s: { inert: boolean; disabled: boolean; peNone: boolean }) => void = () => {}

  function Harness() {
    const [s, set] = useState({ inert: false, disabled: false, peNone: false })
    setState = set
    return (
      <View className="a11y-root" ref={(r: unknown) => { rootRef = r }}>
        <ScrollView className="a11y-inert-wrap" ref={(r: unknown) => { scrollRef = r }} inert={s.inert}>
          <View className="a11y-inert-child" ref={(r: unknown) => { scrollChildRef = r }} role="button" aria-label="Scroll child" />
        </ScrollView>
        <Image className={s.peNone ? 'a11y-img a11y-pe-none' : 'a11y-img'} ref={(r: unknown) => { imgRef = r }} isUserInteractionEnabled inert={s.inert} aria-label="Icon" />
        <TextInput className="a11y-input" ref={(r) => { inputRef = r }} inert={s.inert} disabled={s.disabled} aria-label="Field" />
      </View>
    )
  }

  const isInteractive = (v: unknown) => {
    const info = readA11y(v)
    return info.platform === 'ios' ? info.isUserInteractionEnabled : info.viewEnabled
  }

  await render(<Harness />)
  await waitFor(() => expect(rootRef && scrollRef && scrollChildRef && imgRef && inputRef).toBeTruthy())
  await waitFor(() => {
    expect(isInteractive(imgRef)).toBe(true)
    expect(isInteractive(inputRef)).toBe(true)
    expect(probe.hit(rootRef as never, 40, 24, [scrollChildRef as never])).toBe(0)
  })

  // Interleave: turn on peNone + disabled first, then inert, then clear peNone + disabled while inert stays on.
  setState({ inert: false, disabled: true, peNone: true })
  await waitFor(() => {
    expect(isInteractive(imgRef)).toBe(false)
    expect(isInteractive(inputRef)).toBe(false)
  })

  setState({ inert: true, disabled: true, peNone: true })
  await waitFor(() => {
    expect(probe.hit(rootRef as never, 40, 24, [scrollChildRef as never])).toBe(-1)
  })

  setState({ inert: true, disabled: false, peNone: false })
  await waitFor(() => {
    // inert is still active: interaction must stay disabled on both leaf Image and TextInput!
    expect(isInteractive(imgRef)).toBe(false)
    expect(isInteractive(inputRef)).toBe(false)
    expect(probe.hit(rootRef as never, 40, 24, [scrollChildRef as never])).toBe(-1)
  })

  // Clearing inert now restores interaction on all views.
  setState({ inert: false, disabled: false, peNone: false })
  await waitFor(() => {
    expect(isInteractive(imgRef)).toBe(true)
    expect(isInteractive(inputRef)).toBe(true)
    expect(probe.hit(rootRef as never, 40, 24, [scrollChildRef as never])).toBe(0)
  })
})

it('preserves aria-label across multiline TextInput placeholder changes and restores placeholder when removed', async () => {
  let inputRef: unknown
  let setState: (s: { placeholder: string; label?: string }) => void = () => {}

  function Harness() {
    const [s, set] = useState<{ placeholder: string; label?: string }>({ placeholder: 'First', label: 'Bio' })
    setState = set
    return (
      <View className="a11y-root">
        <TextInput className="a11y-input" ref={(r: unknown) => { inputRef = r }} multiline placeholder={s.placeholder} aria-label={s.label} />
      </View>
    )
  }

  await render(<Harness />)
  await waitFor(() => expect(inputRef).toBeDefined())
  await waitFor(() => {
    const info = readA11y(inputRef)
    expect(info.platform === 'ios' ? info.label : info.contentDescription).toBe('Bio')
  })

  // Changing placeholder must not clobber active aria-label.
  setState({ placeholder: 'Second', label: 'Bio' })
  await waitFor(() => {
    const info = readA11y(inputRef)
    expect(info.platform === 'ios' ? info.label : info.contentDescription).toBe('Bio')
  })

  // Removing aria-label restores the updated placeholder on iOS and clears contentDescription on Android.
  setState({ placeholder: 'Second', label: undefined })
  await waitFor(() => {
    const info = readA11y(inputRef)
    if (info.platform === 'ios') expect(info.label).toBe('Second')
    else expect(info.contentDescription).toBeNull()
  })
})

it('coordinates visibility: hidden and display: none with accessibility', async () => {
  let hiddenRef: unknown
  let visibleChildRef: unknown
  let noneRef: unknown

  await render(
    <View className="a11y-root">
      <View className="a11y-vis-hidden" ref={(r: unknown) => { hiddenRef = r }} role="button" aria-label="Hidden parent">
        <View className="a11y-vis-visible" ref={(r: unknown) => { visibleChildRef = r }} role="button" aria-label="Shown child" />
      </View>
      <View className="a11y-none" ref={(r: unknown) => { noneRef = r }} role="button" aria-label="Gone" />
    </View>,
  )

  await waitFor(() => expect(hiddenRef && visibleChildRef && noneRef).toBeTruthy())
  await waitFor(() => {
    const h = readA11y(hiddenRef)
    const c = readA11y(visibleChildRef)
    const n = readA11y(noneRef)
    if (h.platform === 'ios') {
      expect(h.isElement).toBe(false)
      expect(h.elementsHidden).toBe(false)
      expect((c as IosA11y).isElement).toBe(true)
      expect((c as IosA11y).label).toBe('Shown child')
      expect((n as IosA11y).frame.slice(2)).toEqual([0, 0])
    } else {
      expect(h.importantForAccessibility).toBe(2) // NO (children remain accessible)
      expect((c as AndroidA11y).importantForAccessibility).toBe(1) // YES
      expect((c as AndroidA11y).contentDescription).toBe('Shown child')
      expect([(n as AndroidA11y).width, (n as AndroidA11y).height]).toEqual([0, 0])
    }
  })
})

it('inert hides the subtree, blocks hit-testing, and clears focus on a nested TextInput', async () => {
  let rootRef: unknown
  let wrapRef: unknown
  let childRef: unknown
  let inputRef: TextInputRef | null = null
  let setInert: (v: boolean) => void = () => {}

  function Harness() {
    const [inert, set] = useState(false)
    setInert = set
    return (
      <View className="a11y-root" ref={(r: unknown) => { rootRef = r }}>
        <View className="a11y-inert-wrap" ref={(r: unknown) => { wrapRef = r }} inert={inert}>
          <View className="a11y-inert-child" ref={(r: unknown) => { childRef = r }} role="button" aria-label="Inert child" />
          <TextInput className="a11y-input" ref={(r) => { inputRef = r }} aria-label="Nested field" />
        </View>
      </View>
    )
  }

  await render(<Harness />)
  await waitFor(() => expect(rootRef && wrapRef && childRef && inputRef).toBeTruthy())

  // Focus the nested TextInput and verify hit-testing lands before inert.
  inputRef!.focus()
  await waitFor(() => {
    expect(probe.hit(rootRef as never, 40, 24, [childRef as never])).toBe(0)
  })

  setInert(true)
  await waitFor(() => {
    const w = readA11y(wrapRef)
    const c = readA11y(childRef)
    if (w.platform === 'ios') {
      expect(w.elementsHidden).toBe(true)
      expect(w.hasFirstResponder).toBe(false)
    } else {
      expect(w.importantForAccessibility).toBe(4) // NO_HIDE_DESCENDANTS
      expect((c as AndroidA11y).isImportantForAccessibility).toBe(false)
      expect(w.hasFocus).toBe(false)
    }
    expect(probe.hit(rootRef as never, 40, 24, [childRef as never])).toBe(-1)
  })

  // Clearing inert restores hit-testing and accessibility.
  setInert(false)
  await waitFor(() => {
    const w = readA11y(wrapRef)
    const c = readA11y(childRef)
    if (w.platform === 'ios') expect(w.elementsHidden).toBe(false)
    else {
      expect(w.importantForAccessibility).not.toBe(4)
      expect((c as AndroidA11y).isImportantForAccessibility).toBe(true)
    }
    expect(probe.hit(rootRef as never, 40, 24, [childRef as never])).toBe(0)
  })
})

it('resets native properties and delegates on prop removal and during List cell reuse', async () => {
  let targetRef: unknown
  let setActive: (v: boolean) => void = () => {}

  function Toggle() {
    const [active, set] = useState(true)
    setActive = set
    return (
      <View className="a11y-root">
        <View
          className="a11y-box"
          ref={(r: unknown) => { targetRef = r }}
          role={active ? 'tab' : undefined}
          aria-label={active ? 'Inbox' : undefined}
          aria-selected={active ? true : undefined}
          aria-expanded={active ? true : undefined}
          disabled={active ? true : undefined}
        />
      </View>
    )
  }

  await render(<Toggle />)
  await waitFor(() => expect(targetRef).toBeDefined())
  const before = readA11y(targetRef)
  if (before.platform === 'ios') {
    expect(before.isElement).toBe(true)
    expect(before.label).toBe('Inbox')
  } else {
    expect(before.hasDelegate).toBe(true)
    expect(before.contentDescription).toBe('Inbox')
  }

  setActive(false)
  await waitFor(() => {
    const after = readA11y(targetRef)
    if (after.platform === 'ios') {
      expect(after.isElement).toBe(false)
      expect(after.label).toBeNull()
      expect(after.value).toBeNull()
      expect(after.traits).toEqual([])
    } else {
      expect(after.hasDelegate).toBe(false)
      expect(after.contentDescription).toBeNull()
      expect(after.importantForAccessibility).toBe(0) // AUTO
    }
  })

  // Real NitroUI List cell recycling: early rows have a11y props, later rows are plain.
  type Rows = { row: { idx: number } }
  const rowRefs: Record<number, unknown> = {}
  const renderers: ListRenderers<Rows> = {
    row: ({ item }) => {
      const styled = item.data.idx < 6
      return (
        <View
          className="a11y-list-row"
          ref={(r: unknown) => { rowRefs[item.data.idx] = r }}
          role={styled ? 'button' : undefined}
          aria-label={styled ? `Row ${item.data.idx}` : undefined}
          aria-selected={styled ? true : undefined}
        >
          <Text>Row {item.data.idx}</Text>
        </View>
      )
    },
  }
  const source = createListDataSource<Rows>()
  source.replaceData(Array.from({ length: 40 }, (_, idx) => ({ key: String(idx), type: 'row' as const, data: { idx } })))
  let listWrap: unknown
  await render(
    <View className="a11y-list-wrap" ref={(r: unknown) => { listWrap = r }}>
      <List dataSource={source} renderers={renderers} estimatedItemSize={48} layout={{ flex: 0, height: 120 }} />
    </View>,
  )
  await waitFor(() => expect(rowRefs[0] != null).toBe(true), { timeout: 5000 })
  await waitFor(() => expect((probe.scrollState(listWrap as never) as number[])[3]).toBeGreaterThan(0), { timeout: 5000 })
  const earlyNativeIds = new Set<string | number>()
  for (let i = 0; i < 6; i++) {
    if (rowRefs[i] != null) {
      const info = readA11y(rowRefs[i])
      earlyNativeIds.add(info.platform === 'ios' ? info.viewAddress : info.viewId)
    }
  }
  expect(earlyNativeIds.size).toBeGreaterThan(0)
  const first = readA11y(rowRefs[0])
  if (first.platform === 'ios') expect(first.label).toBe('Row 0')
  else expect(first.contentDescription).toBe('Row 0')

  // Scroll to the end of the list so early cells (rows 0..5) are recycled for plain rows.
  const range = (probe.scrollState(listWrap as never) as number[])[3]!
  expect(probe.scrollTo(listWrap as never, 0, range, false)).toBe(true)
  await waitFor(() => {
    const plainIndices = Object.keys(rowRefs).map(Number).filter((i) => i >= 20 && rowRefs[i] != null)
    expect(plainIndices.length).toBeGreaterThan(0)
    // Verify genuine native view recycling: at least one later plain row reuses an early native view instance.
    const recycledIdx = plainIndices.find((i) => {
      const info = readA11y(rowRefs[i])
      return earlyNativeIds.has(info.platform === 'ios' ? info.viewAddress : info.viewId)
    })
    expect(recycledIdx).toBeDefined()
    const reused = readA11y(rowRefs[recycledIdx!])
    if (reused.platform === 'ios') {
      expect(reused.isElement).toBe(false)
      expect(reused.label).toBeNull()
      expect(reused.traits).toEqual([])
    } else {
      expect(reused.hasDelegate).toBe(false)
      expect(reused.contentDescription).toBeNull()
      expect(reused.importantForAccessibility).toBe(0) // AUTO
    }
  }, { timeout: 5000 })
})

it('matches [role="..."] CSS selectors dynamically', async () => {
  let rootRef: unknown
  let setSelected: (v: boolean) => void = () => {}

  function Tabs() {
    const [selected, set] = useState(false)
    setSelected = set
    return (
      <View className="a11y-root" ref={(r: unknown) => { rootRef = r }}>
        <View className="a11y-box" role="button" />
        <View role="tablist">
          <View role="tab" aria-selected={selected} />
        </View>
      </View>
    )
  }

  await render(<Tabs />)
  await waitFor(() => expect(rootRef).toBeDefined())

  const widths = () => {
    const tree = JSON.parse(probe.read(rootRef as never)) as NativeView
    const [btn, tablist] = tree.children as NativeView[]
    const tab = (tablist!.children as NativeView[])[0]!
    return { scale: tree.pixelScale!, got: [nativeFrame(btn!)[2], nativeFrame(tab)[2]] }
  }

  await waitFor(() => {
    const { scale, got } = widths()
    expect(got).toEqual([snappedFrame([0, 0, 140, 32], scale)[2], snappedFrame([0, 0, 80, 24], scale)[2]])
  })

  setSelected(true)
  await waitFor(() => {
    const { scale, got } = widths()
    expect(got).toEqual([snappedFrame([0, 0, 140, 32], scale)[2], snappedFrame([0, 0, 120, 24], scale)[2]])
  })
})
