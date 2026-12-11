import React, { type ReactNode } from 'react';
import { ScrollView, Text, View } from 'react-native';
import { CssPressable } from './CssPressable';

export function DocScreen({ children }: { children: ReactNode }) {
  return (
    <ScrollView
      className="flex-1 bg-app-bg"
      contentContainerClassName="flex flex-col gap-5 px-4 pt-4 pb-28"
      contentInsetAdjustmentBehavior="automatic"
    >
      {children}
    </ScrollView>
  );
}

export function DocLead({ children, badge }: { children: string; badge?: string }) {
  return (
    <View className="flex flex-col gap-2">
      {badge !== undefined ? (
        <View className="self-start rounded-full bg-app-accent-soft px-2.5 py-1">
          <Text className="text-[11px] font-bold tracking-wide text-app-accent uppercase">
            {badge}
          </Text>
        </View>
      ) : null}
      <Text className="text-[15px] leading-[22px] text-app-muted">{children}</Text>
    </View>
  );
}

export function DocSection({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) {
  return (
    <View className="flex flex-col gap-2.5">
      <View className="flex flex-col gap-0.5">
        <Text className="text-[17px] font-bold text-app-fg">{title}</Text>
        {description !== undefined ? (
          <Text className="text-[13px] leading-[18px] text-app-muted">{description}</Text>
        ) : null}
      </View>
      {children}
    </View>
  );
}

export function DemoCard({
  children,
  className = '',
}: {
  children: ReactNode;
  className?: string;
}) {
  return (
    <View
      className={`flex flex-col gap-3 rounded-2xl border border-app-border bg-app-surface p-3.5 ${className}`}
    >
      {children}
    </View>
  );
}

export function PillButton({
  label,
  active = false,
  onPress,
}: {
  label: string;
  active?: boolean;
  onPress: () => void;
}) {
  return (
    <CssPressable
      onPress={onPress}
      data-active={active ? '' : undefined}
      className="rounded-lg border border-app-border bg-app-surface-2 px-3 py-1.5 data-[active]:border-app-accent data-[active]:bg-app-accent"
    >
      <Text
        className={
          active
            ? 'text-xs font-semibold text-app-accent-fg'
            : 'text-xs font-semibold text-app-fg'
        }
      >
        {label}
      </Text>
    </CssPressable>
  );
}

export function Tile({
  children,
  className = '',
}: {
  children: string;
  className?: string;
}) {
  return (
    <View
      className={`flex h-12 min-w-12 items-center justify-center rounded-xl bg-violet-500 px-2.5 ${className}`}
    >
      <Text className="text-xs font-bold text-white">{children}</Text>
    </View>
  );
}
