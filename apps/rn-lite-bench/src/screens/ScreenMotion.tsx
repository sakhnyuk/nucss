import React, { type ComponentRef, memo, useCallback, useEffect, useRef, useState } from 'react';
import { Pressable, ScrollView, Text, View } from 'react-native';
import {
  documentElement,
  resetMotion,
  type AnimationEvent,
  type NucRnMotionMetrics,
  type TransitionEvent,
} from '@nucss/rn-lite';
import { benchLog, getBenchRuntime } from '../benchDiagnostics';

interface MotionEventCounts {
  tRun: number;
  tStart: number;
  tEnd: number;
  tCancel: number;
  aStart: number;
  aIter: number;
  aEnd: number;
  aCancel: number;
  lastEvent: string;
}

const ZERO_METRICS: NucRnMotionMetrics = {
  wakeMode: 0,
  activeNodes: 0,
  totalTicks: 0,
  visualFrames: 0,
  layoutFrames: 0,
  finalSyncs: 0,
  eventsDispatched: 0,
};

interface VisualCardProps {
  onTransitionRun: (e: TransitionEvent) => void;
  onTransitionStart: (e: TransitionEvent) => void;
  onTransitionEnd: (e: TransitionEvent) => void;
  onTransitionCancel: (e: TransitionEvent) => void;
}

// Memoized with empty-deps callbacks so CSS transitions triggered via `documentElement`
// never cause React re-renders (render counter stays strictly 1).
const TransitionVisualCard = memo(function TransitionVisualCard({
  onTransitionRun,
  onTransitionStart,
  onTransitionEnd,
  onTransitionCancel,
}: VisualCardProps) {
  const rendersRef = useRef(0);
  rendersRef.current += 1;

  return (
    <View className="motion-track">
      <Text className="motion-kv">visualCard renders={rendersRef.current}</Text>
      <View
        className="motion-box"
        onTransitionRun={onTransitionRun}
        onTransitionStart={onTransitionStart}
        onTransitionEnd={onTransitionEnd}
        onTransitionCancel={onTransitionCancel}
      >
        <Text className="motion-btn-text">Box</Text>
      </View>
    </View>
  );
});

interface KeyframesCardProps {
  onAnimationStart: (e: AnimationEvent) => void;
  onAnimationIteration: (e: AnimationEvent) => void;
  onAnimationEnd: (e: AnimationEvent) => void;
  onAnimationCancel: (e: AnimationEvent) => void;
}

const KeyframesVisualCard = memo(function KeyframesVisualCard({
  onAnimationStart,
  onAnimationIteration,
  onAnimationEnd,
  onAnimationCancel,
}: KeyframesCardProps) {
  const rendersRef = useRef(0);
  rendersRef.current += 1;

  return (
    <View className="motion-track">
      <Text className="motion-kv">keyframesCard renders={rendersRef.current}</Text>
      <View className="motion-kf-row">
        <View
          className="motion-pulse"
          onAnimationStart={onAnimationStart}
          onAnimationIteration={onAnimationIteration}
          onAnimationEnd={onAnimationEnd}
          onAnimationCancel={onAnimationCancel}
        >
          <Text className="motion-btn-text">Pulse</Text>
        </View>
        <View className="motion-spin">
          <Text className="motion-btn-text">Spin</Text>
        </View>
      </View>
    </View>
  );
});

