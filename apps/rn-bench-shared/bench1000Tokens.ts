// Canonical card design tokens and geometry matching bench/src/bench/BenchScreen.tsx and
// bench/src/gallery/css/12-bench.css so @nucss/rn, @nucss/rn-lite, and stock StyleSheet
// render identical card trees and visual styling.

import type { Bench1000StepName } from './bench1000Types';

export const BENCH_1000_DEFAULT_SIZES: readonly number[] = [200, 1000];
export const BENCH_1000_DEFAULT_RUNS = 7;

export const BENCH_1000_STEPS: readonly Bench1000StepName[] = [
  'mount',
  'relayout all',
  'one card',
  'all cards padding',
  'theme flip',
  'resize',
  'unmount',
];

export const BENCH_1000_SETTLE_BEFORE_MOUNT_MS = 50;
export const BENCH_1000_SETTLE_BETWEEN_STEPS_MS = 30;
export const BENCH_1000_RESULT_FILENAME = 'nuc-bench-1000.json';
export const BENCH_1000_CONFIG_FILENAME = 'nuc-bench-1000-config.json';

export const BENCH_1000_GEOMETRY = {
  listPadding: 12,
  listWidePaddingHorizontal: 28,
  listGap: 8,
  listResizedWidth: 300,
  cardPadding: 12,
  cardPaddedPadding: 20,
  cardGap: 10,
  cardRadius: 12,
  avatarSize: 40,
  avatarRadius: 20,
  colGap: 2,
  titleFontSize: 16,
  titleFontWeight: '600' as const,
  subFontSize: 13,
  badgeSize: 24,
  badgeRadius: 12,
  badgeEvery: 3,
} as const;

export const BENCH_1000_PALETTE = {
  light: {
    screenBg: '#ffffff',
    cardBg: '#f0f0f3',
    titleColor: '#000000',
    subColor: '#8b8d98',
    avatarBg: '#5b8def',
    badgeBg: '#e5484d',
  },
  dark: {
    screenBg: '#0f172a',
    cardBg: '#1e293b',
    titleColor: '#f8fafc',
    subColor: '#94a3b8',
    avatarBg: '#38bdf8',
    badgeBg: '#fb7185',
  },
} as const;

export function bench1000CardTitle(index: number): string {
  return `Card title number ${index}`;
}

export function bench1000CardSubtitle(index: number): string {
  return `A subtitle with a few more words to wrap ${index}`;
}

export function bench1000HasBadge(index: number): boolean {
  return index % BENCH_1000_GEOMETRY.badgeEvery === 0;
}

/**
 * Number of non-RawText Fabric elements for `n` cards:
 * 1 wrapper (`b1k-wrap`) + 1 list (`b1k-list`) + n * (card + avatar + column + title + subtitle) + ceil(n / 3) badges.
 */
export function bench1000ExpectedElements(n: number): number {
  if (n <= 0) return 0;
  return 2 + n * 5 + Math.ceil(n / BENCH_1000_GEOMETRY.badgeEvery);
}
