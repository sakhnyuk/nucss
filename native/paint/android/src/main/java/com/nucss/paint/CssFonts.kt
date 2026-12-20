package com.nucss.paint
import android.graphics.Typeface
import android.graphics.fonts.Font
import android.graphics.fonts.FontStyle
import android.os.Build
import android.util.SparseArray
import androidx.annotation.RequiresApi
import java.io.File
import kotlin.math.roundToInt
import org.json.JSONArray

/**
 * The faces of the stylesheet's `@font-face` rules on Android, the logic of `ios/Paint/Fonts.swift`: the registry
 * the bundler plugin's modules fill (`CssFonts.nitro.ts`, `src/fonts.ts`), the font files, and the typeface of a
 * family for what a text asks for. Which face is taken is [FontMatcher]'s.
 *
 * - A font file is a resource NitroUI's bundler packaged for an imported `.ttf` / `.otf`: `res/font/<name>`, named by
 *   the module NitroUI made of the import. Under the dev server nothing is packaged: the plugin's own module hands
 *   the bytes over ([registerData]), kept as a file of the cache folder (Android builds fonts from files).
 * - `local()` is a family Android knows by name (`Typeface.create(name)`): it has no lookup by a font's full or
 *   PostScript name.
 * - A face that covers a range of weights or widths is a variable font: its `wght` / `wdth` axis is set to what the
 *   text asks for, within the range, with the face's own `font-variation-settings`.
 * - Synthesis is the platform's: a typeface asked for a bolder or slanted style than its font is drawn emboldened or
 *   slanted. The font is given the weight and slant it stands for, so that happens exactly where CSS's matching says
 *   so ([FontChoice.syntheticBold], [FontChoice.syntheticItalic]).
 * - API 29+: the families after the text's own in its `font-family` list that `@font-face` declares are the
 *   typeface's fallbacks, character by character, before the system's. Below it the system's fallback alone.
 *
 * Used on the main thread only, as the painter is.
 */
object CssFonts {
  /** A family's typeface for a request, with what the label has to set beside it. */
  class Resolved(
    val typeface: Typeface,
    /** The axes the face is used at (its range's `wght` / `wdth`, its own `font-variation-settings`). */
    val axes: Map<String, Float>,
    /** The face's own `font-feature-settings`. */
    val features: List<Pair<String, Float>>,
  )

  /** One source that loads: a file, a packaged font resource, or a family Android has. */
  private class Loaded(val file: File?, val resource: Int, val system: Typeface?)

  private data class Key(val family: String, val request: FontRequest, val fallbacks: List<String>)
  private data class StyledKey(val face: Typeface, val weight: Int, val italic: Boolean)

  private val table = FontFaceTable()

  /** The font files the dev server sent, by name. */
  private val files = HashMap<String, File>()

  /** The sources tried; `null` for one that didn't load (asked once). */
  private val sources = HashMap<FontSource, Loaded?>()
  private val resolved = HashMap<Key, Resolved?>()
  /** Zero-alloc cache for system default families keyed by `(familyId shl 12) or (normWeight shl 1) or italic`. */
  private val systemStyled = SparseArray<Typeface>()
  /** Bounded cache for non-system Typefaces. */
  private val customStyled = HashMap<StyledKey, Typeface>()

  private val folder: File
    get() {
      val context = checkNotNull(CssPaintHost.appContext) { "nucss: CssPaintHost.appContext is not set" }
      return File(context.cacheDir, "nuc-fonts").also { it.mkdirs() }
    }

  /** `CssFonts.setFaces`: the faces a `.css` file declares, in place of the ones it declared before. */
  fun setFaces(file: String, json: String) {
    if (table.set(file, parse(json))) changed()
  }

  /** `CssFonts.registerData`: a font file's bytes under the name its faces know it by. Throws when they are no font. */
  fun registerData(name: String, data: ByteArray) {
    val file = File(folder, name.replace(Regex("[^A-Za-z0-9_.-]"), "_"))
    file.writeBytes(data)
    // `build()` gives null for bytes that are no font.
    requireNotNull(runCatching { Typeface.Builder(file).build() }.getOrNull()) { "nucss: $name is not a TrueType or OpenType font." }
    files[name] = file
    sources.remove(FontSource.Asset(name))
    changed()
  }

  /** An imported font prop on a rich label, without CSS face matching or synthesis. */
  internal fun assetTypeface(name: String): Typeface? {
    val asset = load(FontSource.Asset(name)) ?: return null
    asset.file?.let { return Typeface.createFromFile(it) }
    return CssPaintHost.appContext?.resources?.getFont(asset.resource)
  }

  /** Texts styled before a face was there get their typefaces again; nothing when no painted text is laid out. */
  private fun changed() {
    resolved.clear()
    systemStyled.clear()
    customStyled.clear()
    CssPaintHost.onFontsChanged()
  }

  /** Whether `@font-face` declares the family: it then stands for the name, before a family Android has. */
  fun declares(family: String): Boolean = table.faces(family).isNotEmpty()

