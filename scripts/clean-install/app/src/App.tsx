// The clean-install proof's screen (scripts/clean-install.sh): what an author writes after installing the packages.
import { Text, View } from '__MAIN__'
import './app.css'

export function Board() {
  return (
    <View className="board">
      <View className="cell" />
      <View className="cell" />
      <View className="cell h-20" />
      <Text className="text-lg">Installed</Text>
    </View>
  )
}

export function App() {
  return <Board />
}
