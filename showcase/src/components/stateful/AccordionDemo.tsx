import { Text } from '@nucss/nitro-ui'
import { Accordion, AccordionContent, AccordionItem, AccordionTrigger } from '../../kit/accordion'

export function AccordionDemo() {
  return (
    // #region example
    <Accordion type="single" defaultValue={['item-1']}>
      <AccordionItem value="item-1">
        <AccordionTrigger>Is it accessible?</AccordionTrigger>
        <AccordionContent>
          <Text>Yes. It adheres to the WAI-ARIA design pattern.</Text>
        </AccordionContent>
      </AccordionItem>
      <AccordionItem value="item-2">
        <AccordionTrigger>Is it styled?</AccordionTrigger>
        <AccordionContent>
          <Text>Yes. It comes with default styles that match the other components.</Text>
        </AccordionContent>
      </AccordionItem>
      <AccordionItem value="item-3">
        <AccordionTrigger>Is it animated?</AccordionTrigger>
        <AccordionContent>
          <Text>Its chevron turns, and its height goes to auto and back as a transition (interpolate-size).</Text>
        </AccordionContent>
      </AccordionItem>
    </Accordion>
    // #endregion
  )
}
