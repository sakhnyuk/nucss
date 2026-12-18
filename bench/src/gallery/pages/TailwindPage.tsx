// Page 9: Tailwind. Every className on this page is a Tailwind 4 utility, colors and fonts included; their CSS is
// Tailwind's own output for this file, made by @nucss/tailwind when the app is built and whenever this file
// is saved (../tailwind.css). Add a class here with the dev server running and it is on screen.
import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button, Buttons, Code, Label } from '../ui'

type Person = { name: string; role: string; progress: string; bg: string; badge: boolean }

const people: Person[] = [
  { name: 'Ada Lovelace', role: 'Engine design', progress: 'w-1/3', bg: 'bg-blue-500', badge: true },
  { name: 'Grace Hopper', role: 'Compilers', progress: 'w-2/3', bg: 'bg-purple-500', badge: false },
  { name: 'Alan Kay', role: 'Objects and messages', progress: 'w-1/2', bg: 'bg-teal-500', badge: false },
  { name: 'Margaret Hamilton', role: 'Flight software', progress: 'w-full', bg: 'bg-orange-500', badge: true },
]

export function TailwindPage() {
  const [count, setCount] = useState(4)
  const [badges, setBadges] = useState(true)
  const shown = people.slice(0, count)
  const stats = [
    ['Shown', String(shown.length)],
    ['Badges', String(badges ? shown.filter((p) => p.badge).length : 0)],
    ['Columns', 'md: 2'],
  ] as const
  return (
    <View className="flex flex-col gap-4 p-4 dark:gap-6">
      <Text className="text-sm text-zinc-500">
        Only Tailwind utilities below: flex, grid, gap-*, p-*, size-*, w-1/3, aspect-video, md:grid-cols-2, active:pl-6,
        group-active:w-full, has-[.tw-badge]:py-5, odd:ml-4, first:mt-0, arbitrary values, and now bg-*, text-*,
        rounded-*, shadow-*, ring-*, bg-linear-*. Hold a card; switch to dark mode for dark:gap-6 and the dark: colors.
      </Text>

      <View className="flex flex-row items-center justify-between gap-3">
        <Text className="text-[22px] font-bold">Team</Text>
        <View className="flex flex-row items-center gap-2 rounded-xl bg-zinc-500/15 px-3 py-1.5">
          <View className="size-2 rounded-full bg-green-500" />
          <Text className="text-[13px]">{`${count} online`}</Text>
        </View>
      </View>

      <View className="grid grid-cols-3 gap-3">
        {stats.map(([label, value]) => (
          <View key={label} className="flex flex-col gap-1 rounded-xl bg-white p-3 shadow-sm ring-1 ring-zinc-200 dark:bg-zinc-900 dark:ring-zinc-800">
            <Text className="text-xl font-semibold">{value}</Text>
            <Text className="text-xs text-zinc-500">{label}</Text>
          </View>
        ))}
      </View>

      <View className="flex flex-col gap-3 md:grid md:grid-cols-2">
        {shown.map((p) => (
          <View
            key={p.name}
            className="group relative flex flex-row items-center gap-3 rounded-2xl bg-zinc-500/10 p-3 active:bg-zinc-500/20 active:pl-6 has-[.tw-badge]:py-5"
          >
            <View className={`flex size-12 shrink-0 rounded-full ${p.bg}`}>
              <View className="m-auto">
                <Label>{p.name.slice(0, 1)}</Label>
              </View>
            </View>
            <View className="flex min-w-0 flex-1 flex-col gap-1">
              <Text className="text-base font-semibold" numberOfLines={1}>
                {p.name}
              </Text>
              <Text className="text-[13px] text-zinc-500" numberOfLines={1}>
                {p.role}
              </Text>
              <View className="mt-1 h-1.5 w-full rounded-full bg-zinc-500/15">
                <View className={`h-1.5 rounded-full ${p.progress} ${p.bg} group-active:w-full`} />
              </View>
            </View>
            {badges && p.badge ? (
              <View className="tw-badge absolute top-2 right-2 size-2.5 rounded-full bg-red-500" />
            ) : null}
          </View>
        ))}
      </View>

      <Buttons>
        <Button title="Add" onTap={() => setCount((c) => Math.min(people.length, c + 1))} />
        <Button title="Remove" onTap={() => setCount((c) => Math.max(1, c - 1))} tone="gray" />
        <Button title={badges ? 'Hide badges' : 'Show badges'} onTap={() => setBadges((b) => !b)} tone="purple" />
      </Buttons>

      <View className="flex flex-col">
        {['first:mt-0', 'odd:ml-4', 'mt-2 on every row', 'odd:ml-4', 'last row'].map((s, i) => (
          <View key={String(i)} className="mt-2 flex h-8 rounded-lg bg-blue-500 px-3 first:mt-0 odd:ml-4 odd:bg-sky-500">
            <View className="my-auto">
              <Label>{s}</Label>
            </View>
          </View>
        ))}
      </View>

      <View className="flex aspect-video w-full rounded-2xl bg-linear-to-br from-violet-500 to-fuchsia-500">
        <View className="m-auto">
          <Text className="text-lg font-semibold tracking-wide text-white uppercase">aspect-video w-full</Text>
        </View>
      </View>

      <View className="mx-auto w-[calc(100%-40px)] max-w-md rounded-[10px] border border-dashed border-zinc-400 p-[10px]">
        <Code>{'mx-auto w-[calc(100%-40px)] max-w-md p-[10px]'}</Code>
      </View>

      <View className="rounded-[10px] p-3 ios:bg-sky-500 android:bg-green-600">
        <Label>ios:bg-sky-500 android:bg-green-600: the platform the app runs on</Label>
      </View>

      <View className="hidden rounded-[10px] bg-green-500 md:flex md:p-4">
        <Label>hidden md:flex: only on screens 48rem (768px) and wider</Label>
      </View>
    </View>
  )
}
