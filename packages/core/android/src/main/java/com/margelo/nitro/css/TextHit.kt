package com.margelo.nitro.css

import android.view.MotionEvent
import android.view.View
import android.widget.TextView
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
   * label's own layout. Left-to-right text only (right-to-left comes with RTL).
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
    var at = layout.getOffsetForHorizontal(line, lx)
    // `getOffsetForHorizontal` gives the nearest gap between characters: the character is the one left of it when
    // the gap is right of the point.
    if (at > layout.getLineStart(line) && layout.getPrimaryHorizontal(at) > lx) at -= 1
    return at.coerceAtMost(layout.getLineVisibleEnd(line) - 1).coerceAtLeast(layout.getLineStart(line))
  }
}
