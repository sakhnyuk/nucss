// The screens' own arithmetic: overlapping events in columns (Day), the gauge's caps (Training).
import { expect, test } from 'bun:test'
import { columns, type DayEvent } from '../src/blocks/day/data'
import { cap } from '../src/blocks/training/gauge'

const ev = (id: string, start: number, end: number): DayEvent => ({ id, title: id, start, end, hue: 'blue' })

test('events that overlap share the width; one that starts after a column ends takes that column', () => {
  // 9:00-9:30 and 9:00-10:30 overlap; 9:45-10:15 starts after the first ended: two columns, not three.
  const c = columns([ev('stand-up', 9, 9.5), ev('review', 9, 10.5), ev('call', 9.75, 10.25)])
  expect(Object.fromEntries(c)).toEqual({
    review: { column: 0, of: 2 },
    'stand-up': { column: 1, of: 2 },
    call: { column: 1, of: 2 },
  })
})

test('a cluster ends where no event overlaps the next: separate clusters keep their own column counts', () => {
  const c = columns([ev('a', 8, 9), ev('b', 8.5, 9.5), ev('c', 10, 11)])
  expect([c.get('a'), c.get('b'), c.get('c')]).toEqual([{ column: 0, of: 2 }, { column: 1, of: 2 }, { column: 0, of: 1 }])
})

test('three events at once: three columns', () => {
  const c = columns([ev('a', 15.5, 17), ev('b', 15.5, 16), ev('c', 15.75, 16.25)])
  expect([c.get('a')!.of, c.get('b')!.of, c.get('c')!.of]).toEqual([3, 3, 3])
  expect(new Set([c.get('a')!.column, c.get('b')!.column, c.get('c')!.column]).size).toBe(3)
})

test('a cap sits on the ring\'s middle line: at the start (225°, lower left) and at a full turn (135°, lower right)', () => {
  const r = 130
  const d = r - 10
  const s = Math.SQRT1_2 * d
  const round = (p: { left: number; top: number }) => [Math.round(p.left * 100) / 100, Math.round(p.top * 100) / 100]
  expect(round(cap(r, 0))).toEqual([Math.round((r - s - 10) * 100) / 100, Math.round((r + s - 10) * 100) / 100])
  expect(round(cap(r, 1))).toEqual([Math.round((r + s - 10) * 100) / 100, Math.round((r + s - 10) * 100) / 100])
  // Halfway through the arc (225 + 135 = 360°): straight up.
  expect(round(cap(r, 0.5))).toEqual([r - 10, Math.round((r - d - 10) * 100) / 100])
})
