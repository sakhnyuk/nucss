// Pure-Kotlin cascade state machine resolving coexistence between inline React Native visual
// properties and CSS paint batches (including `!important` CSS overrides) on a single `CssPaint`
// painter (`ViewPaint`). Zero `android.*` dependencies so JVM unit tests cover every edge case.

package com.nucss.paint

/** Dispatch only the winning value. A null record removes the parent's blend operation. */
internal inline fun dispatchMixBlendMode(value: StyleValue, apply: (Int?) -> Boolean): Boolean {
  val code = when (value) {
    is StyleValue.Keyword -> value.code
    StyleValue.Null -> null
    else -> return false
  }
  return apply(code) || code == null
}

class InlineCascade {
  private val _values = HashMap<Int, StyleValue>()
  private val _importantOverridden = HashSet<Int>()

  val values: Map<Int, StyleValue> get() = _values
  val importantOverridden: Set<Int> get() = _importantOverridden
  val isEmpty: Boolean get() = _values.isEmpty() && _importantOverridden.isEmpty()

  fun contains(id: Int): Boolean = _values.containsKey(id)

  /**
   * Records that a non-null CSS value arrived for [id] (i.e. `!important` CSS won over inline).
   * When [id] has no inline value, clears any stale override tracking.
   */
  fun onCssNonNull(id: Int) {
    if (_values.containsKey(id)) {
      _importantOverridden.add(id)
    } else {
      _importantOverridden.remove(id)
    }
  }

  /**
   * Resolves a CSS `StyleValue.Null` record for [id]:
   * - No inline value for [id]: clears override tracking and returns `StyleValue.Null` (pass through).
   * - Inline value exists and [id] was previously overridden by `!important` CSS: removes the override
   *   and returns the preserved inline value so it paints back immediately.
   * - Inline value exists and was NOT overridden by `!important` CSS: returns `null` (drop the CSS
   *   `Null` so the inline value stays painted).
   */
  fun onCssNull(id: Int): StyleValue? {
    val inlineVal = _values[id]
    if (inlineVal == null) {
      _importantOverridden.remove(id)
      return StyleValue.Null
    }
    return if (_importantOverridden.remove(id)) inlineVal else null
  }

  /**
   * Filters and rewrites a decoded CSS paint batch against active inline values (Kotlin counterpart
   * of `native/paint/ios/Paint/InlineCascade.swift::filterCssBatch`).
   */
  fun filterCssBatch(records: List<StyleRecord>): List<StyleRecord> {
    if (_values.isEmpty()) {
      _importantOverridden.clear()
      return records
    }
    val out = ArrayList<StyleRecord>(records.size)
    for (i in 0 until records.size) {
      val r = records[i]
      if (!_values.containsKey(r.id)) {
        _importantOverridden.remove(r.id)
        out.add(r)
        continue
      }
      if (r.value != StyleValue.Null) {
        _importantOverridden.add(r.id)
        out.add(r)
      } else if (_importantOverridden.remove(r.id)) {
        out.add(StyleRecord(r.id, _values[r.id]!!))
      }
    }
    return out
  }

  /**
   * Applies inline prop changes (`value != null` sets/updates; `value == null` removes) and returns
   * the exact [StyleRecord] delta to paint immediately.
   *
   * While an `!important` CSS rule owns `id`, updates to `values[id]` are stored without overwriting
   * the painted `!important` value, and removing the inline prop does not emit `StyleValue.Null`.
   */
  fun applyInlineChanges(changes: List<Pair<Int, StyleValue?>>): List<StyleRecord> {
    if (changes.isEmpty()) return emptyList()
    var records: ArrayList<StyleRecord>? = null
    for (i in 0 until changes.size) {
      val (id, value) = changes[i]
      if (value != null) {
        if (_values[id] == value) continue
        _values[id] = value
        if (!_importantOverridden.contains(id)) {
          (records ?: ArrayList<StyleRecord>(changes.size).also { records = it })
            .add(StyleRecord(id, value))
        }
      } else if (_values.remove(id) != null) {
        val wasImportant = _importantOverridden.remove(id)
        if (!wasImportant) {
          (records ?: ArrayList<StyleRecord>(changes.size).also { records = it })
            .add(StyleRecord(id, StyleValue.Null))
        }
      }
    }
    return records ?: emptyList()
  }

  /** Clears all inline values and `!important` override tracking (used on reset / recycle). */
  fun clear() {
    _values.clear()
    _importantOverridden.clear()
  }
}
