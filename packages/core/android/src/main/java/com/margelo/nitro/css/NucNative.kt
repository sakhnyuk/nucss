package com.margelo.nitro.css

import androidx.annotation.Keep
import com.facebook.proguard.annotations.DoNotStrip
import com.nucss.motion.MotionClock
import com.nucss.paint.ByteCursor
import com.nucss.paint.Colors
import com.nucss.paint.CssPaint
import com.nucss.paint.StyleValueReader

/**
 * The engine's C functions Kotlin calls, and the Kotlin functions the engine calls back
 * (`android/jni/NucJni.cpp`, linked into NitroUI's runtime library with the engine). A node is its
 * view's `layoutNodePtr` as a `Long` (the address of the engine's node).
 *
 * Everything runs on the main thread, as NitroUI's layout does.
 */
@DoNotStrip
@Keep
internal object NucNative {
  private var installed = false

  /** Registers the painter, the animator and the min-content hook with the engine, once. */
  fun install() {
    if (installed) return
    installed = true
    NitroCssPaintHost.install()
    installNative()
    MotionBridge.start()
  }

  @JvmStatic private external fun installNative()

  /** `nuc_deliver_held`: the paint held for nodes whose view wasn't found, handed over again, with nothing solved. */
  @JvmStatic private external fun deliverHeld()

  /** The engine holds paint for a node whose view wasn't found. */
  private var holding = false
  private var asked = false
  private val main = android.os.Handler(android.os.Looper.getMainLooper())

  /** No view for a node: the engine keeps its paint until a view may be there ([viewAttached]) or the next solve. */
  private fun held(): Boolean {
    holding = true
    return false
  }

  /**
   * One of the package's views came into a window. A view that wasn't in one when its paint came (a list's cell laid
   * out ahead of a scroll: NitroUI's own views in it are found only in a window) may be found now, and nothing may be
   * solved again: the held paint is asked for once, after the views attached with this one.
   */
  fun viewAttached() {
    if (!holding || asked) return
    asked = true
    main.post {
      asked = false
      holding = false
      deliverHeld()
    }
  }

  /** `nuc_node_set_state`: switches one state bit of a node and lays out again. */
  @JvmStatic external fun setNodeState(node: Long, bit: Int, on: Boolean)

  /** `nuc_set_window`: the window in dp, the user's text scale, the safe area in dp. */
  @JvmStatic
  external fun setWindow(
    width: Float,
    height: Float,
    textScale: Float,
    top: Float,
    right: Float,
    bottom: Float,
    left: Float,
  )

  /** `nuc_motion_tick`: the tick the engine asked for; `now` is the frame's time, seconds on [motionNow]'s clock. */
  @JvmStatic external fun motionTick(now: Double)

  /** The animator's clock as the engine reads it: seconds of `CLOCK_MONOTONIC`. */
  @JvmStatic external fun motionNow(): Double

  /** `nuc_set_reduced_motion`: the `prefers-reduced-motion` media feature. */
  @JvmStatic external fun setReducedMotion(reduce: Boolean)

  /** `nuc_node_set_min_content`: from now on the engine asks [minContent] for this node. */
  @JvmStatic external fun trackMinContent(node: Long)

  /** `nuc_node_set_element` + `nuc_node_states`: sets a node's CSS element kind and returns observed state bits. */
  @JvmStatic external fun initElement(node: Long, element: Int): Int

  /** `nuc_node_set_element(Text)` + `nuc_node_set_min_content`: initializes a text label node in one JNI call. */
  @JvmStatic external fun initText(node: Long)

  /** `nuc_text_set_pieces`: which pieces of a text's string (UTF-16 units) are in which run's node. */
  @JvmStatic external fun setTextPieces(node: Long, starts: IntArray, ends: IntArray, runs: LongArray)

  /** `nuc_text_touch`: a touch on a text with runs, by the character under it (-1: none); `phase` 0 down … 3 cancel. */
  @JvmStatic external fun textTouch(node: Long, offset: Int, phase: Int): Boolean

  /** The engine asks a text's min-content width, in dp. */
  @JvmStatic
  @DoNotStrip
  @Keep
  fun minContent(node: Long): Float {
    val label = NodeViews.textView(node) ?: return 0f
    return TextMinContent.width(label)
  }

  /** The engine hands a node's changed visual properties (paint records). */
  @JvmStatic
  @DoNotStrip
  @Keep
  fun paint(node: Long, records: java.nio.ByteBuffer): Boolean {
    val view = NodeViews.view(node) ?: return held()
    records.order(java.nio.ByteOrder.LITTLE_ENDIAN)
    val painted = Painter.paint(view, records)
    TextHit.sync(view, node)
    return painted
  }

