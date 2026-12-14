import React, { useState } from 'react'
import { Modal, Platform, Pressable, ScrollView, Text, View } from 'react-native'
import './styles.css'

const selection = [undefined, 'auto', 'none', 'text', 'all']
const shadows = [undefined, 'shadow', 'shadow-list', 'shadow-none']

function ParagraphChecks() {
  const [step, advance] = useState(0)
  const [shadow, cycle] = useState(0)
  const [important, toggle] = useState(false)
  const [inline, setInline] = useState(false)
  return (
    <View>
      <Text className="button" onPress={() => advance((step + 1) % selection.length)}>
        Selection · {selection[step] ?? 'no class'}
      </Text>
      <Text className={selection[step]}>Long press this paragraph</Text>
      <View className="none"><Text className="auto">Auto under none</Text></View>
      <Text className="button" onPress={() => toggle(!important)}>Important · {important ? 'on' : 'off'}</Text>
      <Text selectable className={important ? 'force-none' : undefined}>Selectable by default</Text>
      <Text selectable={false} className={important ? 'force-text' : undefined}>Unselectable by default</Text>
      <Text className="button" onPress={() => setInline(!inline)}>Inline · {inline ? 'on' : 'off'}</Text>
      <Text className="none" style={inline ? { userSelect: 'text' } : undefined}>Inline text over none</Text>
      <Text className="button" onPress={() => cycle((shadow + 1) % shadows.length)}>
        Shadow · {shadows[shadow] ?? 'no class'}
      </Text>
      <Text className={shadows[shadow]}>Text shadow</Text>
      <View className="shadow"><Text className={shadows[shadow]}>Inherited shadow</Text></View>
    </View>
  )
}

export default function App() {
  const [changed, change] = useState(false)
  const [inline, override] = useState(false)
  const [modal, show] = useState(false)
  const [hits, hit] = useState(0)
  const [page, flip] = useState(false)
  const width = React.useRef(0)
  const [shown, measure] = useState(0)
  const { major, minor, patch } = Platform.constants.reactNativeVersion
  const fabric = !!(globalThis as {nativeFabricUIManager?: unknown}).nativeFabricUIManager
  return (
    <ScrollView contentContainerStyle={{ padding: 32, paddingTop: 72 }}>
      <Text>PROFILE · {major}.{minor}.{patch} · {fabric ? 'Fabric' : 'No Fabric'}</Text>
      <View testID="sample" className={changed ? 'wide' : 'base'}
        style={inline ? { width: 160, backgroundColor: 'purple' } : undefined}
        onLayout={e => { width.current = e.nativeEvent.layout.width }} />
      {/* COLD */}
      <Text onPress={() => measure(width.current)}>Read width · {shown}</Text>
      <Text className="button" onPress={() => change(!changed)}>Change class</Text>
      <Text className="button" onPress={() => override(!inline)}>Toggle inline</Text>
      <Text className="button" onPress={() => show(true)}>Open modal · {hits}</Text>
      <Modal visible={modal} onRequestClose={() => show(false)}>
        <Pressable className="button" style={{marginTop: 96}} onPress={() => { hit(hits + 1); show(false) }}>
          <Text>Press and release</Text>
        </Pressable>
      </Modal>
      <Text className="button" onPress={() => flip(!page)}>Reuse rows</Text>
      {[0, 1].map(i => <Text key={i} className={i === Number(page) ? 'marked' : undefined}>Row {i + Number(page) * 2}</Text>)}
      {/* FULL */}
      {/* CHECKS */}
      <ParagraphChecks />
    </ScrollView>
  )
}
