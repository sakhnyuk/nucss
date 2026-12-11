// Resolves nucss's `platform` media feature in the CSS that goes to the browser.
//
// On iOS and Android the compiler evaluates `@media (platform: ios)` against the platform the app runs on. A
// browser does not know the feature and treats every query that uses it as false, so `(platform: web)` would
// never match there. The web pass-through evaluates it instead: on web, `platform` is `web`. Full Media Queries 4
// boolean expressions (`not`, `and`, `or`, media types, nested parentheses, comma-separated query lists) are
// simplified with `(platform: web)` = true and `(platform: <other>)` = false.
// A media rule whose query list then always holds is replaced by its contents; one that never holds is removed;
// queries without `platform` are left to the browser.

const PLATFORM_FEATURE = /^\s*platform\s*:\s*([a-z-]+)\s*$/i

function isIdentChar(c) {
  if (!c) return false
  const code = c.charCodeAt(0)
  return (
    (code >= 48 && code <= 57) ||
    (code >= 65 && code <= 90) ||
    (code >= 97 && code <= 122) ||
    c === '-' ||
    c === '_' ||
    code >= 128
  )
}

/** Replaces CSS comments outside strings with a single space so adjacent tokens stay separated. */
function stripCssComments(text) {
  if (!text.includes('/*')) return text
  let out = ''
  for (let i = 0; i < text.length; i++) {
    const c = text[i]
    if (c === '/' && text[i + 1] === '*') {
      const end = text.indexOf('*/', i + 2)
      if (end === -1) break
      out += ' '
      i = end + 1
    } else if (c === '"' || c === "'") {
      const start = i
      for (i++; i < text.length && text[i] !== c; i++) {
        if (text[i] === '\\') i++
      }
      out += text.slice(start, i + 1)
    } else if (c === '\\') {
      out += text.slice(i, i + 2)
      i++
    } else {
      out += c
    }
  }
  return out
}

/** Splits a comment-stripped media query list at top-level commas, respecting parens, strings, and escapes. */
function splitQueryList(prelude) {
  const out = []
  let depth = 0
  let start = 0
  for (let i = 0; i < prelude.length; i++) {
    const c = prelude[i]
    if (c === '"' || c === "'") {
      for (i++; i < prelude.length && prelude[i] !== c; i++) {
        if (prelude[i] === '\\') i++
      }
    } else if (c === '\\') {
      i++
    } else if (c === '(') {
      depth++
    } else if (c === ')') {
      if (depth > 0) depth--
    } else if (c === ',' && depth === 0) {
      out.push(prelude.slice(start, i).trim())
      start = i + 1
    }
  }
  out.push(prelude.slice(start).trim())
  return out
}

/**
 * Tokenizes a comment-stripped media query or condition at the current parenthesis level into
 * `{ type: 'word', raw, lower }` and `{ type: 'paren', raw, inner }` tokens.
 * Returns `null` if parentheses are unbalanced.
 */
function tokenizeCondition(text) {
  const tokens = []
  let i = 0
  while (i < text.length) {
    const c = text[i]
    if (c === ' ' || c === '\t' || c === '\n' || c === '\r' || c === '\f') {
      i++
      continue
    }
    if (c === '(') {
      const start = i
      let depth = 1
      i++
      while (i < text.length && depth > 0) {
        const ch = text[i]
        if (ch === '"' || ch === "'") {
          for (i++; i < text.length && text[i] !== ch; i++) {
            if (text[i] === '\\') i++
          }
        } else if (ch === '\\') {
          i++
        } else if (ch === '(') {
          depth++
        } else if (ch === ')') {
          depth--
        }
        i++
      }
      if (depth !== 0) return null
      const raw = text.slice(start, i)
      tokens.push({ type: 'paren', raw, inner: raw.slice(1, -1).trim() })
      continue
    }
    if (c === ')') {
      return null
    }
    const start = i
    while (i < text.length) {
      const ch = text[i]
      if (
        ch === ' ' ||
        ch === '\t' ||
        ch === '\n' ||
        ch === '\r' ||
        ch === '\f' ||
        ch === '(' ||
        ch === ')'
      ) {
        break
      }
      if (ch === '"' || ch === "'") {
        for (i++; i < text.length && text[i] !== ch; i++) {
          if (text[i] === '\\') i++
        }
      } else if (ch === '\\') {
        i++
      }
      i++
    }
    const raw = text.slice(start, i)
    tokens.push({ type: 'word', raw, lower: raw.toLowerCase() })
  }
  return tokens
}

function formatInParens(res) {
  return res.isParenGroup ? res.value : `(${res.value})`
}

