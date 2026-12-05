// What the Swift tests get from Swift Testing and Foundation: where the vectors Rust writes are,
// `#expect` that records a failure and goes on (`Expect`), and a JSON reader for
// `color-vectors.json` (`JSONSerialization`). Test-only.

package com.margelo.nitro.css.paint

import java.io.File
import kotlin.test.fail

/** `crates/css-compiler/tests/vectors` of this repository (passed by build.gradle.kts as `nuc.color.vectors`). */
internal val colorVectorsDir: File by lazy {
  File(System.getProperty("nuc.color.vectors") ?: error("no nuc.color.vectors"))
}

/** `crates/css-paint/tests/vectors` of this repository (passed by build.gradle.kts as `nuc.style.vectors`). */
internal val styleVectorsDir: File by lazy {
  File(System.getProperty("nuc.style.vectors") ?: error("no nuc.style.vectors"))
}

/** Swift Testing's `#expect` and `Issue.record` (`issue`): failures are collected, [done] fails with all of them. */
internal class Expect {
  private val failures = ArrayList<String>()

  fun that(condition: Boolean, message: () -> String = { "expectation failed" }) {
    if (!condition) failures.add(message())
  }

  fun issue(message: String) {
    failures.add(message)
  }

  fun done() {
    if (failures.isNotEmpty()) {
      fail("${failures.size} expectation(s) failed:\n" + failures.take(50).joinToString("\n"))
    }
  }
}

/** Runs [body] with an [Expect] and fails at the end with every expectation that failed. */
internal fun expecting(body: Expect.() -> Unit) {
  val e = Expect()
  e.body()
  e.done()
}

/**
 * A small JSON reader: objects as `Map<String, Any?>`, arrays as `List<Any?>`, numbers as `Double`,
 * strings, booleans and `null`.
 */
internal object Json {
  fun parse(text: String): Any? {
    val p = Parser(text)
    val v = p.value()
    p.ws()
    require(p.i == text.length) { "trailing characters at ${p.i}" }
    return v
  }

  private class Parser(val s: String) {
    var i = 0

    fun ws() {
      while (i < s.length && s[i].isWhitespace()) i++
    }

    fun value(): Any? {
      ws()
      require(i < s.length) { "unexpected end" }
      return when (val ch = s[i]) {
        '{' -> obj()
        '[' -> arr()
        '"' -> str()
        't' -> lit("true", true)
        'f' -> lit("false", false)
        'n' -> lit("null", null)
        else -> if (ch == '-' || ch.isDigit()) num() else error("unexpected '$ch' at $i")
      }
    }

    fun lit(word: String, v: Any?): Any? {
      require(s.startsWith(word, i)) { "bad literal at $i" }
      i += word.length
      return v
    }

    fun num(): Double {
      val start = i
      while (i < s.length && (s[i].isDigit() || s[i] in "+-.eE")) i++
      return s.substring(start, i).toDouble()
    }

    fun str(): String {
      i++ // "
      val sb = StringBuilder()
      while (true) {
        require(i < s.length) { "unterminated string" }
        val ch = s[i++]
        when (ch) {
          '"' -> return sb.toString()
          '\\' -> {
            when (val e = s[i++]) {
              '"', '\\', '/' -> sb.append(e)
              'b' -> sb.append('\b')
              'f' -> sb.append('\u000C')
              'n' -> sb.append('\n')
              'r' -> sb.append('\r')
              't' -> sb.append('\t')
              'u' -> {
                sb.append(s.substring(i, i + 4).toInt(16).toChar())
                i += 4
              }
              else -> error("bad escape at $i")
            }
          }
          else -> sb.append(ch)
        }
      }
    }

    fun arr(): List<Any?> {
      i++ // [
      val out = ArrayList<Any?>()
      ws()
      if (s[i] == ']') {
        i++
        return out
      }
      while (true) {
        out.add(value())
        ws()
        when (s[i++]) {
          ',' -> continue
          ']' -> return out
          else -> error("expected , or ] at ${i - 1}")
        }
      }
    }

    fun obj(): Map<String, Any?> {
      i++ // {
      val out = LinkedHashMap<String, Any?>()
      ws()
      if (s[i] == '}') {
        i++
        return out
      }
      while (true) {
        ws()
        val k = str()
        ws()
        require(s[i++] == ':') { "expected : at ${i - 1}" }
        out[k] = value()
        ws()
        when (s[i++]) {
          ',' -> continue
          '}' -> return out
          else -> error("expected , or } at ${i - 1}")
        }
      }
    }
  }
}
