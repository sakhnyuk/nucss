import { findNodeHandle } from 'react-native';
import type { NucRnCommitMetrics, NucRnRuntime, NucRnRuntimeMetrics } from '@nucss/rn-lite';

export interface NodeInspectionResult {
  found: boolean;
  tag: number;
  surfaceId: number;
  componentName: string;
  className: string;
  inlineStyleKeys: string;
  inlineFlags: number;
  shadowNativeId: string;
  platformNativeId: string | null;
  presentLayoutMask: number;
  presentVisualMask: number;
  presentTextMask: number;
  appliedVisualMask: number;
  watchedStates: number;
  backgroundColor: number;
  color: number;
  tintColor: number;
  forcedNonCollapsable: boolean;
  firstSeenCommit: number;
  firstStyledCommit: number;
}

export interface ExtendedNucRnRuntime extends NucRnRuntime {
  inspectNode?: (tag: number, surfaceId?: number) => NodeInspectionResult | null;
  log?: (msg: string) => void;
}

export interface ExtendedNucRnMetrics extends NucRnRuntimeMetrics {
  lastCommitLayoutChanged?: number;
}

export function getBenchRuntime(): ExtendedNucRnRuntime | undefined {
  return (globalThis as { __nucRn?: ExtendedNucRnRuntime }).__nucRn;
}

export function benchLog(line: string): void {
  const rt = getBenchRuntime();
  if (rt?.log) {
    rt.log(line);
  } else {
    console.log(line);
  }
}

export function getBenchMetrics(): ExtendedNucRnMetrics | null {
  const rt = getBenchRuntime();
  if (!rt) return null;
  return rt.getMetrics() as ExtendedNucRnMetrics;
}

export function extractReactTag(ref: unknown): number | null {
  if (!ref || typeof ref !== 'object') return null;
  try {
    const handle = findNodeHandle(ref as Parameters<typeof findNodeHandle>[0]);
    if (typeof handle === 'number' && handle > 0) return handle;
  } catch {
    // Fallback below.
  }
  const r = ref as Record<string, unknown>;
  if (typeof r._nativeTag === 'number') return r._nativeTag;
  const inst = r.__internalInstanceHandle as Record<string, unknown> | undefined;
  const stateNode = inst?.stateNode as Record<string, unknown> | undefined;
  if (typeof stateNode?.canonical === 'object' && stateNode.canonical != null) {
    const canon = stateNode.canonical as Record<string, unknown>;
    if (typeof canon._nativeTag === 'number') return canon._nativeTag;
  }
  if (typeof r.nativeTag === 'number') return r.nativeTag;
  return null;
}

export function percentile(values: number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return sorted[idx]!;
}

export function formatHexColor(argb: number): string {
  return '#' + (argb >>> 0).toString(16).padStart(8, '0');
}

export function summarizeCommits(commits: NucRnCommitMetrics[]): {
  count: number;
  p50Us: number;
  p95Us: number;
  maxUs: number;
  totalFastPath: number;
  totalCloned: number;
} {
  const times = commits.map((c) => c.totalUs);
  return {
    count: commits.length,
    p50Us: percentile(times, 50),
    p95Us: percentile(times, 95),
    maxUs: times.length > 0 ? Math.max(...times) : 0,
    totalFastPath: commits.reduce((acc, c) => acc + c.fastPathCloned, 0),
    totalCloned: commits.reduce((acc, c) => acc + c.propsCloned, 0),
  };
}
