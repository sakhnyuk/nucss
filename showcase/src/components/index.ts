import type { PageEntry } from '../shell/registry'
import { AlertPage } from './AlertPage'
import { AvatarPage } from './AvatarPage'
import { BadgePage } from './BadgePage'
import { ButtonPage } from './ButtonPage'
import { CardPage } from './CardPage'
import { IconPage } from './IconPage'
import { InputPage } from './InputPage'
import { ProgressPage } from './ProgressPage'
import { SeparatorPage } from './SeparatorPage'
import { SkeletonPage } from './SkeletonPage'
import { SliderPage } from './SliderPage'
import { CollapsiblePage } from './CollapsiblePage'
import { AccordionPage } from './AccordionPage'
import { TabsPage } from './TabsPage'
import { TogglePage } from './TogglePage'
import { RadioGroupPage } from './RadioGroupPage'
import { CheckboxPage } from './CheckboxPage'
import { SwitchPage } from './SwitchPage'

export const componentPages: PageEntry[] = [
  { name: 'button', title: 'Button', summary: 'Six variants, four sizes, pressed and disabled', Page: ButtonPage, group: 'Actions' },
  { name: 'badge', title: 'Badge', summary: 'A small label', Page: BadgePage, group: 'Display' },
  { name: 'card', title: 'Card', summary: 'Header, content, footer', Page: CardPage, group: 'Display' },
  { name: 'avatar', title: 'Avatar', summary: 'A picture or initials in a circle', Page: AvatarPage, group: 'Display' },
  { name: 'separator', title: 'Separator', summary: 'A hairline, across or down', Page: SeparatorPage, group: 'Display' },
  { name: 'icon', title: 'Icon', summary: 'Lucide icons as native vectors', Page: IconPage, group: 'Display' },
  { name: 'input', title: 'Input, Textarea, Label', summary: 'Text fields with a focus ring', Page: InputPage, group: 'Forms' },
  { name: 'alert', title: 'Alert', summary: 'A callout, with an icon column through :has()', Page: AlertPage, group: 'Feedback' },
  { name: 'progress', title: 'Progress', summary: 'Completion of a task', Page: ProgressPage, group: 'Feedback' },
  { name: 'skeleton', title: 'Skeleton', summary: 'A pulsing placeholder', Page: SkeletonPage, group: 'Feedback' },
  { name: 'switch', title: 'Switch', summary: 'On and off', Page: SwitchPage, group: 'Forms' },
  { name: 'checkbox', title: 'Checkbox', summary: 'Checked or not, with a check mark', Page: CheckboxPage, group: 'Forms' },
  { name: 'radio-group', title: 'Radio group', summary: 'One of several', Page: RadioGroupPage, group: 'Forms' },
  { name: 'slider', title: 'Slider', summary: 'A value in a range, dragged', Page: SliderPage, group: 'Forms' },
  { name: 'toggle', title: 'Toggle and toggle group', summary: 'Two-state buttons, alone or together', Page: TogglePage, group: 'Actions' },
  { name: 'tabs', title: 'Tabs', summary: 'One section at a time', Page: TabsPage, group: 'Navigation' },
  { name: 'accordion', title: 'Accordion', summary: 'Headings that open their sections', Page: AccordionPage, group: 'Navigation' },
  { name: 'collapsible', title: 'Collapsible', summary: 'A panel that opens and closes', Page: CollapsiblePage, group: 'Navigation' },
]
