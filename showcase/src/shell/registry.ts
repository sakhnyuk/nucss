import type { StackNavigationOptions } from 'nitro-ui-navigation'
import type { ComponentType } from 'react'

/** A screen's native stack options: fixed, or read from its route (a shared element's id from the params). */
export type ScreenOptions = StackNavigationOptions | ((props: { route: { params?: object } }) => StackNavigationOptions)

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
  options?: ScreenOptions
}

/** A page's options as its stack screen takes them: its title, the app's header options, then its own options. */
export function screenOptions(page: PageEntry, header: StackNavigationOptions = {}): ScreenOptions {
  const { title, options } = page
  if (typeof options === 'function') return (props) => ({ title, ...header, ...options(props) })
  return { title, ...header, ...options }
}