function evalInParens(token) {
  const feat = PLATFORM_FEATURE.exec(token.inner)
  if (feat) {
    return {
      value: feat[1].toLowerCase() === 'web',
      touched: true,
      op: 'atom',
      isParenGroup: false,
    }
  }
  if (!/platform/i.test(token.inner)) {
    return { value: token.raw, touched: false, op: 'atom', isParenGroup: true }
  }
  const innerTokens = tokenizeCondition(token.inner)
  if (!innerTokens || innerTokens.length === 0) {
    return { value: token.raw, touched: false, op: 'atom', isParenGroup: true }
  }
  const res = evalCondition(innerTokens, token.inner)
  if (!res.touched) {
    return { value: token.raw, touched: false, op: 'atom', isParenGroup: true }
  }
  if (typeof res.value === 'boolean') {
    return { value: res.value, touched: true, op: 'atom', isParenGroup: false }
  }
  return res
}

function evalCondition(tokens, raw) {
  if (tokens.length === 0) {
    return { value: raw, touched: false, op: 'unknown', isParenGroup: false }
  }
  if (tokens.length === 1 && tokens[0].type === 'paren') {
    return evalInParens(tokens[0])
  }
  if (
    tokens.length === 2 &&
    tokens[0].type === 'word' &&
    tokens[0].lower === 'not' &&
    tokens[1].type === 'paren'
  ) {
    const inner = evalInParens(tokens[1])
    if (!inner.touched) {
      return { value: raw, touched: false, op: 'not', isParenGroup: false }
    }
    if (inner.value === true) {
      return { value: false, touched: true, op: 'atom', isParenGroup: false }
    }
    if (inner.value === false) {
      return { value: true, touched: true, op: 'atom', isParenGroup: false }
    }
    return {
      value: `not ${formatInParens(inner)}`,
      touched: true,
      op: 'not',
      isParenGroup: false,
    }
  }
  if (tokens.length >= 3 && tokens.length % 2 === 1 && tokens[1].type === 'word') {
    const op = tokens[1].lower
    if (op === 'and' || op === 'or') {
      let valid = true
      for (let i = 0; i < tokens.length; i++) {
        if (i % 2 === 0) {
          if (tokens[i].type !== 'paren') {
            valid = false
            break
          }
        } else if (tokens[i].type !== 'word' || tokens[i].lower !== op) {
          valid = false
          break
        }
      }
      if (valid) {
        const operands = []
        let touched = false
        for (let i = 0; i < tokens.length; i += 2) {
          const evaluated = evalInParens(tokens[i])
          if (evaluated.touched) touched = true
          operands.push(evaluated)
        }
        if (!touched) {
          return { value: raw, touched: false, op, isParenGroup: false }
        }
        if (op === 'and') {
          if (operands.some((o) => o.value === false)) {
            return { value: false, touched: true, op: 'atom', isParenGroup: false }
          }
          const rest = operands.filter((o) => o.value !== true)
          if (rest.length === 0) {
            return { value: true, touched: true, op: 'atom', isParenGroup: false }
          }
          if (rest.length === 1) {
            return { ...rest[0], touched: true }
          }
          return {
            value: rest.map(formatInParens).join(' and '),
            touched: true,
            op: 'and',
            isParenGroup: false,
          }
        }
        if (operands.some((o) => o.value === true)) {
          return { value: true, touched: true, op: 'atom', isParenGroup: false }
        }
        const rest = operands.filter((o) => o.value !== false)
        if (rest.length === 0) {
          return { value: false, touched: true, op: 'atom', isParenGroup: false }
        }
        if (rest.length === 1) {
          return { ...rest[0], touched: true }
        }
        return {
          value: rest.map(formatInParens).join(' or '),
          touched: true,
          op: 'or',
          isParenGroup: false,
        }
      }
    }
  }
  return { value: raw, touched: false, op: 'unknown', isParenGroup: false }
}

function isMediaTypeWord(token) {
  return (
    token.type === 'word' &&
    token.lower !== 'and' &&
    token.lower !== 'or' &&
    token.lower !== 'not' &&
    token.lower !== 'only'
  )
}

