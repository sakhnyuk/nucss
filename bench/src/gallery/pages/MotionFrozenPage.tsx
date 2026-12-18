// Page 13: keyframe animations stopped at exact moments (css/14-motion-frozen.css). Five boxes per row show one
// animation at 0, 25, 50, 75 and 99.9 % of its time, paused there by CSS; the first row shows the ends of an
// animation's time, where its fill decides. The page is for comparing platforms box by box (scripts/motion-frozen.py
// reads a screenshot of it); it has no text below its intro.
import { View } from '@nucss/nitro-ui'
import { Page } from '../ui'

/** One row per animation, in the order scripts/motion-frozen.py names them. */
const rows = [
  // First, clear of a tab bar that floats over the bottom of the screen.
  'fz-end',
  'fz-move',
  'fz-turn',
  'fz-scale',
  'fz-list',
  'fz-fade',
  'fz-tint',
  'fz-glass',
  'fz-round',
  'fz-leaf',
  'fz-shadow',
  'fz-ring',
  'fz-ease',
  'fz-steps',
  'fz-alt',
  'fz-rev',
  'fz-mix',
  'fz-add',
]

/** The rows whose five moments span two iterations. */
const twice = new Set(['fz-alt'])

export function MotionFrozenPage() {
  return (
    <Page intro="Keyframe animations paused at exact moments (css/14-motion-frozen.css).">
      <View className="fz-mark" />
      {rows.map((name, r) => (
        <View key={name} className={r % 2 ? 'fz-row fz-odd' : 'fz-row'}>
          {[0, 1, 2, 3, 4].map((t) => (
            <View key={t} className="fz-cell">
              <View className={name === 'fz-end' ? `fz-box fz-e${t}` : `fz-box ${name} ${twice.has(name) ? 'fz-u' : 'fz-t'}${t}`} />
            </View>
          ))}
        </View>
      ))}
    </Page>
  )
}
