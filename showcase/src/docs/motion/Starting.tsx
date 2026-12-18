import { View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button } from '../../kit/button'

export function Starting() {
  const [rows, setRows] = useState([1])
  return (
    <View className="flex flex-col gap-3">
      <Button variant="outline" size="sm" className="self-start" onPress={() => setRows((r) => [...r, r.length + 1])}>
        Add a row
      </Button>
      {/* #region example */}
      <View className="flex flex-col gap-2">
        {rows.map((row) => (
          <View
            key={row}
            className="h-8 rounded bg-emerald-500 transition-[translate,opacity] duration-300 ease-out starting:translate-x-8 starting:opacity-0"
          />
        ))}
      </View>
      {/* #endregion */}
    </View>
  )
}
