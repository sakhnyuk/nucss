import './global.css';
import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { Pressable, Text, View } from 'react-native';
import { GestureHandlerRootView } from 'react-native-gesture-handler';
import { SafeAreaProvider, SafeAreaView } from 'react-native-safe-area-context';
import { documentElement, setColorScheme } from '@nucss/rn';
import { parseBench1000LaunchConfig } from '../../rn-bench-shared/bench1000Runner';
import { ScreenGridLayout } from './screens/ScreenGridLayout';
import { ScreenContainerQueries } from './screens/ScreenContainerQueries';
import { ScreenCssPaint } from './screens/ScreenCssPaint';
import { ScreenCssMotion } from './screens/ScreenCssMotion';
import { ScreenInterop } from './screens/ScreenInterop';
import { ScreenBench } from './screens/ScreenBench';
import { ScreenBench1000 } from './screens/ScreenBench1000';

type TabKey = 'grid' | 'cq' | 'paint' | 'motion' | 'interop' | 'bench' | 'bench1000';

const TABS: { key: TabKey; label: string }[] = [
  { key: 'grid', label: 'Grid & Block' },
  { key: 'cq', label: '@container' },
  { key: 'paint', label: 'CssPaint' },
  { key: 'motion', label: 'CssMotion' },
  { key: 'interop', label: 'Interop' },
  { key: 'bench', label: 'Bench' },
  { key: 'bench1000', label: 'Bench 1000' },
];

export default function App(initialProps: Record<string, unknown> = {}) {
  const launchConfig = useMemo(() => parseBench1000LaunchConfig(initialProps), [initialProps]);
  const [tab, setTab] = useState<TabKey>('grid');
  const [theme, setTheme] = useState<'light' | 'dark'>('light');

  useEffect(() => {
    if (launchConfig.autoRun) return;
    documentElement.setAttribute('data-theme', theme);
    documentElement.classList.toggle('dark', theme === 'dark');
    setColorScheme(theme);
  }, [launchConfig.autoRun, theme]);

  const toggleTheme = useCallback(() => {
    setTheme((prev) => (prev === 'light' ? 'dark' : 'light'));
  }, []);

  if (launchConfig.autoRun) {
    return (
      <GestureHandlerRootView style={{ flex: 1 }}>
        <SafeAreaProvider>
          <SafeAreaView className="b1k-root">
            <ScreenBench1000 launchConfig={launchConfig} />
          </SafeAreaView>
        </SafeAreaProvider>
      </GestureHandlerRootView>
    );
  }

  return (
    <GestureHandlerRootView style={{ flex: 1 }}>
      <SafeAreaProvider>
        <SafeAreaView className="app-root">
          <View className="top-header">
            <Text className="app-title">RnFullBench (@nucss/rn)</Text>
            <Pressable className="theme-toggle" onPress={toggleTheme}>
              <Text className="theme-toggle-text">{theme === 'light' ? 'Light' : 'Dark'}</Text>
            </Pressable>
          </View>

          <View className="tab-bar">
            {TABS.map((t) => {
              const active = tab === t.key;
              return (
                <Pressable
                  key={t.key}
                  className={active ? 'tab-btn tab-btn-active' : 'tab-btn'}
                  onPress={() => setTab(t.key)}
                >
                  <Text className={active ? 'tab-label tab-label-active' : 'tab-label'}>
                    {t.label}
                  </Text>
                </Pressable>
              );
            })}
          </View>

          {tab === 'grid' && <ScreenGridLayout />}
          {tab === 'cq' && <ScreenContainerQueries />}
          {tab === 'paint' && <ScreenCssPaint />}
          {tab === 'motion' && <ScreenCssMotion />}
          {tab === 'interop' && <ScreenInterop />}
          {tab === 'bench' && <ScreenBench theme={theme} onToggleTheme={toggleTheme} />}
          {tab === 'bench1000' && <ScreenBench1000 launchConfig={launchConfig} />}
        </SafeAreaView>
      </SafeAreaProvider>
    </GestureHandlerRootView>
  );
}