  /**
   * Batched paint and resize delivery (`nuc_set_node_paint_batch`): [batch] holds [itemCount]
   * packed entries `[node:i64 LE][len:i32 LE][payload:len bytes]` within `0..<byteLength`.
   * Entries with `len == 0` are `resized` notifications. Returns `null` when every paint entry
   * found its view, or the 0-based indices of missed paint entries.
   */
  @JvmStatic
  @DoNotStrip
  @Keep
  fun paintBatch(batch: java.nio.ByteBuffer, byteLength: Int, itemCount: Int): IntArray? {
    if (itemCount <= 0 || byteLength <= 0) return null
    batch.order(java.nio.ByteOrder.LITTLE_ENDIAN)
    val cursor = ByteCursor(batch, 0, 0)
    var missed: IntArray? = null
    var missedCount = 0
    NodeViews.beginBatch()
    android.os.Trace.beginSection("nucss paint")
    try {
      var pos = 0
      for (i in 0 until itemCount) {
        if (pos + 12 > byteLength) {
          android.util.Log.e("nucss", "paint batch truncated header at item $i/$itemCount (pos=$pos, byteLength=$byteLength)")
          break
        }
        val node = batch.getLong(pos)
        val len = batch.getInt(pos + 8)
        val payloadOffset = pos + 12
        if (len < 0 || payloadOffset + len > byteLength) {
          android.util.Log.e("nucss", "paint batch invalid length $len at item $i/$itemCount (pos=$pos, byteLength=$byteLength)")
          break
        }
        pos = payloadOffset + len
        try {
          val view = NodeViews.view(node)
          if (len == 0) {
            if (view != null) CssPaint.resized(view)
            continue
          }
          if (view == null) {
            held()
            var arr = missed
            if (arr == null) {
              arr = IntArray(4)
              missed = arr
            } else if (missedCount == arr.size) {
              arr = arr.copyOf(arr.size * 2)
              missed = arr
            }
            arr[missedCount++] = i
            continue
          }
          cursor.reset(batch, payloadOffset, len)
          CssPaint.applyCursor(cursor, view)
          TextHit.sync(view, node)
        } catch (t: Throwable) {
          // Isolate one view's exception so the remaining items in the batch and any collected
          // misses are still processed (matches per-node `paint` semantics).
          android.util.Log.e("nucss", "paint batch item $i failed", t)
        }
      }
    } finally {
      android.os.Trace.endSection()
      NodeViews.endBatch()
    }
    return if (missedCount == 0) null else missed!!.copyOf(missedCount)
  }

  /** A painted view got a new size. */
  @JvmStatic
  @DoNotStrip
  @Keep
  fun resized(node: Long) {
    val view = NodeViews.view(node) ?: return
    Painter.resized(view)
  }

  /** A painted text's view built its text again: the CSS text styles go back over it. */
  @JvmStatic
  @DoNotStrip
  @Keep
  fun textChanged(node: Long) {
    val view = NodeViews.view(node) ?: return
    Painter.textChanged(view)
  }

  /**
   * The engine hands a node's motion records (docs/internals/MOTION.md "Motion records"), immediately before
   * the paint batch they belong to. `false`: no view for the node yet; the engine keeps them.
   */
  @JvmStatic
  @DoNotStrip
  @Keep
  fun motion(node: Long, records: java.nio.ByteBuffer): Boolean {
    val view = NodeViews.view(node) ?: return held()
    records.order(java.nio.ByteOrder.LITTLE_ENDIAN)
    MotionBridge.motion(view, records)
    return true
  }

  /** The engine wants [motionTick]: mode 0 no longer, 1 every display frame, 2 once in `delay` seconds. */
  @JvmStatic
  @DoNotStrip
  @Keep
  fun schedule(mode: Int, delay: Double) = MotionClock.engineSchedule(mode, delay)

  /** `nuc_values_changed`: what a role resolves to may differ now (a configuration change). */
  @JvmStatic external fun valuesChanged()

  /**
   * `nuc_fonts_changed`: a face of `@font-face` was registered after texts were styled (a hot update), or its file
   * replaced; the painted texts get their styles again and are measured again.
   */
  @JvmStatic external fun fontsChanged()

  /**
   * The engine asks a color value (a role, an expression of one) resolved in the scheme [dark], for the values JS
   * reads: `0xRRGGBBAA`, 0 for none.
   */
  @JvmStatic
  @DoNotStrip
  @Keep
  fun resolveColor(value: java.nio.ByteBuffer, dark: Boolean): Int {
    // Before any view was painted, NitroUI's application context (the colors are the application's either way).
    val context = Colors.appContext ?: com.margelo.nitro.renderer.AndroidHost.context.applicationContext
    value.order(java.nio.ByteOrder.LITTLE_ENDIAN)
    val v = StyleValueReader.styleValue(ByteCursor(value))
    val argb = Colors.color(v, Colors.traits(context, dark)) ?: return 0
    return (argb shl 8) or (argb ushr 24)
  }

  /**
   * The engine asks that `:active` / `:hover` observers be attached to a node's view (e.g. after a hot CSS update).
   * Returns `false` when the view is not registered yet, holding the node until [viewAttached] or the next solve.
   */
  @JvmStatic
  @DoNotStrip
  @Keep
  fun trackStates(node: Long, @Suppress("UNUSED_PARAMETER") states: Int): Boolean {
    val view = NodeViews.view(node) ?: return held()
    StateObservers.track(view, node)
    return true
  }
}
