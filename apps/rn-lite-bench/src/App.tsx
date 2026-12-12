import './global.css';
import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { Pressable, Text, View } from 'react-native';
import { GestureHandlerRootView } from 'react-native-gesture-handler';
import { SafeAreaProvider, SafeAreaView } from 'react-native-safe-area-context';
import { parseBench1000LaunchConfig } from '../../rn-bench-shared/bench1000Runner';
import { getBenchRuntime } from './benchDiagnostics';
import { ScreenB1Mount } from './screens/ScreenB1Mount';
import { ScreenInlineModal } from './screens/ScreenInlineModal';
import { ScreenTargets } from './screens/ScreenTargets';
import { ScreenStates } from './screens/ScreenStates';
import { ScreenBenchB5 } from './screens/ScreenBenchB5';
import { ScreenBench1000 } from './screens/ScreenBench1000';
/* === rn-js-api === */
import { documentElement } from '@nucss/rn-lite';
import { ScreenJsApi } from './screens/ScreenJsApi';
/* === /rn-js-api === */
/* === rn-motion === */
import { ScreenMotion } from './screens/ScreenMotion';
/* === /rn-motion === */

type TabKey = 'b1' | 'modal' | 'targets' | 'states' | 'b5' | 'bench1000' | 'js-api' | 'motion';

const TABS: { key: TabKey; label: string }[] = [
  { key: 'b1', label: 'B1 Mount' },
  { key: 'modal', label: '#2/#3 Modal' },
  { key: 'targets', label: 'B3 Targets' },
  { key: 'states', label: 'B4 States' },
  { key: 'b5', label: 'B5 Bench' },
  { key: 'bench1000', label: 'Bench 1000' },
  /* === rn-js-api === */
  { key: 'js-api', label: 'JS API' },
  /* === /rn-js-api === */
  /* === rn-motion === */
  { key: 'motion', label: 'Motion' },
  /* === /rn-motion === */
];

export default function App(initialProps: Record<string, unknown> = {}) {
  const launchConfig = useMemo(() => parseBench1000LaunchConfig(initialProps), [initialProps]);
  const [tab, setTab] = useState<TabKey>('b1');
  const [theme, setTheme] = useState<'light' | 'dark'>('light');

  useEffect(() => {
    if (launchConfig.autoRun) return;
    /* === rn-js-api === */
    documentElement.setAttribute('data-theme', theme);
    /* === /rn-js-api === */
    const rt = getBenchRuntime();
    rt?.setRootAttr('data-theme', theme);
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

          {tab === 'b1' && <ScreenB1Mount theme={theme} onToggleTheme={toggleTheme} />}
          {tab === 'modal' && <ScreenInlineModal theme={theme} onToggleTheme={toggleTheme} />}
          {tab === 'targets' && <ScreenTargets theme={theme} onToggleTheme={toggleTheme} />}
          {tab === 'states' && <ScreenStates theme={theme} onToggleTheme={toggleTheme} />}
          {tab === 'b5' && <ScreenBenchB5 />}
          {tab === 'bench1000' && <ScreenBench1000 launchConfig={launchConfig} />}
          {/* === rn-js-api === */}
          {tab === 'js-api' && <ScreenJsApi theme={theme} onToggleTheme={toggleTheme} />}
          {/* === /rn-js-api === */}
          {/* === rn-motion === */}
          {tab === 'motion' && <ScreenMotion />}
          {/* === /rn-motion === */}
        </SafeAreaView>
      </SafeAreaProvider>
    </GestureHandlerRootView>
  );
}
