import { isValidElement, type ReactNode } from 'react'

/** Writing direction, as HTML's `dir` attribute: left-to-right, right-to-left, or inferred from the text. */
export type Dir = 'ltr' | 'rtl' | 'auto'

/**
 * Classifies a Unicode scalar value's strong bidirectional class per UAX #9 (L vs R/AL):
 * returns `1` for strong right-to-left (`R` / `AL`), `-1` for strong left-to-right (`L`),
 * and `0` for weak, neutral, or formatting characters.
 */
function strongDir(cp: number): -1 | 0 | 1 {
  // Fast path: ASCII.
  if (cp < 0x80) {
    if ((cp >= 0x41 && cp <= 0x5a) || (cp >= 0x61 && cp <= 0x7a)) return -1
    return 0
  }

  // Explicit directional marks (LRM / RLM / ALM).
  if (cp === 0x200f || cp === 0x061c) return 1
  if (cp === 0x200e) return -1

  // Hebrew (0x0590–0x05FF): skip combining marks (NSM).
  if (cp >= 0x0590 && cp <= 0x05ff) {
    if (
      (cp >= 0x0591 && cp <= 0x05bd) ||
      cp === 0x05bf ||
      cp === 0x05c1 ||
      cp === 0x05c2 ||
      cp === 0x05c4 ||
      cp === 0x05c5 ||
      cp === 0x05c7
    ) {
      return 0
    }
    return 1
  }

  // Arabic, Syriac, Thaana, NKo, Samaritan, Mandaic, Arabic Extended (0x0600–0x08FF).
  if (cp >= 0x0600 && cp <= 0x08ff) {
    // Arabic-Indic & Extended Arabic-Indic digits, Arabic number signs (incl. U+08E2), NKo symbols
    // (U+07F6–0x07F9), combining marks, and punctuation (AN/EN/NSM/ON/CS/ES/ET).
    if (
      (cp >= 0x0600 && cp <= 0x0607) ||
      cp === 0x0609 ||
      cp === 0x060a ||
      cp === 0x060c ||
      (cp >= 0x060e && cp <= 0x061a) ||
      (cp >= 0x064b && cp <= 0x066c) ||
      cp === 0x0670 ||
      (cp >= 0x06d6 && cp <= 0x06e4) ||
      (cp >= 0x06e7 && cp <= 0x06ed) ||
      (cp >= 0x06f0 && cp <= 0x06f9) ||
      cp === 0x0711 ||
      (cp >= 0x0730 && cp <= 0x074a) ||
      (cp >= 0x07a6 && cp <= 0x07b0) ||
      (cp >= 0x07eb && cp <= 0x07f3) ||
      (cp >= 0x07f6 && cp <= 0x07f9) ||
      cp === 0x07fd ||
      (cp >= 0x0816 && cp <= 0x0819) ||
      (cp >= 0x081b && cp <= 0x0823) ||
      (cp >= 0x0825 && cp <= 0x0827) ||
      (cp >= 0x0829 && cp <= 0x082d) ||
      (cp >= 0x0859 && cp <= 0x085b) ||
      (cp >= 0x0890 && cp <= 0x0891) ||
      (cp >= 0x0897 && cp <= 0x089f) ||
      (cp >= 0x08ca && cp <= 0x08ff)
    ) {
      return 0
    }
    return 1
  }

  // Hebrew & Arabic Presentation Forms (R / AL), excluding NSM/ON.
  if ((cp >= 0xfb1d && cp <= 0xfdff) || (cp >= 0xfe70 && cp <= 0xfefc)) {
    if (cp === 0xfb1e || cp === 0xfb29 || cp === 0xfd3e || cp === 0xfd3f) return 0
    return 1
  }

  // Supplementary RTL scripts: Cypriot..Yezidi/Sogdian (0x10800–0x10FFF), excluding NSM/ON/AN per UCD DerivedBidiClass.
  if (cp >= 0x10800 && cp <= 0x10fff) {
    if (
      cp === 0x1091f ||
      (cp >= 0x10a01 && cp <= 0x10a03) ||
      (cp >= 0x10a05 && cp <= 0x10a06) ||
      (cp >= 0x10a0c && cp <= 0x10a0f) ||
      (cp >= 0x10a38 && cp <= 0x10a3a) ||
      cp === 0x10a3f ||
      (cp >= 0x10ae5 && cp <= 0x10ae6) ||
      (cp >= 0x10b39 && cp <= 0x10b3f) ||
      (cp >= 0x10d24 && cp <= 0x10d27) ||
      (cp >= 0x10d30 && cp <= 0x10d39) ||
      (cp >= 0x10d40 && cp <= 0x10d49) ||
      (cp >= 0x10d69 && cp <= 0x10d6e) ||
      (cp >= 0x10e60 && cp <= 0x10e7e) ||
      (cp >= 0x10eab && cp <= 0x10eac) ||
      (cp >= 0x10ed0 && cp <= 0x10ed8) ||
      (cp >= 0x10efa && cp <= 0x10eff) ||
      (cp >= 0x10f46 && cp <= 0x10f50) ||
      (cp >= 0x10f82 && cp <= 0x10f85)
    ) {
      return 0
    }
    return 1
  }

  // Supplementary RTL scripts: Mende Kikakui..Adlam/Arabic Math (0x1E800–0x1EFFF), excluding NSM/ON.
  if (cp >= 0x1e800 && cp <= 0x1efff) {
    if (
      (cp >= 0x1e8d0 && cp <= 0x1e8d6) ||
      (cp >= 0x1e944 && cp <= 0x1e94a) ||
      (cp >= 0x1eef0 && cp <= 0x1eef1)
    ) {
      return 0
    }
    return 1
  }

  // Latin-1 Supplement & Extended (skipping × 0xD7, ÷ 0xF7, and combining marks 0x0300–0x036F).
  if (
    cp === 0x00aa ||
    cp === 0x00b5 ||
    cp === 0x00ba ||
    (cp >= 0x00c0 && cp <= 0x00d6) ||
    (cp >= 0x00d8 && cp <= 0x00f6) ||
    (cp >= 0x00f8 && cp <= 0x02b8) ||
    (cp >= 0x02bb && cp <= 0x02c1) ||
    cp === 0x02d0 ||
    cp === 0x02d1 ||
    (cp >= 0x02e0 && cp <= 0x02e4) ||
    cp === 0x02ee
  ) {
    return -1
  }

  // Greek, Coptic, Cyrillic, Armenian (0x0370–0x058F), skipping neutral marks/punctuation.
  if (cp >= 0x0370 && cp <= 0x058f) {
    if (
      cp === 0x0374 ||
      cp === 0x0375 ||
      cp === 0x037e ||
      cp === 0x0384 ||
      cp === 0x0385 ||
      cp === 0x0387 ||
      cp === 0x03f6 ||
      (cp >= 0x0483 && cp <= 0x0489) ||
      cp === 0x058a ||
      (cp >= 0x058d && cp <= 0x058f)
    ) {
      return 0
    }
    return -1
  }

  // Indic, Southeast Asian, Georgian, Hangul Jamo, Ethiopic, Cherokee, Runic, Latin/Greek Extended (0x0900–0x1FFF).
  if (cp >= 0x0900 && cp <= 0x1fff) {
    // Skip combining diacritics / marks in common ranges (Devanagari/etc. NSMs are mixed, but letters dominate;
    // exclude General Punctuation & Combining Marks blocks starting at 0x1AB0/0x1DC0).
    if ((cp >= 0x1ab0 && cp <= 0x1aff) || (cp >= 0x1dc0 && cp <= 0x1dff)) return 0
    return -1
  }

  // Letterlike Symbols (L subset of 0x2100–0x214F), Roman Numerals (0x2160–0x2188), and Braille Patterns (0x2800–0x28FF).
  if (
    cp === 0x2102 ||
    cp === 0x2107 ||
    (cp >= 0x210a && cp <= 0x2113) ||
    cp === 0x2115 ||
    (cp >= 0x2119 && cp <= 0x211d) ||
    cp === 0x2124 ||
    cp === 0x2126 ||
    cp === 0x2128 ||
    (cp >= 0x212a && cp <= 0x212d) ||
    (cp >= 0x212f && cp <= 0x2139) ||
    (cp >= 0x213c && cp <= 0x213f) ||
    (cp >= 0x2145 && cp <= 0x2149) ||
    (cp >= 0x214e && cp <= 0x214f) ||
    (cp >= 0x2160 && cp <= 0x2188) ||
    (cp >= 0x2800 && cp <= 0x28ff)
  ) {
    return -1
  }

  // Glagolitic, Latin Ext-C, Coptic, Georgian Supp, Tifinagh, Ethiopic Ext (0x2C00–0x2E7F).
  if (cp >= 0x2c00 && cp <= 0x2dff) return -1

  // CJK ideographic marks (0x3005–0x3007), Hiragana, Katakana, Bopomofo, Hangul, CJK Unified Ideographs, Yi, Vai, Latin Ext-D.
  if (
    (cp >= 0x3005 && cp <= 0x3007) ||
    (cp >= 0x3041 && cp <= 0x3096) ||
    (cp >= 0x30a1 && cp <= 0x30fa) ||
    (cp >= 0x3105 && cp <= 0x312f) ||
    (cp >= 0x3131 && cp <= 0x318e) ||
    (cp >= 0x31f0 && cp <= 0x31ff) ||
    (cp >= 0x3400 && cp <= 0x4dbf) ||
    (cp >= 0x4e00 && cp <= 0xa48c) ||
    (cp >= 0xa4d0 && cp <= 0xd7ff)
  ) {
    return -1
  }

  // CJK Compatibility Ideographs, Alphabetic Presentation Forms, Fullwidth Latin, Halfwidth Katakana/Hangul.
  if (
    (cp >= 0xf900 && cp <= 0xfb17) ||
    (cp >= 0xff21 && cp <= 0xff3a) ||
    (cp >= 0xff41 && cp <= 0xff5a) ||
    (cp >= 0xff66 && cp <= 0xffdc)
  ) {
    return -1
  }

  // Regional Indicator Symbols (flags, 0x1F1E6–0x1F1FF) are strong L per UAX #9.
  if (cp >= 0x1f1e6 && cp <= 0x1f1ff) return -1

  // Supplementary LTR scripts & CJK Extensions (excluding symbols/weak numbers in 0x11000–0x1E7FF per UCD DerivedBidiClass).
  if ((cp >= 0x10000 && cp <= 0x107ff) || (cp >= 0x20000 && cp <= 0x3ffff)) {
    return -1
  }
  if (cp >= 0x11000 && cp <= 0x1e7ff) {
    if (
      (cp >= 0x11052 && cp <= 0x11065) ||
      (cp >= 0x11660 && cp <= 0x1166c) ||
      (cp >= 0x11fd5 && cp <= 0x11ff1) ||
      cp === 0x16fe2 ||
      (cp >= 0x1bca0 && cp <= 0x1bca3) ||
      (cp >= 0x1cc00 && cp <= 0x1cef0) ||
      (cp >= 0x1d167 && cp <= 0x1d169) ||
      (cp >= 0x1d173 && cp <= 0x1d18b) ||
      (cp >= 0x1d1aa && cp <= 0x1d1ad) ||
      (cp >= 0x1d1e9 && cp <= 0x1d1ea) ||
      (cp >= 0x1d200 && cp <= 0x1d245) ||
      (cp >= 0x1d300 && cp <= 0x1d356) ||
      cp === 0x1d6c1 ||
      cp === 0x1d6db ||
      cp === 0x1d6fb ||
      cp === 0x1d715 ||
      cp === 0x1d735 ||
      cp === 0x1d74f ||
      cp === 0x1d76f ||
      cp === 0x1d789 ||
      cp === 0x1d7a9 ||
      cp === 0x1d7c3 ||
      (cp >= 0x1d7ce && cp <= 0x1d7ff) ||
      cp === 0x1e2ff
    ) {
      return 0
    }
    return -1
  }

  return 0
}

