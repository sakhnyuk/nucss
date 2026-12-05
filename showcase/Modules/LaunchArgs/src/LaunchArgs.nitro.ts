import { Android, iOS, type HybridObject } from 'nitro-core'

export * from '#nitro/LaunchArgs'

/**
 * The app's launch arguments, for the checks that open a page by itself: on iOS a launch argument
 * (`simctl launch <device> <bundle> -ShowcaseRoute components/button`), on Android an intent extra
 * (`am start … --es ShowcaseRoute components/button`).
 */
@iOS({ language: 'swift', implementation: { className: 'HybridLaunchArgs' } })
@Android({ language: 'kotlin', implementation: { className: 'HybridLaunchArgs' } })
export declare class LaunchArgs extends HybridObject {
  public constructor()
  /** The argument's value, or '' when the app was launched without it. */
  get(name: string): string
}
