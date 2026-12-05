package com.margelo.nitro.css

import android.graphics.Typeface
import com.margelo.nitro.css.paint.CssFontGeneric
import com.margelo.nitro.css.paint.FontFamily
import com.margelo.nitro.css.paint.FontRequest

/**
 * The typeface of a text — of a label, or of one run of it — from its family list, weight, style and width: the
 * logic of `ios/Paint/TextStyle.swift`'s `FontResolver.font`. Nothing here reads a label.
 */
internal object FontResolve {
  /** A text's typeface, with what a face of `@font-face` asks the label to set beside it. */
  class Result(
    val typeface: Typeface,
    /** The axes a variable face is used at; empty for any other typeface. */
    val axes: Map<String, Float> = emptyMap(),
    /** The face's own `font-feature-settings`. */
    val features: List<Pair<String, Float>> = emptyList(),
  )

  /**
   * The first family of [families] Android has — a family of the stylesheet's `@font-face` rules ([CssFonts]: the
   * face CSS's font matching picks, the `@font-face` families after it as its fallbacks), a generic one, an installed
   * family — at [weight] (1–1000) and [italic]; else [base], the typeface that stands for what the CSS doesn't set
   * (the label's own). [styled]: the CSS sets a weight or a style, so a typeface that isn't a face is made at them.
   */
  fun typeface(families: List<FontFamily>, weight: Int, italic: Boolean, stretch: Float, base: Typeface?, styled: Boolean): Result {
    var family: Typeface? = null
    for ((k, f) in families.withIndex()) {
      if (f is FontFamily.Named && CssFonts.declares(f.name)) {
        // A family `@font-face` declares is that family, before one Android has by the name (CSS Fonts 4 §5.2);
        // when none of its faces loads, the next family of the list is tried.
        val rest = families.drop(k + 1).filterIsInstance<FontFamily.Named>().map { it.name }.filter(CssFonts::declares)
        val face = CssFonts.typeface(f.name, FontRequest(weight.toFloat(), italic, stretch), rest) ?: continue
        return Result(face.typeface, face.axes, face.features)
      }
      family = installed(f)
      if (family != null) break
    }
    val face = family ?: base ?: Typeface.DEFAULT
    if (!styled && family == null) return Result(face)
    return Result(CssFonts.styled(face, weight, italic))
  }

  /** A generic family, or a family Android has by its name. */
  private fun installed(f: FontFamily): Typeface? =
    when (f) {
      is FontFamily.Generic ->
        when (CssFontGeneric.fromCode(f.code)) {
          CssFontGeneric.SYSTEM_UI, CssFontGeneric.SANS_SERIF, CssFontGeneric.UI_SANS_SERIF -> Typeface.SANS_SERIF
          CssFontGeneric.SERIF, CssFontGeneric.UI_SERIF -> Typeface.SERIF
          CssFontGeneric.MONOSPACE, CssFontGeneric.UI_MONOSPACE -> Typeface.MONOSPACE
          // SHORTCUT: no rounded system face on Android: the sans-serif one.
          CssFontGeneric.UI_ROUNDED -> Typeface.SANS_SERIF
          null -> null
        }
      is FontFamily.Named -> {
        val t = Typeface.create(f.name, Typeface.NORMAL)
        // An unknown name gives the default family.
        t.takeIf { it != Typeface.create(null as String?, Typeface.NORMAL) }
      }
    }
}
