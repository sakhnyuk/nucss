import { View } from '@nucss/nitro-ui'
import { Input, Textarea } from '../../kit/input'
import { Label } from '../../kit/label'

export function Fields() {
  return (
    // #region example
    <View className="flex flex-col gap-4">
      <View className="flex flex-col gap-2">
        <Label>Email</Label>
        <Input placeholder="Email" />
      </View>
      <View className="flex flex-col gap-2">
        <Label>Your message</Label>
        <Textarea placeholder="Type your message here." />
      </View>
    </View>
    // #endregion
  )
}