  /**
   * The typeface of the family's face for [request]; `null` for a family no `@font-face` declares, or one none of
   * whose faces loads (a face whose sources don't load is no face: the next best is tried). [fallbacks]: the
   * `@font-face` families after it in the text's list.
   */
  fun typeface(family: String, request: FontRequest, fallbacks: List<String>): Resolved? {
    val key = Key(family.lowercase(), request, fallbacks.map { it.lowercase() })
    if (resolved.containsKey(key)) return resolved[key]
    val made = make(family, request, fallbacks)
    resolved[key] = made
    return made
  }

  private fun make(family: String, request: FontRequest, fallbacks: List<String>): Resolved? {
    val (face, choice, loaded) = pick(family, request) ?: return null
    val axes = axes(face, choice)
    val italic = request.italic
    val weight = request.weight.roundToInt().coerceIn(1, 1000)
    val typeface: Typeface? =
      when {
        loaded.system != null -> styled(loaded.system, weight, italic)
        Build.VERSION.SDK_INT >= 29 -> {
          val first = family29(loaded, declaredWeight(face, choice, request), declaredItalic(choice, request), axes)
          val rest = fallbacks.mapNotNull { name ->
            val (f, c, l) = pick(name, request) ?: return@mapNotNull null
            if (l.system != null) null else family29(l, declaredWeight(f, c, request), declaredItalic(c, request), axes(f, c))
          }
          first?.let { primary ->
            val builder = Typeface.CustomFallbackBuilder(primary)
            // The builder takes 64 families at most.
            for (f in rest.take(63)) builder.addCustomFallback(f)
            builder.setStyle(FontStyle(weight, if (italic) FontStyle.FONT_SLANT_ITALIC else FontStyle.FONT_SLANT_UPRIGHT)).build()
          }
        }
        else -> file(loaded)?.let { file ->
          runCatching {
            Typeface.Builder(file)
              .setWeight(declaredWeight(face, choice, request))
              .setItalic(declaredItalic(choice, request))
              .apply { if (axes.isNotEmpty()) setFontVariationSettings(settings(axes)) }
              .build()
          }.getOrNull()?.let { styled(it, weight, italic) }
        }
      }
    if (typeface == null) {
      CssPaint.report("@font-face: a font of \"${face.family}\" could not be loaded")
      return null
    }
    return Resolved(typeface, axes, face.features)
  }

  /** The family's best face for the request among those whose sources load. */
  private fun pick(family: String, request: FontRequest): Triple<FontFace, FontChoice, Loaded>? {
    val faces = table.faces(family).toMutableList()
    while (true) {
      val choice = FontMatcher.pick(faces, request) ?: return null
      val face = faces[choice.index]
      val loaded = load(face)
      if (loaded != null) return Triple(face, choice, loaded)
      faces.removeAt(choice.index)
    }
  }

  /** The first of the face's sources that loads. */
  private fun load(face: FontFace): Loaded? {
    for (source in face.sources) {
      if (!sources.containsKey(source)) {
        sources[source] = load(source)
        if (sources[source] == null) CssPaint.report("@font-face: $source of \"${face.family}\" is no font this app can load")
      }
      sources[source]?.let { return it }
    }
    return null
  }

  private fun load(source: FontSource): Loaded? =
    when (source) {
      is FontSource.Asset -> {
        val sent = files[source.name]
        if (sent != null) {
          Loaded(sent, 0, null)
        } else {
          val context = CssPaintHost.appContext ?: return null
          val id = context.resources.getIdentifier(source.name, "font", context.packageName)
          if (id != 0) Loaded(null, id, null) else null
        }
      }
      is FontSource.Local -> {
        val named = Typeface.create(source.name, Typeface.NORMAL)
        // An unknown name gives the default family.
        if (named != Typeface.create(null as String?, Typeface.NORMAL)) Loaded(null, 0, named) else null
      }
    }

  /**
   * The weight the font is said to have: the one asked for, so nothing is emboldened; or, where a bold is to be
   * synthesized, far enough below it for the platform to do so (it emboldens from a difference of 200).
   */
  private fun declaredWeight(face: FontFace, choice: FontChoice, request: FontRequest): Int {
    val asked = request.weight.roundToInt().coerceIn(1, 1000)
    if (!choice.syntheticBold) return asked
    val own = (choice.weightAxis ?: face.weightHi).roundToInt()
    return minOf(own, asked - 200).coerceIn(1, 1000)
  }

  /** The slant the font is said to have: the one asked for, unless a slant is to be synthesized. */
  private fun declaredItalic(choice: FontChoice, request: FontRequest): Boolean = request.italic && !choice.syntheticItalic

  /** The axes of a variable face, then the face's own `font-variation-settings` over them (CSS Fonts 4 §7.2). */
  private fun axes(face: FontFace, choice: FontChoice): Map<String, Float> {
    val out = LinkedHashMap<String, Float>()
    choice.weightAxis?.let { out["wght"] = it }
    choice.widthAxis?.let { out["wdth"] = it }
    for ((tag, value) in face.variations) if (tag.length == 4) out[tag] = value
    return out
  }

  fun settings(axes: Map<String, Float>): String = axes.entries.joinToString(", ") { "'${it.key}' ${it.value}" }

