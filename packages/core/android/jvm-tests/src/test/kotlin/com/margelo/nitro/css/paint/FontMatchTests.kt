// The font matcher against the cases of packages/core/test/vectors/font-match.txt, and the faces' table.
//
// The same tests as ios/Paint/Tests/FontMatchTests.swift.

package com.margelo.nitro.css.paint

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class FontMatchTests {
  private fun face(words: List<String>): FontFace {
    val style = words[3]
    val oblique = style.split(":").drop(1).map { it.toFloat() }
    return FontFace(
      family = "F",
      weightLo = words[1].toFloat(),
      weightHi = words[2].toFloat(),
      style = when {
        style == "italic" -> FaceStyle.ITALIC
        style.startsWith("oblique") -> FaceStyle.OBLIQUE
        else -> FaceStyle.NORMAL
      },
      obliqueLo = oblique.firstOrNull() ?: 14f,
      obliqueHi = oblique.lastOrNull() ?: 14f,
      stretchLo = words[4].toFloat(),
      stretchHi = words[5].toFloat(),
      features = emptyList(),
      variations = emptyList(),
      sources = listOf(FontSource.Asset("a")),
    )
  }

  @Test
  fun theMatcherPicksTheFacesOfTheVectors() {
    val file = File(System.getProperty("nuc.font.vectors") ?: error("nuc.font.vectors is not set"), "font-match.txt")
    var faces = mutableListOf<FontFace>()
    var name = ""
    var checked = 0
    for (line in file.readLines(Charsets.UTF_8)) {
      val words = line.split(" ").filter { it.isNotEmpty() }
      when (words.firstOrNull()) {
        "case" -> {
          name = words.drop(1).joinToString(" ")
          faces = mutableListOf()
        }
        "face" -> faces.add(face(words))
        "want" -> {
          val flags = words.drop(6)
          val expected = FontChoice(
            index = words[5].toInt(),
            weightAxis = flags.firstOrNull { it.startsWith("wght=") }?.drop(5)?.toFloat(),
            widthAxis = flags.firstOrNull { it.startsWith("wdth=") }?.drop(5)?.toFloat(),
            syntheticBold = "bold" in flags,
            syntheticItalic = "slant" in flags,
          )
          val request = FontRequest(words[1].toFloat(), words[2] == "italic", words[3].toFloat())
          assertEquals(expected, FontMatcher.pick(faces, request), "$name: $line")
          checked++
        }
      }
    }
    assertTrue(checked > 60, "$checked cases")
    assertNull(FontMatcher.pick(emptyList(), FontRequest(400f, false)))
  }

  @Test
  fun facesAreKeptByFile() {
    fun of(family: String, weight: Float) =
      FontFace(family, weight, weight, FaceStyle.NORMAL, 0f, 0f, 100f, 100f, emptyList(), emptyList(), listOf(FontSource.Asset(family)))
    val brand = of("Brand", 400f)
    val icons = of("Icons", 400f)
    val table = FontFaceTable()
    assertTrue(table.isEmpty)
    assertFalse(table.set("a.css", emptyList()))
    assertTrue(table.set("a.css", listOf(brand)))
    assertTrue(table.set("b.css", listOf(icons, brand)))
    // The same faces again change nothing.
    assertFalse(table.set("a.css", listOf(brand)))
    // A family's faces in the files' order, whatever the case of its name.
    assertEquals(2, table.faces("brand").size)
    assertEquals(listOf(icons), table.faces("ICONS"))
    assertTrue(table.faces("Other").isEmpty())
    // A file registered again replaces its own faces and keeps its place; one with no faces left has none.
    assertTrue(table.set("a.css", listOf(icons)))
    assertEquals(2, table.faces("Icons").size)
    assertEquals(listOf("a.css", "b.css"), table.fileNames)
    assertTrue(table.set("b.css", emptyList()))
    assertTrue(table.faces("Brand").isEmpty())
  }
}
