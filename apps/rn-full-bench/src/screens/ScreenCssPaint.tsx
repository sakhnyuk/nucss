import React, { useState } from 'react';
import { Pressable, ScrollView, Text, View } from 'react-native';

export function ScreenCssPaint() {
  const [noneHits, setNoneHits] = useState(0);
  const [boxNoneParentHits, setBoxNoneParentHits] = useState(0);
  const [boxNoneChildHits, setBoxNoneChildHits] = useState(0);

  return (
    <ScrollView className="screen-scroll" contentContainerClassName="screen-content">
      <View className="section-card">
        <Text className="section-title">Plain Tailwind box visibility check</Text>
        <Text className="section-desc">
          A standard &lt;View className=&quot;bg-red-500 rounded-lg&quot;&gt; must paint solid red
          with rounded corners through CssPaint.
        </Text>
        <View testID="plain-red-box" className="bg-red-500 rounded-lg p-3">
          <Text className="paint-light-label">bg-red-500 rounded-lg (must be visible)</Text>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">Gradients, % border-radius & multi/inset box-shadow</Text>
        <View className="paint-grid">
          <View className="paint-linear">
            <Text className="paint-light-label">linear-gradient</Text>
          </View>
          <View className="paint-radial">
            <Text className="paint-light-label">radial-gradient</Text>
          </View>
          <View className="paint-conic">
            <Text className="paint-light-label">conic + 50%</Text>
          </View>
          <View className="paint-shadows">
            <Text className="grid-tile-text">multi + inset shadow</Text>
          </View>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">mask-image, clip-path, outline & mix-blend-mode</Text>
        <View className="paint-mask">
          <Text className="paint-light-label">mask-image horizontal fade</Text>
        </View>
        <View className="paint-clip">
          <Text className="paint-light-label">clip-path: polygon(...) (iOS)</Text>
        </View>
        <View className="paint-outline-box">
          <Text className="grid-tile-text">outline: 3px dashed + outline-offset: 4px</Text>
        </View>
        <View className="paint-blend-stage">
          <View className="paint-blend-badge">
            <Text className="paint-light-label">mix-blend-mode: multiply</Text>
          </View>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">pointer-events: none & box-none (RN prop + CSS child auto)</Text>
        <View className="paint-pe-none">
          <Pressable onPress={() => setNoneHits((n) => n + 1)}>
            <Text className="grid-tile-text">
              Inside pointer-events: none (taps must stay 0): {noneHits}
            </Text>
          </Pressable>
        </View>

        <Pressable
          className="paint-pe-box-none"
          pointerEvents="box-none"
          onPress={() => setBoxNoneParentHits((n) => n + 1)}
        >
          <Text className="section-desc mb-2">
            Parent pointer-events: none + pointerEvents=&quot;box-none&quot; (parent hits:{' '}
            {boxNoneParentHits}, child hits: {boxNoneChildHits})
          </Text>
          <Pressable
            className="paint-pe-child-btn"
            onPress={() => setBoxNoneChildHits((n) => n + 1)}
          >
            <Text className="paint-light-label">Tap Child (pointer-events: auto)</Text>
          </Pressable>
        </Pressable>
      </View>
    </ScrollView>
  );
}
