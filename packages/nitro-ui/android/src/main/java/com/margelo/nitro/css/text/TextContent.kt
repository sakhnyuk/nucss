package com.margelo.nitro.css.text

import com.margelo.nitro.css.HybridCssTextRun
import com.margelo.nitro.renderer.HybridViewSpec
import com.margelo.nitro.renderer.ViewState
import java.lang.ref.WeakReference

/**
 * What holds a part of a text's content: the text itself (`HybridCssRichText`) or a run (`HybridCssTextRun`).
 *
 * A holder's `content` is the strings around its element children: `n + 1` strings for `n` child positions. A run
 * child fills the position its `slot` names: it goes between the strings `slot` and `slot + 1`, after the runs of
 * the same position that come before it among the children (a component that renders several texts).
 */
internal interface TextContentHolder {
  val content: Array<String>

  /** Its run children in order. Weak: a run is kept by its host instance in JS, and it keeps its parent. */
  val runs: MutableList<WeakReference<HybridCssTextRun>>

  /** Its content, a child's, or its children changed. */
  fun contentChanged()
}

/** Puts a run among a holder's children, before `before` (at the end without it). Anything but a run is refused. */
internal fun TextContentHolder.adopt(child: HybridViewSpec, before: HybridViewSpec?, parent: HybridViewSpec) {
  val run =
    child as? HybridCssTextRun
      ?: error(
        "A Text takes only text and nested Text as children: ${child.javaClass.simpleName} is neither. " +
          "Put a view beside the Text, not inside it."
      )
  runs.removeAll { it.get() == null || it.get() === run }
  val at = if (before == null) -1 else runs.indexOfFirst { it.get() === before }
  if (at >= 0) runs.add(at, WeakReference(run)) else runs.add(WeakReference(run))
  ViewState.of(run).parentReference = parent
  contentChanged()
}

internal fun TextContentHolder.release(child: HybridViewSpec) {
  runs.removeAll { it.get() == null || it.get() === child }
  ViewState.of(child).parentReference = null
  contentChanged()
}

/** A piece of an assembled string that is inside a run: UTF-16 units, and the innermost run. */
internal class TextPiece(val start: Int, val end: Int, val run: HybridCssTextRun)

internal object TextAssembly {
  /** A text's whole string from its content and its runs', and the pieces of it that are inside a run. */
  fun assemble(text: TextContentHolder): Pair<String, List<TextPiece>> {
    val out = StringBuilder()
    val pieces = ArrayList<TextPiece>()
    fun walk(holder: TextContentHolder, run: HybridCssTextRun?) {
      val content = holder.content
      val children = holder.runs.mapNotNull { it.get() }
      for ((position, string) in content.withIndex()) {
        if (string.isNotEmpty()) {
          val start = out.length
          out.append(string)
          if (run != null) pieces.add(TextPiece(start, out.length, run))
        }
        for (child in children) if (child.position == position) walk(child, child)
      }
      // A run whose position its parent's content doesn't have (yet): after everything.
      for (child in children) if (child.position >= content.size) walk(child, child)
    }
    walk(text, null)
    return out.toString() to pieces
  }
}
