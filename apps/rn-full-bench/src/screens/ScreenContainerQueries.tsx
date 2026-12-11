import React, { useState } from 'react';
import { Pressable, ScrollView, Text, View } from 'react-native';

type WidthPreset = 'narrow' | 'medium' | 'wide';

export function ScreenContainerQueries() {
  const [preset, setPreset] = useState<WidthPreset>('narrow');
  const [accentTone, setAccentTone] = useState(false);

  const widthClass =
    preset === 'narrow' ? 'cq-narrow' : preset === 'medium' ? 'cq-medium' : 'cq-wide';

  return (
    <ScrollView className="screen-scroll" contentContainerClassName="screen-content">
      <View className="section-card">
        <Text className="section-title">Named @container/card + cqw sizing</Text>
        <Text className="section-desc">
          Switch container width to trigger 1-col (&lt;240px), 2-col (&gt;=240px), and 3-col
          (&gt;=310px) layouts and observe the 45cqw progress bar scale live.
        </Text>

        <View className="btn-row">
          {(['narrow', 'medium', 'wide'] as const).map((next) => (
            <Pressable
              key={next}
              className={preset === next ? 'action-btn' : 'action-btn-secondary'}
              onPress={() => setPreset(next)}
            >
              <Text className={preset === next ? 'action-btn-text' : 'action-btn-secondary-text'}>
                {next}
              </Text>
            </Pressable>
          ))}
        </View>

        <View className={`cq-shell ${widthClass}`}>
          <View className="cq-meter mb-2">
            <Text className="cq-badge-text">45cqw ({preset})</Text>
          </View>
          <View className="cq-card-body">
            {['One', 'Two', 'Three'].map((item) => (
              <View key={item} className="grid-tile">
                <Text className="grid-tile-text">{item}</Text>
              </View>
            ))}
          </View>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">Nested containers (outer-box → inner-box)</Text>
        <Text className="section-desc">
          Inner container spans 68% of the outer width; its pill turns emerald once inner-box
          reaches 170px.
        </Text>
        <View className={`cq-nested-outer ${widthClass}`}>
          <Text className="section-desc">outer-box ({preset})</Text>
          <View className="cq-nested-inner">
            <View className="cq-nested-pill">
              <Text className="cq-badge-text">inner-box query</Text>
            </View>
          </View>
        </View>
      </View>

      <View className="section-card">
        <Text className="section-title">Container style query: style(--tone: accent)</Text>
        <View className="btn-row">
          <Pressable className="action-btn" onPress={() => setAccentTone((v) => !v)}>
            <Text className="action-btn-text">
              --tone: {accentTone ? 'accent' : 'neutral'}
            </Text>
          </Pressable>
        </View>
        <View className="cq-style-host" data-tone={accentTone ? 'accent' : 'neutral'}>
          <View className="cq-style-target">
            <Text className="grid-tile-text">
              Matches @container styled-box style(--tone: accent)
            </Text>
          </View>
        </View>
      </View>
    </ScrollView>
  );
}
