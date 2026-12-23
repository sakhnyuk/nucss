# React Native Fabric internals

Internal pipeline details for [`@nucss/rn`](../RN-FULL.md) (Full) and [`@nucss/rn-lite`](../RN-LITE.md) (Lite). Both
profiles share Metro's build-time compiler (`packages/rn-shared/metro/nuc_css.wasm`), `crates/nucss-rn`, and the C++20
Fabric commit hook in `native/rn-cpp/`. Neither profile depends on NitroUI.

## Full (`@nucss/rn`)

```text
  *.css (+ @import / @nucss/tailwind)
        │
        ▼  build time (Metro DFS serializer + @nucss/rn-shared/metro nuc_css.wasm, TargetProfile::RnFull)
  single binary StyleSheet module (base64 + Hot CSS reload)
        │
        ▼  runtime (Hermes / JSI, global.__nucRn)
  zero-Babel JSX runtime (<View> → <CssView>) / withCss()
        │
        ▼  Fabric UIManager hook ──► C++20 CommitHook
        │                                     │
        │                                     ▼
        │                       Rust nucss-rn (--features full)
        │                     (cascade, var(), :has(), @container,
        │                      Taffy islands, CssPaint & CssMotion wire)
        │                                     │
        ▼                                     ▼
  CssViewShadowNode (YogaPassthrough by default; dynamic LeafYogaNode/MeasurableYogaNode for Taffy islands + dynamic FormsView)
        │
        ▼  lazy ConcreteState<CssViewState> (nullptr on YogaPassthrough + NativePaint; allocated on Taffy / CssPaint / CssMotion)
  iOS CssViewComponentView (Swift CssPaint/Motion) / Android CssViewGroup (Kotlin com.nucss.{paint,motion})
```

1. **Build time:** `@nucss/rn/metro` delegates to `@nucss/rn-shared/metro` with `TargetProfile::RnFull` (wire mode `4`). Every non-foreign app `.css` file compiles into one deterministic post-order DFS stylesheet (`@nucss/tailwind` runs only on files using Tailwind features), with Hot CSS reload in development.
2. **Transparent `<View>` substitution and batched JSI metadata:** `@nucss/rn/jsx-runtime` and `@nucss/rn/jsx-dev-runtime` transparently replace React Native's stock `<View>` with `<CssView>` (`NucCssView`) while leaving `<Text>`, `<ScrollView>`, `<Image>`, `<Pressable>`, third-party components, `Fragment`, and intrinsic DOM elements untouched. `<CssView>` mirrors React Native `View.js`'s `aria-*`, `id`, and `tabIndex` prop mapping and resets `unstable_TextAncestorContext` when rendered inside `<Text>`. Pure `className` metadata from `createNode` is buffered in JS with interned `classId`s and flushed in a single `setNodeMetaBatch` JSI call before Fabric `completeRoot` (with a safety-flush Proxy for synchronous native reads).
3. **Hybrid Yoga passthrough and continuous Taffy islands:** `CssViewShadowNode` starts as a standard Yoga container (`BaseTraits()` leaves `LeafYogaNode` and `MeasurableYogaNode` unset) with `createInitialState()` returning `nullptr`. Simple `display: flex` views and strictly guarded `display: block` / `flow-root` containers (`YogaBlock`, mapped to Yoga column with direct-child flex-item suppression and full baseline restoration) run directly through stock Yoga with zero Taffy crossings. When a `<CssView>` needs CSS Grid, `calc()`, `@container`, margin collapsing, intrinsic sizing, or any other feature Yoga cannot reproduce identically, `CssViewShadowNode::initialize()` enables `LeafYogaNode` and `MeasurableYogaNode` so Yoga treats the outermost Taffy `<CssView>` as a measurable leaf and every nested `<CssView>` inside it stays inside one contiguous Rust Taffy island. Foreign Fabric views (`<Text>`, `<Image>`, `<LiquidGlassView>`, `<RNSVGSvgView>`, `<Switch>`) inside a Taffy island are measured through a persistent cross-commit `ShadowNode*` cache (skipping `measure` calls completely when explicit `width`/`height` are declared).
4. **View Flattening (`FormsView`):** `CssViewShadowNode::initialize()` dynamically sets or clears `ShadowNodeTraits::Trait::FormsView` and `FormsStackingContext` in both constructors. Layout-only `<CssView>` containers with no painted background, border, shadow, mask, clip, effect, transform, or interaction handlers flatten in Fabric just like stock `<View>`.
5. **Lazy `CssViewState`, `NativePaint`, and `CssPaint`/`CssMotion`:** Views that use only stock RN visual properties stay in `NativePaint` mode and keep `state_ == nullptr` (allocating no `ConcreteState<CssViewState>`). When a view requires `CssPaint`, `CssMotion`, or Taffy layout, `NucRnCommitHook` lazily materializes `ConcreteState<CssViewState>` with the encoded `css-paint` and `css-motion` wire buffers from Rust (reconciling against `mostRecentState` across main-thread interactive commits). iOS (`CssViewComponentView` + `NucRnCssPaintBridge.swift`) and Android (`CssViewManager` + `CssViewGroup`) handle `null` state safely, decode wire bytes with the shared NitroUI-free painters from `native/paint/` (`com.nucss.paint` / `com.nucss.motion` on Android, `Paint/` / `Motion/` on iOS), and reset all auxiliary layers, paint revisions, and in-flight animations on `null` state transitions and `prepareForRecycle`.

