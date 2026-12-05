// The app's theme: the color scheme (light / dark / the system's), a color theme and a radius. The scheme goes
// through NitroUI's `Appearance`, so the native bars, sheets and the keyboard follow it, and CSS sees it as
// `prefers-color-scheme`. The classes go on the document root, as a web app puts them on <html>
// (`documentElement.classList`): `.dark` while the app is dark, the class shadcn's tokens and Tailwind's `dark:` read
// (src/theme.css), `.theme-blue`, `.radius-lg`. So every tree of the app and `useCSSVariable` see them.
import { Appearance } from 'nitro-ui-renderer'
import { documentElement, useColorScheme } from '@nucss/core'
import { createContext, useContext, useLayoutEffect, useMemo, useState, type ReactNode } from 'react'

export type SchemeSetting = 'system' | 'light' | 'dark'
export type ColorTheme = 'neutral' | 'blue' | 'rose' | 'green' | 'system'
export type Radius = '0' | 'sm' | 'md' | 'lg' | 'xl' | 'default'

export const colorThemes: ColorTheme[] = ['neutral', 'blue', 'rose', 'green', 'system']
export const radii: Radius[] = ['0', 'sm', 'default', 'md', 'lg', 'xl']

interface Theme {
  scheme: SchemeSetting
  /** The scheme the app is in now. */
  resolved: 'light' | 'dark'
  color: ColorTheme
  radius: Radius
  setScheme(scheme: SchemeSetting): void
  setColor(color: ColorTheme): void
  setRadius(radius: Radius): void
}

const ThemeContext = createContext<Theme | undefined>(undefined)

export function useTheme(): Theme {
  const theme = useContext(ThemeContext)
  if (theme === undefined) throw new Error('useTheme outside ThemeProvider')
  return theme
}

/** The theme's classes (color theme, radius) without the scheme, for a view that sets its own scheme class. */
export function themeClasses(theme: Pick<Theme, 'color' | 'radius'>): string {
  const classes: string[] = []
  if (theme.color !== 'neutral') classes.push(`theme-${theme.color}`)
  if (theme.radius !== 'default') classes.push(`radius-${theme.radius}`)
  return classes.join(' ')
}

/**
 * The class of a view forced to a scheme inside the app (a preview): `.light` or `.dark`, its `color-scheme`. The
 * tokens are `light-dark()` (src/theme.css), so everything under it takes that branch, the color theme's too.
 */
export function schemeClass(scheme: 'light' | 'dark' | undefined): string {
  return scheme ?? ''
}

export function ThemeProvider({ children, initialScheme = 'system' }: { children: ReactNode; initialScheme?: SchemeSetting }) {
  const [scheme, setSchemeState] = useState<SchemeSetting>(() => {
    if (initialScheme !== 'system') Appearance.setColorScheme(initialScheme)
    return initialScheme
  })
  const [color, setColor] = useState<ColorTheme>('neutral')
  const [radius, setRadius] = useState<Radius>('default')
  const resolved = useColorScheme()
  const value = useMemo<Theme>(
    () => ({
      scheme,
      resolved,
      color,
      radius,
      setScheme(next) {
        Appearance.setColorScheme(next === 'system' ? 'auto' : next)
        setSchemeState(next)
      },
      setColor,
      setRadius,
    }),
    [scheme, resolved, color, radius],
  )
  const classes = [resolved === 'dark' ? 'dark' : '', themeClasses(value)].filter(Boolean).join(' ')
  useLayoutEffect(() => {
    const list = classes.split(' ').filter(Boolean)
    documentElement.classList.add(...list)
    return () => documentElement.classList.remove(...list)
  }, [classes])
  return <ThemeContext.Provider value={value}>{children}</ThemeContext.Provider>
}
