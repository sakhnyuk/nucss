import React, { useState } from 'react';
import { Switch, Text, TextInput, View } from 'react-native';
import { CssPressable } from '../../components/CssPressable';
import { DemoCard, DocLead, DocScreen, DocSection, PillButton } from '../../components/DocPrimitives';
import { useAppTheme } from '../../theme/ThemeProvider';

export function SelectorsDoc() {
  const { resolved } = useAppTheme();
  const [checked, setChecked] = useState(true);
  const [email, setEmail] = useState('invalid');
  const [inlineBg, setInlineBg] = useState<'#10b981' | '#f59e0b' | undefined>('#10b981');
  const [hasTag, setHasTag] = useState(true);

  const isInvalid = !email.includes('@');
  const mutedColor = resolved === 'dark' ? '#94a3b8' : '#64748b';

  const cycleInline = () =>
    setInlineBg((prev) =>
      prev === '#10b981' ? '#f59e0b' : prev === '#f59e0b' ? undefined : '#10b981',
    );

  return (
    <DocScreen>
      <DocLead badge="Selectors & Cascade">
        Full CSS selector matching in Rust: :has(), :nth-child(), :first-child/:last-child,
        :is()/:where()/:not(), :active, :focus-within, :checked, :invalid, @layer, and !important vs
        inline style.
      </DocLead>

      <DocSection
        title=":first-child, :last-child & :nth-child(odd / 3n)"
        description="Odd rows get tinted backgrounds; every 3rd row gets an accent border; first/last round outer corners."
      >
        <DemoCard>
          <View className="flex flex-col gap-1.5">
            {['Row 1 (:first-child, odd)', 'Row 2', 'Row 3 (odd, 3n)', 'Row 4', 'Row 5 (odd)', 'Row 6 (:last-child, 3n)'].map(
              (label) => (
                <View key={label} className="doc-nth-item">
                  <Text className="text-xs font-semibold text-app-fg">{label}</Text>
                </View>
              ),
            )}
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title=":is(), :not() & :has()"
        description="Functional pseudo-classes select siblings, ancestors, and negated sets natively."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <View className="doc-logic-pill doc-kind-a flex-1 rounded-xl p-2.5">
              <Text className="text-xs font-semibold text-app-fg">:is(.a, .b)</Text>
            </View>
            <View className="doc-logic-pill doc-kind-b flex-1 rounded-xl p-2.5">
              <Text className="text-xs font-semibold text-app-fg">:is(.a, .b)</Text>
            </View>
            <View className="doc-logic-pill flex-1 rounded-xl p-2.5">
              <Text className="text-xs font-semibold text-app-muted">:not(.a,.b)</Text>
            </View>
          </View>

          <View className="flex flex-row items-center justify-between pt-1">
            <Text className="text-xs text-app-muted">Toggle descendant for :has(.tag)</Text>
            <PillButton
              label={hasTag ? 'Remove .tag' : 'Add .tag'}
              active={hasTag}
              onPress={() => setHasTag((v) => !v)}
            />
          </View>
          <View className="flex flex-row items-center justify-between rounded-xl border border-app-border bg-app-bg p-3 has-[.tag]:border-violet-500 has-[.tag]:bg-violet-500/12">
            <Text className="text-xs font-semibold text-app-fg">Parent matched by :has(.tag)</Text>
            {hasTag ? (
              <View className="tag rounded-md bg-violet-500 px-2 py-0.5">
                <Text className="text-[11px] font-bold text-white">.tag</Text>
              </View>
            ) : null}
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title=":checked, :invalid & :focus-within"
        description="Switch drives :checked (and parent :has(:checked)); TextInput aria-invalid drives :invalid."
      >
        <DemoCard>
          <View className="doc-check-wrap flex flex-row items-center justify-between rounded-xl border border-app-border bg-app-bg px-3 py-2">
            <Text className="text-xs font-semibold text-app-fg">
              Parent styled via :has(:checked)
            </Text>
            <Switch value={checked} onValueChange={setChecked} />
          </View>

          <View className="flex flex-col gap-1.5 rounded-xl border border-app-border bg-app-surface-2 p-2.5 focus-within:border-app-accent">
            <Text className="text-[11px] font-semibold text-app-muted">
              {isInvalid ? 'Enter "@" to clear :invalid' : 'Valid email (:invalid cleared)'}
            </Text>
            <TextInput
              className="doc-form-input"
              aria-invalid={isInvalid}
              value={email}
              onChangeText={setEmail}
              placeholder="name@example.com"
              placeholderTextColor={mutedColor}
              autoCapitalize="none"
            />
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="@layer & !important vs Inline style"
        description="Unlayered beats layered; later layer wins; !important reverses layer order and beats inline style."
      >
        <DemoCard>
          <View className="grid grid-cols-3 gap-2">
            <View className="doc-layer-a flex h-12 items-center justify-center rounded-xl px-2">
              <Text className="text-[10px] font-bold text-white text-center">unlayered wins</Text>
            </View>
            <View className="doc-layer-b flex h-12 items-center justify-center rounded-xl px-2">
              <Text className="text-[10px] font-bold text-white text-center">doc-high wins</Text>
            </View>
            <View className="doc-layer-c flex h-12 items-center justify-center rounded-xl px-2">
              <Text className="text-[10px] font-bold text-white text-center">low !important</Text>
            </View>
          </View>

          <View className="flex flex-row gap-2 pt-1">
            <CssPressable
              onPress={cycleInline}
              className="rounded-lg bg-app-accent px-3 py-1.5 active:scale-95"
            >
              <Text className="text-xs font-bold text-app-accent-fg">
                {`Inline bg: ${inlineBg ?? 'removed'}`}
              </Text>
            </CssPressable>
          </View>

          <View className="doc-imp-normal" style={{ backgroundColor: inlineBg }}>
            <Text className="text-xs font-bold text-white">
              Normal CSS (#2563eb) — inline style wins when set
            </Text>
          </View>
          <View className="doc-imp-wins" style={{ backgroundColor: inlineBg }}>
            <Text className="text-xs font-bold text-white">
              CSS !important (#e11d48) — always beats inline style
            </Text>
          </View>
        </DemoCard>
      </DocSection>
    </DocScreen>
  );
}
