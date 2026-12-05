import type { StackNavigationOptions } from 'nitro-ui-navigation'
import type { ComponentType } from 'react'

/** A page of a tab: its route name, its title, one line about it, the screen. */
export interface PageEntry {
  name: string
  title: string
  summary: string
  Page: ComponentType
  /** The group it is listed under. */
  group: string
  /** Not listed: a screen another page opens (the native sheet the Platform page opens). */
  hidden?: boolean
  /** Native stack options of the screen (`presentation: 'modal'`). */
  options?: StackNavigationOptions
}
