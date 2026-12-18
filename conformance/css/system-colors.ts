// CSS system colors (CSS Color 4 §6.2 and Appendix A): nucss takes exactly the values Chrome takes.
//
//   cd conformance/css && bun system-colors.ts
//
// Each value is asked of Chrome as `CSS.supports('color', value)` and compiled by nucss's compiler (the
// WebAssembly build the bundler uses, packages/nitro-ui/bundler/nuc_css.wasm) as `.x { color: value }`, which
// takes it when it compiles with no warning. The colors themselves are not compared: a system color is the
// platform's (docs/JS-VALUES.md), Chrome's are a browser's. Exit status 1 when the two sides take different sets.
import { compile } from '../../packages/nitro-ui/bundler/compiler'
import { Browser } from './cdp'

const SYSTEM = [
  'AccentColor', 'AccentColorText', 'ActiveText', 'ButtonBorder', 'ButtonFace', 'ButtonText', 'Canvas', 'CanvasText',
  'Field', 'FieldText', 'GrayText', 'Highlight', 'HighlightText', 'LinkText', 'Mark', 'MarkText', 'SelectedItem',
  'SelectedItemText', 'VisitedText',
]
const DEPRECATED = [
  'ActiveBorder', 'ActiveCaption', 'AppWorkspace', 'Background', 'ButtonHighlight', 'ButtonShadow', 'CaptionText',
  'InactiveBorder', 'InactiveCaption', 'InactiveCaptionText', 'InfoBackground', 'InfoText', 'Menu', 'MenuText',
  'Scrollbar', 'ThreeDDarkShadow', 'ThreeDFace', 'ThreeDHighlight', 'ThreeDLightShadow', 'ThreeDShadow', 'Window',
  'WindowFrame', 'WindowText',
]
const VALUES = [
  ...SYSTEM,
  ...DEPRECATED,
  // Any case.
  'canvas', 'CANVASTEXT', 'accentcolortext',
  // Near misses and names CSS doesn't have.
  'Canvass', 'Canvas-Text', 'ButtonFaces', 'Accent', 'AccentText', 'LinkColor', 'SystemBlue', 'Label',
  // In the functions that take colors.
  'color-mix(in srgb, Canvas 40%, red)',
  'color-mix(in oklch, AccentColor, CanvasText 25%)',
  'rgb(from CanvasText r g b / 50%)',
  'oklch(from AccentColor l c h)',
  'hsl(from Highlight h s l)',
  'light-dark(Canvas, CanvasText)',
  'light-dark(Mark, ButtonFace)',
]

const browser = await Browser.launch()
let differ = 0
try {
  const page = await browser.newPage({ width: 400, height: 300 })
  const chrome = await page.evaluate<boolean[]>(`${JSON.stringify(VALUES)}.map((v) => CSS.supports('color', v))`)
  console.log(`${await browser.version()} against nucss's compiler, ${VALUES.length} values`)
  VALUES.forEach((value, i) => {
    const out = compile([{ name: 'x.css', css: `.x { color: ${value}; }` }])
    const ours = out.ok && out.warnings.length === 0
    const why = out.errors[0]?.message ?? out.warnings[0]?.message ?? ''
    if (ours !== chrome[i]) {
      differ += 1
      console.log(`DIFFERS ${value}: Chrome ${chrome[i] ? 'takes' : 'refuses'}, nucss ${ours ? 'takes' : `refuses (${why})`}`)
    }
  })
  console.log(`${VALUES.length - differ} of ${VALUES.length} the same`)
} finally {
  await browser.close()
}
process.exit(differ === 0 ? 0 : 1)
