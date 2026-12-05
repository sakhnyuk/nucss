import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Transition } from './motion/Transition'
import TransitionCode from './motion/Transition.tsx?source'
import { Animations } from './motion/Animations'
import AnimationsCode from './motion/Animations.tsx?source'
import { Starting } from './motion/Starting'
import StartingCode from './motion/Starting.tsx?source'
import { State } from './motion/State'
import StateCode from './motion/State.tsx?source'
import { Keyframes } from './motion/Keyframes'
import KeyframesCode from './motion/Keyframes.tsx?source'
import KeyframesCss from './motion/keyframes.css?source'

export function MotionPage() {
  return (
    <Screen>
      <Lead>{"CSS transitions and @keyframes animations: the engine decides, the platform plays them (Core Animation on iOS, the UI thread on Android). Layout properties animate too, laid out at every frame."}</Lead>
      <Support ios="yes" android="yes" note={"Not yet: the exit of a view React removes; transitions of inline (layout / style prop) values."} />
      <Section title="Transitions">
        <Example code={TransitionCode} description={"Tap to toggle a class: the width, the color and the radius transition."}>
          <Transition />
        </Example>
      </Section>
      <Section title="Animations">
        <Example code={AnimationsCode} previewClassName="py-2">
          <Animations />
        </Example>
      </Section>
      <Section title="Entering">
        <Example code={StartingCode} description={"@starting-style (starting:): a box added to the tree fades and slides in from its starting style."}>
          <Starting />
        </Example>
      </Section>
      <Section title="Open and closed">
        <Example code={StateCode} description={"Keyframes chosen by a data-state attribute, as shadcn's overlays enter and leave (tw-animate-css): the closed state plays its exit and keeps its last frame (fill-mode-forwards)."}>
          <State />
        </Example>
      </Section>
      <Section title="Your own keyframes">
        <Example code={`${KeyframesCss}\n\n${KeyframesCode}`}>
          <Keyframes />
        </Example>
      </Section>
    </Screen>
  )
}
