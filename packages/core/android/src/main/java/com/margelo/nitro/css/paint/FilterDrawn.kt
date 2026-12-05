package com.margelo.nitro.css.paint

/**
 * The `drop-shadow()` of a `filter` value that is drawn. A view has one shadow effect (as a layer has one shadow on
 * iOS), so of several the last is drawn: what `ios/Paint/Effects.swift` draws and what the compiler's warning says
 * ("only the last `drop-shadow()` of a `filter` is drawn").
 */
internal fun drawnDropShadow(value: StyleValue?): Filter.DropShadow? =
  (value as? StyleValue.Filters)?.filters?.filterIsInstance<Filter.DropShadow>()?.lastOrNull()
