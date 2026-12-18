// Page 12: CSS transitions (css/13-motion.css). The page only switches classes; what animates, for how long and along
// which curve is CSS's.
import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button, Buttons, Code, Label, Page, Section } from '../ui'

/** A block whose `on` class a button switches. */
function Toggle({ className, children }: { className: string; children: React.ReactNode }) {
  const [on, setOn] = useState(false)
  return (
    <>
      <View className={on ? `${className} on` : className}>{children}</View>
      <Buttons>
        <Button title={on ? 'Back' : 'Go'} tone="blue" onTap={() => setOn(!on)} />
      </Buttons>
    </>
  )
}

/** Two lines whose color changes; the second one also gets new words 500 ms into the change. */
function InkToggle() {
  const [on, setOn] = useState(false)
  const [words, setWords] = useState('These words change on the way')
  const go = () => {
    setOn(!on)
    setTimeout(() => setWords(on ? 'These words change on the way' : 'New words, same transition'), 500)
  }
  return (
    <>
      <View className={on ? 'mo-lanes fill-softer on' : 'mo-lanes fill-softer'}>
        <Text className="mo-ink">Glyphs change color</Text>
        <Text className="mo-ink">{words}</Text>
      </View>
      <Buttons>
        <Button title={on ? 'Back' : 'Go'} tone="blue" onTap={go} />
      </Buttons>
    </>
  )
}

/** A transition and an animation whose events are written out. */
function Events() {
  const [on, setOn] = useState(false)
  const [log, setLog] = useState<string[]>([])
  const say = (line: string) => setLog((l) => [...l.slice(-7), line])
  const t = (what: string) => (e: { propertyName: string; elapsedTime: number }) =>
    say(`transition${what} ${e.propertyName} ${e.elapsedTime.toFixed(2)}s`)
  const a = (what: string) => (e: { animationName: string; elapsedTime: number }) =>
    say(`animation${what} ${e.animationName} ${e.elapsedTime.toFixed(2)}s`)
  return (
    <>
      <View className={on ? 'mo-stage fill-softer on' : 'mo-stage fill-softer'}>
        <View
          className="mo-ev fill-blue"
          onTransitionRun={t('run')}
          onTransitionStart={t('start')}
          onTransitionEnd={t('end')}
          onTransitionCancel={t('cancel')}
        />
        <View
          className="mo-ev-pulse fill-red"
          onAnimationStart={a('start')}
          onAnimationIteration={a('iteration')}
          onAnimationEnd={a('end')}
          onAnimationCancel={a('cancel')}
        />
      </View>
      <Buttons>
        <Button title={on ? 'Back' : 'Go'} tone="blue" onTap={() => setOn(!on)} />
        <Button title="Clear" tone="gray" onTap={() => setLog([])} />
      </Buttons>
      <Text className="mo-log">{log.join('\n')}</Text>
    </>
  )
}

/** Text metrics in motion; "200 cards" puts a list under the container whose texts inherit its size. */
function TypeDemo() {
  const [on, setOn] = useState(false)
  const [cards, setCards] = useState(0)
  return (
    <>
      <Buttons>
        <Button title={on ? 'Back' : 'Go'} tone="blue" onTap={() => setOn(!on)} />
        <Button title={cards ? 'No cards' : '200 cards'} tone="gray" onTap={() => setCards(cards ? 0 : 200)} />
      </Buttons>
      <View className={on ? 'mo-type fill-softer on' : 'mo-type fill-softer'}>
        <Text>This text inherits its size.</Text>
        <View className="mo-type-chip fill-teal" />
        <Text className="mo-lead">Line height and letter spacing open up, and the lines move apart.</Text>
        <Text className="mo-swell">A size in key frames</Text>
        {Array.from({ length: cards }, (_, i) => (
          <View key={String(i)} className="mo-tcard fill-soft">
            <View className="mo-tavatar fill-blue" />
            <View className="mo-tcol">
              <Text>{`Card ${i + 1}`}</Text>
              <Text>A subtitle with a few more words</Text>
            </View>
          </View>
        ))}
      </View>
    </>
  )
}

/** Key frames of what the box draws, of `filter`, of a clip path and of a decoration line's color. */
function BoxKeyframes() {
  const [paused, setPaused] = useState(false)
  return (
    <>
      <View className={paused ? 'mo-kb-stage fill-softer paused' : 'mo-kb-stage fill-softer'}>
        <View className="mo-kb mo-kb-radius" />
        <View className="mo-kb mo-kb-shadow" />
        <View className="mo-kb mo-kb-outline" />
        <View className="mo-kb mo-kb-clip" />
        <View className="mo-kb mo-kb-filter" />
        <View className="mo-kb mo-kb-two" />
        <Text className="mo-kb-line">an underline</Text>
      </View>
      <Buttons>
        <Button title={paused ? 'Run' : 'Pause'} tone="blue" onTap={() => setPaused(!paused)} />
      </Buttons>
    </>
  )
}

