import type { BlockIconName } from '../../../components/BlockIcon';

export const rings = [
  { id: 'effort', label: 'Effort', value: 0.72, detail: '72 of 100', r: 130 },
  { id: 'rest', label: 'Rest', value: 0.58, detail: '7 h 12 m', r: 104 },
  { id: 'move', label: 'Move', value: 0.86, detail: '8,640 steps', r: 78 },
] as const;

export const week = [
  { day: 'M', effort: 54 },
  { day: 'T', effort: 81 },
  { day: 'W', effort: 38 },
  { day: 'T', effort: 66 },
  { day: 'F', effort: 92 },
  { day: 'S', effort: 45 },
  { day: 'S', effort: 72, today: true },
];

export const zones = [
  { id: 'z1', label: 'Easy', minutes: 34 },
  { id: 'z2', label: 'Steady', minutes: 41 },
  { id: 'z3', label: 'Tempo', minutes: 22 },
  { id: 'z4', label: 'Hard', minutes: 11 },
  { id: 'z5', label: 'Max', minutes: 4 },
];

export const stats: {
  icon: BlockIconName;
  label: string;
  value: string;
  unit: string;
  status: string;
  tone: 'good' | 'ok' | 'low';
}[] = [
  { icon: 'heart-pulse', label: 'Resting HR', value: '52', unit: 'bpm', status: 'Usual', tone: 'ok' },
  { icon: 'activity', label: 'HRV', value: '64', unit: 'ms', status: 'Above usual', tone: 'good' },
  { icon: 'moon', label: 'Sleep', value: '7:12', unit: 'h', status: 'Short', tone: 'low' },
  { icon: 'flame', label: 'Streak', value: '12', unit: 'days', status: 'Best this year', tone: 'good' },
];

export const sessionColors = {
  effort: '#d95d2b',
  rest: '#2fa070',
  move: '#6f5cd6',
} as const;

export const sessions: {
  icon: BlockIconName;
  name: string;
  detail: string;
  hue: 'effort' | 'rest' | 'move';
  bars: number[];
}[] = [
  { icon: 'bike', name: 'Evening ride', detail: 'Today · 48 min · 21.4 km', hue: 'effort', bars: [30, 55, 80, 65, 90, 45] },
  { icon: 'footprints', name: 'Lunch walk', detail: 'Today · 32 min · 2.9 km', hue: 'move', bars: [40, 45, 50, 42, 48, 44] },
  { icon: 'dumbbell', name: 'Strength', detail: 'Yesterday · 40 min', hue: 'effort', bars: [70, 20, 75, 25, 80, 30] },
  { icon: 'timer', name: 'Mobility', detail: 'Thu · 15 min', hue: 'rest', bars: [20, 25, 22, 28, 24, 20] },
];
