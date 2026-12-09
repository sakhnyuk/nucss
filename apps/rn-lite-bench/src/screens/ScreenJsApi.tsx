import React, { useCallback, useRef, useState, type ComponentRef } from 'react';
import { Pressable, ScrollView, Text, View } from 'react-native';
import {
  CSSScope,
  documentElement,
  getCSSVariable,
  useColorScheme,
  useCSSVariable,
  type CSSVariableTarget,
} from '@nucss/rn-lite';

interface ScreenJsApiProps {
  theme: 'light' | 'dark';
  onToggleTheme: () => void;
}

const SCOPE_PALETTE = ['#7c3aed', '#0d9488', '#ea580c'];
const LOCAL_PALETTE = ['#059669', '#db2777', '#2563eb'];

const RootBrandReader = React.memo(function RootBrandReader() {
  const renders = useRef(0);
  renders.current += 1;
  const brand = useCSSVariable('--js-brand');
  return (
    <View className="jsapi-row" testID="jsapi-root-reader">
      <View
        className="jsapi-swatch"
        style={{ backgroundColor: typeof brand === 'string' ? brand : '#94a3b8' }}
      />
      <Text className="jsapi-kv">
        :root --js-brand = {String(brand)} (renders: {renders.current})
      </Text>
    </View>
  );
});

const ScopeBrandReader = React.memo(function ScopeBrandReader() {
  const renders = useRef(0);
  renders.current += 1;
  const brand = useCSSVariable('--js-brand');
  return (
    <View className="jsapi-row" testID="jsapi-scope-reader">
      <View
        className="jsapi-swatch"
        style={{ backgroundColor: typeof brand === 'string' ? brand : '#94a3b8' }}
      />
      <Text className="jsapi-kv">
        {'<CSSScope>'} --js-brand = {String(brand)} (renders: {renders.current})
      </Text>
    </View>
  );
});

const RefLocalReader = React.memo(function RefLocalReader({
  targetRef,
}: {
  targetRef: React.RefObject<CSSVariableTarget | null>;
}) {
  const renders = useRef(0);
  renders.current += 1;
  const local = useCSSVariable('--js-local', targetRef);
  return (
    <View className="jsapi-row" testID="jsapi-ref-reader">
      <View
        className="jsapi-swatch"
        style={{ backgroundColor: typeof local === 'string' ? local : '#94a3b8' }}
      />
      <Text className="jsapi-kv">
        ref --js-local = {String(local)} (renders: {renders.current})
      </Text>
    </View>
  );
});

function RoleSwatch({ name }: { name: string }) {
  const value = useCSSVariable(name);
  return (
    <View className="jsapi-role-chip">
      <View
        className="jsapi-swatch"
        style={{ backgroundColor: typeof value === 'string' ? value : '#94a3b8' }}
      />
      <Text className="jsapi-role-text">
        {name}: {String(value)}
      </Text>
    </View>
  );
}

function EnvironmentMetricsPanel() {
  const scheme = useColorScheme();
  const safeTop = useCSSVariable('--js-safe-top');
  const safeBottom = useCSSVariable('--js-safe-bottom');
  const oneRem = useCSSVariable('--js-rem');
  const fullVw = useCSSVariable('--js-vw');
  const fullVh = useCSSVariable('--js-vh');

  return (
    <View className="jsapi-card">
      <Text className="jsapi-heading">Environment &amp; Units</Text>
      <Text className="jsapi-kv" testID="jsapi-scheme">
        useColorScheme() = {scheme}
      </Text>
      <Text className="jsapi-kv" testID="jsapi-safe-area">
        env(safe-area-inset-top) = {String(safeTop)} | bottom = {String(safeBottom)}
      </Text>
      <Text className="jsapi-kv" testID="jsapi-units">
        1rem = {String(oneRem)} | 100vw = {String(fullVw)} | 100vh = {String(fullVh)}
      </Text>
    </View>
  );
}

