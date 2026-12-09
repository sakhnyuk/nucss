import React, { memo, useMemo, useRef, useState } from 'react';
import { Pressable, ScrollView, Text, View } from 'react-native';
import {
  benchLog,
  getBenchMetrics,
  getBenchRuntime,
  summarizeCommits,
} from '../benchDiagnostics';

const BenchGrid = memo(function BenchGrid({ count }: { count: number }) {
  const items = useMemo(() => Array.from({ length: count }, (_, i) => i), [count]);
  return (
    <View className="flex-row flex-wrap gap-1 mt-2">
      {items.map((i) => (
        <View key={i} className="bench-cell">
          <Text className="bench-cell-text">{i}</Text>
        </View>
      ))}
    </View>
  );
});

export function ScreenBenchB5() {
  const [cellCount, setCellCount] = useState<250 | 500>(500);
  const [unrelatedTick, setUnrelatedTick] = useState(0);
  const [resultText, setResultText] = useState('Ready for B5 benchmarks');
  const runningRef = useRef(false);

  const runSkipBench = (disableSkip: boolean) => {
    const rt = getBenchRuntime();
    if (!rt || runningRef.current) return;
    runningRef.current = true;
    rt.setDisableSkip?.(disableSkip);
    rt.resetMetrics?.();

    const label = disableSkip ? 'NO-SKIP' : 'SKIP-ON';
    let step = 0;
    const totalSteps = 100;

    const next = () => {
      if (step < totalSteps) {
        step += 1;
        setUnrelatedTick((t) => t + 1);
        requestAnimationFrame(next);
        return;
      }
      setTimeout(() => {
        const metrics = getBenchMetrics();
        const commits = (metrics?.lastCommits ?? []).filter((c) => c.changedNodes === 0);
        const slice = commits.slice(-totalSteps);
        const s = summarizeCommits(slice);
        const nodes = metrics?.nodeCount ?? 0;
        const line =
          `[B5 ${label} cells=${cellCount} nodes=${nodes}] samples=${s.count} ` +
          `p50=${s.p50Us.toFixed(1)}us p95=${s.p95Us.toFixed(1)}us max=${s.maxUs.toFixed(1)}us`;
        setResultText(line);
        benchLog(line);
        rt.setDisableSkip?.(false);
        runningRef.current = false;
      }, 100);
    };
    requestAnimationFrame(next);
  };

  // Pure Theme 5x benchmark: strictly 5 theme-switch commits with NO unrelated React state commits!
  const runTheme5x = () => {
    const rt = getBenchRuntime();
    if (!rt || runningRef.current) return;
    runningRef.current = true;
    rt.setDisableSkip?.(false);

    const beforeCommits = getBenchMetrics()?.lastCommits ?? [];
    const beforeIdx =
      beforeCommits.length > 0 ? beforeCommits[beforeCommits.length - 1]!.commitIndex : 0;

    let step = 0;
    const toggleNext = () => {
      if (step < 5) {
        const nextTheme = step % 2 === 0 ? 'dark' : 'light';
        rt.setRootAttr('data-theme', nextTheme);
        step += 1;
        setTimeout(toggleNext, 80);
        return;
      }
      setTimeout(() => {
        const metrics = getBenchMetrics();
        const themeCommits = (metrics?.lastCommits ?? []).filter(
          (c) => c.commitIndex > beforeIdx && c.changedNodes > 0,
        );
        const s = summarizeCommits(themeCommits);
        const nodes = metrics?.nodeCount ?? 0;
        const avgWalk =
          themeCommits.length > 0
            ? themeCommits.reduce((a, c) => a + c.diffWalkUs, 0) / themeCommits.length
            : 0;
        const avgEng =
          themeCommits.length > 0
            ? themeCommits.reduce((a, c) => a + c.engineUs, 0) / themeCommits.length
            : 0;
        const avgClone =
          themeCommits.length > 0
            ? themeCommits.reduce((a, c) => a + c.cloneUs, 0) / themeCommits.length
            : 0;
        const line =
          `[B5 THEME-5X cells=${cellCount} nodes=${nodes}] samples=${s.count} ` +
          `p50=${s.p50Us.toFixed(1)}us (${(s.p50Us / 1000).toFixed(2)}ms) ` +
          `p95=${s.p95Us.toFixed(1)}us (${(s.p95Us / 1000).toFixed(2)}ms) ` +
          `avg(w/e/c)=${avgWalk.toFixed(0)}/${avgEng.toFixed(0)}/${avgClone.toFixed(0)}us ` +
          `fastPath=${s.totalFastPath}/${s.totalCloned} layoutChanged=${metrics?.lastCommitLayoutChanged ?? 0}`;
        setResultText(line);
        benchLog(line);
        runningRef.current = false;
      }, 150);
    };
    toggleNext();
  };

  return (
    <ScrollView className="flex-1 p-3" contentContainerStyle={{ gap: 10, paddingBottom: 24 }}>
      <View className="card">
        <Text className="card-title">B5 + #7: Performance ({cellCount} cells / ~{cellCount * 2} nodes)</Text>
        <Text className="card-muted">Unrelated tick: {unrelatedTick}</Text>
        <View className="flex-row flex-wrap gap-2 mt-2">
          <Pressable
            className="btn-press"
            onPress={() => setCellCount((n) => (n === 500 ? 250 : 500))}
          >
            <Text className="btn-press-text">Toggle Size ({cellCount * 2}n)</Text>
          </Pressable>
          <Pressable className="btn-press" onPress={() => runSkipBench(false)}>
            <Text className="btn-press-text">SKIP-ON 100x</Text>
          </Pressable>
          <Pressable className="btn-press" onPress={() => runSkipBench(true)}>
            <Text className="btn-press-text">NO-SKIP 100x</Text>
          </Pressable>
          <Pressable className="btn-press" onPress={runTheme5x}>
            <Text className="btn-press-text">Theme 5x</Text>
          </Pressable>
        </View>
        <Text className="card-muted mt-2" selectable>
          {resultText}
        </Text>
      </View>

      <BenchGrid count={cellCount} />
    </ScrollView>
  );
}