/** Layout transitions; "200 cards" puts a long list under the panel, which moves with it. */
function LayoutDemo() {
  const [open, setOpen] = useState(false)
  const [narrow, setNarrow] = useState(false)
  const [on, setOn] = useState(false)
  const [cards, setCards] = useState(0)
  return (
    <>
      {/* Above the box: with 200 cards in it, what is under it is far away. */}
      <Buttons>
        <Button title={open ? 'Close' : 'Open'} tone="blue" onTap={() => setOpen(!open)} />
        <Button title={narrow ? 'Wide' : 'Narrow'} tone="purple" onTap={() => setNarrow(!narrow)} />
        <Button title={on ? 'Even' : 'Grow'} tone="teal" onTap={() => setOn(!on)} />
        <Button title={cards ? 'No cards' : '200 cards'} tone="gray" onTap={() => setCards(cards ? 0 : 200)} />
      </Buttons>
      <View className={narrow ? 'mo-acc fill-softer narrow' : 'mo-acc fill-softer'}>
        <View className={open ? 'mo-panel fill-blue open' : 'mo-panel fill-blue'}>
          <Text className="ink-white fs-14">A panel that opens</Text>
        </View>
        <View className="mo-wrap fill-soft">
          <Text className="fs-14">This text wraps again at every frame while the width of its box changes, as it would in a browser.</Text>
        </View>
        <Text className="mo-tag">A text with a background and a border</Text>
        <View className={on ? 'mo-flex fill-soft on' : 'mo-flex fill-soft'}>
          <View className="mo-flex-item fill-teal" />
          <View className="mo-flex-item pick fill-orange" />
          <View className="mo-flex-item fill-teal" />
        </View>
        {Array.from({ length: cards }, (_, i) => (
          <View key={String(i)} className="mo-card fill-soft">
            <View className="mo-avatar fill-blue" />
            <View className="mo-card-col">
              <Text className="mo-card-title">{`Card ${i + 1}`}</Text>
              <Text className="mo-card-sub">A subtitle with a few more words</Text>
            </View>
          </View>
        ))}
      </View>
    </>
  )
}

/** Rows that are added (each enters), and a banner hidden and shown with a `display` transition. */
function Rows() {
  const [count, setCount] = useState(1)
  const [gone, setGone] = useState(false)
  return (
    <>
      <View className="mo-rows fill-softer">
        <View className={gone ? 'mo-banner fill-orange gone' : 'mo-banner fill-orange'}>
          <Text className="ink-white fs-14">A banner</Text>
        </View>
        {Array.from({ length: count }, (_, i) => (
          <View key={String(i)} className="mo-row fill-blue">
            <Text className="ink-white fs-14">{`Row ${i + 1}`}</Text>
          </View>
        ))}
      </View>
      <Buttons>
        <Button title="Add" tone="blue" onTap={() => setCount(count + 1)} />
        <Button title="Reset" tone="gray" onTap={() => setCount(1)} />
        <Button title={gone ? 'Show' : 'Hide'} tone="orange" onTap={() => setGone(!gone)} />
      </Buttons>
    </>
  )
}

/** Running animations and a button that pauses them. */
function PauseToggle() {
  const [paused, setPaused] = useState(false)
  return (
    <>
      <View className={paused ? 'mo-stage fill-softer paused' : 'mo-stage fill-softer'}>
        <View className="mo-spin fill-blue" />
        <View className="mo-pulse fill-red" />
        <View className="mo-steps fill-purple" />
        <View className="mo-tint" />
        <View className="mo-walk fill-teal" />
        <Text className="mo-blink">color</Text>
      </View>
      <Buttons>
        <Button title={paused ? 'Run' : 'Pause'} tone="blue" onTap={() => setPaused(!paused)} />
      </Buttons>
    </>
  )
}

const easings: [string, string][] = [
  ['linear', 'mo-e-linear'],
  ['ease', 'mo-e-ease'],
  ['ease-in-out', 'mo-e-in-out'],
  ['steps(5)', 'mo-e-steps'],
  ['linear(…)', 'mo-e-points'],
  ['-nuc-spring', 'mo-e-spring'],
]