export function ScreenJsApi({ theme, onToggleTheme }: ScreenJsApiProps) {
  const [darkClass, setDarkClass] = useState(() => documentElement.classList.contains('dark'));
  const [dir, setDir] = useState<'ltr' | 'rtl'>(() =>
    documentElement.dir === 'rtl' ? 'rtl' : 'ltr',
  );
  const [brandOverride, setBrandOverride] = useState(false);
  const [unrelatedCount, setUnrelatedCount] = useState(0);
  const [scopeIdx, setScopeIdx] = useState(0);
  const [localIdx, setLocalIdx] = useState(0);
  const [directRead, setDirectRead] = useState<string>('');

  const cardRef = useRef<ComponentRef<typeof View> | null>(null);

  const toggleDarkClass = useCallback(() => {
    const next = documentElement.classList.toggle('dark');
    setDarkClass(next);
  }, []);

  const toggleDir = useCallback(() => {
    const next = dir === 'ltr' ? 'rtl' : 'ltr';
    documentElement.dir = next;
    setDir(next);
  }, [dir]);

  const toggleBrandOverride = useCallback(() => {
    if (brandOverride) {
      documentElement.style.removeProperty('--js-brand');
      setBrandOverride(false);
    } else {
      documentElement.style.setProperty('--js-brand', '#e11d48');
      setBrandOverride(true);
    }
  }, [brandOverride]);

  const bumpUnrelated = useCallback(() => {
    setUnrelatedCount((n) => {
      const next = n + 1;
      documentElement.style.setProperty('--js-unrelated', String(next));
      return next;
    });
  }, []);

  const readImperative = useCallback(() => {
    const rootVal = getCSSVariable('--js-brand');
    const refVal = getCSSVariable('--js-local', cardRef);
    setDirectRead(`root=${String(rootVal)} | ref=${String(refVal)}`);
  }, []);

  return (
    <ScrollView className="jsapi-scroll" contentContainerStyle={{ padding: 12, gap: 10 }}>
      <View className="jsapi-card">
        <Text className="jsapi-heading">documentElement Controls</Text>
        <View className="jsapi-btn-row">
          <Pressable className="jsapi-btn" onPress={toggleDarkClass} testID="btn-toggle-dark-class">
            <Text className="jsapi-btn-text">.dark: {darkClass ? 'ON' : 'OFF'}</Text>
          </Pressable>
          <Pressable className="jsapi-btn" onPress={onToggleTheme} testID="btn-toggle-data-theme">
            <Text className="jsapi-btn-text">data-theme: {theme}</Text>
          </Pressable>
          <Pressable className="jsapi-btn" onPress={toggleDir} testID="btn-toggle-dir">
            <Text className="jsapi-btn-text">dir: {dir}</Text>
          </Pressable>
          <Pressable
            className="jsapi-btn"
            onPress={toggleBrandOverride}
            testID="btn-toggle-brand-var"
          >
            <Text className="jsapi-btn-text">
              {brandOverride ? 'Reset --js-brand' : 'Set --js-brand #e11d48'}
            </Text>
          </Pressable>
          <Pressable className="jsapi-btn" onPress={bumpUnrelated} testID="btn-bump-unrelated">
            <Text className="jsapi-btn-text">Mutate --js-unrelated ({unrelatedCount})</Text>
          </Pressable>
          <Pressable className="jsapi-btn" onPress={readImperative} testID="btn-read-imperative">
            <Text className="jsapi-btn-text">getCSSVariable()</Text>
          </Pressable>
        </View>
        <View className="jsapi-dark-banner">
          <Text className="jsapi-kv">
            className=&quot;{documentElement.className}&quot; | dir=&quot;{documentElement.dir}&quot;
          </Text>
          {directRead.length > 0 && <Text className="jsapi-kv">{directRead}</Text>}
        </View>
        <View className="jsapi-dir-box">
          <Text className="jsapi-kv">RTL-aware box (:dir(rtl) flips border &amp; alignment)</Text>
        </View>
      </View>

      <View className="jsapi-card">
        <Text className="jsapi-heading">useCSSVariable (0 Extra Renders Proof)</Text>
        <RootBrandReader />

        <CSSScope
          className="jsapi-scope-box"
          style={{ '--js-brand': SCOPE_PALETTE[scopeIdx] }}
        >
          <ScopeBrandReader />
          <Pressable
            className="jsapi-btn"
            onPress={() => setScopeIdx((i) => (i + 1) % SCOPE_PALETTE.length)}
            testID="btn-cycle-scope"
          >
            <Text className="jsapi-btn-text">Cycle CSSScope --js-brand</Text>
          </Pressable>
        </CSSScope>

        <View
          ref={cardRef}
          className="jsapi-ref-box"
          style={{ '--js-local': LOCAL_PALETTE[localIdx] }}
        >
          <RefLocalReader targetRef={cardRef} />
          <Pressable
            className="jsapi-btn"
            onPress={() => setLocalIdx((i) => (i + 1) % LOCAL_PALETTE.length)}
            testID="btn-cycle-local"
          >
            <Text className="jsapi-btn-text">Cycle ref --js-local</Text>
          </Pressable>
        </View>
      </View>

      <EnvironmentMetricsPanel />

      <View className="jsapi-card">
        <Text className="jsapi-heading">Platform Color Roles (UIKit / Material 3)</Text>
        <View className="jsapi-role-grid">
          <RoleSwatch name="--label" />
          <RoleSwatch name="--background" />
          <RoleSwatch name="--secondary-background" />
          <RoleSwatch name="--link" />
          <RoleSwatch name="--on-accent" />
          <RoleSwatch name="--system-red" />
          <RoleSwatch name="--system-blue" />
          <RoleSwatch name="--separator" />
        </View>
        <View className="jsapi-role-paint-preview">
          <Text className="jsapi-role-paint-text">
            Painted via var(--label) on var(--secondary-background)
          </Text>
        </View>
      </View>
    </ScrollView>
  );
}
