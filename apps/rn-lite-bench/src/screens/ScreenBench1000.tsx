import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { NativeModules, Platform, Pressable, ScrollView, Text, View } from 'react-native';
import { documentElement } from '@nucss/rn-lite';
import {
  INITIAL_BENCH_1000_LIST_STATE,
  nowMs,
  runBench1000Suite,
  waitForPresentedFrame,
  type Bench1000StepMeasureResult,
} from '../../../rn-bench-shared/bench1000Runner';
import {
  bench1000CardSubtitle,
  bench1000CardTitle,
  bench1000HasBadge,
} from '../../../rn-bench-shared/bench1000Tokens';
import type {
  Bench1000LaunchConfig,
  Bench1000ListState,
  Bench1000NativeReporter,
} from '../../../rn-bench-shared/bench1000Types';

interface Props {
  launchConfig: Bench1000LaunchConfig;
}

function CardsList({ state }: { state: Bench1000ListState }) {
  const listClass = `b1k-list${state.wide ? ' b1k-list-wide' : ''}${
    state.allPad ? ' b1k-list-padded' : ''
  }`;

  return (
    <View className={state.resized ? 'b1k-wrap-resized' : 'b1k-wrap'}>
      <View className={listClass}>
        {Array.from({ length: state.n }, (_, i) => (
          <View
            key={i}
            className={state.bump && i === 0 ? 'b1k-card b1k-card-bump' : 'b1k-card'}
          >
            <View className="b1k-avatar" />
            <View className="b1k-col">
              <Text className="b1k-title">{bench1000CardTitle(i)}</Text>
              <Text className="b1k-sub">{bench1000CardSubtitle(i)}</Text>
            </View>
            {bench1000HasBadge(i) ? <View className="b1k-badge" /> : null}
          </View>
        ))}
      </View>
    </View>
  );
}

export function ScreenBench1000({ launchConfig }: Props) {
  const [listState, setListState] = useState<Bench1000ListState>(INITIAL_BENCH_1000_LIST_STATE);
  const [lines, setLines] = useState<string[]>(['Ready: @nucss/rn-lite 1000-card benchmark']);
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
        pendingStepRef.current = {
          startMs: nowMs(),
          resolve,
        };
        setListState((prev) => ({ ...prev, ...patch }));
      }),
    [],
  );

  const runDirectThemeStep = useCallback(async (dark: boolean): Promise<Bench1000StepMeasureResult> => {
    const startMs = nowMs();
    documentElement.setAttribute('data-theme', dark ? 'dark' : 'light');
    const jsCommitMs = nowMs() - startMs;
    const endWallMs = await waitForPresentedFrame();
    return {
      jsCommitMs,
      wallMs: Math.max(jsCommitMs, endWallMs - startMs),
    };
  }, []);

  const resetThemeLight = useCallback(() => {
    documentElement.setAttribute('data-theme', 'light');
  }, []);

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
        `Running @nucss/rn-lite (${effectiveConfig.sizes.join(',')} cards, ${effectiveConfig.runs} runs)...`,
      ]);

      const reporter = (
        NativeModules as { NucBench1000?: Bench1000NativeReporter }
      ).NucBench1000;

      try {
        await runBench1000Suite({
          target: 'rn-lite',
          label: '@nucss/rn-lite (Yoga fast-path)',
          platform: Platform.OS,
          config: effectiveConfig,
          reporter,
          runReactStep,
          runDirectThemeStep,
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
    [launchConfig, resetThemeLight, runDirectThemeStep, runReactStep],
  );

  useEffect(() => {
    if (launchConfig.autoRun) {
      void startRun();
    }
  }, [launchConfig.autoRun, startRun]);

  return (
    <ScrollView className="b1k-scroll">
      <View className="b1k-header">
        {!launchConfig.autoRun ? (
          <View className="flex-row flex-wrap gap-2">
            <Pressable
              className="btn-press"
              disabled={running}
              onPress={() => void startRun({ autoRun: false, sizes: [200, 1000], runs: 7 })}
            >
              <Text className="btn-press-text">{running ? 'Running...' : 'Run 1000 (flex)'}</Text>
            </Pressable>
            <Pressable
              className="btn-press"
              disabled={running}
              onPress={() => void startRun({ autoRun: false, sizes: [200], runs: 3 })}
            >
              <Text className="btn-press-text">Quick 200x3</Text>
            </Pressable>
          </View>
        ) : null}
        {lines.map((line, idx) => (
          <Text key={idx} className="b1k-status">
            {line}
          </Text>
        ))}
      </View>
      {listState.show ? <CardsList state={listState} /> : null}
    </ScrollView>
  );
}
