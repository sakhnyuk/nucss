// Resolves nucss's `platform` media feature in the CSS that goes to the browser.
//
// On iOS and Android the compiler evaluates `@media (platform: ios)` against the platform the app runs on. A
// browser does not know the feature and treats every query that uses it as false, so `(platform: web)` would
// never match there. The web pass-through evaluates it instead: on web, `platform` is `web`. A query
// `(platform: X)` or `(platform: X) and <rest>` holds when X is `web` (leaving `<rest>`), and never otherwise.
// A media rule whose query list then always holds is replaced by its contents; one that never holds is removed;
// queries without `platform` are left to the browser.

const PLATFORM_FEATURE = /^\(\s*platform\s*:\s*([a-z-]+)\s*\)$/i
const PLATFORM_LEAD = /^\(\s*platform\s*:\s*([a-z-]+)\s*\)\s+and\s+(.+)$/is

/** Splits a media query list at top-level commas. */
function splitQueryList(prelude) {
  const out = []
  let depth = 0
  let start = 0
  for (let i = 0; i < prelude.length; i++) {
    const c = prelude[i]
    if (c === '(') depth++
    else if (c === ')') depth--
    else if (c === ',' && depth === 0) {
      out.push(prelude.slice(start, i).trim())
      start = i + 1
    }
  }
  out.push(prelude.slice(start).trim())
  return out
}

/**
 * Evaluates one media query list for web. Returns `true` (always holds), `false` (never holds), or the query
 * list left for the browser (a string), or `null` when the list has no `platform` query.
 */
export function evaluatePlatformQueryList(prelude) {
  if (!/platform/i.test(prelude)) return null
  const kept = []
  let touched = false
  for (const query of splitQueryList(prelude)) {
    const whole = PLATFORM_FEATURE.exec(query)
    if (whole) {
      touched = true
      if (whole[1].toLowerCase() === 'web') return true
      continue
    }
    const lead = PLATFORM_LEAD.exec(query)
    if (lead) {
      touched = true
      if (lead[1].toLowerCase() === 'web') kept.push(lead[2].trim())
      continue
    }
    kept.push(query)
  }
  if (!touched) return null
  return kept.length === 0 ? false : kept.join(', ')
}

/** Index of the `}` that closes the block opened at `open` (a `{`), skipping strings and comments. */
function matchingBrace(css, open) {
  let depth = 0
  for (let i = open; i < css.length; i++) {
    const c = css[i]
    if (c === '/' && css[i + 1] === '*') {
      const end = css.indexOf('*/', i + 2)
      i = end === -1 ? css.length : end + 1
    } else if (c === '"' || c === "'") {
      for (i++; i < css.length && css[i] !== c; i++) {
        if (css[i] === '\\') i++
      }
    } else if (c === '{') depth++
    else if (c === '}') {
      depth--
      if (depth === 0) return i
    }
  }
  return -1
}

const MEDIA_AT = /@media\b/gi

/** Resolves every `@media` rule that uses the `platform` feature, for the browser. */
export function resolvePlatformMediaForWeb(css) {
  if (!/platform/i.test(css)) return css
  let out = ''
  let from = 0
  MEDIA_AT.lastIndex = 0
  for (let m = MEDIA_AT.exec(css); m !== null; m = MEDIA_AT.exec(css)) {
    if (m.index < from) continue
    const open = css.indexOf('{', m.index)
    if (open === -1) break
    const prelude = css.slice(m.index + m[0].length, open).trim()
    const verdict = evaluatePlatformQueryList(prelude)
    if (verdict === null) continue
    const close = matchingBrace(css, open)
    if (close === -1) break
    out += css.slice(from, m.index)
    if (verdict === true) {
      out += resolvePlatformMediaForWeb(css.slice(open + 1, close))
    } else if (typeof verdict === 'string') {
      out += `@media ${verdict} {${resolvePlatformMediaForWeb(css.slice(open + 1, close))}}`
    }
    from = close + 1
    MEDIA_AT.lastIndex = from
  }
  return out + css.slice(from)
}
