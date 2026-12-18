import { registerStyles } from './engine'

const digits = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/'
const values = new Uint8Array(128).fill(255)
for (let i = 0; i < digits.length; i++) values[digits.charCodeAt(i)] = i

/** Base64 (RFC 4648, padded) to bytes. Hermes has no `atob`. */
export function decodeBase64(text: string): Uint8Array {
  if (text.length % 4 !== 0) throw new Error('nucss: the stylesheet is cut short.')
  const padding = text.endsWith('==') ? 2 : text.endsWith('=') ? 1 : 0
  const bytes = new Uint8Array((text.length / 4) * 3 - padding)
  let at = 0
  for (let i = 0; i < text.length; i += 4) {
    const a = values[text.charCodeAt(i)]!
    const b = values[text.charCodeAt(i + 1)]!
    const c = text.charCodeAt(i + 2) === 61 ? 0 : values[text.charCodeAt(i + 2)]!
    const d = text.charCodeAt(i + 3) === 61 ? 0 : values[text.charCodeAt(i + 3)]!
    if ((a | b | c | d) > 63) throw new Error('nucss: the stylesheet is not base64.')
    const group = (a << 18) | (b << 12) | (c << 6) | d
    if (at < bytes.length) bytes[at++] = group >> 16
    if (at < bytes.length) bytes[at++] = (group >> 8) & 255
    if (at < bytes.length) bytes[at++] = group & 255
  }
  return bytes
}

let registered: string | undefined

/**
 * Loads the stylesheet the bundler plugin (`@nucss/nitro-ui/bundler`) compiled from the app's `.css` imports. The
 * module the plugin generates calls it, at start and again whenever a `.css` file is edited in development; app
 * code imports `.css` files and does not call this.
 *
 * `sheet` is the stylesheet's bytes in a built app. Under the dev server it is text: the stylesheet in base64 after
 * `skip` characters (the marker a build finds it by); a hot update is a third of the size that way, and decoding it
 * costs milliseconds an app's start should not pay. The same text again does nothing.
 */
export function registerEncodedStyles(sheet: string | Uint8Array, skip: number): void {
  if (typeof sheet !== 'string') return registerStyles(sheet)
  const encoded = sheet.slice(skip)
  if (encoded === '') {
    throw new Error('nucss: the stylesheet was not compiled into this bundle. Is "@nucss/nitro-ui/bundler" in bundler.plugins of app.json?')
  }
  if (encoded === registered) return
  registerStyles(decodeBase64(encoded))
  registered = encoded
}
