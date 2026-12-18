import { View } from '@nucss/nitro-ui'
import './areas.css'

export function Areas() {
  return (
    // #region example
    <View className="layout">
      <View className="layout-head rounded-md bg-sky-500 p-2" />
      <View className="layout-side rounded-md bg-pink-500 p-2" />
      <View className="layout-main rounded-md bg-indigo-500 p-2" />
      <View className="layout-foot rounded-md bg-amber-500 p-2" />
    </View>
    // #endregion
  )
}
