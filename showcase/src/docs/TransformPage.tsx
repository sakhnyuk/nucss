import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { TwoD } from './transform/TwoD'
import TwoDCode from './transform/TwoD.tsx?source'
import { Origin } from './transform/Origin'
import OriginCode from './transform/Origin.tsx?source'
import { ThreeD } from './transform/ThreeD'
import ThreeDCode from './transform/ThreeD.tsx?source'

export function TransformPage() {
  return (
    <Screen>
      <Lead>{"Transforms move, turn, scale and skew a box without moving its neighbours: 2D and 3D, with a transform origin."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="2D">
        <Example code={TwoDCode} previewClassName="py-4">
          <TwoD />
        </Example>
      </Section>
      <Section title="Origin">
        <Example code={OriginCode} previewClassName="py-4">
          <Origin />
        </Example>
      </Section>
      <Section title="3D">
        <Example code={ThreeDCode} previewClassName="py-4">
          <ThreeD />
        </Example>
      </Section>
    </Screen>
  )
}
