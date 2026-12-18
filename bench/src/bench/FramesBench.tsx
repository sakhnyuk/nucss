// Scripted frame-timing scenarios for Android (scripts/android-frames.sh), launched with `--es NucFrames <scenario>`.
import { Text, View } from '@nucss/nitro-ui'
import { useEffect, useState } from 'react'
import './frames.css'

function TicketBody({ animate }: { animate: boolean }) {
  return (
    <View className="fb-ticket">
      <Text className="fb-title">Boarding Pass</Text>
      <View className="fb-arc">
        <View className={animate ? 'fb-arm' : undefined}>
          <View className="fb-dot" />
        </View>
      </View>
      <Text className="fb-title">LIS → TYO</Text>
    </View>
  )
}

function TicketStack({ shadowed }: { shadowed: boolean }) {
  return (
    <View className="fb-pass-stack">
      {[2, 1, 0].map((pos) => (
        <View
          key={pos}
          className={shadowed ? 'fb-pass-item fb-shadow-wrap' : 'fb-pass-item'}
          data-pos={String(pos)}
        >
          <TicketBody animate={pos === 0} />
        </View>
      ))}
    </View>
  )
}

function WalletTextures() {
  const [open, setOpen] = useState(0)
  useEffect(() => {
    const id = setInterval(() => setOpen((n) => (n + 1) % 4), 600)
    return () => clearInterval(id)
  }, [])
  return (
    <View className="fb-stack">
      <View className="fb-wcard fb-wcard-titanium" data-open={open === 0 ? '' : undefined}>
        <Text className="fb-title">Titanium</Text>
      </View>
      <View className="fb-wcard fb-wcard-weave" data-open={open === 1 ? '' : undefined}>
        <Text className="fb-title">Weave</Text>
      </View>
      <View className="fb-wcard fb-wcard-aurora" data-open={open === 2 ? '' : undefined}>
        <Text className="fb-title">Aurora</Text>
      </View>
      <View className="fb-wcard fb-wcard-guilloche" data-open={open === 3 ? '' : undefined}>
        <Text className="fb-title">Guilloche</Text>
      </View>
    </View>
  )
}

export function FramesBench({ scenario }: { scenario: string }) {
  return (
    <View className="fb-screen">
      <Text className="fb-title">{scenario}</Text>
      {scenario === 'conic-fan' && (
        <View className="fb-conic-card">
          <Text className="fb-title">Titanium 720</Text>
        </View>
      )}
      {scenario === 'wallet-textures' && <WalletTextures />}
      {scenario === 'mask-anim' && <TicketStack shadowed={false} />}
      {scenario === 'drop-shadow-static' && <TicketStack shadowed={true} />}
      {scenario === 'drop-shadow-dynamic' && (
        <View className="fb-dyn-stage">
          <View className="fb-dyn-shadow">
            <View className="fb-dyn-shape" />
          </View>
        </View>
      )}
    </View>
  )
}
