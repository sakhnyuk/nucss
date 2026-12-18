import { Android, iOS, type HybridObject } from 'nitro-core'

export * from '#nitro/CssEngine'

/**
 * nucss's engine as JS sees it: a thin layer over the engine's C functions
 * (`nucss_engine.h`), which live in the layout provider `@nucss/nitro-ui/layout`. A node is
 * addressed by its view's `layoutNodePtr`.
 */
@Android({
  language: 'c++',
  implementation: {
    className: 'HybridCssEngine',
    include: '<NitroCss/HybridCssEngine.hpp>',
  },
})
@iOS({
  language: 'c++',
  implementation: {
    className: 'HybridCssEngine',
    include: '<NitroCss/HybridCssEngine.hpp>',
  },
})
export declare class CssEngine extends HybridObject {
  public constructor()

  /** Loads the app's stylesheet: the bytes `nuc-css` writes. Throws if they are not one. */
  setStylesheet(bytes: ArrayBuffer): void

  /**
   * Says which element a node is (`NUCElement`: 1 View, 2 Text, 3 ScrollView, 4 Image, 5 TextInput).
   * Returns the state bits rules can read on the node now (as {@link setClassName}).
   */
  setElement(layoutNodePtr: number, element: number): number

  /**
   * Sets a node's `className`. Returns the state bits rules can read on the node with its element
   * and classes now (pressed 1, focused 2, hover 16…): its view needs native observers for these
   * only.
   */
  setClassName(layoutNodePtr: number, className: string): number

  /**
   * Says which fields a node's `layout` prop object has (bits of the engine's `style::field`), so
   * the prop beats the node's CSS on exactly those fields.
   */
  setInlineMask(layoutNodePtr: number, mask: number): void

  /**
   * Says which visual properties (CSS names, comma separated) a node's `style` prop or a text's own
   * props set: CSS doesn't paint them.
   */
  setInlinePaint(layoutNodePtr: number, names: string): void

  /**
   * Sets a node's state bits a host switches (pressed 1, focused 2, hover 16). `:disabled`, `:enabled`,
   * `:read-write` and `:focus-within` are the engine's, from {@link setFlags} and the tree.
   */
  setStates(layoutNodePtr: number, states: number): void

  /**
   * Sets a node's flags from its props: control 1 (it takes `disabled`: `:enabled` / `:disabled` apply),
   * disabled 2, read-only 4 (a text field's `readOnly`), inert 8. They decide `:disabled`, `:enabled`,
   * `:read-write` / `:read-only` and the attributes `[disabled]`, `[readonly]`, `[inert]`.
   */
  setFlags(layoutNodePtr: number, flags: number): void

  /**
   * Sets a node's `data-*` or `aria-*` attribute (any ASCII case) to `value`; `undefined` removes it.
   * Other names are ignored.
   */
  setAttribute(layoutNodePtr: number, name: string, value?: string): void

  /** Every state bit the stylesheet's selectors name (pressed 1, focused 2, hover 16…). */
  stylesheetStates(): number

  /**
   * The keys of the stylesheet's image table, in table order (the index a layer's image has): each the image's
   * path from the app folder, or `data:<hash>.<ext>` for a `data:` URL, as the bundler plugin registers them.
   */
  imageKeys(): string[]

  /** Lays out every root again, after a change made outside a React commit. */
  relayout(): void

  /** The color scheme: `prefers-color-scheme` and `light-dark()`. */
  setDark(dark: boolean): void

  /**
   * Says which motion events a node's component listens to: bits of the engine's `NUCMotionEvent`
   * (transition run 1, start 2, end 4, cancel 8; animation start 16, iteration 32, end 64,
   * cancel 128). 0, the default, costs nothing.
   */
  setMotionEvents(layoutNodePtr: number, mask: number): void

  /**
   * Sets the one function that receives the motion events of the nodes that listen: the node, the
   * event's bit, the CSS property (transitions) or the animation's name, and the elapsed time in
   * seconds. The engine times events by its own clock and sends them outside any layout.
   */
  setMotionListener(listener: (layoutNodePtr: number, kind: number, name: string, elapsed: number) => void): void

  /** What `@media`, viewport units, `rem` and `env(safe-area-inset-*)` read. */
  setEnvironment(
    width: number,
    height: number,
    dark: boolean,
    textScale: number,
    safeTop: number,
    safeRight: number,
    safeBottom: number,
    safeLeft: number,
  ): void

  /**
   * The document root's value of a custom property (`--brand`), as the engine computed it: the values
   * `getComputedStyle(document.documentElement)` gives on the web (`:root`, `*` and `@media` rules). Typed: a
   * color is `'#rrggbbaa'` (a platform role resolved now), a `<number>` or a `<length>` a number in points,
   * anything else the computed value as CSS text; `undefined` when it has no value.
   */
  rootValue(name: string): string | number | undefined

  /** `prefers-color-scheme: dark`, as the engine has it. */
  isDark(): boolean

  /**
   * Sets the one function called when the values {@link rootValue} gives may have changed: the stylesheet, the
   * color scheme, the window, the contrast setting, the app's tint or (Android) its configuration. Called on the
   * UI thread outside any layout.
   */
  setValuesListener(listener: () => void): void

  /**
   * Sets the `display` of a node's `layout` prop (nucss's components; NitroUI's `layout` prop has none): 0 not
   * set, 1 `block`, 2 `flex`, 3 `grid`, 4 `none`. An inline style, as the prop's other fields.
   */
  setDisplay(layoutNodePtr: number, display: number): void

  /**
   * The document root's `layoutNodePtr` (the bits of its node's address): the web's `document.documentElement`.
   * Its classes and attributes are set with {@link setClassName} and {@link setAttribute}.
   */
  documentRoot(): number

  /**
   * Says a text or a nested text can be pressed, with the id the press listener gets for it (never 0, never used for
   * another element); 0: it can't be pressed.
   */
  setPress(layoutNodePtr: number, id: number): void

  /**
   * A nested text's inline style, from its props: `flags` says which of `color` (2, `0xRRGGBBAA`), `fontSize` (4,
   * points) and `fontWeight` (8, 1–1000) are set; 0 removes them.
   */
  setRunInline(layoutNodePtr: number, flags: number, color: number, fontSize: number, fontWeight: number): void

  /**
   * Sets the one function that receives presses on texts: the pressed element's id, and `false`; or an id and `true`
   * once the element with that id is gone.
   */
  setPressListener(listener: (id: number, gone: boolean) => void): void

  /**
   * Sets or removes an inline CSS custom property (`--*`, case-sensitive) on a node (including
   * {@link documentRoot}). `undefined` or `''` removes it. Returns `false` if the name does not start
   * with `--` or the value fails CSS syntax parsing (leaving any previous value unchanged).
   */
  setCustomProperty(layoutNodePtr: number, name: string, value?: string): boolean

  /**
   * A live node's computed value of a custom property (`--accent`), typed like {@link rootValue},
   * using the node's own `em`, `color-scheme`, `currentcolor` and container units.
   */
  nodeValue(layoutNodePtr: number, name: string): string | number | undefined

  /** Subscribes to changes of the custom property `name` on the node. */
  watchNodeValue(layoutNodePtr: number, name: string): void

  /** Unsubscribes from changes of `name` on the node. Safe after the node has been destroyed. */
  unwatchNodeValue(layoutNodePtr: number, name: string): void

  /**
   * Sets the one function called when a watched node's custom property changes (`gone: false`) or
   * when a watched node is destroyed (`gone: true`, `name: ''`).
   */
  setNodeValuesListener(listener: (layoutNodePtr: number, name: string, gone: boolean) => void): void
}