/**
 * First strong character direction of `text` per UAX #9 rules P2/P3 (skipping isolate runs LRI/RLI/FSI..PDI).
 * Returns `1` for RTL, `-1` for LTR, or `0` if `text` has no strong directional characters.
 */
function firstStrong(text: string): -1 | 0 | 1 {
  let isolateDepth = 0
  for (let i = 0; i < text.length; i++) {
    const cp = text.codePointAt(i)!
    if (cp > 0xffff) i++
    // UAX #9 P2: skip characters inside explicit isolate runs.
    if (cp === 0x2066 || cp === 0x2067 || cp === 0x2068) {
      isolateDepth++
      continue
    }
    if (cp === 0x2069) {
      if (isolateDepth > 0) isolateDepth--
      continue
    }
    if (isolateDepth > 0) continue
    const dir = strongDir(cp)
    if (dir !== 0) return dir
  }
  return 0
}

/**
 * Whether `text` resolves to right-to-left under HTML `dir="auto"` (UAX #9 P2/P3: first strong character is
 * `R` or `AL`; defaults to LTR when none is found).
 */
export function firstStrongRtl(text: string): boolean {
  return firstStrong(text) === 1
}

function walkChildren(node: ReactNode): -1 | 0 | 1 {
  if (node == null || typeof node === 'boolean') return 0
  if (typeof node === 'string') return firstStrong(node)
  if (typeof node === 'number') return 0
  if (Array.isArray(node)) {
    for (const child of node) {
      const dir = walkChildren(child)
      if (dir !== 0) return dir
    }
    return 0
  }
  if (isValidElement(node)) {
    const props = node.props as { dir?: unknown; children?: ReactNode; text?: unknown } | null
    // HTML spec: descendants with a valid `dir` attribute do not contribute to an ancestor's `dir="auto"`.
    if (typeof props?.dir === 'string') {
      const d = props.dir.toLowerCase()
      if (d === 'ltr' || d === 'rtl' || d === 'auto') return 0
    }
    if (props?.children !== undefined) {
      const dir = walkChildren(props.children)
      if (dir !== 0) return dir
    }
    if (typeof props?.text === 'string') {
      return firstStrong(props.text)
    }
  }
  return 0
}

/**
 * Resolves `dir="auto"` for `<Text>` by scanning its children (and fallback `text` prop) for the first strong
 * directional character per UAX #9 P2/P3.
 */
export function textDirAutoRtl(children: ReactNode, text?: string): boolean {
  const fromChildren = walkChildren(children)
  if (fromChildren !== 0) return fromChildren === 1
  return text !== undefined && firstStrongRtl(text)
}
