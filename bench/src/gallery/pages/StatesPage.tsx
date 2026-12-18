// Page 8: :active and :hover (css/08-states.css), then attributes and form states. The first sections have no
// JavaScript state: press and hold, CSS does the rest. The last ones hold an attribute or a prop in React state.
import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Code, Label, Page, Section, Tap } from '../ui'
import { TextInput } from '@nucss/nitro-ui'

export function StatesPage() {
  return (
    <Page intro="States from css/08-states.css. Nothing on this page has a gesture handler or React state: a native observer reports touches and pointers to the engine, and the rules re-lay the views out. Press and hold.">
      <Section title=":active on the view itself" note="Press and hold the button: its padding grows from 12px 16px to 18px 32px, and the content below moves.">
        <Code>{'.st-btn:active { padding: 18px 32px }'}</Code>
        <View className="st-btn fill-blue">
          <Text className="ink-white fs-15">
            Hold me
          </Text>
        </View>
      </Section>

      <Section title="A pressed offset" note="position: relative with top/left: 4px while pressed. Relative offsets don't move the neighbours.">
        <Code>{'.st-card:active { top: 4px; left: 4px }'}</Code>
        <View className="st-card fill-teal">
          <Text className="ink-white fs-15">
            Press this card
          </Text>
        </View>
      </Section>

      <Section
        title=".group:active .child"
        note="Hold anywhere on the card: the meter inside goes from 15% to 100%, and one line is swapped for another with display: none."
      >
        <Code>{'.st-group:active .st-meter { width: 100% }'}</Code>
        <View className="st-group fill-softer">
          <Text className="st-idle fs-15">
            Idle: hold the card
          </Text>
          <Text className="st-busy fs-15">
            Pressed
          </Text>
          <View className="st-meter fill-green r-5" />
        </View>
      </Section>

      <Section
        title=":active with the ~ combinator"
        note="Hold an item: it moves right (:active) and every item after it moves down (.st-item:active ~ .st-item)."
      >
        <View className="st-list">
          {[1, 2, 3, 4, 5].map((i) => (
            <View key={String(i)} className="box st-item fill-purple r-6">
              <Label>{`item ${i}`}</Label>
            </View>
          ))}
        </View>
      </Section>

      <Section title=":has(:active)" note="The parent reacts to a pressed child: hold either knob and the container's padding grows.">
        <Code>{'.st-parent:has(.st-knob:active) { padding: 28px 8px }'}</Code>
        <View className="st-parent fill-softer">
          <View className="box st-knob fill-orange r-6">
            <Label>knob</Label>
          </View>
          <View className="box st-knob fill-orange r-6">
            <Label>knob</Label>
          </View>
        </View>
      </Section>

      <Section
        title=":focus and :focus-within"
        note="Tap the field. The field grows (:focus) and the form around it gets more padding (:focus-within); tap Done on the keyboard or elsewhere to end editing. The focus comes from UIKit's editing notifications."
      >
        <Code>{'.st-form:focus-within { padding: 24px }  .st-input:focus { height: 64px }'}</Code>
        <View className="st-form fill-softer">
          <TextInput className="st-input field" placeholder="Type here" />
        </View>
      </Section>

      <Section
        title=":hover"
        note="Needs a pointer: an iPad with a trackpad or mouse, Apple Pencil hover, or the app on a Mac. On an iPhone nothing happens here. Hovering adds 48px on the left."
      >
        <Code>{'.st-hover:hover { padding-left: 48px }'}</Code>
        <View className="st-hover fill-blue">
          <Text className="ink-white fs-15">
            Hover with a pointer
          </Text>
        </View>
      </Section>

      <Attributes />
      <Disabled />
      <ReadOnly />
    </Page>
  )
}

/** `data-state` and `aria-expanded` from React state; the panel and its chevron follow them through CSS. */
function Attributes() {
  const [open, setOpen] = useState(false)
  return (
    <Section
      title="Attributes: data-state, aria-expanded"
      note="Tap the header. Its data-state and aria-expanded change; the panel below shows through [data-state=open] on the group, and the chevron turns through [aria-expanded=true]."
    >
      <Code>{'.st-acc[data-state=open] .st-panel { display: flex }  .st-chev[aria-expanded="true"] { rotate: 90deg }'}</Code>
      <View className="st-acc fill-softer" data-state={open ? 'open' : 'closed'}>
        <Tap className="st-head" onTap={() => setOpen((o) => !o)}>
          <View className="st-chev fill-blue r-2" aria-expanded={open} />
          <Text className="fs-15">{open ? 'Open' : 'Closed'}</Text>
        </Tap>
        <View className="st-panel fill-teal r-6">
          <Label>the panel</Label>
        </View>
      </View>
    </Section>
  )
}

/** A `View` given `disabled`: `:disabled` / `:enabled` style it, and while disabled its own tap is detached. */
function Disabled() {
  const [disabled, setDisabled] = useState(true)
  const [taps, setTaps] = useState(0)
  return (
    <Section
      title=":disabled and :enabled"
      note="The first button is disabled: tapping it does nothing (its own gesture is detached) and it is dimmed by :disabled. The second switches it."
    >
      <Code>{'.st-act:disabled { opacity: 0.35 }  .st-act:enabled { border-width: 2px }'}</Code>
      <Tap className="st-act fill-purple r-6" disabled={disabled} onTap={() => setTaps((t) => t + 1)}>
        <Label>{`tapped ${taps} times`}</Label>
      </Tap>
      <Tap className="st-act fill-gray r-6" disabled={false} onTap={() => setDisabled((d) => !d)}>
        <Label>{disabled ? 'enable it' : 'disable it'}</Label>
      </Tap>
    </Section>
  )
}

/** A read-only text field: focus and selection, no edits and no keyboard; `:read-only` styles it. */
function ReadOnly() {
  const [readOnly, setReadOnly] = useState(true)
  return (
    <Section
      title=":read-only and :read-write"
      note="The field is read-only: it can be focused and its text selected, but not edited, and no keyboard comes up. :read-only gives it a dashed border; tap the button to make it editable (:read-write)."
    >
      <Code>{'.st-ro:read-only { border-style: dashed }  .st-ro:read-write { border-style: solid }'}</Code>
      <TextInput className="st-ro field" defaultValue="Read me, don't edit me" readOnly={readOnly} />
      <Tap className="st-act fill-gray r-6" onTap={() => setReadOnly((r) => !r)}>
        <Label>{readOnly ? 'make it editable' : 'make it read-only'}</Label>
      </Tap>
    </Section>
  )
}