export function ScreenMotion() {
  const [showStarting, setShowStarting] = useState(false);
  const [recycleItem, setRecycleItem] = useState<'A' | 'B'>('A');
  const [resetResult, setResetResult] = useState<string>('idle');
  const [metrics, setMetrics] = useState<NucRnMotionMetrics>(ZERO_METRICS);
  const [counts, setCounts] = useState<MotionEventCounts>({
    tRun: 0,
    tStart: 0,
    tEnd: 0,
    tCancel: 0,
    aStart: 0,
    aIter: 0,
    aEnd: 0,
    aCancel: 0,
    lastEvent: 'none',
  });

  const cellRef = useRef<ComponentRef<typeof View> | null>(null);
  const reverseTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const springTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    return () => {
      if (reverseTimerRef.current) clearTimeout(reverseTimerRef.current);
      if (springTimerRef.current) clearTimeout(springTimerRef.current);
      documentElement.classList.remove(
        'motion-on',
        'motion-kf-active',
        'motion-kf-paused',
        'motion-spring-right',
        'motion-expanded',
      );
    };
  }, []);

  const refreshMetrics = useCallback(() => {
    const rt = getBenchRuntime();
    const m = rt?.getMotionMetrics?.() ?? ZERO_METRICS;
    setMetrics(m);
    benchLog(
      `[MOTION metrics] wake=${m.wakeMode} active=${m.activeNodes} ticks=${m.totalTicks} ` +
        `vis=${m.visualFrames} lay=${m.layoutFrames} sync=${m.finalSyncs} ev=${m.eventsDispatched}`,
    );
  }, []);

  const onTransitionRun = useCallback((e: TransitionEvent) => {
    setCounts((c) => ({
      ...c,
      tRun: c.tRun + 1,
      lastEvent: `tRun:${e.propertyName}@${e.elapsedTime.toFixed(2)}s`,
    }));
  }, []);

  const onTransitionStart = useCallback((e: TransitionEvent) => {
    setCounts((c) => ({
      ...c,
      tStart: c.tStart + 1,
      lastEvent: `tStart:${e.propertyName}@${e.elapsedTime.toFixed(2)}s`,
    }));
  }, []);

  const onTransitionEnd = useCallback((e: TransitionEvent) => {
    setCounts((c) => ({
      ...c,
      tEnd: c.tEnd + 1,
      lastEvent: `tEnd:${e.propertyName}@${e.elapsedTime.toFixed(2)}s`,
    }));
  }, []);

  const onTransitionCancel = useCallback((e: TransitionEvent) => {
    setCounts((c) => ({
      ...c,
      tCancel: c.tCancel + 1,
      lastEvent: `tCancel:${e.propertyName}@${e.elapsedTime.toFixed(2)}s`,
    }));
  }, []);

  const onAnimationStart = useCallback((e: AnimationEvent) => {
    setCounts((c) => ({
      ...c,
      aStart: c.aStart + 1,
      lastEvent: `aStart:${e.animationName}@${e.elapsedTime.toFixed(2)}s`,
    }));
  }, []);

  const onAnimationIteration = useCallback((e: AnimationEvent) => {
    setCounts((c) => ({
      ...c,
      aIter: c.aIter + 1,
      lastEvent: `aIter:${e.animationName}@${e.elapsedTime.toFixed(2)}s`,
    }));
  }, []);

  const onAnimationEnd = useCallback((e: AnimationEvent) => {
    setCounts((c) => ({
      ...c,
      aEnd: c.aEnd + 1,
      lastEvent: `aEnd:${e.animationName}@${e.elapsedTime.toFixed(2)}s`,
    }));
  }, []);

  const onAnimationCancel = useCallback((e: AnimationEvent) => {
    setCounts((c) => ({
      ...c,
      aCancel: c.aCancel + 1,
      lastEvent: `aCancel:${e.animationName}@${e.elapsedTime.toFixed(2)}s`,
    }));
  }, []);

  const toggleTransition = useCallback(() => {
    documentElement.classList.toggle('motion-on');
  }, []);

  // Reverses mid-flight back to the original value (1.0 -> 0.35 -> 1.0) to verify
  // iOS CALayer / Android UI-thread sync even when prevShadowProps == finalShadowProps.
  const runMidFlightReverse = useCallback(() => {
    if (reverseTimerRef.current) clearTimeout(reverseTimerRef.current);
    documentElement.classList.add('motion-on');
    reverseTimerRef.current = setTimeout(() => {
      documentElement.classList.remove('motion-on');
    }, 220);
  }, []);

  const toggleKeyframes = useCallback(() => {
    documentElement.classList.toggle('motion-kf-active');
    if (!documentElement.classList.contains('motion-kf-active')) {
      documentElement.classList.remove('motion-kf-paused');
    }
  }, []);

  const toggleKeyframesPaused = useCallback(() => {
    documentElement.classList.toggle('motion-kf-paused');
  }, []);

  const toggleSpring = useCallback(() => {
    documentElement.classList.toggle('motion-spring-right');
  }, []);

  const runSpringRapid = useCallback(() => {
    if (springTimerRef.current) clearTimeout(springTimerRef.current);
    documentElement.classList.add('motion-spring-right');
    springTimerRef.current = setTimeout(() => {
      documentElement.classList.remove('motion-spring-right');
    }, 150);
  }, []);

  const toggleLayoutDrawer = useCallback(() => {
    documentElement.classList.toggle('motion-expanded');
  }, []);

  const startSlowRecycle = useCallback(() => {
    setRecycleItem((prev) => (prev === 'A' ? 'B' : 'A'));
    setResetResult('animating');
  }, []);

  const triggerResetRecycle = useCallback(() => {
    const ok = resetMotion(cellRef, { subtree: true });
    setRecycleItem((prev) => (prev === 'A' ? 'B' : 'A'));
    setResetResult(`resetOk=${String(ok)}`);
  }, []);

  return (
    <ScrollView className="motion-scroll" contentContainerStyle={{ padding: 10, gap: 10 }}>
      <View className="motion-card">
        <Text className="motion-heading">Motion Telemetry & Events</Text>
        <Text className="motion-kv">
          wake={metrics.wakeMode} active={metrics.activeNodes} ticks={metrics.totalTicks} vis=
          {metrics.visualFrames} lay={metrics.layoutFrames} sync={metrics.finalSyncs} ev=
          {metrics.eventsDispatched}
        </Text>
        <Text className="motion-kv">
          tRun={counts.tRun} tStart={counts.tStart} tEnd={counts.tEnd} tCancel={counts.tCancel} |
          aStart={counts.aStart} aIter={counts.aIter} last={counts.lastEvent}
        </Text>
        <View className="motion-btn-row">
          <Pressable className="motion-btn" onPress={refreshMetrics}>
            <Text className="motion-btn-text">Refresh Metrics</Text>
          </Pressable>
        </View>
      </View>

      <View className="motion-card">
        <Text className="motion-heading">1. Transitions & Mid-Flight Reverse</Text>
        <TransitionVisualCard
          onTransitionRun={onTransitionRun}
          onTransitionStart={onTransitionStart}
          onTransitionEnd={onTransitionEnd}
          onTransitionCancel={onTransitionCancel}
        />
        <View className="motion-btn-row">
          <Pressable className="motion-btn" onPress={toggleTransition}>
            <Text className="motion-btn-text">Toggle Transition</Text>
          </Pressable>
          <Pressable className="motion-btn-alt" onPress={runMidFlightReverse}>
            <Text className="motion-btn-text">Reverse 1-0.35-1</Text>
          </Pressable>
        </View>
      </View>

      <View className="motion-card">
        <Text className="motion-heading">2. @keyframes & Pause/Resume</Text>
        <KeyframesVisualCard
          onAnimationStart={onAnimationStart}
          onAnimationIteration={onAnimationIteration}
          onAnimationEnd={onAnimationEnd}
          onAnimationCancel={onAnimationCancel}
        />
        <View className="motion-btn-row">
          <Pressable className="motion-btn" onPress={toggleKeyframes}>
            <Text className="motion-btn-text">Toggle Keyframes</Text>
          </Pressable>
          <Pressable className="motion-btn-alt" onPress={toggleKeyframesPaused}>
            <Text className="motion-btn-text">Pause / Resume</Text>
          </Pressable>
        </View>
      </View>

      <View className="motion-card">
        <Text className="motion-heading">3. @starting-style Mount</Text>
        <View className="motion-btn-row">
          <Pressable className="motion-btn" onPress={() => setShowStarting((v) => !v)}>
            <Text className="motion-btn-text">
              {showStarting ? 'Unmount Entry' : 'Mount Entry'}
            </Text>
          </Pressable>
        </View>
        {showStarting && (
          <View className="motion-starting-card">
            <Text className="motion-btn-text">Entered via @starting-style</Text>
          </View>
        )}
      </View>

      <View className="motion-card">
        <Text className="motion-heading">4. -nuc-spring() & Velocity</Text>
        <View className="motion-track">
          <View className="motion-spring-ball">
            <Text className="motion-btn-text">Spr</Text>
          </View>
        </View>
        <View className="motion-btn-row">
          <Pressable className="motion-btn" onPress={toggleSpring}>
            <Text className="motion-btn-text">Spring Toggle</Text>
          </Pressable>
          <Pressable className="motion-btn-alt" onPress={runSpringRapid}>
            <Text className="motion-btn-text">Spring Rapid 2x</Text>
          </Pressable>
        </View>
      </View>

      <View className="motion-card">
        <Text className="motion-heading">5. Layout Transition (width/height)</Text>
        <View className="motion-drawer">
          <Text className="motion-kv">Layout Drawer</Text>
        </View>
        <View className="motion-btn-row">
          <Pressable className="motion-btn" onPress={toggleLayoutDrawer}>
            <Text className="motion-btn-text">Expand Layout</Text>
          </Pressable>
        </View>
      </View>

      <View className="motion-card">
        <Text className="motion-heading">6. Recycling resetMotion(ref, subtree)</Text>
        <Text className="motion-kv">
          item={recycleItem} status={resetResult}
        </Text>
        <View ref={cellRef} className="motion-recycle-cell" data-item={recycleItem}>
          <View className="motion-recycle-bar">
            <Text className="motion-btn-text">Cell {recycleItem}</Text>
          </View>
        </View>
        <View className="motion-btn-row">
          <Pressable className="motion-btn" onPress={startSlowRecycle}>
            <Text className="motion-btn-text">Start Slow 1.5s</Text>
          </Pressable>
          <Pressable className="motion-btn-alt" onPress={triggerResetRecycle}>
            <Text className="motion-btn-text">Recycle + Reset</Text>
          </Pressable>
        </View>
      </View>
    </ScrollView>
  );
}
