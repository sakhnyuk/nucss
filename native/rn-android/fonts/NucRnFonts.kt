package com.nucss.rnfonts

import android.content.Context
import android.graphics.Typeface
import android.util.Base64
import android.util.Log
import com.facebook.react.common.assets.ReactFontManager
import java.io.File

/** Each distinct set of CSS files has its own RN cache key. Never overwrite a family's app registration. */
internal object NucRnFonts {
  private val registered = mutableMapOf<String, MutableMap<Int, Typeface>>()

  @Synchronized
  fun register(context: Context, data: String, family: String, embedded: String, alias: String, style: Int): String {
    if (registered[alias]?.containsKey(style) == true) return alias
    val manager = ReactFontManager.getInstance()
    return try {
      val bytes = Base64.decode(data, Base64.NO_WRAP)
      val nativeNames = manager.customFontFamilies
      // expo-font's config plugin links an XML family. A matching name alone cannot prove it
      // refers to the supplied file. Reuse only an identical resource at the requested style.
      val linked = listOf(family, embedded).distinct().firstOrNull {
        it in nativeNames && matchesLinkedFace(context, it, style, bytes)
      }
      val typeface = if (linked != null) {
        manager.getTypeface(linked, style, context.assets)
      } else {
        if (family in nativeNames) {
          Log.w("nucss", "Keeping the app's $family registration. CSS uses its own font file.")
        }
        // createFromFile is available at the minimum API level. Unlink after Android has mapped it.
        val file = File.createTempFile("nucss", ".font", context.cacheDir)
        try {
          file.writeBytes(bytes)
          Typeface.createFromFile(file)
        } finally {
          file.delete()
        }
      }
      // RN falls through to the system font for any missing slot. Populate every slot
      // from the closest loaded face, preferring matching slant (bit 2) over weight (bit 1).
      // Recompute when an exact match arrives, regardless of @font-face declaration order.
      val faces = registered.getOrPut(alias) { mutableMapOf() }
      faces[style] = typeface
      for (wanted in Typeface.NORMAL..Typeface.BOLD_ITALIC) {
        val nearest = faces.minBy { it.key xor wanted }
        val selected = if (nearest.key == wanted) nearest.value else Typeface.create(nearest.value, wanted)
        manager.setTypeface(alias, wanted, selected)
      }
      alias
    } catch (e: Exception) {
      Log.w("nucss", "Could not register $family", e)
      ""
    }
  }

  private fun matchesLinkedFace(context: Context, family: String, style: Int, bytes: ByteArray): Boolean {
    val name = family.replace(Regex("([a-z])([A-Z])"), "$1_$2")
      .replace(Regex("([A-Z])([A-Z][a-z])"), "$1_$2")
      .lowercase().replace(Regex("[^a-z0-9]+"), "_")
    val resources = context.resources
    return try {
      val id = resources.getIdentifier("xml_$name", "font", context.packageName)
      if (id == 0) return false
      resources.getXml(id).use { xml ->
        while (xml.next() != org.xmlpull.v1.XmlPullParser.END_DOCUMENT) {
          if (xml.eventType != org.xmlpull.v1.XmlPullParser.START_TAG || xml.name != "font") continue
          var file = 0
          var weight = 400
          var italic = false
          for (i in 0 until xml.attributeCount) {
            when (xml.getAttributeName(i)) {
              "font" -> file = xml.getAttributeResourceValue(i, 0)
              "fontWeight" -> weight = xml.getAttributeIntValue(i, 400)
              "fontStyle" -> italic = xml.getAttributeIntValue(i, 0) == 1
            }
          }
          if (file != 0 && weight == (if (style and Typeface.BOLD != 0) 700 else 400) &&
            italic == (style and Typeface.ITALIC != 0)) {
            return resources.openRawResource(file).use { it.readBytes().contentEquals(bytes) }
          }
        }
        false
      }
    } catch (_: Exception) {
      false
    }
  }
}
