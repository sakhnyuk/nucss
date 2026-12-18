import { View } from '@nucss/nitro-ui'
import { useEffect, useState } from 'react'
import { Progress } from '../../kit/progress'

export function ProgressDemo() {
  const [value, setValue] = useState(13)
  useEffect(() => {
    const timer = setTimeout(() => setValue(66), 500)
    return () => clearTimeout(timer)
  }, [])
  return (
    // #region example
    <View className="flex flex-col gap-4">
      <Progress value={value} />
      <Progress value={33} className="h-1" />
    </View>
    // #endregion
  )
}
