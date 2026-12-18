// Stylesheet registration and Hot CSS reload runtime for `@nucss/rn-lite`.
//
// Uses a pure-JS base64 decoder so it works identically on Hermes (no `Buffer` / `atob` required),
// Bun, and Node.
import { getNativeRuntime, getNucssPackageName, notifyJsRootValuesChanged } from './nativeRuntime.ts'

const B64_LOOKUP = new Int16Array(128).fill(-1)
const B64_CHARS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/'
for (let i = 0; i < B64_CHARS.length; i++) {
  B64_LOOKUP[B64_CHARS.charCodeAt(i)] = i
}

/**
 * Decodes a standard base64 string into raw bytes without relying on `atob` or Node `Buffer`
 * (Hermes-safe). Rejects malformed inputs.
 */
export function decodeBase64(input: string): Uint8Array {
  const len = input.length
  if (len === 0) return new Uint8Array(0)
  if ((len & 3) !== 0) {
    throw new Error(`[${getNucssPackageName()}] Invalid base64 stylesheet payload length (${len}).`)
  }

  let padding = 0
  if (input.charCodeAt(len - 1) === 61 /* '=' */) {
    padding = input.charCodeAt(len - 2) === 61 ? 2 : 1
  }
  const outLen = (len >> 2) * 3 - padding
  const out = new Uint8Array(outLen)

  let outIdx = 0
  for (let i = 0; i < len; i += 4) {
    const c0 = input.charCodeAt(i)
    const c1 = input.charCodeAt(i + 1)
    const c2 = input.charCodeAt(i + 2)
    const c3 = input.charCodeAt(i + 3)

    const v0 = c0 < 128 ? B64_LOOKUP[c0]! : -1
    const v1 = c1 < 128 ? B64_LOOKUP[c1]! : -1
    const isLast = i + 4 === len
    const v2 = isLast && padding === 2 ? 0 : c2 < 128 ? B64_LOOKUP[c2]! : -1
    const v3 = isLast && padding >= 1 ? 0 : c3 < 128 ? B64_LOOKUP[c3]! : -1

    if (v0 < 0 || v1 < 0 || v2 < 0 || v3 < 0) {
      throw new Error(`[${getNucssPackageName()}] Invalid base64 character in stylesheet payload at offset ${i}.`)
    }

    const triple = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3
    out[outIdx++] = (triple >> 16) & 0xff
    if (outIdx < outLen) out[outIdx++] = (triple >> 8) & 0xff
    if (outIdx < outLen) out[outIdx++] = triple & 0xff
  }

  return out
}

const SHEET_STATE_SYMBOL = Symbol.for('nucss.rnLite.sheetState')

interface SheetState {
  lastBase64: string | undefined
}

function getSheetState(): SheetState {
  const g = globalThis as Record<symbol, SheetState | undefined>
  let state = g[SHEET_STATE_SYMBOL]
  if (state === undefined) {
    state = { lastBase64: undefined }
    g[SHEET_STATE_SYMBOL] = state
  }
  return state
}

declare const require: (id: string) => unknown

interface FontModule {
  registerFont(data: string, family: string, embedded: string, alias: string, style: number): string
}

interface Family {
  family: string
  alias: string
  faces: { style: number; candidates: [number, string][] }[]
}

// Metro sends the font bytes separately from the small URI-encoded manifest. Pass them
// directly to native without copying them into JS byte arrays on startup.
function registerFonts(payload: string): Record<string, string[]> {
  // Resolve only when a CSS module needs fonts. The early bootstrap may run before
  // React Native has initialized the module registry, especially on a bridgeless reload.
  const { TurboModuleRegistry } = require('react-native') as typeof import('react-native')
  const name = getNucssPackageName() === '@nucss/rn' ? 'NucRn' : 'NucRnLite'
  const mod = TurboModuleRegistry.get<FontModule>(name)
  if (!mod?.registerFont) {
    throw new Error(`[${getNucssPackageName()}] Rebuild the native app to use CSS font files (${name} ${mod ? 'has no registerFont' : 'is unavailable'}).`)
  }
  const [manifest, ...files] = payload.split(':')
  const families: Family[] = JSON.parse(decodeURIComponent(manifest!))
  const aliases: Record<string, string[]> = Object.create(null)
  for (const { family, alias, faces } of families) {
    const key = family.replace(/[A-Z]/g, ch => ch.toLowerCase())
    // React Native caches text metrics by font name. A newly added weight must
    // change the name requested for that weight, even within the same iOS family.
    const names = ['', '', '', '']
    let nativeFamily: string | undefined
    for (const { style, candidates } of faces) {
      let loaded = false
      for (const [index, embedded] of candidates) {
        const name = mod.registerFont(files[index]!, family, embedded, alias, style)
        if (!name) continue
        if (name !== alias && nativeFamily && nativeFamily !== embedded) {
          console.warn(`[nucss] "${family}" uses multiple native families. Use faces from the same family on iOS.`)
          continue
        }
        nativeFamily = embedded
        names[style] = name
        loaded = true
        break
      }
      if (!loaded) console.warn(`[nucss] Could not load a CSS font face for "${family}".`)
    }
    if (names.some(Boolean)) aliases[key] = names
  }
  return aliases
}

/**
 * Registers a compiled stylesheet (raw `Uint8Array` or base64 string) with the native runtime.
 */
export function registerStyles(bytesOrBase64: Uint8Array | string): boolean {
  const bytes = typeof bytesOrBase64 === 'string' ? decodeBase64(bytesOrBase64) : bytesOrBase64
  const ok = getNativeRuntime().registerStyles(bytes)
  /* === rn-js-api === */
  if (ok) {
    notifyJsRootValuesChanged()
  }
  /* === /rn-js-api === */
  return ok
}

/**
 * Called by Metro's generated `global.css` module (and on Hot CSS reload).
 * Deduplicates identical payloads so unchanged Fast Refresh evaluations are no-ops,
 * while updated CSS payloads hot-swap the active stylesheet without resetting React state.
 */
export function registerEncodedStyles(base64: string, _order = 0): boolean {
  const state = getSheetState()
  if (state.lastBase64 === base64) {
    return false
  }
  const marker = base64.indexOf(':F1:')
  const bytes = decodeBase64(marker < 0 ? base64 : base64.slice(0, marker))
  const ok = marker < 0
    ? getNativeRuntime().registerStyles(bytes)
    : getNativeRuntime().registerStyles(bytes, registerFonts(base64.slice(marker + 4)))
  if (ok) {
    state.lastBase64 = base64
    /* === rn-js-api === */
    notifyJsRootValuesChanged()
    /* === /rn-js-api === */
  }
  return ok
}

/** Returns the last base64 payload registered through `registerEncodedStyles` (for diagnostics/tests). */
export function getLastRegisteredBase64(): string | undefined {
  return getSheetState().lastBase64
}

/** Clears cached registration state (for tests). */
export function resetRegisteredStyles(): void {
  getSheetState().lastBase64 = undefined
}
