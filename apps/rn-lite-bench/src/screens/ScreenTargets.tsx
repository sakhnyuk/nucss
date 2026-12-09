import React, { useEffect, useRef, useState } from 'react';
import {
  ActivityIndicator,
  FlatList,
  Image,
  Platform,
  Pressable,
  ScrollView,
  Switch,
  Text,
  TextInput,
  View,
} from 'react-native';
import { Home, Heart, Sparkles } from 'lucide-react-native';
import { LiquidGlassView } from '@callstack/liquid-glass';
import { registerCssTarget } from '@nucss/rn-lite';
import { benchLog, getBenchRuntime } from '../benchDiagnostics';

interface Props {
  theme: 'light' | 'dark';
  onToggleTheme: () => void;
}

// 16x16 dark-slate rounded PNG data URI for verifying Image object-fit + accent-color tinting.
const SAMPLE_PNG_URI =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAAAI0lEQVR4nGNgAAI5Tev/5GAGSjTDDRk1YNSAUQOoZACl2RkAq9p7DKFGGxgAAAAASUVORK5CYII=';

const GRID_ITEMS = ['Grid A', 'Grid B', 'Grid C', 'Grid D'];

export function ScreenTargets({ theme }: Props) {
  const rendersRef = useRef(0);
  rendersRef.current += 1;
  const nativeThemeRef = useRef<'light' | 'dark'>(theme);

  const [switchOn, setSwitchOn] = useState(true);
  const [peChildTaps, setPeChildTaps] = useState(0);
  const [importantOn, setImportantOn] = useState(true);
  const [customTargetOk, setCustomTargetOk] = useState(false);

  useEffect(() => {
    registerCssTarget('NucBenchCustomGlyph', {
      componentKind: 'symbol',
      props: {
        tintColor: { prop: 'glyphTint', fallbackChannel: 'color' },
      },
      skipBackgroundColor: true,
    });
    setCustomTargetOk(typeof getBenchRuntime()?.registerTarget === 'function');
  }, []);

  const flipNativeTheme = () => {
    const next = nativeThemeRef.current === 'light' ? 'dark' : 'light';
    nativeThemeRef.current = next;
    getBenchRuntime()?.setRootAttr('data-theme', next);
    benchLog(`[B3] native theme -> ${next} (renders=${rendersRef.current})`);
  };

  return (
    <ScrollView
      className="flex-1"
      contentContainerClassName="targets-scroll-content"
      contentContainerStyle={{ paddingBottom: 32 }}
    >
      <View className="card">
        <Text className="card-title">B3 + Wave 2 Targets (renders={rendersRef.current})</Text>
        <Text className="card-muted">
          Native theme flip keeps React renders unchanged while SVG, LiquidGlass, TextSpan,
          Switch, ActivityIndicator, Image, and registerCssTarget ({customTargetOk ? 'JSI OK' : 'stub'}) work natively.
        </Text>
        <View className="mt-2">
          <Pressable className="btn-press" onPress={flipNativeTheme}>
            <Text className="btn-press-text">Native Theme Flip (0 rerender)</Text>
          </Pressable>
        </View>
      </View>

      <View className="card">
        <Text className="card-title">lucide-react-native (RNSVGSvgView* currentColor)</Text>
        <View className="flex-row gap-4 mt-3 items-center icon-wrap">
          <View className="items-center">
            <Home size={30} className="icon-wrap" />
            <Text className="card-muted">Inherited</Text>
          </View>
          <View className="items-center">
            <Heart size={30} className="icon-wrap-alt" />
            <Text className="card-muted">CSS Pink</Text>
          </View>
          <View className="items-center">
            <Sparkles size={30} color="#16a34a" className="icon-wrap-alt" />
            <Text className="card-muted">Explicit Green</Text>
          </View>
        </View>
      </View>

      <View className="card">
        <Text className="card-title">Nested Text (TextSpan) + TextInput Inheritance</Text>
        <Text className="span-outer mt-2">
          Outer inherited text with{' '}
          <Text className="span-override">bold pink span</Text> and{' '}
          <Text className="span-override-alt">italic emerald span</Text>.
        </Text>
        <View className="inherited-input-wrap mt-2">
          <TextInput
            className="targets-input"
            placeholder="Orange ::placeholder & purple inherited text"
          />
        </View>
      </View>

      <View className="card">
        <Text className="card-title">Switch (accent-color), ActivityIndicator &amp; Image</Text>
        <View className="flex-row items-center gap-4 mt-2">
          <View className="targets-accent-wrap">
            <Switch value={switchOn} onValueChange={setSwitchOn} />
          </View>
          <View className="icon-wrap-alt">
            <ActivityIndicator />
          </View>
          <Image source={{ uri: SAMPLE_PNG_URI }} className="targets-image-tint" />
          <View className="icon-wrap-alt">
            <Image source={{ uri: SAMPLE_PNG_URI }} className="targets-image-plain" />
          </View>
        </View>
        <Text className="card-muted mt-1">
          Switch inherits pink accent-color; green tinted template image vs untinted plain image.
        </Text>
      </View>

      <View className="card">
        <Text className="card-title">FlatList columnWrapperClassName (2 cols)</Text>
        <FlatList
          scrollEnabled={false}
          data={GRID_ITEMS}
          keyExtractor={(item) => item}
          numColumns={2}
          columnWrapperClassName="targets-grid-row"
          contentContainerClassName="mt-2"
          renderItem={({ item }) => (
            <View className="targets-grid-cell">
              <Text className="card-title">{item}</Text>
            </View>
          )}
        />
      </View>

      <View className="card">
        <Text className="card-title">pointer-events: none parent + auto child</Text>
        <View className="pe-none-box mt-2">
          <Text className="card-muted">Parent has pointer-events: none (promoted to box-none)</Text>
          <Pressable
            className="pe-auto-btn mt-2"
            onPress={() => setPeChildTaps((c) => c + 1)}
          >
            <Text className="btn-press-text">Auto Child Taps: {peChildTaps}</Text>
          </Pressable>
        </View>
      </View>

      <View className="card">
        <Text className="card-title">!important &gt; inline style (+ restore on toggle)</Text>
        <View
          className={importantOn ? 'imp-override mt-2' : 'imp-normal mt-2'}
          style={{ backgroundColor: '#64748b' }}
        >
          <Text className="btn-press-text">
            {importantOn
              ? 'Red (!important beats inline slate)'
              : 'Slate (inline beats normal blue)'}
          </Text>
        </View>
        <Pressable className="btn-press mt-2" onPress={() => setImportantOn((v) => !v)}>
          <Text className="btn-press-text">Toggle !important ({importantOn ? 'ON' : 'OFF'})</Text>
        </Pressable>
      </View>

      <View className="card">
        <Text className="card-title">LiquidGlassView (accent-color -&gt; tintColor)</Text>
        {Platform.OS === 'ios' ? (
          <LiquidGlassView className="glass-box mt-2 icon-wrap">
            <Text className="card-title">iOS Liquid Glass Surface</Text>
            <Text className="card-muted">
              tintColor updates from --glass-tint; color &amp; vars pass through to children.
            </Text>
          </LiquidGlassView>
        ) : (
          <View className="card-accent mt-2">
            <Text className="card-title">Android Fallback Card</Text>
            <Text className="card-muted">
              LiquidGlassView is iOS-native; on Android this verifies accent styling.
            </Text>
          </View>
        )}
      </View>
    </ScrollView>
  );
}
