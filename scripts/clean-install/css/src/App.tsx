// The clean-install proof's screen (scripts/clean-install.sh): what an author writes after installing the packages.
/// <reference types="__MAIN__/css" />
import '__MAIN__/base.css'
import { Text, View } from '__MAIN__'
import './app.css'

export function Board() {
  return (
    <View className="board">
      <View className="cell" />
      <View className="cell" />
      <View className="cell tall" />
      <Text>Installed</Text>
    </View>
  )
}

export function App() {
  return <Board />
}
