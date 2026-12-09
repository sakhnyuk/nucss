import React, { useRef, useState, type ComponentRef } from 'react';
import { Image, Modal, Pressable, ScrollView, Text, View } from 'react-native';
import {
  benchLog,
  extractReactTag,
  getBenchMetrics,
  getBenchRuntime,
} from '../benchDiagnostics';

// 16x4 wide PNG (red left half, blue right half) to visibly distinguish object-contain vs object-cover.
const WIDE_TEST_PNG =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAECAIAAAAI1ii7AAAAFklEQVR4nGN47+KCFakmv8aKGAafBgC38V1BsB5n7AAAAABJRU5ErkJggg==';

interface Props {
  theme: 'light' | 'dark';
  onToggleTheme: () => void;
}

export function ScreenInlineModal({ theme, onToggleTheme }: Props) {
  const [modalVisible, setModalVisible] = useState(false);
  const [applyCssBg, setApplyCssBg] = useState(true);
  const [applyResetClass, setApplyResetClass] = useState(true);
  const [applyActiveClass, setApplyActiveClass] = useState(true);
  const [b3Step, setB3Step] = useState<0 | 1 | 2>(0);
  const [isHiddenVis, setIsHiddenVis] = useState(true);
  const [isObjectContain, setIsObjectContain] = useState(true);
  const [leakReport, setLeakReport] = useState('Open and close Modal to verify 0 leaks');
  const [baselineSnapshot, setBaselineSnapshot] = useState<{
    surfaces: number;
    nodes: number;
    meta: number;
  } | null>(null);

  const activeBoxRef = useRef<ComponentRef<typeof View>>(null);
  const [collapsableLog, setCollapsableLog] = useState('');

  const recordBaselineAndOpen = () => {
    const m = getBenchMetrics();
    if (m) {
      setBaselineSnapshot({
        surfaces: m.surfaceCount,
        nodes: m.nodeCount,
        meta: m.metaCount,
      });
      benchLog(
        `[MODAL-BEFORE] surfaces=${m.surfaceCount} nodes=${m.nodeCount} meta=${m.metaCount}`,
      );
    }
    setModalVisible(true);
  };

  const closeModalAndCheck = () => {
    setModalVisible(false);
    setTimeout(() => {
      const m = getBenchMetrics();
      if (m && baselineSnapshot) {
        const diffS = m.surfaceCount - baselineSnapshot.surfaces;
        const diffN = m.nodeCount - baselineSnapshot.nodes;
        const diffM = m.metaCount - baselineSnapshot.meta;
        const line =
          `[MODAL-AFTER] surfaces=${m.surfaceCount} (d=${diffS}) ` +
          `nodes=${m.nodeCount} (d=${diffN}) meta=${m.metaCount} (d=${diffM})`;
        setLeakReport(line);
        benchLog(line);
      }
    }, 600);
  };

  const inspectCollapsable = (expectedActive?: boolean) => {
    const rt = getBenchRuntime();
    const tag = extractReactTag(activeBoxRef.current);
    const activeFlag = expectedActive ?? applyActiveClass;
    if (rt?.inspectNode && tag != null) {
      const info = rt.inspectNode(tag);
      const line = `[COLLAPSABLE] applyActive=${activeFlag} forcedNonCollapsable=${String(
        info?.forcedNonCollapsable,
      )} watchedStates=${info?.watchedStates ?? 0}`;
      setCollapsableLog(line);
      benchLog(line);
    }
  };

  return (
    <ScrollView className="flex-1 p-3" contentContainerStyle={{ gap: 12, paddingBottom: 24 }}>
      <View className="card">
        <Text className="card-title">Req #2: Multi-Surface Modal + 0 Leaks</Text>
        <Text className="card-muted">{leakReport}</Text>
        <View className="flex-row gap-2 mt-2">
          <Pressable className="btn-press" onPress={recordBaselineAndOpen}>
            <Text className="btn-press-text">Open Modal</Text>
          </Pressable>
          <Pressable className="btn-press" onPress={onToggleTheme}>
            <Text className="btn-press-text">Theme ({theme})</Text>
          </Pressable>
        </View>
      </View>

      <View className="card">
        <Text className="card-title">Req #3: Inline Style Priority &amp; reset_mask</Text>
        <View
          className={applyCssBg ? 'bg-red-500 p-3 rounded-lg mt-2' : 'p-3 rounded-lg mt-2'}
          style={{ backgroundColor: '#2563eb' }}
        >
          <Text className="text-white font-bold">
            View bg-red-500 ({applyCssBg ? 'ON' : 'OFF'}) + inline blue -&gt; MUST stay BLUE
          </Text>
        </View>

        <View className="mt-2 p-2 rounded-lg bg-slate-200">
          <Text
            className={applyCssBg ? 'text-red-500 font-bold' : 'font-bold'}
            style={{ color: '#15803d' }}
          >
            Text text-red-500 ({applyCssBg ? 'ON' : 'OFF'}) + inline green -&gt; MUST stay GREEN
          </Text>
        </View>

        <View
          className={applyResetClass ? 'reset-box-styled p-3 mt-2' : 'p-3 mt-2'}
          style={{ borderRadius: 4 }}
        >
          <Text className={applyResetClass ? 'reset-text-styled' : ''}>
            reset_mask target ({applyResetClass ? 'STYLED' : 'RESET TO BASELINE'})
          </Text>
        </View>

        <View className="flex-row flex-wrap gap-2 mt-2">
          <Pressable className="btn-press" onPress={() => setApplyCssBg((v) => !v)}>
            <Text className="btn-press-text">Toggle bg-red-500</Text>
          </Pressable>
          <Pressable className="btn-press" onPress={() => setApplyResetClass((v) => !v)}>
            <Text className="btn-press-text">Toggle reset_mask</Text>
          </Pressable>
        </View>
      </View>

      <View className="card">
        <Text className="card-title">B3: Baseline Refresh (Inline -&gt; CSS -&gt; Default)</Text>
        <Text className="card-muted">
          Step {b3Step}:{' '}
          {b3Step === 0
            ? 'bg-red-500 + inline blue (BLUE)'
            : b3Step === 1
              ? 'bg-red-500, no inline (RED)'
              : 'no bg class, no inline (DEFAULT, must NOT resurrect blue)'}
        </Text>
        <View className="mt-2 border border-slate-400 rounded-lg">
          <View
            className={b3Step < 2 ? 'bg-red-500 rounded-lg' : 'rounded-lg'}
            style={b3Step === 0 ? { backgroundColor: '#2563eb' } : undefined}
          >
            <Text className={b3Step < 2 ? 'text-white font-bold p-3' : 'card-title p-3'}>
              B3 Target (Step {b3Step})
            </Text>
          </View>
        </View>
        <View className="flex-row gap-2 mt-2">
          <Pressable
            className="btn-press"
            onPress={() => {
              const next = ((b3Step + 1) % 3) as 0 | 1 | 2;
              setB3Step(next);
              benchLog(`[B3-STEP] step=${next}`);
            }}
          >
            <Text className="btn-press-text">Next B3 Step ({b3Step})</Text>
          </Pressable>
        </View>
      </View>

      <View className="card">
        <Text className="card-title">M3: .truncate, objectFit &amp; visibility+opacity</Text>
        <View className="w-48 mt-2 p-2 rounded-lg bg-slate-200">
          <Text className="truncate text-slate-900 font-semibold">
            This very long single line text must truncate with an ellipsis via text-wrap nowrap
          </Text>
        </View>
        <View className="flex-row items-center gap-3 mt-2">
          <Image
            source={{ uri: WIDE_TEST_PNG }}
            className={
              isObjectContain
                ? 'w-16 h-16 rounded-lg bg-slate-300 object-contain'
                : 'w-16 h-16 rounded-lg bg-slate-300 object-cover'
            }
          />
          <View className="flex-1">
            <View className="border border-slate-400 rounded-lg">
              <View
                className={
                  isHiddenVis
                    ? 'invisible opacity-50 bg-blue-600 rounded-lg'
                    : 'opacity-50 bg-blue-600 rounded-lg'
                }
              >
                <Text className="text-white font-bold p-2">
                  visibility={isHiddenVis ? 'hidden (0)' : 'visible (0.5)'}
                </Text>
              </View>
            </View>
          </View>
        </View>
        <View className="flex-row flex-wrap gap-2 mt-2">
          <Pressable
            className="btn-press"
            onPress={() => {
              const next = !isHiddenVis;
              setIsHiddenVis(next);
              benchLog(`[M3-VIS] hidden=${next}`);
            }}
          >
            <Text className="btn-press-text">
              Toggle Visibility ({isHiddenVis ? 'HIDDEN' : '0.5'})
            </Text>
          </Pressable>
          <Pressable
            className="btn-press"
            onPress={() => {
              const next = !isObjectContain;
              setIsObjectContain(next);
              benchLog(`[M3-FIT] mode=${next ? 'contain' : 'cover'}`);
            }}
          >
            <Text className="btn-press-text">
              Fit: {isObjectContain ? 'contain' : 'cover'}
            </Text>
          </Pressable>
        </View>
      </View>

      <View className="card">
        <Text className="card-title">Req #3: collapsable Reset on :active Removal</Text>
        <View
          ref={activeBoxRef}
          className={applyActiveClass ? 'btn-press mt-2' : 'card mt-2'}
        >
          <Text className={applyActiveClass ? 'btn-press-text' : 'card-title'}>
            :active class = {applyActiveClass ? 'ON (non-collapsable)' : 'OFF (baseline)'}
          </Text>
        </View>
        <View className="flex-row gap-2 mt-2">
          <Pressable
            className="btn-press"
            onPress={() => {
              const next = !applyActiveClass;
              setApplyActiveClass(next);
              setTimeout(() => inspectCollapsable(next), 150);
            }}
          >
            <Text className="btn-press-text">Toggle :active Rule</Text>
          </Pressable>
          <Pressable className="btn-press" onPress={() => inspectCollapsable()}>
            <Text className="btn-press-text">Inspect collapsable</Text>
          </Pressable>
        </View>
        {collapsableLog.length > 0 && <Text className="card-muted mt-1">{collapsableLog}</Text>}
      </View>

      <Modal visible={modalVisible} transparent animationType="none" onRequestClose={closeModalAndCheck}>
        <View
          className="flex-1 items-center justify-center p-6"
          style={{ backgroundColor: 'rgba(0,0,0,0.45)' }}
        >
          <View className="modal-card w-full">
            <Text className="card-title">Modal Surface (data-theme={theme})</Text>
            <Text className="card-muted mt-1">
              Toggling theme updates BOTH the root surface and this Modal surface without leaks.
            </Text>
            <View className="flex-row gap-2 mt-4">
              <Pressable className="btn-press" onPress={onToggleTheme}>
                <Text className="btn-press-text">Toggle Theme</Text>
              </Pressable>
              <Pressable className="btn-press" onPress={closeModalAndCheck}>
                <Text className="btn-press-text">Close Modal</Text>
              </Pressable>
            </View>
          </View>
        </View>
      </Modal>
    </ScrollView>
  );
}
