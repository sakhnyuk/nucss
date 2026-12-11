import React, { memo, useMemo, useRef, useState } from 'react';
import { Pressable, ScrollView, Text, View } from 'react-native';
import {
  benchLog,
  getBenchMetrics,
  getBenchRuntime,
  summarizeCommits,
} from '../benchDiagnostics';

interface Props {
  theme: 'light' | 'dark';
  onToggleTheme: () => void;
}

const BenchCards = memo(function BenchCards({
  count,
  layout,
}: {
  count: number;
  layout: 'grid' | 'flex';
}) {
  const items = useMemo(() => Array.from({ length: count }, (_, i) => i), [count]);
  return (
    <View className={layout === 'grid' ? 'bench-grid' : 'bench-flex'}>
      {items.map((i) => (
        <View
          key={i}
          className={i % 4 === 0 ? 'bench-card bench-card-accent' : 'bench-card'}
        >
          <Text className="bench-card-text">#{i}</Text>
        </View>
      ))}
    </View>
  );
});

export function ScreenBench({ theme, onToggleTheme }: Props) {
  const [cardCount, setCardCount] = useState<240 | 400>(240);
  const [layoutMode, setLayoutMode] = useState<'grid' | 'flex'>('grid');
  const [narrow, setNarrow] = useState(false);
  const [resultText, setResultText] = useState('Ready: 240+ Taffy cards');
  const runningRef = useRef(false);

  const runThemeBench = () => {
    const rt = getBenchRuntime();
    if (!rt || runningRef.current) return;
    runningRef.current = true;
    rt.resetMetrics?.();

    let step = 0;
    const next = () => {
      if (step < 6) {
        const nextTheme = step % 2 === 0 ? 'dark' : 'light';
        rt.setRootAttr('data-theme', nextTheme);
        step += 1;
        setTimeout(next, 90);
        return;
      }
      setTimeout(() => {
        const metrics = getBenchMetrics();
        const commits = (metrics?.lastCommits ?? []).filter((c) => c.changedNodes > 0);
        const s = summarizeCommits(commits);
        const line =
          `[RN-FULL THEME cards=${cardCount} mode=${layoutMode} nodes=${metrics?.nodeCount ?? 0}] ` +
          `samples=${s.count} p50=${(s.p50Us / 1000).toFixed(2)}ms p95=${(s.p95Us / 1000).toFixed(2)}ms ` +
          `max=${(s.maxUs / 1000).toFixed(2)}ms`;
        setResultText(line);
        benchLog(line);
        runningRef.current = false;
      }, 140);
    };
    next();
  };

  const runResizeBench = () => {
    if (runningRef.current) return;
    runningRef.current = true;
    const rt = getBenchRuntime();
    rt?.resetMetrics?.();

    const started = Date.now();
    let step = 0;
    const next = () => {
      if (step < 6) {
        step += 1;
        setNarrow((v) => !v);
        requestAnimationFrame(next);
        return;
      }
      setTimeout(() => {
        const elapsedMs = Date.now() - started;
        const metrics = getBenchMetrics();
        const commits = (metrics?.lastCommits ?? []).filter((c) => c.totalUs > 0);
        const s = summarizeCommits(commits);
        const line =
          `[RN-FULL RESIZE cards=${cardCount} mode=${layoutMode}] ` +
          `6x wall=${elapsedMs.toFixed(1)}ms commit p50=${(s.p50Us / 1000).toFixed(2)}ms ` +
          `p95=${(s.p95Us / 1000).toFixed(2)}ms`;
        setResultText(line);
        benchLog(line);
        runningRef.current = false;
      }, 120);
    };
    requestAnimationFrame(next);
  };

  return (
    <ScrollView className="screen-scroll" contentContainerClassName="screen-content">
      <View className="section-card">
        <Text className="section-title">
          Stress Bench ({cardCount} cards, {layoutMode}, theme={theme})
        </Text>
        <View className="btn-row">
          <Pressable
            className="action-btn"
            onPress={() => setLayoutMode((m) => (m === 'grid' ? 'flex' : 'grid'))}
          >
            <Text className="action-btn-text">Mode: {layoutMode}</Text>
          </Pressable>
          <Pressable
            className="action-btn-secondary"
            onPress={() => setCardCount((c) => (c === 240 ? 400 : 240))}
          >
            <Text className="action-btn-secondary-text">Cards: {cardCount}</Text>
          </Pressable>
          <Pressable className="action-btn-secondary" onPress={() => setNarrow((v) => !v)}>
            <Text className="action-btn-secondary-text">
              Width: {narrow ? '240px' : '100%'}
            </Text>
          </Pressable>
          <Pressable className="action-btn-secondary" onPress={onToggleTheme}>
            <Text className="action-btn-secondary-text">Flip Theme</Text>
          </Pressable>
        </View>
        <View className="btn-row">
          <Pressable className="action-btn" onPress={runThemeBench}>
            <Text className="action-btn-text">Run Theme 6x</Text>
          </Pressable>
          <Pressable className="action-btn" onPress={runResizeBench}>
            <Text className="action-btn-text">Run Resize 6x</Text>
          </Pressable>
        </View>
        <View className="diag-box">
          <Text className="diag-text">{resultText}</Text>
        </View>
      </View>

      <View className={narrow ? 'bench-container-narrow' : 'bench-container-wide'}>
        <BenchCards count={cardCount} layout={layoutMode} />
      </View>
    </ScrollView>
  );
}
