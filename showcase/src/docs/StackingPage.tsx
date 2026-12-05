import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Contents } from './stacking/Contents'
import ContentsCode from './stacking/Contents.tsx?source'
import { Fixed } from './stacking/Fixed'
import FixedCode from './stacking/Fixed.tsx?source'
import { PointerEvents } from './stacking/PointerEvents'
import PointerEventsCode from './stacking/PointerEvents.tsx?source'
import { Visibility } from './stacking/Visibility'
import VisibilityCode from './stacking/Visibility.tsx?source'
import { ZIndex } from './stacking/ZIndex'
import ZIndexCode from './stacking/ZIndex.tsx?source'

export function StackingPage() {
  return (
    <Screen>
      <Lead>{"Which box is drawn over which, which one takes a press, and boxes that leave the layout: z-index, position: fixed, visibility, pointer-events, display: contents."}</Lead>
      <Support ios="yes" android="yes" note={"Every parent is a stacking context: a z-index orders a box among its siblings and doesn't lift it out of its parent. A fixed box inside a scroll view scrolls with the content."} />
      <Section title="z-index">
        <Example code={ZIndexCode} description={"Overlapping boxes are drawn in tree order: 03 is on top. z-index lifts one, and it takes the presses where it covers the others; a flex item needs no position for it."}>
          <ZIndex />
        </Example>
      </Section>
      <Section title="position: fixed">
        <Example code={FixedCode} description={"A fixed box is placed against the viewport, unless an ancestor has a transform: then against that ancestor. translate-x-0 is one, so the square sits in the box's corner."}>
          <Fixed />
        </Example>
      </Section>
      <Section title="visibility">
        <Example code={VisibilityCode} description={"invisible keeps the box's place and draws nothing of it; visibility inherits, so 03, which says visible, still shows."}>
          <Visibility />
        </Example>
      </Section>
      <Section title="pointer-events">
        <Example code={PointerEventsCode} description={"A layer lies over the button and takes its presses; with pointer-events-none they go through it to the button."}>
          <PointerEvents />
        </Example>
      </Section>
      <Section title="display: contents">
        <Example code={ContentsCode} description={"contents takes the wrapper's box away: its children become items of the row."}>
          <Contents />
        </Example>
      </Section>
    </Screen>
  )
}
