import { View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button } from '../../kit/button'

export function State() {
  const [open, setOpen] = useState(true)
  return (
    <View className="flex flex-col gap-3">
      <Button variant="outline" size="sm" className="self-start" onPress={() => setOpen((o) => !o)}>
        {open ? 'Close' : 'Open'}
      </Button>
      {/* #region example */}
      <View
        data-state={open ? 'open' : 'closed'}
        className="h-16 rounded-lg bg-indigo-500 duration-200 data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=open]:zoom-in-95 data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=closed]:zoom-out-95 data-[state=closed]:fill-mode-forwards"
      />
      {/* #endregion */}
    </View>
  )
}
