import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Chips } from '../../shell/doc'

// The box's width with its border and padding (border-box); a container query reads its content box, 18 pt less:
// 206 (no query), 270 (@3xs: 16rem = 256), 302 (@2xs: 18rem = 288 too).
const widths = { '224': 'w-56', '288': 'w-72', '320': 'w-80' } as const
export type BoxWidth = keyof typeof widths

export function ContainerBox({ width }: { width: BoxWidth }) {
  return (
    // #region example
    <View className={`@container ${widths[width]} rounded-lg border border-border p-2`}>
      <View className="flex flex-col gap-2 @3xs:flex-row">
        <View className="h-10 rounded bg-sky-500 @3xs:w-16 @2xs:bg-emerald-500" />
        <Text className="text-xs @2xs:text-base">@3xs: a row, @2xs: green and larger</Text>
      </View>
    </View>
    // #endregion
  )
}

export function Container() {
  const [width, setWidth] = useState<BoxWidth>('224')
  return (
    <View className="flex flex-col gap-3">
      <Chips label="box width" options={['224', '288', '320'] as const} value={width} onChange={setWidth} />
      <ContainerBox width={width} />
    </View>
  )
}
