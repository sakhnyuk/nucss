import React from 'react';
import { ScrollView, Text, View } from 'react-native';
import { useRouter } from 'expo-router';
import { ChevronRight } from 'lucide-react-native';
import { CssPressable } from '../../../src/components/CssPressable';
import { DOC_ENTRIES, type DocEntry } from '../../../src/screens/docs';
import { useAppTheme } from '../../../src/theme/ThemeProvider';

const GROUPS: DocEntry['group'][] = ['Layout', 'Paint & Motion', 'Cascade & Theming'];

export default function DocsIndex() {
  const router = useRouter();
  const { resolved } = useAppTheme();
  const chevronColor = resolved === 'dark' ? '#94a3b8' : '#64748b';

  return (
    <ScrollView
      className="flex-1 bg-app-bg"
      contentContainerClassName="flex flex-col gap-5 px-4 pt-3 pb-28"
      contentInsetAdjustmentBehavior="automatic"
    >
      <Text className="text-[14px] leading-[20px] text-app-muted">
        Interactive previews of CSS capabilities unavailable in stock React Native, compiled for
        TargetProfile::RnFull.
      </Text>

      {GROUPS.map((group) => {
        const items = DOC_ENTRIES.filter((entry) => entry.group === group);
        return (
          <View key={group} className="flex flex-col gap-2">
            <Text className="px-1 text-xs font-bold tracking-wider text-app-muted uppercase">
              {group}
            </Text>
            <View className="flex flex-col overflow-hidden rounded-2xl border border-app-border bg-app-surface">
              {items.map((item, idx) => (
                <CssPressable
                  key={item.slug}
                  onPress={() => router.push(`/(tabs)/docs/${item.slug}`)}
                  className={`flex flex-row items-center gap-3 px-4 py-3 active:bg-app-surface-2 ${idx > 0 ? 'border-t border-app-border' : ''}`}
                >
                  <View className="flex flex-1 flex-col gap-0.5">
                    <Text className="text-[15px] font-bold text-app-fg">{item.title}</Text>
                    <Text className="text-[12px] leading-[17px] text-app-muted">{item.summary}</Text>
                  </View>
                  <ChevronRight size={18} color={chevronColor} />
                </CssPressable>
              ))}
            </View>
          </View>
        );
      })}
    </ScrollView>
  );
}
