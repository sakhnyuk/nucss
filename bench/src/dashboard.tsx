// The bench app's entry for the flavor `kit` (bench/flavors.json): the showcase's Dashboard block measured
// (src/bench/DashboardBench.tsx; scripts/showcase-bench.sh), with the showcase's stylesheet and theme.
import { View } from '@nucss/nitro-ui'
import { registerApp } from 'nitro-ui-renderer'
import { ThemeProvider } from '../../showcase/src/theme/ThemeProvider'
import { DashboardBench } from './bench/DashboardBench'
import './kit.css'
import './kit-icons.css'

function App() {
  return (
    <ThemeProvider>
      <View className="relative flex min-h-0 flex-1 flex-col bg-background text-foreground">
        <DashboardBench />
      </View>
    </ThemeProvider>
  )
}

registerApp(App)