function evalMediaQuery(query) {
  const tokens = tokenizeCondition(query)
  if (!tokens || tokens.length === 0) {
    return { value: query, touched: false }
  }
  let modifier = null
  let mediaType = null
  let rest = null
  if (
    tokens.length >= 2 &&
    tokens[0].type === 'word' &&
    (tokens[0].lower === 'not' || tokens[0].lower === 'only') &&
    isMediaTypeWord(tokens[1])
  ) {
    modifier = tokens[0].lower
    mediaType = tokens[1].raw
    rest = tokens.slice(2)
  } else if (isMediaTypeWord(tokens[0])) {
    mediaType = tokens[0].raw
    rest = tokens.slice(1)
  }

  if (mediaType !== null) {
    if (rest.length === 0) {
      return { value: query, touched: false }
    }
    if (rest.length >= 2 && rest[0].type === 'word' && rest[0].lower === 'and') {
      const cond = evalCondition(rest.slice(1), query)
      if (!cond.touched) {
        return { value: query, touched: false }
      }
      if (cond.value === false) {
        return { value: modifier === 'not' ? true : false, touched: true }
      }
      const prefix = modifier ? `${modifier} ${mediaType}` : mediaType
      if (cond.value === true) {
        return { value: prefix, touched: true }
      }
      const condText = cond.op === 'and' ? cond.value : formatInParens(cond)
      return { value: `${prefix} and ${condText}`, touched: true }
    }
    return { value: query, touched: false }
  }

  return evalCondition(tokens, query)
}

/**
 * Evaluates one media query list for web. Returns `true` (always holds), `false` (never holds), or the query
 * list left for the browser (a string), or `null` when the list has no `platform` query.
 */
export function evaluatePlatformQueryList(prelude) {
  if (!/platform/i.test(prelude)) return null
  const cleaned = stripCssComments(prelude)
  if (!/platform/i.test(cleaned)) return null
  const kept = []
  let touched = false
  for (const query of splitQueryList(cleaned)) {
    const res = evalMediaQuery(query)
    if (res.touched) touched = true
    if (res.value === true) return true
    if (res.value === false) continue
    kept.push(res.value)
  }
  if (!touched) return null
  return kept.length === 0 ? false : kept.join(', ')
}

/** Scans from `start` (right after `@media`) to the rule's opening `{`, skipping comments, strings, and escapes. */
function findRuleOpenBrace(css, start) {
  let parenDepth = 0
  for (let i = start; i < css.length; i++) {
    const c = css[i]
    if (c === '/' && css[i + 1] === '*') {
      const end = css.indexOf('*/', i + 2)
      if (end === -1) return -1
      i = end + 1
    } else if (c === '"' || c === "'") {
      for (i++; i < css.length && css[i] !== c; i++) {
        if (css[i] === '\\') i++
      }
    } else if (c === '\\') {
      i++
    } else if (c === '(') {
      parenDepth++
    } else if (c === ')') {
      if (parenDepth > 0) parenDepth--
    } else if (c === '{' && parenDepth === 0) {
      return i
    } else if ((c === ';' || c === '}') && parenDepth === 0) {
      return -1
    }
  }
  return -1
}

/** Index of the `}` that closes the block opened at `open` (a `{`), skipping strings, comments, and escapes. */
function matchingBrace(css, open) {
  let depth = 0
  for (let i = open; i < css.length; i++) {
    const c = css[i]
    if (c === '/' && css[i + 1] === '*') {
      const end = css.indexOf('*/', i + 2)
      if (end === -1) return -1
      i = end + 1
    } else if (c === '"' || c === "'") {
      for (i++; i < css.length && css[i] !== c; i++) {
        if (css[i] === '\\') i++
      }
    } else if (c === '\\') {
      i++
    } else if (c === '{') {
      depth++
    } else if (c === '}') {
      depth--
      if (depth === 0) return i
    }
  }
  return -1
}

/** Resolves every `@media` rule that uses the `platform` feature, for the browser. */
export function resolvePlatformMediaForWeb(css) {
  if (!/platform/i.test(css)) return css
  let out = ''
  let from = 0
  for (let i = 0; i < css.length; i++) {
    const c = css[i]
    if (c === '/' && css[i + 1] === '*') {
      const end = css.indexOf('*/', i + 2)
      if (end === -1) break
      i = end + 1
    } else if (c === '"' || c === "'") {
      for (i++; i < css.length && css[i] !== c; i++) {
        if (css[i] === '\\') i++
      }
    } else if (c === '\\') {
      i++
    } else if (
      c === '@' &&
      css.slice(i + 1, i + 6).toLowerCase() === 'media' &&
      !isIdentChar(css[i + 6]) &&
      css[i + 6] !== '\\'
    ) {
      const open = findRuleOpenBrace(css, i + 6)
      if (open === -1) continue
      const prelude = css.slice(i + 6, open).trim()
      const verdict = evaluatePlatformQueryList(prelude)
      if (verdict === null) {
        i = open
        continue
      }
      const close = matchingBrace(css, open)
      if (close === -1) {
        i = open
        continue
      }
      out += css.slice(from, i)
      if (verdict === true) {
        out += resolvePlatformMediaForWeb(css.slice(open + 1, close))
      } else if (typeof verdict === 'string') {
        out += `@media ${verdict} {${resolvePlatformMediaForWeb(css.slice(open + 1, close))}}`
      }
      from = close + 1
      i = close
    }
  }
  return out + css.slice(from)
}
