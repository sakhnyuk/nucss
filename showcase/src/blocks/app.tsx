// A block that opens as an app: its first screen is pushed full-screen from the Blocks list, its other screens are
// routes of the same native stack (`<app>-<screen>`), and its files open as code in a native sheet (`<app>-source`)
// from a "Source" row the app puts on its first screen. An app is registered in index.ts as `...blockApp(app)`.
import { useNavigation, type StackNavigationOptions } from 'nitro-ui-navigation'
import { useSafeAreaInsets } from 'nitro-ui-renderer'
import { ScrollView, Text, View } from '@nucss/nitro-ui'
import { useState, type ComponentType } from 'react'
import { Icon } from '../kit/icon'
import { Pressable } from '../kit/pressable'
import { Chips, Code } from '../shell/doc'
import type { PageEntry, ScreenOptions } from '../shell/registry'
import { BlockIcon } from './icons'

/** A screen of an app besides its first: a route of the Blocks stack, not listed. */
export interface AppScreen {
  /** Its route is `<app>-<name>` (appRoute). */
  name: string
  /** The native title, unless its options set one from the route. */
  title: string
  Screen: ComponentType
  options?: ScreenOptions
}

export interface BlockApp {
  /** The route of the first screen, and the prefix of the others. */
  name: string
  /** The row in Blocks and the first screen's native title. */
  title: string
  summary: string
  /** The group it is listed under in Blocks. */
  group?: string
  /** The first screen. */
  Root: ComponentType
  /** The first screen's stack options (its title is `title`). */
  options?: ScreenOptions
  screens?: AppScreen[]
  /** What the Source sheet shows, in this order: each file's path and its text (`import code from './X.tsx?source'`). */
  files: { path: string; code: string }[]
}

/** The native sheet the Source row opens. */
export const SOURCE_SHEET: StackNavigationOptions = {
  presentation: 'modal',
  sheetAllowedDetents: [0.5, 1],
  sheetGrabberVisible: true,
  headerShown: false,
}

const apps = new Map<string, BlockApp>()

/** The route of one of an app's screens: appRoute('mail', 'message') is 'mail-message'. */
export function appRoute(app: string, screen: string): string {
  return `${app}-${screen}`
}

/** The pages of an app on the Blocks stack: its first screen (listed), its other screens and its Source sheet. */
export function blockApp(app: BlockApp): PageEntry[] {
  apps.set(app.name, app)
  const group = app.group ?? 'Screens'
  return [
    { name: app.name, title: app.title, summary: app.summary, Page: app.Root, group, options: app.options },
    ...(app.screens ?? []).map((s) => ({ name: appRoute(app.name, s.name), title: s.title, summary: '', Page: s.Screen, group, hidden: true, options: s.options })),
    { name: appRoute(app.name, 'source'), title: 'Source', summary: '', Page: sourceSheet(app), group, hidden: true, options: SOURCE_SHEET },
  ]
}

/** The row that opens an app's files as code. */
export function SourceRow({ app }: { app: string }) {
  const navigation = useNavigation<{ push(name: string): void }>()
  const count = apps.get(app)?.files.length ?? 0
  return (
    <Pressable
      onPress={() => navigation.push(appRoute(app, 'source'))}
      className="flex min-h-11 flex-row items-center gap-3 rounded-xl border border-border bg-card px-4 py-3 active:bg-accent"
    >
      <BlockIcon name="code" className="size-5 text-muted-foreground" />
      <Text className="flex-1 text-body text-card-foreground">Source</Text>
      <Text className="text-subheadline text-muted-foreground">{count === 1 ? '1 file' : `${count} files`}</Text>
      <Icon name="chevron-right" className="text-muted-foreground" />
    </Pressable>
  )
}

function sourceSheet(app: BlockApp): ComponentType {
  return function SourceSheet() {
    const insets = useSafeAreaInsets()
    const paths = app.files.map((f) => f.path)
    const [path, setPath] = useState(paths[0] ?? '')
    const file = app.files.find((f) => f.path === path)
    return (
      <View className="flex min-h-0 flex-1 flex-col bg-background">
        <ScrollView className="min-h-0 flex-1">
          <View className="flex flex-col gap-4 px-4 pt-6" layout={{ paddingBottom: insets.bottom + 24 }}>
            <View className="flex flex-col gap-0.5">
              <Text className="text-title3 font-semibold text-foreground">{app.title}</Text>
              <Text className="text-subheadline text-muted-foreground">{`Source, ${paths.length === 1 ? '1 file' : `${paths.length} files`}`}</Text>
            </View>
            <Chips options={paths} value={path} onChange={setPath} />
            {file === undefined ? null : <Code>{file.code}</Code>}
          </View>
        </ScrollView>
      </View>
    )
  }
}
