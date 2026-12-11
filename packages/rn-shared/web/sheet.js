// Web pass-through stylesheet helpers (zero native imports).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
// On Web, the browser applies CSS stylesheets directly.

const B64_LOOKUP = new Int16Array(128).fill(-1)
const B64_CHARS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/'
for (let i = 0; i < B64_CHARS.length; i++) {
  B64_LOOKUP[B64_CHARS.charCodeAt(i)] = i
}

/** Pure-JS base64 decoder matching `@nucss/rn-shared` stylesheet decoding. */
export function decodeBase64(input) {
  const len = input.length
  if (len === 0) return new Uint8Array(0)
  if ((len & 3) !== 0) {
    throw new Error(`[@nucss/rn-shared] Invalid base64 stylesheet payload length (${len}).`)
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

    const v0 = c0 < 128 ? B64_LOOKUP[c0] : -1
    const v1 = c1 < 128 ? B64_LOOKUP[c1] : -1
    const isLast = i + 4 === len
    const v2 = isLast && padding === 2 ? 0 : c2 < 128 ? B64_LOOKUP[c2] : -1
    const v3 = isLast && padding >= 1 ? 0 : c3 < 128 ? B64_LOOKUP[c3] : -1

    if (v0 < 0 || v1 < 0 || v2 < 0 || v3 < 0) {
      throw new Error(`[@nucss/rn-shared] Invalid base64 character in stylesheet payload at offset ${i}.`)
    }

    const triple = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3
    out[outIdx++] = (triple >> 16) & 0xff
    if (outIdx < outLen) out[outIdx++] = (triple >> 8) & 0xff
    if (outIdx < outLen) out[outIdx++] = triple & 0xff
  }

  return out
}

/** No-op on Web: the browser applies CSS stylesheets directly. */
export function registerStyles(_bytesOrBase64) {
  return false
}

/** No-op on Web: the browser applies CSS stylesheets directly. */
export function registerEncodedStyles(_base64, _order = 0) {
  return false
}
