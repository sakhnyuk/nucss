// shadcn/ui's Slider: a track, the range up to the value, and a thumb. Dragged with NitroUI's pan gesture recognizer:
// the value follows the finger's movement over the track's width. The range's width and the thumb's place are inline
// layout values, as Radix sets them in its inline style.
import { PanGestureRecognizer, GestureRecognizerState } from 'nitro-ui-renderer'
import { View } from '@nucss/nitro-ui'
import { useMemo, useRef } from 'react'
import { cn } from './cn'
import { useControllable } from './state'

type Frameable = { getFrame(): { width: number } }

export function Slider({
  value,
  defaultValue = 50,
  min = 0,
  max = 100,
  step = 1,
  onValueChange,
  className,
}: {
  value?: number
  defaultValue?: number
  min?: number
  max?: number
  step?: number
  onValueChange?: (value: number) => void
  className?: string
}) {
  const [current, set] = useControllable(value, defaultValue, onValueChange)
  const latest = useRef({ current, set, min, max, step })
  latest.current = { current, set, min, max, step }
  const track = useRef<Frameable | null>(null)
  const start = useRef(current)
  const pan = useMemo(() => {
    const g = new PanGestureRecognizer()
    g.onPan = (recognizer, view) => {
      const l = latest.current
      if (recognizer.state === GestureRecognizerState.Began) start.current = l.current
      const width = track.current?.getFrame().width ?? 1
      const dx = recognizer.translation(view).x
      const raw = start.current + (dx / width) * (l.max - l.min)
      const stepped = Math.round(raw / l.step) * l.step
      const next = Math.max(l.min, Math.min(l.max, stepped))
      if (next !== l.current) l.set(next)
    }
    return g
  }, [])
  const percent = ((current - min) / (max - min)) * 100
  return (
    <View gestureRecognizers={[pan]} aria-valuenow={current} className={cn('relative flex h-11 w-full flex-row items-center', className)}>
      <View ref={(r: unknown) => { track.current = r as Frameable | null }} className="relative h-1.5 w-full grow overflow-hidden rounded-full bg-muted">
        <View className="absolute h-full bg-primary" layout={{ width: `${percent}%` }} />
      </View>
      <View
        className="absolute size-5 rounded-full border border-primary bg-white shadow-sm"
        layout={{ left: `${percent}%`, marginLeft: -10 }}
      />
    </View>
  )
}
