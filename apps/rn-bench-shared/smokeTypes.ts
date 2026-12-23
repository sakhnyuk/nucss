// Types of the React Native Fabric runtime smoke shared by apps/rn-full-bench and apps/rn-lite-bench.
// The host side (scripts/ci/rn-smoke-report.ts) reads the JSON these describe.

export type SmokeTarget = 'rn-full' | 'rn-lite';

export interface SmokeCheck {
  name: string;
  ok: boolean;
  expected?: unknown;
  actual?: unknown;
}

export interface SmokeCaseResult {
  id: string;
  title: string;
  status: 'pass' | 'fail';
  durationMs: number;
  checks: SmokeCheck[];
  /** Structural counters the case read from `__nucRn.getMetrics()`, by name. */
  metrics: Record<string, number>;
  error?: string;
}

export interface SmokeRunOutput {
  schema: 1;
  target: SmokeTarget;
  platform: string;
  rnVersion: string;
  pixelRatio: number;
  window: { width: number; height: number };
  durationMs: number;
  cases: SmokeCaseResult[];
  /** A JS error outside any case, or a runtime that is not installed. */
  fatal?: string;
}

/** What the apps' native `NucBench1000` module offers the smoke. */
export interface SmokeNativeModule {
  writeResult(filename: string, contents: string): Promise<string>;
  logLine(message: string): void;
  probeView(tag: number): Promise<SmokeViewProbe>;
  /** Android only: a touch on the root view at the center of the view with `tag`. */
  touchView?(tag: number, phase: 'down' | 'up'): Promise<boolean>;
}

/** What the platform's view hierarchy holds for a React tag. */
export interface SmokeViewProbe {
  mounted: boolean;
  className?: string;
  /** iOS: the class names of the view layer's sublayers. Android: empty. */
  sublayers?: string[];
  /** Android: the class names of the background and foreground drawables (`''` when none). */
  background?: string;
  foreground?: string;
  alpha?: number;
  /** `'#rrggbbaa'`, or `''` when the view has no background color. */
  backgroundColor?: string;
  childCount?: number;
  /** Full on iOS: native subview tags in UIKit stacking order. */
  childTags?: number[];
  /** Size in physical pixels. */
  widthPx?: number;
  heightPx?: number;
}

export interface SmokeCommitSample {
  commitIndex: number;
  propsCloned: number;
  fastPathCloned: number;
  newNodes?: number;
  pendingMetaSweepIterations?: number;
  layout?: {
    measureCalls: number;
    layoutCalls: number;
    foreignLeafProbes: number;
    foreignLeafCacheHits: number;
    foreignLeafReLayouts: number;
    foreignLeafReuses: number;
    cssChildClones: number;
    cssChildInPlace: number;
    followUpCommitsScheduled: number;
  };
}

/** Sums over the commits of one window (`SmokeMetricsWindow`). */
export interface SmokeMetricsSums {
  commits: number;
  propsCloned: number;
  fastPathCloned: number;
  newNodes: number;
  pendingMetaSweepIterations: number;
  maxPendingMetaSweepIterations: number;
  measureCalls: number;
  layoutCalls: number;
  foreignLeafProbes: number;
  foreignLeafCacheHits: number;
  foreignLeafReLayouts: number;
  foreignLeafReuses: number;
  cssChildClones: number;
  cssChildInPlace: number;
  followUpCommitsScheduled: number;
  /** The window held more commits than the runtime's ring keeps: the sums miss some. */
  ringOverflow: number;
}

export interface SmokeCssView {
  hasState: boolean;
  yogaPassthrough: boolean;
  yogaBlock: boolean;
  nativePaint: boolean;
  islandRoot: boolean;
  formsView: boolean;
}

export interface SmokeInspection {
  found: boolean;
  tag: number;
  className: string;
  backgroundColor: number;
  firstSeenCommit: number;
  firstStyledCommit: number;
  cssView: SmokeCssView | null;
}
