// A settings screen made of the kit: grouped rows as the platforms draw them (rounded groups on iOS, flat ones on
// Android, through `ios:` / `android:`), switches, rows that open more, and a destructive action.
import { Text, View } from '@nucss/nitro-ui'
import type { ReactNode } from 'react'
import { Avatar } from '../kit/avatar'
import { Button } from '../kit/button'
import { cn } from '../kit/cn'
import { Icon } from '../kit/icon'
import { Pressable } from '../kit/pressable'
import { Switch } from '../kit/switch'

function Group({ title, footer, children }: { title: string; footer?: string; children: ReactNode }) {
  return (
    <View className="flex flex-col gap-1.5">
      <Text className="px-4 text-footnote text-muted-foreground uppercase android:normal-case android:font-medium android:text-primary">{title}</Text>
      <View className="overflow-hidden bg-card ios:rounded-xl android:rounded-none">{children}</View>
      {footer === undefined ? null : <Text className="px-4 text-footnote text-muted-foreground">{footer}</Text>}
    </View>
  )
}

function Row({ label, detail, first, children, onPress }: { label: string; detail?: string; first?: boolean; children?: ReactNode; onPress?: () => void }) {
  return (
    <Pressable
      onPress={onPress}
      className={cn('flex min-h-11 flex-row items-center gap-3 px-4 py-2 active:bg-accent', !first && 'border-t border-border ios:ml-4 ios:pl-0')}
    >
      <Text className="flex-1 text-body text-card-foreground">{label}</Text>
      {detail === undefined ? null : <Text className="text-body text-muted-foreground">{detail}</Text>}
      {children ?? <Icon name="chevron-right" className="text-muted-foreground" />}
    </Pressable>
  )
}

export function Settings() {
  return (
    <View className="-mx-4 flex flex-col gap-6 bg-muted px-4 py-4 ios:bg-secondary">
      <Pressable className="flex flex-row items-center gap-3 rounded-xl bg-card p-4 active:bg-accent">
        <Avatar fallback="PD" className="size-14" />
        <View className="flex flex-1 flex-col">
          <Text className="text-title3 font-semibold text-card-foreground">Pedro Duarte</Text>
          <Text className="text-subheadline text-muted-foreground">Account, security, purchases</Text>
        </View>
        <Icon name="chevron-right" className="text-muted-foreground" />
      </Pressable>
      <Group title="Connectivity">
        <Row label="Airplane mode" first>
          <Switch />
        </Row>
        <Row label="Wi-Fi" detail="Home" />
        <Row label="Bluetooth" detail="On" />
      </Group>
      <Group title="Notifications" footer="Previews show the text of a message on the lock screen.">
        <Row label="Allow notifications" first>
          <Switch defaultChecked />
        </Row>
        <Row label="Show previews" detail="When unlocked" />
        <Row label="Sounds">
          <Switch defaultChecked />
        </Row>
      </Group>
      <Group title="General">
        <Row label="Language" detail="English" first />
        <Row label="Date and time" />
        <Row label="Storage" detail="48.2 GB" />
      </Group>
      <Button variant="destructive">Sign out</Button>
    </View>
  )
}
