// A native sheet is compiled during serialization, after Metro has frozen the module graph.
// Carry static faces beside the postcard bytes, once per file, even in an offline bundle.
import { createHash } from 'node:crypto'
import { readFileSync, realpathSync, statSync } from 'node:fs'
import { isAbsolute, relative, resolve, sep } from 'node:path'

const sha = bytes => createHash('sha256').update(bytes).digest('hex')

// Only read the SFNT directory and family records. The OS parses the glyphs. Reject files
// without a usable static font structure before they can become part of the JS bundle.
function fontFamily(bytes) {
  if (bytes.length < 12 || ![0x00010000, 0x4f54544f, 0x74727565].includes(bytes.readUInt32BE(0))) return
  const count = bytes.readUInt16BE(4)
  if (12 + count * 16 > bytes.length) return
  const tables = new Map()
  for (let i = 0; i < count; i++) {
    const at = 12 + i * 16
    const offset = bytes.readUInt32BE(at + 8)
    const length = bytes.readUInt32BE(at + 12)
    if (offset + length > bytes.length) return
    tables.set(bytes.toString('ascii', at, at + 4), bytes.subarray(offset, offset + length))
  }
  if (tables.has('fvar')) throw new Error('variable fonts are unsupported, use a static TTF or OTF')
  if (!tables.has('cmap') || !tables.has('head') || !tables.has('maxp')) return
  const names = tables.get('name')
  if (!names || names.length < 6) return
  const n = names.readUInt16BE(2)
  if (6 + n * 12 > names.length) return
  let family
  for (let i = 0; i < n; i++) {
    const at = 6 + i * 12
    const platform = names.readUInt16BE(at)
    const id = names.readUInt16BE(at + 6)
    if ((id !== 1 && id !== 16) || (platform !== 3 && platform !== 0)) continue
    const offset = names.readUInt16BE(4) + names.readUInt16BE(at + 10)
    const length = names.readUInt16BE(at + 8)
    if (length % 2 || offset + length > names.length) continue
    const value = new TextDecoder('utf-16be').decode(names.subarray(offset, offset + length))
    if (id === 16 && value) return value
    family ||= value
  }
  return family
}

function loadFont(root, file, cache) {
  const path = realpathSync(resolve(root, file))
  const rel = relative(root, path)
  if (isAbsolute(file) || rel === '..' || rel.startsWith('..' + sep) || isAbsolute(rel)) {
    throw new Error('the file must be inside the app project')
  }
  if (cache.has(path)) return cache.get(path)
  if (!statSync(path).isFile()) throw new Error('not a regular file')
  const bytes = readFileSync(path)
  const embedded = fontFamily(bytes)
  if (!embedded) throw new Error('expected a static TTF or OTF font')
  const entry = { key: sha(bytes), embedded, bytes, path }
  cache.set(path, entry)
  return entry
}

export function packFonts(projectRoot, fonts, dependencies, warnings) {
  const root = realpathSync(projectRoot)
  const cache = new Map()
  const files = new Map()
  const families = new Map()
  for (const face of fonts) {
    const style = (face.weight[0] === 700 ? 1 : 0) | (face.style === 'italic' ? 2 : 0)
    const candidates = []
    for (const { file } of face.src) {
      try {
        const entry = loadFont(root, file, cache)
        dependencies.add(entry.path)
        if (!files.has(entry.key)) files.set(entry.key, { index: files.size, ...entry })
        const { index, embedded } = files.get(entry.key)
        if (!candidates.some(([i]) => i === index)) candidates.push([index, embedded])
      } catch (error) {
        const message = `Skipping font "${file}" for ${face.family}: ${error.message}`
        const { file: source, line, column } = face
        warnings.push({ file: source, line, column, message, offset: 0, len: 0, help: null,
          text: `${source}:${line}:${column} ${message}` })
      }
    }
    if (!candidates.length) continue
    const key = face.family.replace(/[A-Z]/g, ch => ch.toLowerCase())
    if (!families.has(key)) families.set(key, { family: face.family, faces: [] })
    families.get(key).faces.push({ style, candidates })
  }
  if (!files.size) return ''
  const assets = [...files.values()]
  const manifest = [...families.values()].map(({ family, faces }) => {
    const identity = faces.map(({ style, candidates }) => [style, candidates.map(([i]) => assets[i].key)])
    return { family, alias: 'nucss-' + sha(JSON.stringify(identity)), faces }
  })
  // The serializer injects a literal into either a single- or double-quoted string.
  const metadata = encodeURIComponent(JSON.stringify(manifest)).replaceAll("'", '%27')
  return ':F1:' + metadata + ':' + assets.map(({ bytes }) => bytes.toString('base64')).join(':')
}
