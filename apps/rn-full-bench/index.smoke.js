// Entry of the runtime smoke (scripts/ci/rn-ios.sh, scripts/ci/rn-android.sh): bundled instead of
// index.js into a Release build, so it runs without Metro.
import React from 'react';
import { AppRegistry } from 'react-native';
import './src/smoke/smoke.css';
import { SmokeStage } from './src/smoke/SmokeStage';
import { FULL_CASES } from './src/smoke/cases';
import { name as appName } from './app.json';

function SmokeApp(initialProps) {
  return <SmokeStage target="rn-full" cases={FULL_CASES} launchProps={initialProps ?? {}} />;
}

AppRegistry.registerComponent(appName, () => SmokeApp);
