import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { NativeModules, Platform, Pressable, ScrollView, Text, View } from 'react-native';
import {
  INITIAL_BENCH_1000_LIST_STATE,
  nowMs,
  runBench1000Suite,
  waitForPresentedFrame,
  type Bench1000StepMeasureResult,
} from '../../rn-bench-shared/bench1000Runner';
import {
  bench1000CardSubtitle,
  bench1000CardTitle,
  bench1000HasBadge,
} from '../../rn-bench-shared/bench1000Tokens';
import type {
  Bench1000LaunchConfig,
  Bench1000ListState,
  Bench1000NativeReporter,
} from '../../rn-bench-shared/bench1000Types';
import { darkBenchStyles, lightBenchStyles } from './benchStyles';

interface Props {
  launchConfig: Bench1000LaunchConfig;
  onThemeChange: (dark: boolean) => void;
}

function StockCardsList({ state }: { state: Bench1000ListState }) {
  const styles = state.dark ? darkBenchStyles : lightBenchStyles;

  return (
    <View style={state.resized ? styles.wrapResized : styles.wrap}>
      <View style={state.wide ? styles.listWide : styles.list}>
        {Array.from({ length: state.n }, (_, i) => {
          const isPadded = state.allPad || (state.bump && i === 0);
          return (
            <View key={i} style={isPadded ? styles.cardPadded : styles.card}>
              <View style={styles.avatar} />
              <View style={styles.col}>
                <Text style={styles.title}>{bench1000CardTitle(i)}</Text>
                <Text style={styles.sub}>{bench1000CardSubtitle(i)}</Text>
              </View>
              {bench1000HasBadge(i) ? <View style={styles.badge} /> : null}
            </View>
          );
        })}
      </View>
    </View>
  );
}

export function ScreenBench1000({ launchConfig, onThemeChange }: Props) {
  const [listState, setListState] = useState<Bench1000ListState>(INITIAL_BENCH_1000_LIST_STATE);
  const [lines, setLines] = useState<string[]>(['Ready: stock StyleSheet 1000-card benchmark']);
  const [running, setRunning] = useState(false);

  const runningRef = useRef(false);
  const pendingStepRef = useRef<{
    startMs: number;
    resolve: (result: Bench1000StepMeasureResult) => void;
  } | null>(null);

  useLayoutEffect(() => {
    const pending = pendingStepRef.current;
    if (!pending) return;
    pendingStepRef.current = null;
    const jsCommitMs = nowMs() - pending.startMs;
    void waitForPresentedFrame().then((endWallMs) => {
      pending.resolve({
        jsCommitMs,
        wallMs: Math.max(jsCommitMs, endWallMs - pending.startMs),
      });
    });
  }, [listState]);

  const runReactStep = useCallback(
    (patch: Partial<Bench1000ListState>) =>
      new Promise<Bench1000StepMeasureResult>((resolve) => {
        if (patch.dark !== undefined) {
          onThemeChange(patch.dark);
        }
        pendingStepRef.current = {
          startMs: nowMs(),
          resolve,
        };
        setListState((prev) => ({ ...prev, ...patch }));
      }),
    [onThemeChange],
  );

  const resetThemeLight = useCallback(() => {
    onThemeChange(false);
  }, [onThemeChange]);

  const startRun = useCallback(
    async (override?: Partial<Bench1000LaunchConfig>) => {
      if (runningRef.current) return;
      runningRef.current = true;
      setRunning(true);
      const effectiveConfig: Bench1000LaunchConfig = {
        ...launchConfig,
        ...override,
      };
      setLines([
        `Running stock StyleSheet (${effectiveConfig.sizes.join(',')} cards, ${effectiveConfig.runs} runs)...`,
      ]);

      const reporter = (
        NativeModules as { NucBench1000?: Bench1000NativeReporter }
      ).NucBench1000;

      try {
        await runBench1000Suite({
          target: 'rn-stock',
          label: 'Stock React Native StyleSheet (Yoga)',
          platform: Platform.OS,
          config: effectiveConfig,
          reporter,
          runtime: undefined,
          runReactStep,
          resetThemeLight,
          onStatusLine: (line) => {
            setLines((prev) => [...prev.slice(-14), line]);
          },
        });
      } finally {
        runningRef.current = false;
        setRunning(false);
      }
    },
    [launchConfig, resetThemeLight, runReactStep],
  );

  useEffect(() => {
    if (launchConfig.autoRun) {
      void startRun();
    }
  }, [launchConfig.autoRun, startRun]);

  const styles = listState.dark ? darkBenchStyles : lightBenchStyles;

  return (
    <ScrollView style={styles.scroll}>
      <View style={styles.header}>
        {!launchConfig.autoRun ? (
          <View style={styles.btnRow}>
            <Pressable
              style={styles.btn}
              disabled={running}
              onPress={() => void startRun({ autoRun: false, sizes: [200, 1000], runs: 7 })}
            >
              <Text style={styles.btnText}>{running ? 'Running...' : 'Run 1000 (StyleSheet)'}</Text>
            </Pressable>
            <Pressable
              style={styles.btn}
              disabled={running}
              onPress={() => void startRun({ autoRun: false, sizes: [200], runs: 3 })}
            >
              <Text style={styles.btnText}>Quick 200x3</Text>
            </Pressable>
          </View>
        ) : null}
        {lines.map((line, idx) => (
          <Text key={idx} style={styles.status}>
            {line}
          </Text>
        ))}
      </View>
      {listState.show ? <StockCardsList state={listState} /> : null}
    </ScrollView>
  );
}
