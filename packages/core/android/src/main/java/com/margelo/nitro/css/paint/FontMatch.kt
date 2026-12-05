package com.margelo.nitro.css.paint

/**
 * Font matching for `@font-face` faces (CSS Fonts 4 §5.2), without `android.*`: which face of a family a text gets
 * for the width, style and weight it asks for, what a variable face's axes are set to, and what is synthesized. The
 * logic of `ios/Paint/FontMatch.swift`; both run the cases of `test/vectors/font-match.txt`.
 */

/** One entry of a face's `src`: a font file the app packaged (the asset's name), or `local()`. */
internal sealed class FontSource {
  data class Asset(val name: String) : FontSource()

  data class Local(val name: String) : FontSource()
}

internal enum class FaceStyle { NORMAL, ITALIC, OBLIQUE }

/** One `@font-face` rule. */
internal data class FontFace(
  val family: String,
  /** The weights it covers, 1–1000: one weight twice, or a variable font's range. */
  val weightLo: Float,
  val weightHi: Float,
  val style: FaceStyle,
  /** An oblique face's angles in degrees, lowest first. */
  val obliqueLo: Float,
  val obliqueHi: Float,
  /** The widths it covers, percentages. */
  val stretchLo: Float,
  val stretchHi: Float,
  /** The face's own `font-feature-settings` and `font-variation-settings`: a tag and its value. */
  val features: List<Pair<String, Float>>,
  val variations: List<Pair<String, Float>>,
  val sources: List<FontSource>,
)

/** What a text asks a family for: the weight (1–1000), the style, and `font-width` (a percentage). */
internal data class FontRequest(val weight: Float, val italic: Boolean, val stretch: Float = 100f)

/** The face a request gets, with how it is used. */
internal data class FontChoice(
  /** The face's index in the list matched. */
  val index: Int,
  /** The `wght` axis for a face that covers a range of weights: the weight asked for, within the range. */
  val weightAxis: Float?,
  /** The `wdth` axis, likewise. */
  val widthAxis: Float?,
  /** The face is lighter than bold and the text asks for bold. */
  val syntheticBold: Boolean,
  /** The face is upright and the text asks for italic. */
  val syntheticItalic: Boolean,
)

internal object FontMatcher {
  /** From this weight on a text is bold: a lighter face is emboldened (as Chrome does it). */
  const val BOLD_THRESHOLD = 600f

  /** How far a face's range is from the value asked for, by the order CSS tries candidates in: the smaller the better. */
  private data class Rank(val step: Int, val distance: Float) : Comparable<Rank> {
    override fun compareTo(other: Rank): Int = if (step != other.step) step.compareTo(other.step) else distance.compareTo(other.distance)
  }

  /** §5.2 4.a: a width inside the range; else narrower faces first for a width of normal or narrower, wider first otherwise. */
  private fun stretchRank(lo: Float, hi: Float, wanted: Float): Rank {
    if (wanted in lo..hi) return Rank(0, 0f)
    val narrower = hi < wanted
    val distance = if (narrower) wanted - hi else lo - wanted
    return if (wanted <= 100f) Rank(if (narrower) 1 else 2, distance) else Rank(if (narrower) 2 else 1, distance)
  }

  /**
   * §5.2 4.b: for italic, italic faces, then oblique ones (from 11deg up, then below it), then upright ones; for
   * normal, upright faces, then oblique ones (from 0deg up), then italic, then backwards slants.
   */
  private fun styleRank(face: FontFace, italic: Boolean): Rank =
    when (face.style) {
      FaceStyle.ITALIC -> if (italic) Rank(0, 0f) else Rank(2, 0f)
      FaceStyle.NORMAL -> if (italic) Rank(3, 0f) else Rank(0, 0f)
      FaceStyle.OBLIQUE ->
        if (italic) {
          if (face.obliqueHi >= 11f) Rank(1, maxOf(face.obliqueLo, 11f) - 11f) else Rank(2, 11f - face.obliqueHi)
        } else {
          if (face.obliqueHi >= 0f) Rank(1, maxOf(face.obliqueLo, 0f)) else Rank(3, -face.obliqueHi)
        }
    }

  /**
   * §5.2 4.c: a weight inside the range; else for 400–500 heavier faces up to 500, then lighter ones, then heavier
   * than 500; below 400 lighter faces, then heavier; above 500 heavier, then lighter. Always the nearest of its group.
   */
  private fun weightRank(lo: Float, hi: Float, wanted: Float): Rank {
    if (wanted in lo..hi) return Rank(0, 0f)
    val lighter = hi < wanted
    val distance = if (lighter) wanted - hi else lo - wanted
    if (wanted in 400f..500f) {
      if (!lighter && lo <= 500f) return Rank(1, distance)
      return Rank(if (lighter) 2 else 3, distance)
    }
    return if (wanted < 400f) Rank(if (lighter) 1 else 2, distance) else Rank(if (lighter) 2 else 1, distance)
  }

  /**
   * The face of [faces] (one family's, in the stylesheet's order) for [request]; `null` for no faces. Of faces that
   * match alike the last declared wins, as a later rule does.
   */
  fun pick(faces: List<FontFace>, request: FontRequest): FontChoice? {
    var candidates = faces.indices.toList()
    fun narrow(rank: (FontFace) -> Rank) {
      val best = candidates.minOfOrNull { rank(faces[it]) } ?: return
      candidates = candidates.filter { rank(faces[it]) == best }
    }
    narrow { stretchRank(it.stretchLo, it.stretchHi, request.stretch) }
    narrow { styleRank(it, request.italic) }
    narrow { weightRank(it.weightLo, it.weightHi, request.weight) }
    val index = candidates.lastOrNull() ?: return null
    val face = faces[index]
    return FontChoice(
      index = index,
      weightAxis = if (face.weightLo < face.weightHi) request.weight.coerceIn(face.weightLo, face.weightHi) else null,
      widthAxis = if (face.stretchLo < face.stretchHi) request.stretch.coerceIn(face.stretchLo, face.stretchHi) else null,
      syntheticBold = request.weight >= BOLD_THRESHOLD && face.weightHi < BOLD_THRESHOLD,
      syntheticItalic = request.italic && face.style == FaceStyle.NORMAL,
    )
  }
}

/**
 * The faces registered, by the `.css` file that declares them, in the order the files first registered: a file
 * registered again (a hot update) replaces its own faces and keeps its place, so of two alike faces the one of the
 * later file wins, as in the stylesheet.
 */
internal class FontFaceTable {
  private val files = LinkedHashMap<String, List<FontFace>>()

  /** Family name, lowercased → its faces in order. */
  private var families: Map<String, List<FontFace>> = emptyMap()

  val isEmpty: Boolean get() = families.isEmpty()

  /** The files that have registered, in their order. */
  val fileNames: List<String> get() = files.keys.toList()

  /** Whether anything changed. */
  fun set(file: String, faces: List<FontFace>): Boolean {
    val known = files[file]
    if (known == null && faces.isEmpty()) return false
    if (known == faces) return false
    files[file] = faces
    families = files.values.flatten().groupBy { it.family.lowercase() }
    return true
  }

  /** The faces of a family (names compare without case, as CSS family names do); empty for one no `@font-face` declares. */
  fun faces(family: String): List<FontFace> = families[family.lowercase()] ?: emptyList()
}
