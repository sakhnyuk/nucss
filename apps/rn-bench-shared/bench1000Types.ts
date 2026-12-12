// Shared type definitions and JSON v1 schema for the React Native 1000-card benchmark.

export type Bench1000Target = 'rn-full' | 'rn-lite' | 'rn-stock';

export type Bench1000Mode = 'flex' | 'grid';

export type Bench1000ModeOption = 'flex' | 'grid' | 'both';

export type Bench1000StepName =
  | 'mount'
  | 'relayout all'
  | 'one card'
  | 'all cards padding'
  | 'theme flip'
  | 'resize'
  | 'unmount';

export interface Bench1000ListState {
  show: boolean;
  n: number;
  mode: Bench1000Mode;
  wide: boolean;
  bump: boolean;
  allPad: boolean;
  resized: boolean;
  dark: boolean;
}

export interface Bench1000LaunchConfig {
  autoRun: boolean;
  runs: number;
  sizes: number[];
  modeOption: Bench1000ModeOption;
  only: string;
  delayMs: number;
  resultFile: string;
}

export interface Bench1000CommitSample {
  commitIndex: number;
  totalNodes: number;
  visitedNodes: number;
  skippedSubtrees: number;
  changedNodes: number;
  propsCloned: number;
  fastPathCloned: number;
  totalUs: number;
  diffWalkUs: number;
  engineUs: number;
  cloneUs: number;
  wasSkippedFastPath: boolean;
}

export interface Bench1000CommitSummary {
  sampleCount: number;
  p50Us: number;
  p10Us?: number;
  p90Us?: number;
  p95Us: number;
  maxUs: number;
  avgDiffWalkUs: number;
  avgEngineUs: number;
  avgCloneUs: number;
  totalPropsCloned: number;
  totalFastPathCloned: number;
}

export interface Bench1000MetricSummary {
  p50: number;
  p95: number;
  max: number;
  p10: number;
  p90: number;
  samples: number[];
}

export interface Bench1000StepResult {
  step: Bench1000StepName;
  jsCommitMs: Bench1000MetricSummary;
  wallMs: Bench1000MetricSummary;
  commitHook: Bench1000CommitSummary | null;
}

export interface Bench1000FrameSummary {
  source: 'cadisplaylink' | 'choreographer' | 'gfxinfo' | 'none';
  targetFps: number;
  totalFrames: number;
  droppedFrames: number;
  jankyPct: number;
  frameP50Ms: number;
  frameP90Ms: number;
  frameP95Ms: number;
  worstFrameMs: number;
  /** Number of frames in the PROFILEDATA ring buffer sample (Android gfxinfo, typically <=120). */
  profiledFrames?: number;
  over16msPct?: number;
  cmdP50Ms?: number;
  cmdP90Ms?: number;
}

export interface Bench1000CaseResult {
  cards: number;
  variant: string;
  mode: Bench1000Mode;
  expectedElements: number;
  observedNodeCount: number | null;
  ruleCount: number | null;
  firstRunMountJsMs: number;
  firstRunMountWallMs: number;
  /** Legacy alias kept optional for backward-compatible parsing of earlier JSON files. */
  coldMountJsMs?: number;
  /** Legacy alias kept optional for backward-compatible parsing of earlier JSON files. */
  coldMountWallMs?: number;
  steps: Record<Bench1000StepName, Bench1000StepResult>;
  frames: Bench1000FrameSummary;
}

export interface Bench1000RunOutput {
  format: 1;
  target: Bench1000Target;
  label: string;
  platform: string;
  runs: number;
  sizes: number[];
  timestamp: string;
  error?: string;
  results: Bench1000CaseResult[];
}

export interface Bench1000NativeReporter {
  writeResult?: (filename: string, contents: string) => Promise<string> | void;
  startFrameMonitor?: () => void;
  stopFrameMonitor?: () => Promise<Partial<Bench1000FrameSummary> | null>;
  logLine?: (message: string) => void;
}

export interface Bench1000RuntimeLike {
  getMetrics?: () => {
    ruleCount?: number;
    nodeCount?: number;
    lastCommits?: Bench1000CommitSample[];
  };
  resetMetrics?: () => void;
  setRootAttr?: (key: string, value: string) => void;
  log?: (message: string) => void;
}
