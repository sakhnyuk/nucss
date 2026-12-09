import React, { useEffect, useRef, useState, type ComponentRef } from 'react';
import { Pressable, ScrollView, Text, View } from 'react-native';
import {
  benchLog,
  extractReactTag,
  formatHexColor,
  getBenchMetrics,
  getBenchRuntime,
  type NodeInspectionResult,
} from '../benchDiagnostics';

interface Props {
  theme: 'light' | 'dark';
  onToggleTheme: () => void;
}

export function ScreenB1Mount({ theme, onToggleTheme }: Props) {
  const cardRef = useRef<ComponentRef<typeof View>>(null);
  const [counter, setCounter] = useState(0);
  const [sameKeyColor, setSameKeyColor] = useState<'#dc2626' | '#2563eb'>('#dc2626');
  const [hasFlag, setHasFlag] = useState(true);
  const [inspection, setInspection] = useState<NodeInspectionResult | null>(null);
  const [summary, setSummary] = useState('inspecting...');

  const runInspect = () => {
    const rt = getBenchRuntime();
    const tag = extractReactTag(cardRef.current);
    const metrics = getBenchMetrics();
    if (rt?.inspectNode && tag != null) {
      const info = rt.inspectNode(tag);
      setInspection(info);
      const zeroFouc =
        info != null &&
        info.found &&
        info.firstSeenCommit > 0 &&
        info.firstSeenCommit === info.firstStyledCommit;
      const nativeIdOk =
        info != null &&
        info.shadowNativeId === 'keep-my-native-id' &&
        (info.platformNativeId == null || info.platformNativeId === 'keep-my-native-id');
      const line =
        `[B1] tag=${tag} zeroFouc=${zeroFouc} (seen=${info?.firstSeenCommit} styled=${info?.firstStyledCommit}) ` +
        `shadowId=${info?.shadowNativeId} platId=${info?.platformNativeId ?? 'null'} ` +
        `bg=${formatHexColor(info?.backgroundColor ?? 0)} rules=${metrics?.ruleCount ?? 0} ` +
        `surfaces=${metrics?.surfaceCount ?? 0} nodes=${metrics?.nodeCount ?? 0} meta=${metrics?.metaCount ?? 0}`;
      setSummary(line);
      benchLog(line);
    } else {
      setSummary(`runtime=${Boolean(rt)} tag=${String(tag)} rules=${metrics?.ruleCount ?? 0}`);
    }
  };

  useEffect(() => {
    const id = setTimeout(runInspect, 120);
    return () => clearTimeout(id);
  }, [theme]);

  return (
    <ScrollView className="flex-1 p-3" contentContainerStyle={{ gap: 12, paddingBottom: 24 }}>
      <View
        ref={cardRef}
        nativeID="keep-my-native-id"
        className="card-accent"
        data-kind="b1-card"
      >
        <Text className="card-title">B1: Zero-FOUC Mount + nativeID + Prealloc</Text>
        <Text className="card-muted">
          Theme: {theme} | Counter (Hot CSS preserve): {counter}
        </Text>
        <View className="hot-badge mt-2">
          <Text className="text-white font-bold text-xs">
            Hot CSS / Tailwind badge (bg-emerald-500 test target)
          </Text>
        </View>
        <View className="mt-2 rounded-lg p-2 bg-emerald-500">
          <Text className="text-white font-semibold text-xs">
            Tailwind Utility Box (bg-emerald-500)
          </Text>
        </View>
      </View>

      <View className="card">
        <Text className="card-title">Inline Style Same-Keys Update (Seam 1a #1 + B1)</Text>
        <Text className="card-muted">
          Layout+visual (p-3) and visual-only fast-path (bg-amber-400 rounded-lg) + style={sameKeyColor}
        </Text>
        <View
          className="bg-amber-400 p-3 rounded-lg mt-2"
          style={{ backgroundColor: sameKeyColor }}
        >
          <Text className="text-white font-bold">
            Layout+Visual inline color: {sameKeyColor}
          </Text>
        </View>
        <View className="mt-2">
          <View
            testID="b1-visual-only"
            accessibilityLabel="b1-visual-only-label"
            className="bg-amber-400 rounded-lg"
            style={{ backgroundColor: sameKeyColor }}
          >
            <Text className="text-white font-bold p-3">
              B1 Visual-Only Fast-Path ({sameKeyColor})
            </Text>
          </View>
        </View>
        <View className="flex-row gap-2 mt-2">
          <Pressable
            className="btn-press"
            onPress={() =>
              setSameKeyColor((c) => (c === '#dc2626' ? '#2563eb' : '#dc2626'))
            }
          >
            <Text className="btn-press-text">Flip Inline Color</Text>
          </Pressable>
          <Pressable className="btn-press" onPress={() => setCounter((n) => n + 1)}>
            <Text className="btn-press-text">Inc Counter ({counter})</Text>
          </Pressable>
        </View>
      </View>

      <View className="group-row">
        <Text className="card-title">:has() + CSS Vars Card</Text>
        {hasFlag ? (
          <View className="child-flag mt-1">
            <Text className="card-muted">.child-flag present (border must be accent 2px)</Text>
          </View>
        ) : (
          <Text className="card-muted">.child-flag absent (border must be 1px card-border)</Text>
        )}
        <View className="flex-row gap-2 mt-2">
          <Pressable className="btn-press" onPress={() => setHasFlag((v) => !v)}>
            <Text className="btn-press-text">Toggle :has()</Text>
          </Pressable>
          <Pressable className="btn-press" onPress={onToggleTheme}>
            <Text className="btn-press-text">Theme ({theme})</Text>
          </Pressable>
          <Pressable className="btn-press" onPress={runInspect}>
            <Text className="btn-press-text">Re-Inspect</Text>
          </Pressable>
        </View>
      </View>

      <View className="card">
        <Text className="card-title">Diagnostics</Text>
        <Text className="card-muted" selectable>
          {summary}
        </Text>
        {inspection && (
          <Text className="card-muted" selectable>
            zeroFouc={String(
              inspection.found &&
                inspection.firstSeenCommit > 0 &&
                inspection.firstSeenCommit === inspection.firstStyledCommit,
            )}{' '}
            nativeID={inspection.shadowNativeId}/{inspection.platformNativeId ?? 'null'}
          </Text>
        )}
      </View>
    </ScrollView>
  );
}
