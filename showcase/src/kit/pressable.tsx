// A view that can be pressed: NitroUI's tap recognizer (UIKit's UITapGestureRecognizer; on Android a tap that fails
// past the touch slop): a finger that moves before it lifts is no tap, and the scroll view the view is in takes the
// gesture, as a native button and React Native's Pressable do. A long press after its delay for `onLongPress`. (A
// long press with no delay, the first version, was recognized at the touch: moving no longer failed it, the scroll
// view never got the gesture and the lift pressed the button.) Given `disabled`, the view is a control as a <button>
// is: `:disabled` / `:enabled` match it (Tailwind's `disabled:`), and while disabled it takes no presses (nucss
// detaches its recognizers; docs/SELECTORS.md). `data-disabled` is set too, as Radix's parts set it (`data-[disabled]:`).
import { GestureRecognizerState, LongPressGestureRecognizer, TapGestureRecognizer } from 'nitro-ui-renderer'
import { View, type ViewProps } from '@nucss/nitro-ui'
import { useMemo, useRef, type Ref } from 'react'
import type { ViewRef } from 'nitro-ui-renderer'

export type PressableProps = ViewProps & {
  /** The native view (its frame in the window, for an anchored overlay). */
  ref?: Ref<ViewRef>
  onPress?: () => void
  onLongPress?: () => void
  disabled?: boolean
}

export function Pressable({ onPress, onLongPress, disabled, ...props }: PressableProps) {
  // The latest handlers, read when the gesture ends: the recognizers are made once.
  const handlers = useRef({ onPress, onLongPress, disabled })
  handlers.current = { onPress, onLongPress, disabled }
  const gestures = useMemo(() => {
    const tap = new TapGestureRecognizer()
    tap.onTap = () => {
      const h = handlers.current
      if (!h.disabled) h.onPress?.()
    }
    return [tap]
  }, [])
  const long = useMemo(() => {
    const g = new LongPressGestureRecognizer()
    g.onLongPress = ({ state }) => {
      const h = handlers.current
      if (state === GestureRecognizerState.Began && !h.disabled) h.onLongPress?.()
    }
    return g
  }, [])
  const recognizers = onLongPress === undefined ? gestures : [long, ...gestures]
  return (
    <View {...props} disabled={disabled} data-disabled={disabled === true ? '' : undefined} gestureRecognizers={recognizers} />
  )
}
