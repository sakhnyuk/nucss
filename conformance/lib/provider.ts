// Loads a layout provider dylib with bun:ffi and exposes it two ways:
//  - `installNitroLayout()` puts the JS-facing subset on globalThis.nitroLayout with the same names, argument
//    order and constants as NitroUI's generated Static Hermes bindings (nitro-ui-layout/Generated/native.ts);
//  - `native` holds the calls NitroUI makes from Swift (LayoutNode.swift, HybridLabel.swift): NLCreate,
//    NLSetFrameCallback, NLSetMeasureCallback (through the shim), NLGetFrame / NLGetInsets (through the shim),
//    NLMarkDirty, NLDestroy.
// NLNodeRef is a JS number (the address) here; NitroUI's Hermes build boxes it as a native pointer. Both
// compare by value and the null node is `null` in both cases on this side.
import { dlopen, JSCallback, suffix, toArrayBuffer, type FFIFunction, type Pointer } from 'bun:ffi'
import { resolve } from 'node:path'
import { recordDelivery, recorded } from './record'

export const NITRO = resolve(import.meta.dir, '../../third_party/nitro-ui')
const GENERATED_NATIVE_TS = resolve(NITRO, 'packages/nitro-ui-layout/Generated/native.ts')
const FFI_CONFIG = resolve(NITRO, 'packages/nitro-ui-layout/ffi.config.ts')
const SHIM = resolve(import.meta.dir, `../build/libnlshim.${suffix}`)

export const enum Mode {
  Undefined = 0,
  Exactly = 1,
  AtMost = 2,
}

const node = 'ptr' as const
const f32 = 'f32' as const
const i32 = 'i32' as const

// C signatures from Layout.h. Enums are int-sized; NitroUI's adapters pass them as int32_t.
const jsApi = {
  NLNullNode: { args: [], returns: node },
  NLNodeFromHandle: { args: ['f64'], returns: node },
  NLParent: { args: [node], returns: node },
  NLFirstChild: { args: [node], returns: node },
  NLNextSibling: { args: [node], returns: node },
  NLChildCount: { args: [node], returns: 'usize' },
  NLAppendChild: { args: [node, node], returns: 'void' },
  NLInsertBefore: { args: [node, node, node], returns: 'void' },
  NLRemoveChild: { args: [node, node], returns: 'void' },
  NLSolve: { args: [node, f32, f32], returns: 'void' },
  NLApplyLayout: { args: [node], returns: 'void' },
  NLSetWidth: { args: [node, f32, i32], returns: 'void' },
  NLSetHeight: { args: [node, f32, i32], returns: 'void' },
  NLSetFlexGrow: { args: [node, f32], returns: 'void' },
  NLSetFlexShrink: { args: [node, f32], returns: 'void' },
  NLSetFlexBasis: { args: [node, f32], returns: 'void' },
  NLSetFlexDirection: { args: [node, i32], returns: 'void' },
  NLSetFlexWrap: { args: [node, i32], returns: 'void' },
  NLSetRowGap: { args: [node, f32, i32], returns: 'void' },
  NLSetColumnGap: { args: [node, f32, i32], returns: 'void' },
  NLSetJustifyContent: { args: [node, i32], returns: 'void' },
  NLSetAlignItems: { args: [node, i32], returns: 'void' },
  NLSetAlignSelf: { args: [node, i32], returns: 'void' },
  NLSetPositionType: { args: [node, i32], returns: 'void' },
  NLSetOverflow: { args: [node, i32], returns: 'void' },
  NLSetInset: { args: [node, i32, f32, i32], returns: 'void' },
  NLSetMargin: { args: [node, i32, f32, i32], returns: 'void' },
  NLSetPadding: { args: [node, i32, f32, i32], returns: 'void' },
  NLSetBorder: { args: [node, i32, f32], returns: 'void' },
  NLSetHidden: { args: [node, 'bool'], returns: 'void' },
  NLSetMinWidth: { args: [node, f32, i32], returns: 'void' },
  NLSetMaxWidth: { args: [node, f32, i32], returns: 'void' },
  NLSetMinHeight: { args: [node, f32, i32], returns: 'void' },
  NLSetMaxHeight: { args: [node, f32, i32], returns: 'void' },
  NLSetAspectRatio: { args: [node, f32], returns: 'void' },
} satisfies Record<string, FFIFunction>

const nativeApi = {
  NLCreate: { args: [f32], returns: node },
  NLDestroy: { args: [node], returns: 'void' },
  NLSetScale: { args: [node, f32], returns: 'void' },
  NLSetFrameCallback: { args: [node, 'ptr', 'ptr'], returns: 'void' },
  NLMarkDirty: { args: [node], returns: 'void' },
  NLIsDirty: { args: [node], returns: 'bool' },
} satisfies Record<string, FFIFunction>

const shimApi = {
  NLShimLoad: { args: ['cstring', 'ptr'], returns: 'i32' },
  NLShimGetFrame: { args: [node, 'ptr'], returns: 'void' },
  NLShimGetInsets: { args: [node, 'ptr'], returns: 'void' },
  NLShimSetMeasure: { args: [node, 'ptr', i32], returns: 'void' },
} satisfies Record<string, FFIFunction>