## Lite (`@nucss/rn-lite`)

```text
  *.css (+ @import / @nucss/tailwind)
        │
        ▼  build time (Metro DFS serializer + nuc_css.wasm, TargetProfile::RnLite)
  single binary StyleSheet module (base64 + Hot CSS reload)
        │
        ▼  runtime (Hermes / JSI, global.__nucRn)
  zero-Babel JSX runtime / withCss() ──► B1 Fabric UIManager hook ──► C++20 CommitHook
                                                                             │
                                                                             ▼
                                                                 Rust nucss-rn engine
                                                               (cascade, inheritance,
                                                                var(), :has(), states)
                                                                             │
                                                                             ▼
                                                          cloned Fabric ShadowNode props
                                                        (Yoga layout + native ViewProps)
```

1. **Build time:** `@nucss/rn-lite/metro` transforms every non-foreign app `.css` file into an import of one shared sheet module. During serialization, `serializer.customSerializer` collects all reachable app `.css` files in deterministic post-order DFS order (static imports first, dynamic `import()` last), runs `@nucss/tailwind/metro` only on files that use Tailwind features, and compiles all stylesheets together in one `nuc_css.wasm` (`TargetProfile::RnLite`) pass.
2. **Runtime metadata:** `withNucss()` redirects `react/jsx-runtime` and `react/jsx-dev-runtime` to `@nucss/rn-lite` automatically for app files (or projects can configure `jsxImportSource: '@nucss/rn-lite'` / `withCss()`). The runtime normalizes `className`, `data-*`, `aria-*`, `dir`, `role`, `disabled`, `inert`, inline `--*` custom properties, composite `*ClassName` props (`contentContainerClassName`, `columnWrapperClassName`, `imageClassName`, `ListHeaderComponentClassName`, `ListFooterComponentClassName`), and explicit inline style keys without mutating `nativeID`.
3. **Fabric commit hook:** A C++20 `UIManagerCommitHook` walks only dirty subtrees, evaluates the cascade in Rust (`libnucss_rn.a`), and clones updated Fabric props directly onto `ShadowNode` instances. Unchanged commits take an early skip path.

## Android text selection

With prepared text layout enabled, React Native uses different view managers for ordinary and selectable
paragraphs. Fabric fixes the manager when it creates the node. A later class change, inherited rule or
stylesheet update can enable `user-select` even on a paragraph that started without a class.

On Android builds with this split, both profiles create outer text nodes through React Native's
`RCTSelectableText` manager. This uses a native TextView for those paragraphs. It leaves the selection
value to React Native and the CSS cascade. Nested text and raw text keep their original hosts.

## Measured release metrics

Measured on Release builds of `apps/rn-lite-bench` (1,032 Fabric nodes, React Native `0.88.2`):

| Benchmark | iOS | Android |
|---|---|---|
| Full theme toggle (1,032 nodes) | `1.74–1.80 ms` | `2.49–2.72 ms` |
| C++ fast-path prop clones | `99.9%` (`0` Yoga layout passes) | `99.9%` (`0` Yoga layout passes) |
| Steady-state commit skip | `11.2 µs` | `33.2 µs` |
| `libnucss_rn_lite_fabric.so` size (gzipped) | — | `901.6 KB` |
