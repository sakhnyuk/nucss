// Shared parts of the nucss gallery (the bench app's reference pages).
//
// Every color, radius and font here comes from CSS (css/00-gallery.css): no `style` prop, no text color or font props.
import { TapGestureRecognizer } from 'nitro-ui-renderer'
import { Text, View, type ViewProps } from '@nucss/nitro-ui'
import { useMemo, type ReactNode } from 'react'

/** The gallery's palette: each has a `fill-<tone>` class in css/00-gallery.css. */
export type Tone = 'blue' | 'red' | 'green' | 'orange' | 'purple' | 'teal' | 'gray' | 'soft' | 'softer'

/**
 * A tap on a view: NitroUI's tap recognizer, which fails when the finger moves, so a scroll view takes a drag that
 * starts on the view. (A long press with no delay was recognized at the touch and pressed the view on lift after a
 * drag, with the scroll view blocked.)
 */
export function useTap(onTap: () => void) {
  return useMemo(() => {
    const gesture = new TapGestureRecognizer()
    gesture.onTap = () => onTap()
    return gesture
  }, [onTap])
}

/** A view that calls `onTap`; its className and style are the caller's. */
export function Tap({ onTap, ...props }: ViewProps & { onTap: () => void }) {
  const tap = useTap(onTap)
  return <View {...props} gestureRecognizers={[tap]} />
}

/** A small white label inside a filled box. */
export function Label({ children }: { children: string }) {
  return (
    <Text className="label">
      {children}
    </Text>
  )
}

export function Button({ title, onTap, tone = 'red' }: { title: string; onTap: () => void; tone?: Tone }) {
  return (
    <Tap className={`button fill-${tone}`} onTap={onTap}>
      <Text>
        {title}
      </Text>
    </Tap>
  )
}

/** A row of buttons that wraps. */
export function Buttons({ children }: { children: ReactNode }) {
  return <View className="buttons">{children}</View>
}

/** A titled block of a page: what CSS feature it shows and what to tap. */
export function Section({ title, note, children }: { title: string; note?: string; children?: ReactNode }) {
  return (
    <View className="section">
      <Text className="h">{title}</Text>
      {note ? (
        <Text className="note">{note}</Text>
      ) : null}
      {children}
    </View>
  )
}

/** CSS source shown on a page, as plain small text. */
export function Code({ children }: { children: string }) {
  return (
    <Text className="code">{children}</Text>
  )
}

/** A page's frame: its intro line and its sections. */
export function Page({ intro, className, children }: { intro: string; className?: string; children: ReactNode }) {
  return (
    <View className={className ? `page ${className}` : 'page'}>
      <Text className="intro">{intro}</Text>
      {children}
    </View>
  )
}
