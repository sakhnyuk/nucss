import React, { useMemo, useState } from 'react';
import { FlatList, Modal, Pressable, Text, View } from 'react-native';
import { Home, Sparkles } from 'lucide-react-native';
import { LiquidGlassView } from '@callstack/liquid-glass';
import { CssView } from '@nucss/rn';

interface RecycleItem {
  id: string;
  index: number;
  variant: 'plain' | 'grad' | 'inset';
}

export function ScreenInterop() {
  const [modalVisible, setModalVisible] = useState(false);
  const [inlineColor, setInlineColor] = useState<'#10b981' | '#f59e0b' | undefined>('#10b981');

  const recycleItems = useMemo<RecycleItem[]>(
    () =>
      Array.from({ length: 80 }, (_, index) => ({
        id: `row-${index}`,
        index,
        variant: index % 3 === 0 ? 'grad' : index % 3 === 1 ? 'inset' : 'plain',
      })),
    [],
  );

  const cycleInlineColor = () => {
    setInlineColor((prev) =>
      prev === '#10b981' ? '#f59e0b' : prev === '#f59e0b' ? undefined : '#10b981',
    );
  };

  const listHeader = (
    <View className="flex flex-col gap-3 mb-3">
      <View className="section-card">
        <Text className="section-title">Foreign containers: LiquidGlassView, Icons & Modal</Text>
        <LiquidGlassView className="interop-glass" interactive>
          <CssView className="grid grid-cols-2 gap-2">
            <View className="grid-tile flex flex-row gap-2">
              <Home size={16} color="#2563eb" />
              <Text className="grid-tile-text">CssView + Home</Text>
            </View>
            <View className="grid-tile flex flex-row gap-2">
              <Sparkles size={16} color="#7c3aed" />
              <Text className="grid-tile-text">CssView + Sparkles</Text>
            </View>
          </CssView>
        </LiquidGlassView>

        <View className="btn-row">
          <Pressable className="action-btn" onPress={() => setModalVisible(true)}>
            <Text className="action-btn-text">Open Modal with CssView</Text>
          </Pressable>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">&lt;View&gt; inside &lt;Text&gt; (TextAncestorContext reset)</Text>
        <Text className="grid-tile-text">
          Inline badge{' '}
          <View className="interop-inline-badge" />
          {' '}renders cleanly without nested Text invariant error.
        </Text>
      </View>

      <View className="section-card">
        <Text className="section-title">Inline style + className + !important cascade</Text>
        <View className="btn-row">
          <Pressable className="action-btn" onPress={cycleInlineColor}>
            <Text className="action-btn-text">
              Inline bg: {inlineColor ?? 'removed (CSS returns)'}
            </Text>
          </Pressable>
        </View>

        <View
          className="cascade-normal-bg p-4"
          style={{ width: '50%', backgroundColor: inlineColor }}
        >
          <Text className="paint-light-label">width:50% + p-4 + inline bg (wins over CSS)</Text>
        </View>

        <View className="flex flex-row gap-2">
          <View className="grid-tile" style={{ flex: 1 }}>
            <Text className="grid-tile-text">style flex: 1</Text>
          </View>
          <View
            className="grid-tile"
            style={{ flex: 1, transform: [{ translateX: 16 }] }}
          >
            <Text className="grid-tile-text">translateX: 16</Text>
          </View>
        </View>

        <View
          className="cascade-important-bg"
          style={{ backgroundColor: inlineColor }}
        >
          <Text className="paint-light-label">!important red beats inline {inlineColor ?? 'none'}</Text>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">Long FlatList (80 rows) — prepareForRecycle verification</Text>
        <Text className="section-desc">
          Scroll rapidly: gradient, inset-shadow + outline, and plain rows must not bleed layers
          across recycled cells.
        </Text>
      </View>
    </View>
  );

  return (
    <View className="flex flex-col flex-1 min-h-0">
      <FlatList
        className="flex-1 min-h-0"
        data={recycleItems}
        keyExtractor={(item) => item.id}
        contentContainerClassName="screen-content"
        ListHeaderComponent={listHeader}
        renderItem={({ item }) => {
          const rowClass =
            item.variant === 'grad'
              ? 'recycle-row recycle-row-grad'
              : item.variant === 'inset'
                ? 'recycle-row recycle-row-inset'
                : 'recycle-row';
          const labelClass = item.variant === 'grad' ? 'paint-light-label' : 'grid-tile-text';
          return (
            <View className={rowClass}>
              <Text className={labelClass}>Row #{item.index}</Text>
              <Text className={labelClass}>{item.variant}</Text>
            </View>
          );
        }}
      />

      <Modal
        visible={modalVisible}
        transparent
        animationType="fade"
        onRequestClose={() => setModalVisible(false)}
      >
        <View className="modal-backdrop">
          <CssView className="modal-sheet">
            <Text className="section-title">Modal Surface Taffy Island</Text>
            <View className="grid grid-cols-2 gap-2">
              <View className="paint-linear">
                <Text className="paint-light-label">Modal Grad</Text>
              </View>
              <View className="paint-shadows">
                <Text className="grid-tile-text">Modal Shadow</Text>
              </View>
            </View>
            <Pressable className="action-btn" onPress={() => setModalVisible(false)}>
              <Text className="action-btn-text">Close Modal</Text>
            </Pressable>
          </CssView>
        </View>
      </Modal>
    </View>
  );
}
