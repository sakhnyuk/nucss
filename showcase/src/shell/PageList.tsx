// A tab's first screen: its pages by group, each a row that opens it.
import { useNavigation } from 'nitro-ui-navigation'
import { Text, View } from '@nucss/nitro-ui'
import { cn } from '../kit/cn'
import { Pressable } from '../kit/pressable'
import type { PageEntry } from './registry'
import { Lead } from './doc'
import { Screen } from './Screen'

export function PageList({ lead, pages }: { lead: string; pages: PageEntry[] }) {
  const navigation = useNavigation<{ push(name: string): void }>()
  const listed = pages.filter((p) => p.hidden !== true)
  const groups = [...new Set(listed.map((p) => p.group))]
  return (
    <Screen>
      <Lead>{lead}</Lead>
      {groups.map((group) => (
        <View key={group} className="flex flex-col gap-2">
          <Text className="px-1 text-footnote font-medium text-muted-foreground uppercase">{group}</Text>
          <View className="overflow-hidden rounded-xl border border-border bg-card">
            {listed
              .filter((p) => p.group === group)
              .map((p, i) => (
                <Pressable
                  key={p.name}
                  onPress={() => navigation.push(p.name)}
                  className={cn('min-h-14 flex flex-col justify-center gap-0.5 px-4 py-2.5 active:bg-accent', i > 0 && 'border-t border-border')}
                >
                  <Text className="text-body text-card-foreground">{p.title}</Text>
                  <Text className="text-footnote text-muted-foreground">{p.summary}</Text>
                </Pressable>
              ))}
          </View>
        </View>
      ))}
    </Screen>
  )
}