/** Reads the object literal NitroUI's generated bindings assign to globalThis.nitroLayout. */
async function generatedShape(): Promise<{ functions: string[]; constants: Record<string, number> }> {
  const source = await Bun.file(GENERATED_NATIVE_TS).text()
  const match = source.match(/globalThis\.nitroLayout = \{([^}]*)\}/)
  if (!match) throw new Error(`Cannot find the nitroLayout object in ${GENERATED_NATIVE_TS}`)
  const functions: string[] = []
  const constants: Record<string, number> = {}
  for (const entry of match[1].split(',')) {
    const [key, value] = entry.split(':').map((s) => s.trim())
    if (!key) continue
    if (/^call_\d+$/.test(value)) functions.push(key)
    else constants[key] = Number(value)
  }
  return { functions, constants }
}

export type FrameListener = (context: number, x: number, y: number, w: number, h: number) => void
export type MeasureFunction = (context: number, w: number, wm: Mode, h: number, hm: Mode) => [number, number]

export interface LoadedProvider {
  native: {
    NLCreate(scale: number): number
    NLDestroy(node: number): void
    NLSetScale(node: number, scale: number): void
    NLMarkDirty(node: number): void
    NLIsDirty(node: number): boolean
    /** NLSetFrameCallback with the shared JS frame listener; context identifies the view. */
    bindFrame(node: number, context: number): void
    /** NLSetMeasureCallback with the shared JS measure function; context identifies the view. */
    bindMeasure(node: number, context: number): void
    getFrame(node: number): [number, number, number, number]
    /** top, right, bottom, left as NLInsets. */
    getInsets(node: number): [number, number, number, number]
  }
  installNitroLayout(): void
}

export async function loadProvider(
  dylib: string,
  onFrame: FrameListener,
  measure: MeasureFunction,
): Promise<LoadedProvider> {
  const s = recorded(dlopen(dylib, { ...jsApi, ...nativeApi }).symbols, { ...jsApi, ...nativeApi })
  const shim = recorded(dlopen(SHIM, shimApi).symbols, shimApi)

  const frameCallback = new JSCallback(
    (context: number, x: number, y: number, w: number, h: number) => {
      recordDelivery(context, x, y, w, h)
      onFrame(context, x, y, w, h)
    },
    { args: ['ptr', f32, f32, f32, f32], returns: 'void' },
  )
  const measureCallback = new JSCallback(
    (context: number, w: number, wm: number, h: number, hm: number, out: Pointer) => {
      const [mw, mh] = measure(context, w, wm as Mode, h, hm as Mode)
      const result = new Float32Array(toArrayBuffer(out, 0, 8))
      result[0] = mw
      result[1] = mh
    },
    { args: ['ptr', f32, i32, f32, i32, 'ptr'], returns: 'void' },
  )
  const status = shim.NLShimLoad(Buffer.from(dylib + '\0'), measureCallback.ptr)
  if (status !== 0) throw new Error(`nlshim could not resolve the provider's symbols (status ${status})`)

  const out = new Float32Array(4)
  const quad = (fill: (n: number, p: Float32Array) => void) => (n: number) => {
    fill(n, out)
    return [out[0], out[1], out[2], out[3]] as [number, number, number, number]
  }

  // Node refs and view contexts are plain numbers on the JS side; bun:ffi brands pointers, so cast at the edge.
  const P = (n: number) => n as Pointer
  const native: LoadedProvider['native'] = {
    NLCreate: (scale) => s.NLCreate(scale) as number,
    NLDestroy: (n) => s.NLDestroy(P(n)),
    NLSetScale: (n, scale) => s.NLSetScale(P(n), scale),
    NLMarkDirty: (n) => s.NLMarkDirty(P(n)),
    NLIsDirty: (n) => s.NLIsDirty(P(n)),
    bindFrame: (n, context) => s.NLSetFrameCallback(P(n), P(context), frameCallback.ptr),
    bindMeasure: (n, context) => shim.NLShimSetMeasure(P(n), P(context), 1),
    getFrame: quad((n, p) => shim.NLShimGetFrame(P(n), p)),
    getInsets: quad((n, p) => shim.NLShimGetInsets(P(n), p)),
  }

  const shape = await generatedShape()
  const config = (await import(FFI_CONFIG)).default as { functions: string[] }
  const declared = Object.keys(jsApi)
  const sameList = (a: string[], b: string[]) => a.length === b.length && [...a].sort().join() === [...b].sort().join()
  if (!sameList(shape.functions, declared) || !sameList(config.functions, declared)) {
    throw new Error(
      `The harness's JS API list no longer matches NitroUI's generated bindings.\n` +
        `generated: ${shape.functions.join(',')}\nffi.config: ${config.functions.join(',')}\nharness: ${declared.join(',')}`,
    )
  }
  const api: Record<string, unknown> = { ...shape.constants }
  for (const name of shape.functions) {
    const fn = (s as unknown as Record<string, (...args: unknown[]) => unknown>)[name]
    // size_t comes back as a bigint from bun:ffi; the Hermes binding returns a number.
    api[name] = name === 'NLChildCount' ? (n: unknown) => Number(fn(n)) : fn
  }

  return {
    native,
    installNitroLayout() {
      ;(globalThis as Record<string, unknown>).nitroLayout = api
    },
  }
}
