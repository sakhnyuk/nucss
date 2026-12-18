// The app's theme switch (src/theme/ThemeProvider.tsx, the button of src/shell/ThemeButton.tsx): a switch of the
// scheme puts `dark` on the document root, where the engine restyles every tree from, and renders again only what
// reads the theme in JS: a page under the provider is not rendered again.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { documentElement, View } from '@nucss/nitro-ui'
import '../src/app.css'
import { ThemeProvider, useTheme, type SchemeSetting } from '../src/theme/ThemeProvider'

it('a switch of the scheme restyles from the document root and renders no page again', async () => {
  let pageRenders = 0
  let readerRenders = 0
  let setScheme: ((scheme: SchemeSetting) => void) | undefined
  function Page() {
    pageRenders++
    return <View className="h-10 bg-background" />
  }
  function Reader() {
    const theme = useTheme()
    readerRenders++
    setScheme = theme.setScheme
    return null
  }
  await render(
    <ThemeProvider initialScheme="light">
      <Page />
      <Reader />
    </ThemeProvider>,
  )
  await waitFor(() => expect(setScheme).toBeDefined())
  await waitFor(() => expect(documentElement.classList.contains('dark')).toBe(false))
  const [pages, readers] = [pageRenders, readerRenders]
  try {
    setScheme!('dark')
    await waitFor(() => expect(documentElement.classList.contains('dark')).toBe(true))
    // What reads the theme rendered again; the page did not.
    expect(readerRenders).toBeGreaterThan(readers)
    expect(pageRenders).toBe(pages)
    setScheme!('light')
    await waitFor(() => expect(documentElement.classList.contains('dark')).toBe(false))
    expect(pageRenders).toBe(pages)
  } finally {
    setScheme!('system')
  }
})
