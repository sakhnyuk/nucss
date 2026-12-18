// An icon whose image arrives after the view first asks for it (a page opened at once, the stylesheet's images still
// loading) is drawn when the image arrives: the painter keeps the views that wait for an image and draws them again.
// The plus's loader is swapped for one that answers 400 ms late, so the mask asks first. Read back as pixels of the
// view (iOS: before the fix the waiting view was never recorded and the icon stayed empty; Android: the same check).
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { ImageLoader } from 'nitro-ui-renderer/hybrids'
import { imageLoader, registerImage } from '../../../packages/nitro-ui/src/images'
import '../../src/kit.css'
import '../../src/kit-icons.css'

const probe = new CssProbe()
// The image's name in the bench app: its path from the app's folder, through the src/showcase link (src/kit-icons.css).
const KEY = 'src/showcase/assets/kit/plus.svg'

it('an icon drawn before its image loads is drawn when the image arrives', async () => {
  const original = imageLoader(KEY)
  expect(original).toBeDefined()
  registerImage(
    KEY,
    new ImageLoader(async () => {
      await new Promise((r) => setTimeout(r, 400))
      return original!.loadImage()
    }),
  )
  try {
    let icon: unknown
    await render(
      <View className="bg-white p-2 text-red-500">
        <View className="icon-plus size-16 bg-current mask-contain mask-center mask-no-repeat" ref={(r: unknown) => { icon = r }} />
      </View>,
    )
    await waitFor(() => expect(icon).toBeDefined())
    // Lucide's plus: two strokes through the middle (12, 12 of 24), at 64 pt the point (32, 32); a corner stays empty.
    await waitFor(() => expect(probe.sample(icon as never, 32, 32) >>> 24).toBeGreaterThan(200), { timeout: 3000 })
    expect(probe.sample(icon as never, 4, 4) >>> 24).toBeLessThan(16)
  } finally {
    registerImage(KEY, original!)
  }
})
