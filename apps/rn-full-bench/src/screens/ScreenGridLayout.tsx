import React, { useState } from 'react';
import { Pressable, ScrollView, Text, View } from 'react-native';

export function ScreenGridLayout() {
  const [rtl, setRtl] = useState(false);
  const [swapOrder, setSwapOrder] = useState(false);
  const [mode, setMode] = useState<'grid' | 'flex' | 'block'>('grid');

  const modeClass =
    mode === 'grid'
      ? 'switchable-mode-grid'
      : mode === 'flex'
        ? 'switchable-mode-flex'
        : 'switchable-mode-block';

  return (
    <ScrollView className="screen-scroll" contentContainerClassName="screen-content">
      <View className="section-card">
        <Text className="section-title">CSS Grid: auto-fill, minmax, spans & explicit lines</Text>
        <Text className="section-desc">
          Continuous Taffy island across nested views with grid-cols-*, col-span-*, row-span-*,
          explicit grid-column/grid-row lines, gap, and dynamic order.
        </Text>

        <View className="grid grid-cols-3 gap-2">
          <View className="grid-tile col-span-2">
            <Text className="grid-tile-text">col-span-2</Text>
          </View>
          <View className="grid-tile row-span-2">
            <Text className="grid-tile-text">row-span-2</Text>
          </View>
          <View className={swapOrder ? 'grid-tile order-last' : 'grid-tile'}>
            <Text className="grid-tile-text">A ({swapOrder ? 'order:5' : '0'})</Text>
          </View>
          <View className={swapOrder ? 'grid-tile order-first' : 'grid-tile'}>
            <Text className="grid-tile-text">B ({swapOrder ? 'order:-1' : '0'})</Text>
          </View>
        </View>

        <View className="btn-row">
          <Pressable className="action-btn" onPress={() => setSwapOrder((v) => !v)}>
            <Text className="action-btn-text">Toggle CSS order</Text>
          </Pressable>
        </View>

        <View className="grid-explicit">
          <View className="grid-placed-hero">
            <Text className="grid-tile-text">Explicit 1/3 x 1/3</Text>
          </View>
          <View className="grid-placed-side">
            <Text className="grid-tile-text">3/4, 1/2</Text>
          </View>
          <View className="grid-placed-bottom">
            <Text className="grid-tile-text">3/4, 2/3</Text>
          </View>
        </View>

        <View className="grid-autofill">
          {['1', '2', '3', '4', '5', '6'].map((label) => (
            <View key={label} className="grid-tile">
              <Text className="grid-tile-text">auto {label}</Text>
            </View>
          ))}
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">Dynamic display switch (grid / flex / block)</Text>
        <View className="btn-row">
          {(['grid', 'flex', 'block'] as const).map((next) => (
            <Pressable
              key={next}
              className={mode === next ? 'action-btn' : 'action-btn-secondary'}
              onPress={() => setMode(next)}
            >
              <Text className={mode === next ? 'action-btn-text' : 'action-btn-secondary-text'}>
                {next}
              </Text>
            </Pressable>
          ))}
        </View>
        <View className={modeClass}>
          <View className="grid-tile mb-1">
            <Text className="grid-tile-text">Item 1</Text>
          </View>
          <View className="grid-tile mb-1">
            <Text className="grid-tile-text">Item 2</Text>
          </View>
          <View className="grid-tile">
            <Text className="grid-tile-text">Item 3</Text>
          </View>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">Block margin collapse & mixed calc()</Text>
        <View className="block-collapse-wrap">
          <View className="block-margin-a">
            <Text className="grid-tile-text">Block A (mb: 24px)</Text>
          </View>
          <View className="block-margin-b">
            <Text className="grid-tile-text">Block B (mt: 16px → collapses to 24px)</Text>
          </View>
        </View>
        <View className="calc-bar-track">
          <View className="calc-bar-fill">
            <Text className="paint-light-label">width: calc(100% - 48px)</Text>
          </View>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">display: contents & RTL logical properties</Text>
        <View className="grid grid-cols-3 gap-2">
          <View className="grid-tile">
            <Text className="grid-tile-text">Col 1</Text>
          </View>
          <View className="contents-wrapper">
            <View className="grid-tile">
              <Text className="grid-tile-text">Contents A</Text>
            </View>
            <View className="grid-tile">
              <Text className="grid-tile-text">Contents B</Text>
            </View>
          </View>
        </View>

        <View className="btn-row">
          <Pressable className="action-btn" onPress={() => setRtl((v) => !v)}>
            <Text className="action-btn-text">Direction: {rtl ? 'rtl' : 'ltr'}</Text>
          </Pressable>
        </View>
        <View dir={rtl ? 'rtl' : 'ltr'} className="rtl-box ps-6 pe-2 py-3">
          <Text className="grid-tile-text">Start (ps-6)</Text>
          <Text className="grid-tile-text">End (pe-2)</Text>
        </View>
      </View>
    </ScrollView>
  );
}