export function MotionPage() {
  return (
    <Page intro="Transitions from css/13-motion.css. The engine decides what animates; Core Animation plays it. Nothing on this page is animated from JavaScript.">
      <Section title="A state" note="Press and hold: opacity, scale and the background go to their :active values and come back.">
        <Code>{'.mo-press { transition: opacity 150ms ease-out, scale 150ms ease-out, background-color 300ms }'}</Code>
        <View className="mo-press fill-blue">
          <Text className="ink-white fs-15">Hold me</Text>
        </View>
      </Section>

      <Section title="Individual transforms" note="translate, rotate (a whole turn), scale, and a transform list, each with its own transition.">
        <Code>{'.on .mo-turn { rotate: 360deg }  .mo-turn { transition: rotate 800ms ease-in-out }'}</Code>
        <Toggle className="mo-stage fill-softer">
          <View className="mo-chip mo-move fill-blue"><Label>translate</Label></View>
          <View className="mo-chip mo-turn fill-purple"><Label>rotate</Label></View>
          <View className="mo-chip mo-grow fill-green"><Label>scale</Label></View>
          <View className="mo-chip mo-matrix fill-orange"><Label>transform</Label></View>
        </Toggle>
      </Section>

      <Section title="Easing functions" note="The same distance in one second along six curves.">
        <Toggle className="mo-lanes fill-softer">
          {easings.map(([name, cls]) => (
            <View key={name} className="mo-lane">
              <Text className="mo-lane-name">{name}</Text>
              <View className={`mo-dot fill-red ${cls}`} />
            </View>
          ))}
        </Toggle>
      </Section>

      <Section title="A delay, and back in flight" note="It waits 300 ms, then takes 2 s. Tap Back before it arrives: it returns from where it is, in the time it had used.">
        <Code>{'.mo-slow { transition: translate 2s linear 300ms, background-color 2s linear 300ms }'}</Code>
        <Toggle className="mo-stage fill-softer">
          <View className="mo-chip mo-slow fill-blue" />
        </Toggle>
      </Section>

      <Section title="Colors of the box" note="Background and border colors; on the right a background that was not declared before.">
        <Toggle className="mo-stage fill-softer">
          <View className="mo-colors" />
          <View className="mo-fade-in r-10" />
        </Toggle>
      </Section>

      <Section title="Radii and shadows" note="Left: one radius on all corners. Middle: corners that end up different, with a border. Right: from no shadow to two.">
        <Code>{'.on .mo-leaf { border-radius: 36px 4px 36px 4px }'}</Code>
        <Toggle className="mo-stage fill-softer">
          <View className="mo-round fill-teal" />
          <View className="mo-leaf" />
          <View className="mo-shadow" />
        </Toggle>
      </Section>

      <Section title="A text's color" note="The color of the glyphs goes from blue to orange in 1.5 s. The second line changes its words on the way.">
        <Code>{'.mo-ink { transition: color 1.5s linear }'}</Code>
        <InkToggle />
      </Section>

      <Section title="Keyframe animations" note="They run from the first style on: a turn, a pulse (two styles, alternating), eight steps, colors, a walk in percent of its own box, a text's color. Pause holds them where they are.">
        <Code>{'.mo-spin { animation: mo-turn 1.6s linear infinite }'}</Code>
        <PauseToggle />
      </Section>

      <Section title="Once, with a fill" note="Go adds the animation's name: a drop with a delay that fills both ways, a shake twice, a reversed drop that stays at its end. Back removes the name; Go again restarts.">
        <Code>{'.on .mo-drop { animation: mo-drop 900ms cubic-bezier(0.3, 0, 0.2, 1) 150ms both }'}</Code>
        <Toggle className="mo-stage fill-softer">
          <View className="mo-once mo-drop fill-blue" />
          <View className="mo-once mo-shake fill-purple" />
          <View className="mo-once mo-leave fill-orange" />
        </Toggle>
      </Section>

      <Section title="Entering and leaving" note="Add puts a new row in: it comes from its @starting-style values, its height and padding among them, so it opens its own place and what is under it moves down. Hide sets display: none with a display transition: the banner fades out, then its box goes and the rows move up; Show brings it back through @starting-style.">
        <Code>{'@starting-style { .mo-row { opacity: 0; translate: -24px 0; scale: 0.9; height: 0 } }'}</Code>
        <Rows />
      </Section>

      <Section title="Layout properties" note="height and padding of a panel (what is under it moves), width of a box whose text wraps again, flex-grow, margin and gap with a spring. The engine lays out at every frame.">
        <Code>{'.mo-panel { transition: height 450ms ease-in-out, padding 450ms ease-in-out }'}</Code>
        <LayoutDemo />
      </Section>

      <Section title="Layout in key frames" note="Go: the blue bar's width goes from 120 pt to 100 % (a calc() of the two on the way). The purple panel breathes: its height is in @keyframes, forever, there and back, and the line under it moves with it. The orange bar goes from 60 pt to auto, which has no value in between: it switches at the middle of its 1.2 s.">
        <Code>{'@keyframes mo-breathe { from { height: 24px } to { height: 56px } }'}</Code>
        <Toggle className="mo-kf fill-softer">
          <View className="mo-mix fill-blue" />
          <View className="mo-breath fill-purple" />
          <Text className="fs-14">This line is under the panel.</Text>
          <View className="mo-auto fill-orange" />
        </Toggle>
      </Section>

      <Section title="Text metrics" note="Go: the container's font-size goes from 14 to 22 pt, and the text that inherits it and the teal chip sized in em grow with it. The second paragraph opens its line-height and letter-spacing. The last line's font-size is in @keyframes. The engine styles and lays out at every frame.">
        <Code>{'.mo-type { transition: font-size 600ms ease-in-out }  .mo-type-chip { width: 3em; height: 1em }'}</Code>
        <TypeDemo />
      </Section>

      <Section title="Composition" note="Three boxes with a translate of 40 pt and a scale of 0.8 of their own, and the same key frames. Blue (replace) goes to the key frame's place, left and up. Purple (add) keeps its 40 pt and only moves up; its scale is 0.8 × 1.3. Orange (accumulate) moves like purple and its scale is 0.8 + 1.3 − 1.">
        <Code>{'@keyframes mo-nudge { to { translate: 0 -14px; scale: 1.3 } }  animation-composition: add'}</Code>
        <Toggle className="mo-comp-stage fill-softer">
          <View className="mo-comp fill-blue" />
          <View className="mo-comp mo-comp-add fill-purple" />
          <View className="mo-comp mo-comp-acc fill-orange" />
        </Toggle>
      </Section>

      <Section title="Key frames of the box" note="From the left: corners that become a leaf, with their border; a shadow that grows into two; an outline that widens and moves off; a clip path from a square to a diamond; filter: opacity() and drop-shadow(); a box that turns in 2.4 s and hops in 0.7 s (two animations, composed in the render server); an underline whose color changes. Pause holds them all.">
        <Code>{'@keyframes mo-kb-outline { to { outline-width: 5px; outline-offset: 4px } }'}</Code>
        <BoxKeyframes />
      </Section>

      <Section title="Outline, clip path, filter, underline" note="The same styles in transitions. Go: the outline widens and moves off, the square becomes a diamond, the green box fades to 0.4 and gets a shadow, the underline goes from blue to orange in a second. Back mid-way: each returns from where it is.">
        <Code>{'.mo-t2-outline { transition: outline-width 500ms ease-in-out, outline-offset 500ms ease-in-out }'}</Code>
        <Toggle className="mo-t2-stage fill-softer">
          <View className="mo-t2 mo-t2-outline" />
          <View className="mo-t2 mo-t2-clip" />
          <View className="mo-t2 mo-t2-filter" />
          <Text className="mo-t2-line">an underline</Text>
        </Toggle>
      </Section>

      <Section title="Events" note="The handlers are props, named as in React DOM. Go: the box reports run, start and end of each property (translate starts 150 ms late); the dot's animation reports its start, two iterations and its end.">
        <Code>{'<View onTransitionEnd={(e) => …} onAnimationIteration={(e) => …} />'}</Code>
        <Events />
      </Section>

      <Section title="Reduced motion" note="With Reduce Motion on in Settings › Accessibility › Motion, this square stops turning: the stylesheet turns its animation off under prefers-reduced-motion.">
        <Code>{'@media (prefers-reduced-motion: reduce) { .mo-calm { animation: none } }'}</Code>
        <View className="mo-stage fill-softer">
          <View className="mo-calm fill-green" />
        </View>
      </Section>

      <Section title="A value that can't be interpolated" note="mix-blend-mode has keywords only. Left: it changes at once. Right: with allow-discrete it changes at half of its second.">
        <Code>{'.mo-blend-flip { transition: mix-blend-mode 1s linear allow-discrete }'}</Code>
        <Toggle className="mo-blend-stage r-10">
          <View className="mo-blend mo-blend-jump fill-teal"><Label>at once</Label></View>
          <View className="mo-blend mo-blend-flip fill-teal"><Label>at 500 ms</Label></View>
        </Toggle>
      </Section>
    </Page>
  )
}
