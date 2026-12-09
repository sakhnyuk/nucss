import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Active } from './states/Active'
import ActiveCode from './states/Active.tsx?source'
import { Group } from './states/Group'
import GroupCode from './states/Group.tsx?source'
import { Focus } from './states/Focus'
import FocusCode from './states/Focus.tsx?source'
import { Structural } from './states/Structural'
import StructuralCode from './states/Structural.tsx?source'
import { Has } from './states/Has'
import { Hover } from './states/Hover'
import HoverCode from './states/Hover.tsx?source'
import HasCode from './states/Has.tsx?source'
import { Children } from './states/Children'
import ChildrenCode from './states/Children.tsx?source'
import { Attributes } from './states/Attributes'
import AttributesCode from './states/Attributes.tsx?source'
import { Disabled } from './states/Disabled'
import DisabledCode from './states/Disabled.tsx?source'
import { Inert } from './states/Inert'
import InertCode from './states/Inert.tsx?source'

export function StatesPage() {
  return (
    <Screen>
      <Lead>{"Selectors as written: states (active:, focus:, :hover under a pointer), groups and peers, :has(), structural pseudo-classes, and the arbitrary selectors Tailwind writes."}</Lead>
      <Support ios="yes" android="yes" note={":checked, :invalid and other form states select nothing (no element here has them): write the state as an attribute, as shadcn does."} />
      <Section title="Pressed">
        <Example code={ActiveCode} description={"Press and hold."}>
          <Active />
        </Example>
        <Example code={GroupCode} description={"group-active: styles a child while its group is pressed."}>
          <Group />
        </Example>
      </Section>
      <Section title="Hover">
        <Example code={HoverCode} description={":hover follows a pointer — an iPad's trackpad or mouse, a mouse on Android — never a finger: for a touch use active:. Tailwind's own hover: doesn't apply: it is written inside @media (hover: hover), which is never true here. [&:hover]: is the pseudo-class itself, and group-[&:hover]: reaches a child."}>
          <Hover />
        </Example>
      </Section>
      <Section title="Focus">
        <Example code={FocusCode} description={"focus: on the field, focus-within: on its box."}>
          <Focus />
        </Example>
      </Section>
      <Section title="Structure">
        <Example code={StructuralCode}>
          <Structural />
        </Example>
        <Example code={HasCode} description={"has-[.badge]: a card with a badge inside gets a ring."}>
          <Has />
        </Example>
        <Example code={ChildrenCode} description={"*: styles every direct child from the parent."}>
          <Children />
        </Example>
      </Section>
      <Section title="Attributes">
        <Example code={AttributesCode} description={"data-[state=open]: and aria-checked:, as shadcn writes state: every component takes data-* and aria-* props."}>
          <Attributes />
        </Example>
        <Example code={DisabledCode} description={"A view given disabled is a control, as a <button> is: disabled: and enabled: match it, and a disabled one takes no presses."}>
          <Disabled />
        </Example>
        <Example code={InertCode} description={"inert: matches a view given inert, as [inert] on the web. An inert view hides its subtree from screen readers and blocks presses and focus."}>
          <Inert />
        </Example>
      </Section>
    </Screen>
  )
}
