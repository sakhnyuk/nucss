import React, { useRef, useState, type ComponentRef } from 'react';
import { Pressable, ScrollView, Text, View } from 'react-native';
import { resetMotion, type AnimationEvent, type TransitionEvent } from '@nucss/rn';
import { benchLog } from '../benchDiagnostics';

export function ScreenCssMotion() {
  const motionBoxRef = useRef<ComponentRef<typeof View>>(null);
  const [transitionActive, setTransitionActive] = useState(false);
  const [keyframesRunning, setKeyframesRunning] = useState(false);
  const [discreteHidden, setDiscreteHidden] = useState(false);
  const [events, setEvents] = useState<string[]>([]);

  const pushEvent = (entry: string) => {
    benchLog(`[motion] ${entry}`);
    setEvents((prev) => [entry, ...prev].slice(0, 8));
  };

  const handleTransitionEnd = (e: TransitionEvent) => {
    pushEvent(`transitionend: ${e.propertyName} (${e.elapsedTime.toFixed(2)}s)`);
  };

  const handleAnimationEnd = (e: AnimationEvent) => {
    pushEvent(`animationend: ${e.animationName} (${e.elapsedTime.toFixed(2)}s)`);
  };

  return (
    <ScrollView className="screen-scroll" contentContainerClassName="screen-content">
      <View className="section-card">
        <Text className="section-title">CSS transition (color, transform, opacity, radius)</Text>
        <View className="btn-row">
          <Pressable className="action-btn" onPress={() => setTransitionActive((v) => !v)}>
            <Text className="action-btn-text">
              Toggle transition ({transitionActive ? 'active' : 'base'})
            </Text>
          </Pressable>
          <Pressable
            className="action-btn-secondary"
            onPress={() => {
              const ok = resetMotion(motionBoxRef);
              pushEvent(`resetMotion(motionBoxRef) -> ${String(ok)}`);
            }}
          >
            <Text className="action-btn-secondary-text">Reset Motion</Text>
          </Pressable>
        </View>
        <View className="motion-stage">
          <View
            ref={motionBoxRef}
            className="motion-card-box"
            data-active={transitionActive ? 'true' : 'false'}
            onTransitionEnd={handleTransitionEnd}
          >
            <Text className="paint-light-label">CssMotion</Text>
          </View>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">@keyframes (finite + infinite) & onAnimationEnd</Text>
        <View className="btn-row">
          <Pressable className="action-btn" onPress={() => setKeyframesRunning((v) => !v)}>
            <Text className="action-btn-text">
              {keyframesRunning ? 'Stop @keyframes' : 'Start @keyframes'}
            </Text>
          </Pressable>
        </View>
        <View className="motion-stage flex flex-row items-center gap-4">
          <View
            className="motion-kf-pill"
            data-running={keyframesRunning ? 'true' : 'false'}
            onAnimationEnd={handleAnimationEnd}
          >
            <Text className="paint-light-label">Pulse 2x</Text>
          </View>
          <View
            className="motion-spinner"
            data-running={keyframesRunning ? 'true' : 'false'}
          >
            <Text className="paint-light-label">Spin</Text>
          </View>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">Discrete allow-discrete & prefers-reduced-motion</Text>
        <View className="btn-row">
          <Pressable className="action-btn" onPress={() => setDiscreteHidden((v) => !v)}>
            <Text className="action-btn-text">
              visibility: {discreteHidden ? 'hidden' : 'visible'}
            </Text>
          </Pressable>
        </View>
        <View
          className="motion-discrete-box"
          data-hidden={discreteHidden ? 'true' : 'false'}
          onTransitionEnd={handleTransitionEnd}
        >
          <Text className="paint-light-label">
            transition: opacity 320ms, visibility 320ms allow-discrete
          </Text>
        </View>
        <View className="motion-reduced-indicator">
          <Text className="grid-tile-text">
            @media (prefers-reduced-motion: reduce) shortens transitions to 1ms
          </Text>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">Motion event log</Text>
        <View className="diag-box">
          <Text className="diag-text">
            {events.length > 0 ? events.join('\n') : 'Trigger a transition or keyframe above...'}
          </Text>
        </View>
      </View>
    </ScrollView>
  );
}
