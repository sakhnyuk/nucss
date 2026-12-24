import React, {useState} from 'react'
import {Platform, ScrollView, Text, View} from 'react-native'
import {router} from 'expo-router'
import {LinkZoomTransitionSource} from 'expo-router/build/link/preview/native'

function Source({id, children}: {id: string, children: React.ReactNode}) {
  return Platform.OS === 'ios'
    ? <LinkZoomTransitionSource identifier={id}>{children}</LinkZoomTransitionSource>
    : <>{children}</>
}

function stock(label: string, retained: boolean) {
  return React.createElement(View, {style: {width: 256}}, <Source id={label}>
    {React.createElement(View, {
      ...(retained && {collapsable: false}), style: {backgroundColor: '#efcfda', width: 240, height: 36},
    }, React.createElement(Text, null, label))}
  </Source>)
}

export default function RouterChecks() {
  const [count, toggle] = useState(0)
  const open = count % 2 === 1
  return <ScrollView contentContainerStyle={{paddingTop: 68, paddingHorizontal: 20}}>
    <Text className="button" onPress={() => router.back()}>Back to checks</Text>
    <Text className="button" onPress={() => toggle(count + 1)}>Toggle {count}</Text>
    <View className="router-card">
      <Text>First</Text>
      {open && <Text>Validation error</Text>}
      <Text>Last</Text>
      {open && <Text>End</Text>}
    </View>
    <View className="router-card">
      <View className="router-row"><Text>Reference</Text></View>
      <Source id="retained"><View collapsable={false} className="router-row"><Text>Wrapped</Text></View></Source>
    </View>
    {stock('Stock flattened', false)}
    {stock('Stock retained', true)}
    {open && <View className="router-card">
      {[1, 2, 3, 4, 5].map(n => <View key={n} className="router-row"><Text>Label {n}</Text></View>)}
      {React.createElement(View, {}, <View className="router-row"><Text>Nested</Text></View>)}
    </View>}
  </ScrollView>
}
