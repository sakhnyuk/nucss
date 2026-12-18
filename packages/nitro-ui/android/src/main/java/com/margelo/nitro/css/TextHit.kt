package com.margelo.nitro.css

import android.graphics.Path
import android.graphics.RectF
import android.view.MotionEvent
import android.view.View
import android.widget.TextView
import com.nucss.paint.CssPaint
import java.util.WeakHashMap

/**
 * Presses on a text and its runs (nested texts with `onPress`), and `:active` on a run: which character of a label a
 * touch is on, and the touch told to the engine (`nuc_text_touch`), which knows the runs. The logic of
 * `ios/TextHit.swift`.
 *
 * Touches are watched by [StateObservers]' window callback, which takes none: the engine keeps `:active` and calls
 * the press handler when a touch ends on the element it went down on. Android's gesture recognizers of NitroUI
 * choose no winner among views, so a tap recognizer of a view around the text fires as it would for any pressable
 * view inside it (docs/internals/NITRO-UI.md).
 */
internal object TextHit {
  private const val DOWN = 0
  private const val MOVE = 1
  private const val UP = 2
  private const val CANCEL = 3

  /** How far a touch may leave a label and still be on it, in dp (as a view's press). */
  private const val SLOP_DP = 70f

  /** The labels whose text takes touches, with their nodes. */
  private val texts = WeakHashMap<TextView, Long>()

  /** The label a touch went down on, while it is down. */
  private var active: TextView? = null
  private val location = IntArray(2)
  private val hitPath = Path()
  private val hitRect = RectF()

  /** After a label's paint: it takes touches when the engine's runs value says so. */
  fun sync(view: View, node: Long) {
    val label = view as? TextView ?: return
    if (CssPaint.existing(label)?.text?.takesTouches == true) {
      if (texts.put(label, node) == null) StateObservers.watchTouches()
    } else if (texts.isNotEmpty()) {
      texts.remove(label)
    }
  }

  /** A touch event of the window; `target` gives the view a touch lands on (asked only when a text takes touches). */
  fun touch(event: MotionEvent, target: () -> View?) {
    when (event.actionMasked) {
      MotionEvent.ACTION_DOWN -> {
        active = null
        if (texts.isEmpty()) return
        val label = target() as? TextView ?: return
        val node = texts[label] ?: return
        active = label
        NucNative.textTouch(node, offset(label, event), DOWN)
      }
      MotionEvent.ACTION_MOVE -> {
        val label = active ?: return
        val node = texts[label] ?: return
        if (inside(label, event)) NucNative.textTouch(node, offset(label, event), MOVE) else NucNative.textTouch(node, -1, CANCEL)
      }
      MotionEvent.ACTION_UP -> end(UP, event)
      MotionEvent.ACTION_CANCEL -> end(CANCEL, event)
    }
  }

  /** A scroll view started moving under the touch: the press ends, as a button's highlight does. */
  fun cancel() = end(CANCEL, null)

  private fun end(phase: Int, event: MotionEvent?) {
    val label = active ?: return
    active = null
    val node = texts[label] ?: return
    NucNative.textTouch(node, if (event != null && phase == UP) offset(label, event) else -1, phase)
  }

  private fun inside(label: TextView, event: MotionEvent): Boolean {
    label.getLocationOnScreen(location)
    val slop = SLOP_DP * label.resources.displayMetrics.density
    val x = event.rawX - location[0]
    val y = event.rawY - location[1]
    return x >= -slop && y >= -slop && x < label.width + slop && y < label.height + slop
  }

  /** The character under a touch as the engine counts it: of the text's source string; -1 on no character. */
  private fun offset(label: TextView, event: MotionEvent): Int {
    label.getLocationOnScreen(location)
    val shown = character(label, event.rawX - location[0], event.rawY - location[1])
    if (shown < 0) return -1
    return CssPaint.existing(label)?.text?.sourceOffset(shown) ?: shown
  }

  /**
   * The character of the label's shown text drawn at a point of the label; -1 where no character is. From the
   * label's own layout, bidi-aware (works for LTR, RTL, and mixed bidirectional paragraphs).
   */
  fun character(label: TextView, x: Float, y: Float): Int {
    // A label whose text was just set (a restyle a moment ago: `:active`) has no layout until its next draw: the
    // label makes it now (`onPreDraw` does, with the size it has), or a touch in that moment would land on nothing.
    if (label.layout == null) label.onPreDraw()
    val layout = label.layout ?: return -1
    val lx = x - label.totalPaddingLeft + label.scrollX
    val ly = (y - label.totalPaddingTop + label.scrollY).toInt()
    if (ly < 0 || ly >= layout.height) return -1
    val line = layout.getLineForVertical(ly)
    if (lx < layout.getLineLeft(line) || lx > layout.getLineRight(line)) return -1
    val lineStart = layout.getLineStart(line)
    val lineEnd = layout.getLineVisibleEnd(line)
    if (lineEnd <= lineStart) return -1
    val text = layout.text

    fun contains(index: Int): Boolean {
      if (index < lineStart || index >= lineEnd) return false
      var start = index
      var end = index + 1
      if (start > lineStart && Character.isLowSurrogate(text[start]) && Character.isHighSurrogate(text[start - 1])) {
        start -= 1
      }
      if (end < lineEnd && Character.isHighSurrogate(text[start]) && Character.isLowSurrogate(text[end])) {
        end += 1
      }
      hitPath.reset()
      layout.getSelectionPath(start, end, hitPath)
      hitPath.computeBounds(hitRect, true)
      return !hitRect.isEmpty && lx >= hitRect.left && lx <= hitRect.right
    }

    // Fast path: probe the anchor from `getOffsetForHorizontal` and its logical/visual neighbors.
    val anchor = layout.getOffsetForHorizontal(line, lx)
    val leftOf = layout.getOffsetToLeftOf(anchor)
    val rightOf = layout.getOffsetToRightOf(anchor)
    val candidates = intArrayOf(anchor, anchor - 1, leftOf, leftOf - 1, rightOf, rightOf - 1)
    for (c in candidates) {
      if (contains(c)) return c
    }

    // Fallback for Arabic ligatures / complex bidi boundaries: scan the touched line for exact or nearest box.
    var bestIndex = -1
    var bestDist = Float.POSITIVE_INFINITY
    var i = lineStart
    while (i < lineEnd) {
      val next =
        if (i + 1 < lineEnd && Character.isHighSurrogate(text[i]) && Character.isLowSurrogate(text[i + 1])) i + 2 else i + 1
      hitPath.reset()
      layout.getSelectionPath(i, next, hitPath)
      hitPath.computeBounds(hitRect, true)
      if (!hitRect.isEmpty) {
        if (lx >= hitRect.left && lx <= hitRect.right) return i
        val dist = if (lx < hitRect.left) hitRect.left - lx else lx - hitRect.right
        if (dist < bestDist) {
          bestDist = dist
          bestIndex = i
        }
      }
      i = next
    }
    return if (bestIndex >= 0) bestIndex else anchor.coerceIn(lineStart, lineEnd - 1)
  }
}
