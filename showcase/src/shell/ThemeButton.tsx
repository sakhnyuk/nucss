// The app's scheme at a tap, on every screen: a round button in the screen's corner, above the tab bar. NitroUI's
// navigation has no button in its native bar (a screen's options are its title, tint and presentation), so the shell
// draws this one inside each screen, placed by the screen's own safe area. It goes through the app's theme
// (ThemeProvider: the platform's appearance and a class on the document root), as the Theme tab's setting does, and
// the two show the same: after a tap the setting is light or dark, no longer the system's.
import { useSafeAreaInsets } from 'nitro-ui-renderer'
import { Icon } from '../kit/icon'
import { Pressable } from '../kit/pressable'
import { useTheme } from '../theme/ThemeProvider'

export function ThemeButton() {
  const theme = useTheme()
  const insets = useSafeAreaInsets()
  const dark = theme.resolved === 'dark'
  return (
    <Pressable
      aria-label={dark ? 'Color scheme: dark. Switch to light' : 'Color scheme: light. Switch to dark'}
      onPress={() => theme.setScheme(dark ? 'light' : 'dark')}
      className="absolute right-4 flex size-11 items-center justify-center rounded-full border border-border bg-card text-card-foreground shadow-lg transition-transform active:scale-90"
      layout={{ bottom: insets.bottom + 12 }}
    >
      <Icon name={dark ? 'moon' : 'sun'} className="size-5" />
    </Pressable>
  )
}
