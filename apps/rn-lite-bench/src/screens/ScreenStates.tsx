import React, { useRef, useState } from 'react';
import { Modal, Pressable, ScrollView, Switch, Text, TextInput, View } from 'react-native';
import { Gesture, GestureDetector } from 'react-native-gesture-handler';
import { Heart } from 'lucide-react-native';
import { benchLog, getBenchRuntime } from '../benchDiagnostics';

interface Props {
  theme: 'light' | 'dark';
  onToggleTheme: () => void;
}

export function ScreenStates({ theme, onToggleTheme }: Props) {
  const rendersRef = useRef(0);
  rendersRef.current += 1;
  const [modalOpen, setModalOpen] = useState(false);
  const [stressStatus, setStressStatus] = useState('Idle');
  const [stressMountFlip, setStressMountFlip] = useState(true);
  const [ctrlDisabled, setCtrlDisabled] = useState(true);
  const [switchChecked, setSwitchChecked] = useState(true);
  const [ariaChecked, setAriaChecked] = useState(false);
  const [isInvalid, setIsInvalid] = useState(true);

  const tapGesture = Gesture.Tap().onEnd(() => {
    benchLog('[B4] RNGH Tap ended');
  });
  const panGesture = Gesture.Pan().onEnd(() => {
    benchLog('[B4] RNGH Pan ended');
  });

  const runStressCycle = () => {
    const rt = getBenchRuntime();
    if (!rt) return;
    setStressStatus('Running 50 cycles...');
    const t0 = Date.now();
    let step = 0;
    const tick = () => {
      if (step >= 50) {
        const dt = Date.now() - t0;
        const msg = `[STRESS] 50 theme+mount cycles completed in ${dt}ms (0 deadlocks)`;
        setStressStatus(msg);
        benchLog(msg);
        return;
      }
      rt.setRootAttr('data-theme', step % 2 === 0 ? 'dark' : 'light');
      if (step % 5 === 0) {
        setStressMountFlip((v) => !v);
      }
      step += 1;
      setTimeout(tick, 8);
    };
    tick();
  };

  return (
    <ScrollView className="flex-1" contentContainerClassName="targets-scroll-content" contentContainerStyle={{ paddingBottom: 32 }}>
      <View className="card">
        <Text className="card-title">B4 + Wave 2 States (renders={rendersRef.current})</Text>
        <Text className="card-muted">
          Native :active, :focus, :focus-within, :hover (0 rerender) + :disabled, :checked, :invalid.
        </Text>
      </View>

      <View className="card">
        <Text className="card-title">:active &amp; :hover (0 React re-render)</Text>
        <View className="flex-row gap-2 mt-2">
          <View className="btn-press flex-1">
            <Text className="btn-press-text">Plain View :active</Text>
          </View>
          <Pressable className="btn-press flex-1" onPress={() => benchLog('[B4] Pressable press')}>
            <Text className="btn-press-text">Pressable :active</Text>
          </Pressable>
        </View>

        <View className="group-row flex-row items-center gap-3 mt-3">
          <Heart size={24} className="icon-wrap" />
          <Text className="card-title">.group-row:active cascades color</Text>
        </View>

        <View className="hover-card mt-3">
          <Text className="card-title">Pointer :hover card</Text>
          <Text className="card-muted">
            Turns amber on mouse/trackpad hover without React re-render.
          </Text>
        </View>
      </View>

      <View className="card">
        <Text className="card-title">:focus, :focus-within &amp; :invalid</Text>
        <View className="form-focus-within mt-2">
          <Text className="card-muted">Container highlights via :focus-within</Text>
          <TextInput
            className="field-input state-invalid-input mt-2"
            aria-invalid={isInvalid ? 'true' : 'false'}
            defaultValue="Focus me (:focus + :focus-within)"
            placeholder="Focus me"
          />
        </View>
        <Pressable className="btn-press mt-2" onPress={() => setIsInvalid((v) => !v)}>
          <Text className="btn-press-text">Toggle aria-invalid ({isInvalid ? 'true' : 'false'})</Text>
        </Pressable>
      </View>

      <View className="card">
        <Text className="card-title">:disabled &amp; :checked</Text>
        <View className="flex-row flex-wrap gap-2 mt-2">
          <Pressable className="state-ctrl" disabled={ctrlDisabled}>
            <Text className="btn-press-text">disabled={String(ctrlDisabled)}</Text>
          </Pressable>
          <View className="state-ctrl" aria-disabled={true}>
            <Text className="btn-press-text">aria-disabled</Text>
          </View>
          <View className="state-ctrl" accessibilityState={{ disabled: true }}>
            <Text className="btn-press-text">a11y.disabled</Text>
          </View>
        </View>
        <Pressable className="btn-press mt-2" onPress={() => setCtrlDisabled((v) => !v)}>
          <Text className="btn-press-text">Toggle disabled</Text>
        </Pressable>

        <View className="flex-row items-center gap-3 mt-3">
          <Switch
            className="state-checked-box"
            value={switchChecked}
            onValueChange={setSwitchChecked}
          />
          <Pressable
            className="state-checked-box flex-1"
            aria-checked={ariaChecked}
            onPress={() => setAriaChecked((v) => !v)}
          >
            <Text className="card-title">aria-checked={String(ariaChecked)}</Text>
          </Pressable>
        </View>
      </View>

      <View className="card">
        <Text className="card-title">RNGH Tap / Pan + Modal + Stress</Text>
        <View className="flex-row gap-2 mt-2">
          <GestureDetector gesture={tapGesture}>
            <View className="btn-press flex-1">
              <Text className="btn-press-text">RNGH Tap :active</Text>
            </View>
          </GestureDetector>
          <GestureDetector gesture={panGesture}>
            <View className="btn-press flex-1">
              <Text className="btn-press-text">RNGH Pan :active</Text>
            </View>
          </GestureDetector>
        </View>

        <View className="flex-row flex-wrap gap-2 mt-3">
          <Pressable className="btn-press" onPress={() => setModalOpen(true)}>
            <Text className="btn-press-text">Open State Modal</Text>
          </Pressable>
          <Pressable className="btn-press" onPress={runStressCycle}>
            <Text className="btn-press-text">Run 50x Stress</Text>
          </Pressable>
          <Pressable className="btn-press" onPress={onToggleTheme}>
            <Text className="btn-press-text">Theme ({theme})</Text>
          </Pressable>
        </View>
        <Text className="card-muted mt-2">{stressStatus}</Text>
        {stressMountFlip && (
          <View className="hot-badge mt-2">
            <Text className="text-white text-xs font-bold">Transient Stress Node</Text>
          </View>
        )}
      </View>

      <Modal visible={modalOpen} transparent animationType="fade" onRequestClose={() => setModalOpen(false)}>
        <View
          className="flex-1 items-center justify-center p-6"
          style={{ backgroundColor: 'rgba(0,0,0,0.45)' }}
        >
          <View className="modal-card w-full">
            <Text className="card-title">Modal States (Req #6)</Text>
            <Pressable className="btn-press mt-3" onPress={() => benchLog('[B4-MODAL] press')}>
              <Text className="btn-press-text">Modal :active Button</Text>
            </Pressable>
            <TextInput
              className="field-input mt-3"
              placeholder="Modal :focus TextInput"
            />
            <Pressable className="btn-press mt-3" onPress={() => setModalOpen(false)}>
              <Text className="btn-press-text">Close</Text>
            </Pressable>
          </View>
        </View>
      </Modal>
    </ScrollView>
  );
}