  /** A typeface at a weight and a slant; below API 28 a typeface has only bold and italic. */
  fun styled(face: Typeface, weight: Int, italic: Boolean): Typeface {
    val normWeight =
      if (Build.VERSION.SDK_INT >= 28) weight.coerceIn(1, 1000)
      else if (weight >= 600) 700 else 400
    val familyId =
      when {
        face === Typeface.DEFAULT -> 0
        face === Typeface.SANS_SERIF -> 1
        face === Typeface.SERIF -> 2
        face === Typeface.MONOSPACE -> 3
        else -> -1
      }
    if (familyId >= 0) {
      val key = (familyId shl 12) or (normWeight shl 1) or (if (italic) 1 else 0)
      systemStyled.get(key)?.let { return it }
      val created = createStyled(face, normWeight, italic)
      systemStyled.put(key, created)
      return created
    }
    val key = StyledKey(face, normWeight, italic)
    customStyled[key]?.let { return it }
    if (customStyled.size >= 256) customStyled.clear()
    val created = createStyled(face, normWeight, italic)
    customStyled[key] = created
    return created
  }

  private fun createStyled(face: Typeface, weight: Int, italic: Boolean): Typeface =
    if (Build.VERSION.SDK_INT >= 28) {
      Typeface.create(face, weight, italic)
    } else {
      val style = (if (weight >= 600) Typeface.BOLD else 0) or (if (italic) Typeface.ITALIC else 0)
      Typeface.create(face, style)
    }

  @RequiresApi(29)
  private fun family29(loaded: Loaded, weight: Int, italic: Boolean, axes: Map<String, Float>): android.graphics.fonts.FontFamily? =
    runCatching {
      val builder = if (loaded.file != null) {
        Font.Builder(loaded.file)
      } else {
        val context = CssPaintHost.appContext ?: return null
        Font.Builder(context.resources, loaded.resource)
      }
      builder.setWeight(weight).setSlant(if (italic) FontStyle.FONT_SLANT_ITALIC else FontStyle.FONT_SLANT_UPRIGHT)
      if (axes.isNotEmpty()) builder.setFontVariationSettings(settings(axes))
      android.graphics.fonts.FontFamily.Builder(builder.build()).build()
    }.getOrNull()

  /** A source as a file: API 26–28 build a typeface with axes from a file only, so a packaged resource is copied once. */
  private fun file(loaded: Loaded): File? {
    loaded.file?.let { return it }
    val context = CssPaintHost.appContext ?: return null
    val copy = File(folder, "res-${loaded.resource}-${context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime}")
    if (!copy.exists()) {
      runCatching {
        context.resources.openRawResource(loaded.resource).use { input -> copy.outputStream().use { input.copyTo(it) } }
      }.onFailure { copy.delete() }
    }
    return copy.takeIf { it.exists() }
  }

  /** The faces of `setFaces`'s JSON (`FontFace[]` of src/fonts.ts); a face that can't be read is left out. */
  private fun parse(json: String): List<FontFace> {
    val list = runCatching { JSONArray(json) }.getOrNull() ?: return emptyList()
    fun range(a: JSONArray?, fallback: Float): Pair<Float, Float> {
      val lo = a?.optDouble(0, fallback.toDouble())?.toFloat() ?: fallback
      val hi = a?.optDouble(1, lo.toDouble())?.toFloat() ?: lo
      return minOf(lo, hi) to maxOf(lo, hi)
    }
    fun tags(a: JSONArray?): List<Pair<String, Float>> =
      (0 until (a?.length() ?: 0)).mapNotNull { i ->
        val pair = a?.optJSONArray(i) ?: return@mapNotNull null
        val tag = pair.optString(0)
        if (tag.isEmpty() || pair.length() != 2) null else tag to pair.optDouble(1, 0.0).toFloat()
      }
    return (0 until list.length()).mapNotNull { i ->
      val o = list.optJSONObject(i) ?: return@mapNotNull null
      val family = o.optString("family")
      val src = o.optJSONArray("src")
      val sources = (0 until (src?.length() ?: 0)).mapNotNull { k ->
        val s = src?.optJSONObject(k) ?: return@mapNotNull null
        when {
          s.has("asset") -> FontSource.Asset(s.optString("asset"))
          s.has("local") -> FontSource.Local(s.optString("local"))
          else -> null
        }
      }
      if (family.isEmpty() || sources.isEmpty()) return@mapNotNull null
      val weight = range(o.optJSONArray("weight"), 400f)
      val stretch = range(o.optJSONArray("stretch"), 100f)
      val oblique = range(o.optJSONArray("oblique"), 14f)
      val style = when (o.optString("style")) {
        "italic" -> FaceStyle.ITALIC
        "oblique" -> FaceStyle.OBLIQUE
        else -> FaceStyle.NORMAL
      }
      FontFace(family, weight.first, weight.second, style, oblique.first, oblique.second, stretch.first, stretch.second,
        tags(o.optJSONArray("features")), tags(o.optJSONArray("variations")), sources)
    }
  }
}
