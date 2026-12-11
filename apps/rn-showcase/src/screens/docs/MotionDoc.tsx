import React, { useRef, useState, type ComponentRef } from 'react';
import { Text, View } from 'react-native';
import { resetMotion, type AnimationEvent, type TransitionEvent } from '@nucss/rn';
import { DemoCard, DocLead, DocScreen, DocSection, PillButton } from '../../components/DocPrimitives';

export function MotionDoc() {
  const boxRef = useRef<ComponentRef<typeof View>>(null);
  const [moved, setMoved] = useState(false);
  const [springGo, setSpringGo] = useState(false);
  const [kfRunning, setKfRunning] = useState(false);
  const [discreteHidden, setDiscreteHidden] = useState(false);
  const [rows, setRows] = useState([1, 2]);
  const [events, setEvents] = useState<string[]>([]);

  const pushEvent = (entry: string) =>
    setEvents((prev) => [entry, ...prev].slice(0, 8));

  const onTransitionEnd = (e: TransitionEvent) =>
    pushEvent(`transitionend: ${e.propertyName} (${e.elapsedTime.toFixed(2)}s)`);

  const onAnimationEnd = (e: AnimationEvent) =>
    pushEvent(`animationend: ${e.animationName} (${e.elapsedTime.toFixed(2)}s)`);

  return (
    <DocScreen>
      <DocLead badge="Native CssMotion">
        Hardware-driven CSS transitions, @keyframes, @starting-style entry animations,
        transition-behavior: allow-discrete, -nuc-spring() physics curves, prefers-reduced-motion,
        live transition/animation events, and resetMotion().
      </DocLead>

      <DocSection
        title="CSS Transition & resetMotion()"
        description="Animates transform, background-color, border-radius, and opacity on the native thread."
      >
        <DemoCard>
          <View className="flex flex-row flex-wrap gap-2">
            <PillButton
              label={moved ? 'Reset to Base' : 'Run Transition'}
              active={moved}
              onPress={() => setMoved((v) => !v)}
            />
            <PillButton
              label="resetMotion(ref)"
              onPress={() => {
                const ok = resetMotion(boxRef);
                pushEvent(`resetMotion(boxRef) -> ${String(ok)}`);
              }}
            />
          </View>
          <View className="rounded-xl border border-app-border bg-app-bg p-3">
            <View
              ref={boxRef}
              className="doc-motion-box"
              data-active={moved ? 'true' : 'false'}
              onTransitionEnd={onTransitionEnd}
            >
              <Text className="text-xs font-bold text-white">CssMotion</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="-nuc-spring() vs ease-out"
        description="Compare native spring physics (-nuc-spring(0.35)) side-by-side against standard ease-out."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <PillButton
              label={springGo ? 'Return' : 'Race!'}
              active={springGo}
              onPress={() => setSpringGo((v) => !v)}
            />
          </View>
          <View className="flex flex-col gap-2 rounded-xl border border-app-border bg-app-bg p-3">
            <View className="doc-spring-pill doc-spring-bouncy" data-go={springGo ? 'true' : 'false'}>
              <Text className="text-[11px] font-bold text-white">spring</Text>
            </View>
            <View className="doc-spring-pill doc-spring-ease" data-go={springGo ? 'true' : 'false'}>
              <Text className="text-[11px] font-bold text-white">ease-out</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="@keyframes (Finite & Infinite)"
        description="Pulse plays 2× alternating and fires onAnimationEnd; Spin loops infinitely."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <PillButton
              label={kfRunning ? 'Stop @keyframes' : 'Start @keyframes'}
              active={kfRunning}
              onPress={() => setKfRunning((v) => !v)}
            />
          </View>
          <View className="flex flex-row items-center gap-4 rounded-xl border border-app-border bg-app-bg p-3">
            <View
              className="doc-kf-pulse"
              data-running={kfRunning ? 'true' : 'false'}
              onAnimationEnd={onAnimationEnd}
            >
              <Text className="text-xs font-bold text-white">Pulse 2×</Text>
            </View>
            <View className="doc-kf-spin" data-running={kfRunning ? 'true' : 'false'}>
              <Text className="text-xs font-bold text-white">Spin</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="@starting-style Entry Animation"
        description="Newly mounted rows slide and fade in automatically from @starting-style without JS animation code."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <PillButton
              label="+ Add Row"
              active
              onPress={() => setRows((r) => [...r, (r[r.length - 1] ?? 0) + 1])}
            />
            <PillButton label="Reset" onPress={() => setRows([1])} />
          </View>
          <View className="flex flex-col gap-1.5">
            {rows.map((id) => (
              <View key={id} className="doc-starting-row">
                <Text className="text-xs font-semibold text-app-fg">{`Mounted row #${id}`}</Text>
                <Text className="text-[11px] font-mono text-app-muted">@starting-style</Text>
              </View>
            ))}
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="allow-discrete & prefers-reduced-motion"
        description="visibility flips at the end of the opacity fade via transition-behavior: allow-discrete."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <PillButton
              label={discreteHidden ? 'visibility: hidden' : 'visibility: visible'}
              active={discreteHidden}
              onPress={() => setDiscreteHidden((v) => !v)}
            />
          </View>
          <View
            className="doc-discrete-box"
            data-hidden={discreteHidden ? 'true' : 'false'}
            onTransitionEnd={onTransitionEnd}
          >
            <Text className="text-xs font-bold text-white">
              transition: opacity 340ms, visibility 340ms allow-discrete
            </Text>
          </View>
          <View className="doc-reduced-banner">
            <Text className="text-xs font-semibold text-app-fg">
              @media (prefers-reduced-motion: reduce) collapses transition durations to 1ms.
            </Text>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection title="Live Motion Event Log">
        <DemoCard>
          <Text className="font-mono text-[11px] leading-[16px] text-app-muted">
            {events.length > 0
              ? events.join('\n')
              : 'Trigger a transition or keyframe above to observe native events...'}
          </Text>
        </DemoCard>
      </DocSection>
    </DocScreen>
  );
}
