import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Bordered } from './scroll/Bordered'
import BorderedCode from './scroll/Bordered.tsx?source'
import { Decorated } from './scroll/Decorated'
import DecoratedCode from './scroll/Decorated.tsx?source'
import { InsetShadow } from './scroll/InsetShadow'
import InsetShadowCode from './scroll/InsetShadow.tsx?source'
import { Row } from './scroll/Row'
import RowCode from './scroll/Row.tsx?source'

export function ScrollPage() {
  return (
    <Screen>
      <Lead>{"A ScrollView is the scroll container: its overflow says which axes scroll, its display, padding and gap lay out what scrolls, and its own box takes a background, a border, a radius and an outline as any view does."}</Lead>
      <Support ios="yes" android="partly" note={"Scrolling is NitroUI's scroll view. On Android it scrolls vertically only: a horizontal row doesn't move there, and NitroUI's List with horizontal is what scrolls sideways. A scroll view inside this page's own takes the drag on Android by NitroUI's isNestedScrollingEnabled prop."} />
      <Section title="The box stays, the content scrolls">
        <Example code={DecoratedCode} description={"The gradient, the border at the bottom, the rounded corners and the outline belong to the scroll view's box: they stay where they are while the rows scroll, during a bounce too. The rows go under the bottom border, never over it."}>
          <Decorated />
        </Example>
        <Example code={InsetShadowCode} description={"An inset ring and an inset shadow are drawn along the box's edge and stay with it as well."}>
          <InsetShadow />
        </Example>
      </Section>
      <Section title="A border and the scroll range">
        <Example code={BorderedCode} description={"A border is outside what scrolls, the padding is part of it. At the top the first row starts after the border and the padding; scrolled to the end, the last row and the padding after it show in full above the bottom border."}>
          <Bordered />
        </Example>
      </Section>
      <Section title="A horizontal row">
        <Example code={RowCode} description={"overflow-y-hidden closes the vertical axis, and the row scrolls along the other one where its cards don't fit. iOS scrolls it sideways; Android doesn't yet."}>
          <Row />
        </Example>
      </Section>
    </Screen>
  )
}
