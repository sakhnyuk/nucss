import React, { useState } from 'react';
import { Platform, Pressable, ScrollView, Text, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';
import { useAppTheme } from '../../../theme/ThemeProvider';
import { levels, stations } from './stations';
import './radio.css';

export function RadioScreen() {
  const { resolved } = useAppTheme();
  const [current, tune] = useState(0);

  return (
    <SafeAreaView
      edges={Platform.OS === 'android' ? [] : undefined}
      style={{ flex: 1, backgroundColor: resolved === 'dark' ? '#151515' : '#f4f4f5' }}
    >
      <ScrollView
        contentInsetAdjustmentBehavior="never"
        contentContainerStyle={{
          flexGrow: 1,
          alignItems: 'center',
          justifyContent: 'center',
          paddingHorizontal: 8,
          paddingTop: 12,
          // Leave room to scroll the presets above the floating iOS tab bar.
          paddingBottom: Platform.OS === 'ios' ? 96 : 12,
        }}
      >
        <View className="radio">
          <View className="radio-row radio-topline">
            <View className="radio-row">
              {levels.map((height) => (
                <View key={height} className="radio-bar" style={{ height }} />
              ))}
              <Text className="radio-tag">ON AIR</Text>
            </View>
            <Text className="radio-tag">STEREO   /   33⅓ RPM</Text>
          </View>
          <View className="radio-title">
            <Text>{stations[current].name}</Text>
          </View>
          <View className="radio-vinyl">
            <View className="radio-label">
              <View className="radio-sun" />
              <View className="radio-waves" />
              <View className="radio-hole" />
            </View>
          </View>
          <View className="radio-row radio-legend">
            <Text className="radio-tag">STATIONS</Text>
            <Text className="radio-tag">MHz</Text>
          </View>
          <View className="grid grid-cols-3 gap-2">
            {stations.map(({ id, name, frequency }, i) => (
              <Pressable
                key={id}
                accessibilityLabel={`${name}, ${frequency} MHz`}
                accessibilityRole="button"
                accessibilityState={{ selected: current === i }}
                onPress={() => tune(i)}
              >
                <View className={`preset ${id}${current === i ? ' on' : ''}`}>
                  <Text>{frequency}</Text>
                </View>
              </Pressable>
            ))}
          </View>
        </View>
      </ScrollView>
    </SafeAreaView>
  );
}
