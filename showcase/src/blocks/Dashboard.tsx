// A dashboard made of the kit: stat cards, a bar chart drawn with CSS (each bar a flex item, its height inline),
// recent sales, and a list of transactions. Static data, no navigation: the screen the bench measures as the kit's
// realistic load (showcase/README.md).
import { Text, View } from '@nucss/nitro-ui'
import { Avatar } from '../kit/avatar'
import { Badge } from '../kit/badge'
import { Button } from '../kit/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '../kit/card'
import { cn } from '../kit/cn'
import { Separator } from '../kit/separator'

const stats = [
  { title: 'Total revenue', value: '$45,231.89', change: '+20.1% from last month' },
  { title: 'Subscriptions', value: '+2,350', change: '+180.1% from last month' },
  { title: 'Sales', value: '+12,234', change: '+19% from last month' },
  { title: 'Active now', value: '+573', change: '+201 since last hour' },
]

const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
const revenue = [42, 65, 38, 80, 56, 92, 70, 48, 85, 60, 74, 95]

const people = ['Olivia Martin', 'Jackson Lee', 'Isabella Nguyen', 'William Kim', 'Sofia Davis', 'Liam Johnson', 'Emma Brown', 'Noah Wilson']
const sales = people.map((name, i) => ({
  name,
  email: `${name.split(' ')[0]!.toLowerCase()}@example.com`,
  amount: `+$${(1999 - i * 137).toLocaleString('en-US')}.00`,
}))

const statuses = ['paid', 'pending', 'failed', 'paid', 'paid', 'refunded'] as const
const transactions = Array.from({ length: 24 }, (_, i) => ({
  id: `INV-${(1042 + i).toString()}`,
  customer: people[i % people.length]!,
  status: statuses[i % statuses.length]!,
  amount: `$${(120 + ((i * 7919) % 900)).toLocaleString('en-US')}.00`,
}))

function StatCard({ title, value, change }: (typeof stats)[number]) {
  return (
    <Card className="gap-2 py-4">
      <CardHeader className="px-4">
        <CardDescription>{title}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-1 px-4">
        <Text className="text-2xl font-bold tabular-nums">{value}</Text>
        <Text className="text-xs text-muted-foreground">{change}</Text>
      </CardContent>
    </Card>
  )
}

function Chart() {
  return (
    <Card>
      <CardHeader>
        <CardTitle>Overview</CardTitle>
        <CardDescription>Revenue by month</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-2">
        <View className="flex h-40 flex-row items-end gap-1.5">
          {revenue.map((value, i) => (
            <View key={months[i]} className="flex-1 rounded-t-sm bg-chart-1" layout={{ height: `${value}%` }} />
          ))}
        </View>
        <View className="flex flex-row gap-1.5">
          {months.map((m) => (
            <Text key={m} className="flex-1 text-center text-caption2 text-muted-foreground">{m.slice(0, 1)}</Text>
          ))}
        </View>
      </CardContent>
    </Card>
  )
}

function RecentSales() {
  return (
    <Card>
      <CardHeader>
        <CardTitle>Recent sales</CardTitle>
        <CardDescription>You made 265 sales this month.</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-5">
        {sales.map((s) => (
          <View key={s.email} className="flex flex-row items-center gap-3">
            <Avatar fallback={s.name.split(' ').map((w) => w[0]).join('')} className="size-9" />
            <View className="flex min-w-0 flex-1 flex-col">
              <Text className="text-sm leading-none font-medium">{s.name}</Text>
              <Text className="mt-1 text-sm text-muted-foreground">{s.email}</Text>
            </View>
            <Text className="text-sm font-medium tabular-nums">{s.amount}</Text>
          </View>
        ))}
      </CardContent>
    </Card>
  )
}

const statusVariant = { paid: 'secondary', pending: 'outline', failed: 'destructive', refunded: 'outline' } as const

function Transactions() {
  return (
    <Card className="gap-0 pb-0">
      <CardHeader className="pb-4">
        <CardTitle>Transactions</CardTitle>
        <CardDescription>Recent transactions from your store.</CardDescription>
      </CardHeader>
      <View className="flex flex-row border-y border-border bg-muted/50 px-6 py-2">
        <Text className="flex-1 text-xs font-medium text-muted-foreground">Invoice</Text>
        <Text className="w-24 text-xs font-medium text-muted-foreground">Status</Text>
        <Text className="w-20 shrink-0 text-right text-xs font-medium text-muted-foreground">Amount</Text>
      </View>
      {transactions.map((t, i) => (
        <View key={t.id} className={cn('flex flex-row items-center px-6 py-3', i > 0 && 'border-t border-border')}>
          <View className="flex min-w-0 flex-1 flex-col">
            <Text className="text-sm font-medium">{t.id}</Text>
            <Text className="text-xs text-muted-foreground">{t.customer}</Text>
          </View>
          <View className="w-24">
            <Badge variant={statusVariant[t.status]}>{t.status[0]!.toUpperCase() + t.status.slice(1)}</Badge>
          </View>
          <Text className="w-20 shrink-0 text-right text-sm tabular-nums">{t.amount}</Text>
        </View>
      ))}
    </Card>
  )
}

/** The dashboard's content, without a screen around it. */
export function Dashboard() {
  return (
    <View className="flex flex-col gap-4">
      <View className="flex flex-row items-center justify-between">
        <Text className="text-sm text-muted-foreground">Jan 20 to Feb 9, 2026</Text>
        <Button>Download</Button>
      </View>
      <View className="grid grid-cols-2 gap-3">
        {stats.map((s) => (
          <StatCard key={s.title} {...s} />
        ))}
      </View>
      <Chart />
      <RecentSales />
      <Separator />
      <Transactions />
    </View>
  )
}
