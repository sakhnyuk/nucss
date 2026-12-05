// A value a component holds itself unless its caller does (Radix's controlled / uncontrolled props): `value` and
// `onValueChange` from the caller win; without `value` the component keeps its own, starting from `defaultValue`.
import { useCallback, useState } from 'react'

export function useControllable<T>(value: T | undefined, defaultValue: T, onChange?: (next: T) => void): [T, (next: T) => void] {
  const [own, setOwn] = useState(defaultValue)
  const controlled = value !== undefined
  const current = controlled ? value : own
  const set = useCallback(
    (next: T) => {
      if (!controlled) setOwn(next)
      onChange?.(next)
    },
    [controlled, onChange],
  )
  return [current, set]
}
