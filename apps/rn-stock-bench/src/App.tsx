import React, { useMemo, useState } from 'react';
import { GestureHandlerRootView } from 'react-native-gesture-handler';
import { SafeAreaProvider, SafeAreaView } from 'react-native-safe-area-context';
import { parseBench1000LaunchConfig } from '../../rn-bench-shared/bench1000Runner';
import { ScreenBench1000 } from './ScreenBench1000';
import { darkBenchStyles, lightBenchStyles } from './benchStyles';

export default function App(initialProps: Record<string, unknown> = {}) {
  const launchConfig = useMemo(() => parseBench1000LaunchConfig(initialProps), [initialProps]);
  const [dark, setDark] = useState(false);
  const styles = dark ? darkBenchStyles : lightBenchStyles;

  return (
    <GestureHandlerRootView style={{ flex: 1 }}>
      <SafeAreaProvider>
        <SafeAreaView style={styles.root}>
          <ScreenBench1000 launchConfig={launchConfig} onThemeChange={setDark} />
        </SafeAreaView>
      </SafeAreaProvider>
    </GestureHandlerRootView>
  );
}
