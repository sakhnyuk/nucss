package com.nucss.paint
import android.graphics.Color
import android.graphics.Matrix
import android.os.Build
import android.util.Log
import android.view.View
import android.widget.TextView
import com.nucss.motion.MotionClock
import com.nucss.motion.MotionRecord
import com.nucss.motion.MotionSchedule
import com.nucss.motion.MotionStats
import com.nucss.motion.ViewMotion
import com.nucss.motion.Wake
import com.nucss.motion.readMotion
import java.lang.ref.WeakReference
import java.nio.ByteBuffer
import java.util.WeakHashMap

/**
 * The painting of CSS on NitroUI's Android views, the logic of `ios/Paint/CssPaint.swift`: the
 * engine computes each view's visual styles and sends the changes; this applies them to the view.
 *
 * A view nothing styles is never touched: its [ViewPaint] is made by its first record. Each part
 * keeps what the view had before CSS first changed it, and a style back to `null` puts that back.
 * Everything runs on the main thread.
 */
object CssPaint {
  /** Paints for NitroUI's own view classes (our `CssViewGroup` / `CssTextView` keep a direct field). */
  private val otherPaints = WeakHashMap<View, ViewPaint>()
  /** Views whose painted values or active motion depend on theme / configuration traits. */
  private val dynamicPaints = DynamicPaintTracker<View, ViewPaint>()
  /** Reusable single-slot cursor on the main thread (re-entrant calls allocate their own). */
  private var pooledCursor: ByteCursor? = null
  private val emptyBuffer: ByteBuffer = ByteBuffer.allocate(0).order(java.nio.ByteOrder.LITTLE_ENDIAN)

  init {
    PaintReport.sink = ::report
  }

  private fun paintOf(view: View): ViewPaint =
    if (view is CssPaintView) {
      view.viewPaint ?: ViewPaint().also { view.viewPaint = it }
    } else {
      otherPaints.getOrPut(view) { ViewPaint() }
    }

  private fun trackDynamic(view: View, paint: ViewPaint) {
    paint.inDynamic = dynamicPaints.sync(view, paint, paint.needsTraits, paint.inDynamic)
  }

  internal fun untrackDynamicIfIdle(view: View, paint: ViewPaint) {
    paint.inDynamic = dynamicPaints.untrackIfIdle(view, paint.needsTraits, paint.inDynamic)
  }

  /** Applies a batch of records to a view directly from the wire buffer. */
  fun apply(records: ByteBuffer, view: View) {
    if (!records.hasRemaining()) return
    val cursor = pooledCursor?.also { pooledCursor = null } ?: ByteCursor(records)
    cursor.reset(records)
    try {
      applyCursor(cursor, view)
    } finally {
      cursor.reset(emptyBuffer)
      pooledCursor = cursor
    }
  }

  /** Applies records from an already-bound [ByteCursor] to a view without borrowing global cursor state. */
  fun applyCursor(cursor: ByteCursor, view: View) {
    if (cursor.remaining <= 0) return
    var paint = existing(view)
    var appliedCount = 0
    var state = 0
    try {
      while (cursor.remaining > 0) {
        val id = cursor.u16()
        val tag = cursor.u8()
        if (paint != null && paint.isInline(id)) {
          if (tag == 0) {
            val restore = paint.resolveCssNullForInline(id)
            if (restore != null) {
              state = state or paint.applyRecord(id, restore, view)
            }
            appliedCount++
            continue
          }
          // Non-null CSS while inline is active means `!important` CSS won over inline.
          paint.markImportantOverridden(id)
        }
        if (tag <= 4) {
          var floatVal = 0f
          var intVal = 0
          when (tag) {
            0 -> {}
            1 -> floatVal = cursor.f32()
            2 -> intVal = cursor.u32().toInt()
            3 -> intVal = cursor.u16()
            4 -> {
              val r = cursor.u8()
              val g = cursor.u8()
              val b = cursor.u8()
              val a = cursor.u8()
              intVal = (a shl 24) or (r shl 16) or (g shl 8) or b
            }
          }
          val p = paint ?: paintOf(view).also { paint = it }
          state = state or p.applyPrimitiveRecord(id, tag, floatVal, intVal, view)
          appliedCount++
          continue
        }
        val value = StyleValueReader.styleValueWithTag(tag, cursor)
        val p = paint ?: paintOf(view).also { paint = it }
        state = state or p.applyRecord(id, value, view)
        appliedCount++
      }
    } catch (e: ReadError) {
      report("a batch stopped at $e after $appliedCount records")
    }
    val p = paint ?: return
    if (appliedCount == 0) return
    p.finishBatch(state, view)
    // What is in motion shows where it is, over the model the batch just set.
    p.showMotion(view)
    trackDynamic(view, p)
    CssPaintHost.onPaintSynced(view, p)
  }

  /**
   * Sets or removes (`null`) inline values of a view of ours (`HybridCssView` / `CssViewGroup`):
   * drawn by this single painter alongside CSS styles through [InlineCascade].
   */
  fun setInline(view: View, changes: List<Pair<Int, StyleValue?>>) {
    val paint = paintOf(view)
    paint.setInline(changes, view)
    trackDynamic(view, paint)
    CssPaintHost.onPaintSynced(view, paint)
  }

  /**
   * Synchronizes the complete set of active inline visual properties onto [view]: properties absent
   * from [next] that were previously set inline are cleared (unless currently owned by `!important`
   * CSS). No-ops without allocating [ViewPaint] when both current and [next] are empty.
   */
  fun setInlineSnapshot(view: View, next: Map<Int, StyleValue>) {
    val existingPaint = existing(view)
    if (next.isEmpty() && (existingPaint == null || existingPaint.inline.isEmpty())) return
    val paint = existingPaint ?: paintOf(view)
    val current = paint.inline
    val changes = ArrayList<Pair<Int, StyleValue?>>(current.size + next.size)
    for (id in current.keys) {
      if (!next.containsKey(id)) changes.add(id to null)
    }
    for ((id, value) in next) {
      changes.add(id to value)
    }
    paint.setInline(changes, view)
    trackDynamic(view, paint)
    CssPaintHost.onPaintSynced(view, paint)
  }

  /**
   * Re-asserts authoritative host-view properties (`BoxDrawable`/`OutlineDrawable`/`MaskDrawable`
   * wrapping, `alpha`, `transform`, concealment) after a host update without starting transitions.
   */
  fun reconcileHostView(view: View) {
    existing(view)?.reconcileHostView(view)
  }

  /**
   * Fully stops active motion, clears [InlineCascade], resets all painted visual styles back to
   * platform defaults, detaches listeners, and removes [view] from painter registries (used on
   * view unmount, recycle, and `YES -> NO` CSS paint handoff).
   */
  fun reset(view: View) {
    val paint = existing(view) ?: return
    paint.reset(view)
    dynamicPaints.remove(view)
    otherPaints.remove(view)
    if (view is CssPaintView) {
      view.viewPaint = null
    }
    CssPaintHost.onPaintSynced(view, paint)
  }

  /**
   * A view's motion records (docs/internals/MOTION.md "Motion records"), immediately before the paint batch
   * they belong to: its transitions start from what it shows now.
   */
  fun motion(records: ByteBuffer, view: View) {
    val read = readMotion(records)
    read.error?.let { report("motion: $it after ${read.records.size} records") }
    if (read.records.isEmpty()) return
    val paint = paintOf(view)
    paint.motionRecords(read.records, view)
    trackDynamic(view, paint)
    CssPaintHost.onPaintSynced(view, paint)
  }

  /** The view got a new size: size-dependent paint follows. */
  fun resized(view: View) {
    if (MotionStats.on) MotionStats.resized++
    val paint = existing(view) ?: return
    paint.resized(view)
    paint.showMotion(view)
    CssPaintHost.onPaintSynced(view, paint)
  }

  /** NitroUI set a label's text again: the CSS text styles go back over it. */
  fun textChanged(view: View) {
    val paint = existing(view) ?: return
    // A text field's hint set again: its placeholder's font goes back on.
    if (view is android.widget.EditText) paint.placeholder?.apply(view)
    val label = view as? TextView ?: return
    paint.text?.let {
      it.platformChanged(label)
      it.apply(label)
    }
  }

  /** The configuration changed (light / dark): colors are resolved again. */
  fun traitsChanged() {
    Colors.invalidate()
    for ((view, paint) in dynamicPaints.snapshot()) {
      paint.traitsChanged(view)
      paint.showMotion(view)
    }
  }

  fun existing(view: View): ViewPaint? =
    if (view is CssPaintView) view.viewPaint else otherPaints[view]

  /** A view's `color-scheme` changed: the painted views of its subtree resolve their colors again. */
  fun schemeChanged(view: View) {
    fun walk(v: View) {
      if (v !== view) existing(v)?.let {
        it.traitsChanged(v)
        it.showMotion(v)
      }
      if (v is android.view.ViewGroup) for (i in 0 until v.childCount) walk(v.getChildAt(i))
    }
    walk(view)
  }

  private val reported = HashSet<String>()

  /** A problem worth a developer's attention, once per message. */
  fun report(message: String) {
    if (reported.add(message)) Log.w("nucss", "paint: $message")
  }
}

/**
 * The CSS paint of one view: its model (what the paint batches set), and over it what its motion
 * shows now (docs/internals/MOTION.md, "Android"): a style in a running transition or keyframe animation is
 * drawn at the value [ViewMotion] gives for the frame's time, by the same parts that draw the model.
 */
class ViewPaint : ViewMotion.Host, MotionSchedule.Client {
  /** The view, for the clock's frames; created lazily when motion starts. */
  private var owner: WeakReference<View>? = null
  /** Whether this paint is registered in [CssPaint.dynamicPaints]. */
  internal var inDynamic: Boolean = false
  var box: BoxStyle? = null
    private set
  var text: LabelText? = null
    private set
  /**
   * `color-scheme` where it differs from the parent view's (style 79, `CssColorScheme`: light, dark, follow the
   * system); `null`: the parent's. Role colors here and below resolve in it ([Colors.traits]); NitroUI's own widget
   * colors don't follow (no per-view night mode for views already made).
   */
  var scheme: Int? = null
    private set

  /** A text field's `::placeholder` (style 194). */
  var placeholder: PlaceholderStyle? = null
    private set
  private var transform: Transforms.ViewTransform? = null
  /** The view's place among its siblings (`-nuc-stack`). */
  private var stack: Stacking? = null
  /** How the view takes presses (`-nuc-hit` bits: 1 not itself, 2 nor its subtree), for `:active` (HitTarget.kt). */
  var hit = 0
    private set
  /** `visibility: hidden` (or `collapse`): the view draws nothing of its own (Visibility.kt). */
  private var hidden = false
  private var concealment: Concealment? = null

  /** `transform-origin` as set, dp from the top left (empty: the centre): for nuc-bench's probe, which reads the matrix from the view. */
  val transformOrigin: List<Float> get() = transform?.origin ?: emptyList()

  /** Whether this view must be revisited on theme / configuration changes (including active motion). */
  val needsTraits: Boolean
    get() = motion != null || placeholder != null || filter.isTraitDependent || box?.needsTraits == true || text?.needsTraits == true
  /** The transform is the view's animation matrix (a skew or a perspective: not hit-tested by Android). */
  private var platformMatrix: Boolean = false
  /** Lazily allocated reusable Matrix for skew/perspective transforms (avoids per-frame Matrix allocation). */
  private var animMatrix: Matrix? = null
  /** The transform is the view's translation, rotation and scale (pivot at its top left): Android hit-tests it. */
  private var viewProperties: Boolean = false
  /** `opacity` (`null`: the view's own alpha). */
  private var opacity: Float? = null
  /** `filter` as sent, and its `opacity()`. */
  private var filter: StyleValue = StyleValue.Null
  private var filterOpacity: Float = 1f
  private var platformEnabled: Boolean? = null
  private var platformAlpha: Float? = null
  /** `object-fit` (`CssObjectFit` code), applied through the image view's `resizeMode` prop. */
  var objectFit: Int? = null
    private set
  var objectFitTouched = false
    private set
  /** Whether a scroll view's CSS `direction` is `rtl`. */
  private var scrollRtl = false

  /**
   * The inline values of a view (React `style` visual props), drawn by this single painter alongside
   * CSS styles. [InlineCascade] tracks active inline values and `!important` CSS overrides so normal
   * CSS `Null` resets never erase inline visuals while `!important` CSS wins over inline and cleanly
   * restores inline when removed.
   */
  private var inlineCascade: InlineCascade? = null

  /** Read-only view of currently active inline properties. */
  val inline: Map<Int, StyleValue> get() = inlineCascade?.values ?: emptyMap()

  /** Whether [id] currently has an active inline value. */
  fun isInline(id: Int): Boolean = inlineCascade?.contains(id) == true

  /** Marks an inline-backed [id] as currently overridden by a non-null `!important` CSS record. */
  internal fun markImportantOverridden(id: Int) {
    inlineCascade?.onCssNonNull(id)
  }

  /** Resolves a CSS `Null` record for an inline-backed [id] (returns restored inline value or `null` to skip). */
  internal fun resolveCssNullForInline(id: Int): StyleValue? = inlineCascade?.onCssNull(id)

  /** Sets (a value) or removes (`null`) inline values and draws them via [InlineCascade]. */
  fun setInline(changes: List<Pair<Int, StyleValue?>>, view: View) {
    val cascade = inlineCascade ?: if (changes.none { it.second != null }) return else InlineCascade().also { inlineCascade = it }
    val records = cascade.applyInlineChanges(changes)
    if (cascade.isEmpty) inlineCascade = null
    if (records.isEmpty()) return
    var state = 0
    for (i in 0 until records.size) {
      val r = records[i]
      state = state or applyRecord(r.id, r.value, view)
    }
    finishBatch(state, view)
    showMotion(view)
  }

  /** Clears all inline values and `!important` override tracking without emitting draws (used on reset). */
  fun clearInline() {
    inlineCascade?.clear()
    inlineCascade = null
  }

  /** Re-asserts authoritative view drawables, alpha, transform, and concealment after a host update. */
  fun reconcileHostView(view: View) {
    box?.finish(view)
    if (opacity != null || filter != StyleValue.Null || hidden) {
      applyAlpha(view)
    }
    if (shadowState != null) {
      applyFilterShadow(view)
    }
    if (platformMatrix || viewProperties) {
      applyTransform(view)
    }
    if (hidden) {
      conceal(view)
    }
  }

  /** Stops motion, clears inline tracking, detaches listeners, and resets all painted styles to `Null`. */
  fun reset(view: View) {
    motion = null
    shown = NOTHING
    scratch = NOTHING
    MotionClock.wake(this, Wake.NEVER)
    detachAttachListener(view)
    owner = null
    inDynamic = false
    clearInline()

    var state = 0
    for (id in RESET_STYLE_IDS) {
      state = state or applyPrimitiveRecord(id, 0, 0f, 0, view)
    }
    finishBatch(state, view)
    clearMatrix(view)
    clearProperties(view)
    if (view is CssContainerView) {
      view.dropShadowDrawer?.configure(0f, 0f, 0f, 0, false)
      view.childClip = null
    }
  }

  /** Zero-allocation dispatch for primitive wire tags (0 Null, 1 Number, 2 IntValue, 3 Keyword, 4 Rgba). */
  fun applyPrimitiveRecord(id: Int, tag: Int, floatVal: Float, intVal: Int, view: View): Int {
    if (BoxStyle.handles(id)) {
      val b = box ?: BoxStyle().also { box = it }
      if (!b.applyPrimitive(id, tag, floatVal, intVal, view)) {
        b.apply(id, materializePrimitive(tag, floatVal, intVal), view)
      }
      return if ((id == SID.OVERFLOW || id == SID.OVERFLOW_Y) && text != null && view is TextView) FLAG_TEXT else 0
    }
    if (id == SID.DIRECTION) {
      if (view is TextView) {
        val t = text ?: LabelText().also { text = it }
        if (!t.setPrimitive(id, tag, floatVal, intVal)) {
          t.set(id, materializePrimitive(tag, floatVal, intVal))
        }
        return FLAG_TEXT
      } else if (view is android.widget.ScrollView || view is android.widget.HorizontalScrollView) {
        val rtl = tag == 3 && intVal == CssDirection.RTL.code
        scrollRtl = rtl
        ScrollBox.syncDirection(view, rtl)
      }
      return 0
    }
    if (LabelText.handles(id)) {
      if (view !is TextView) return 0
      val t = text ?: LabelText().also { text = it }
      if (!t.setPrimitive(id, tag, floatVal, intVal)) {
        t.set(id, materializePrimitive(tag, floatVal, intVal))
      }
      return FLAG_TEXT
    }
    when (id) {
      SID.OPACITY -> {
        opacity = if (tag == 1) floatVal.coerceIn(0f, 1f) else null
        return FLAG_ALPHA
      }
      SID.FILTER -> if (tag == 0) {
        filter = StyleValue.Null
        filterOpacity = 1f
        return FLAG_ALPHA
      }
      SID.OBJECT_FIT -> {
        objectFit = if (tag == 3) intVal else null
        objectFitTouched = true
        return 0
      }
      SID.COLOR_SCHEME -> {
        val next = if (tag == 3) intVal else null
        if (next != scheme) {
          if (scheme == null && next != null) Colors.colorSchemeOverrides++
          else if (scheme != null && next == null) Colors.colorSchemeOverrides = maxOf(0, Colors.colorSchemeOverrides - 1)
          scheme = next
          return FLAG_SCHEME
        }
        return 0
      }
      SID.VISIBILITY -> {
        hidden = tag != 0
        return FLAG_VISIBILITY or FLAG_ALPHA
      }
      SID.STACK -> {
        (stack ?: Stacking().also { stack = it }).set(if (tag == 2) intVal else null, view)
        return 0
      }
      SID.HIT -> {
        hit = if (tag == 2) intVal else 0
        applyHit(view)
        return 0
      }
    }
    return applyRecord(id, materializePrimitive(tag, floatVal, intVal), view)
  }

  private fun materializePrimitive(tag: Int, floatVal: Float, intVal: Int): StyleValue =
    when (tag) {
      0 -> StyleValue.Null
      1 -> StyleValue.Number(floatVal)
      2 -> StyleValue.IntValue(intVal)
      3 -> StyleValue.Keyword(intVal)
      4 -> StyleValue.Rgba((intVal shr 16) and 0xFF, (intVal shr 8) and 0xFF, intVal and 0xFF, (intVal ushr 24) and 0xFF)
      else -> StyleValue.Null
    }

  /** Applies one decoded style record and returns a bitmask of changed subsystems for [finishBatch]. */
  fun applyRecord(id: Int, value: StyleValue, view: View): Int {
    if (BoxStyle.handles(id)) {
      val b = box ?: BoxStyle().also { box = it }
      b.apply(id, value, view)
      // A label's `text-overflow` follows its `overflow`.
      return if ((id == SID.OVERFLOW || id == SID.OVERFLOW_Y) && text != null && view is TextView) FLAG_TEXT else 0
    }
    if (id == SID.DIRECTION) {
      if (view is TextView) {
        val t = text ?: LabelText().also { text = it }
        t.set(id, value)
        return FLAG_TEXT
      } else if (view is android.widget.ScrollView || view is android.widget.HorizontalScrollView) {
        val rtl = (value as? StyleValue.Keyword)?.code == CssDirection.RTL.code
        scrollRtl = rtl
        ScrollBox.syncDirection(view, rtl)
      }
      return 0
    }
    if (LabelText.handles(id)) {
      // A text style on anything but a label has nothing to draw (the engine sends the styles a
      // label inherits to the label itself).
      if (view !is TextView) return 0
      val t = text ?: LabelText().also { text = it }
      t.set(id, value)
      return FLAG_TEXT
    }
    when (id) {
      SID.OPACITY -> {
        opacity = (value as? StyleValue.Number)?.value?.coerceIn(0f, 1f)
        return FLAG_ALPHA
      }
      SID.FILTER -> {
        filter = value
        filterOpacity = Effects.filterOpacity(value, view)
        return FLAG_ALPHA
      }
      SID.TRANSFORM, SID.TRANSLATE, SID.ROTATE, SID.SCALE, SID.TRANSFORM_ORIGIN, SID.PERSPECTIVE,
      SID.PERSPECTIVE_ORIGIN -> {
        (transform ?: Transforms.ViewTransform().also { transform = it }).set(id, value)
        if (id == SID.PERSPECTIVE && value != StyleValue.Null) {
          CssPaint.report("perspective on a view's children isn't drawn on Android yet")
        }
        return FLAG_TRANSFORM
      }
      SID.OBJECT_FIT -> {
        objectFit = (value as? StyleValue.Keyword)?.code
        objectFitTouched = true
      }
      SID.COLOR_SCHEME -> {
        val next = (value as? StyleValue.Keyword)?.code
        if (next != scheme) {
          if (scheme == null && next != null) Colors.colorSchemeOverrides++
          else if (scheme != null && next == null) Colors.colorSchemeOverrides = maxOf(0, Colors.colorSchemeOverrides - 1)
          scheme = next
          return FLAG_SCHEME
        }
      }
      SID.MIX_BLEND_MODE -> {
        val host = CssPaintHost.adapter as? MixBlendModeHost
        val handled = dispatchMixBlendMode(value) { code -> host?.setPaintMixBlendMode(view, code) == true }
        if (!handled) CssPaint.report("mix-blend-mode isn't drawn on Android yet")
      }
      SID.OBJECT_POSITION ->
        if (value != StyleValue.Null) CssPaint.report("object-position isn't drawn yet")
      SID.BACKDROP_FILTER ->
        if (value != StyleValue.Null) CssPaint.report("backdrop-filter isn't drawn yet")
      SID.TRANSFORM_STYLE, SID.BACKFACE_VISIBILITY ->
        if (value != StyleValue.Null) CssPaint.report("transform-style and backface-visibility aren't drawn yet")
      SID.VISIBILITY -> {
        // `collapse` comes as `hidden`; `visible` as `Null`.
        hidden = value != StyleValue.Null
        return FLAG_VISIBILITY or FLAG_ALPHA
      }
      SID.PLACEHOLDER ->
        if (view is android.widget.EditText) (placeholder ?: PlaceholderStyle().also { placeholder = it }).set(value, view)
      SID.STACK -> (stack ?: Stacking().also { stack = it }).set((value as? StyleValue.IntValue)?.value, view)
      SID.HIT -> {
        hit = (value as? StyleValue.IntValue)?.value ?: 0
        applyHit(view)
      }
      else -> CssPaint.report("style #$id isn't a painted style")
    }
    return 0
  }

  /** Flushes deferred per-batch work after all records of a batch have been applied. */
  fun finishBatch(state: Int, view: View) {
    if ((state and FLAG_ALPHA) != 0) {
      applyAlpha(view)
      applyFilterShadow(view)
    }
    // The view and what it holds resolve their role colors in its scheme now (this batch's colors included: they
    // are applied below with the new traits).
    if ((state and FLAG_SCHEME) != 0) CssPaint.schemeChanged(view)
    if ((state and FLAG_TRANSFORM) != 0) applyTransform(view)
    box?.finish(view)
    if (shadowState != null) applyFilterShadow(view)
    if ((state and FLAG_VISIBILITY) != 0) CssPaintHost.onCssHiddenChanged(view, hidden)
    if ((state and FLAG_VISIBILITY) != 0 || hidden) conceal(view)
    if ((state and FLAG_TEXT) != 0 && view is TextView) {
      text?.let {
        it.clipsInline = box?.clipsX ?: false
        it.apply(view)
      }
    }
  }

  /**
   * `-nuc-hit` on the view: nucss's own view classes take the mode (`CssHitTarget`); another view (NitroUI's
   * label, image, text field, scroll view) can only be switched off whole, with its own `isEnabled` (what NitroUI's
   * `isUserInteractionEnabled` sets), coordinated via [InteractionLock] with `inert` and `TextInput` `disabled`.
   * A view of another class whose children are targets while it is none (bit 1 alone) stays a target: a limit,
   * docs/STACKING.md.
   */
  private fun applyHit(view: View) {
    if (view is CssHitTarget) {
      view.cssHitMode = hit
      return
    }
    val blocked = hit and CssHitTarget.NOT_SUBTREE != 0
    if (CssPaintHost.onHitBlockChanged(view, blocked)) return
    if (blocked) {
      if (platformEnabled == null) platformEnabled = view.isEnabled
      view.isEnabled = false
    } else {
      platformEnabled?.let { saved ->
        platformEnabled = null
        view.isEnabled = saved
      }
    }
  }

  /** A hidden container draws nothing of its own, its children what they say; a hidden leaf is transparent (`applyAlpha`). */
  private fun conceal(view: View) {
    if (Concealment.isLeaf(view)) return
    if (hidden) {
      (concealment ?: Concealment().also { concealment = it }).conceal(view)
    } else {
      concealment?.reveal(view)
      concealment = null
    }
  }

  fun resized(view: View) {
    box?.boundsChanged(view)
    if (scrollRtl) ScrollBox.resized(view)
    (view as? TextView)?.let { text?.resized(it) }
    if (hidden) conceal(view)
    if (platformMatrix || viewProperties) applyTransform(view)
  }

  fun traitsChanged(view: View) {
    applyFilterShadow(view)
    box?.resolveColors(view)
    val label = view as? TextView
    if (label != null) text?.apply(label)
    if (view is android.widget.EditText) placeholder?.apply(view)
  }

  /** `opacity` times `filter: opacity()`, each where its motion has it; none set: the view's own alpha. */
  private fun applyAlpha(view: View) {
    val shownOpacity = (shown[SID.OPACITY] as? StyleValue.Number)?.value?.coerceIn(0f, 1f)
    // A hidden leaf: nothing of it shows.
    val visible = if (hidden && Concealment.isLeaf(view)) 0f else 1f
    val shownFilter = shown[SID.FILTER]?.let { Effects.filterOpacity(it, view) }?.times(visible)
    val filterOpacity = filterOpacity * visible
    if (opacity == null && filterOpacity == 1f && shownOpacity == null && shownFilter == null) {
      platformAlpha?.let {
        view.alpha = it
        platformAlpha = null
      }
      return
    }
    if (platformAlpha == null) platformAlpha = view.alpha
    val alpha = (shownOpacity ?: opacity ?: platformAlpha ?: 1f) * (shownFilter ?: filterOpacity)
    if (view.alpha != alpha) view.alpha = alpha
  }

  private var shadowState: Effects.ShadowState? = null

  /** The `drop-shadow()` of `filter`, where its motion has it. */
  private fun applyFilterShadow(view: View) {
    val shadow = Effects.dropShadow(shown[SID.FILTER] ?: filter)
    if (shadow == null && shadowState == null) return
    val state = shadowState ?: Effects.ShadowState().also { shadowState = it }
    val color = shadow?.let { Colors.color(it.color, Colors.traits(view)) } ?: 0
    Effects.applyShadow(view, state, shadow, color, box)
  }

  /**
   * The transform styles on the view. A matrix without skew or perspective (translate, rotate, scale, a flip: what UI
   * transforms are) is the view's own translation, rotation and scale about its top left, which Android's touch
   * dispatch and accessibility follow, so a press lands where the box is drawn (CSS Transforms 1 §6). Any other matrix
   * is the view's animation matrix, drawn exactly and hit-tested at the layout box (reported). None set: the view's
   * own properties as NitroUI's `translation`, `scale` and `rotation` left them, which CSS shares on both platforms.
   */
  private fun applyTransform(view: View) {
    val base = transform ?: Transforms.ViewTransform().also { transform = it }
    val hasShown = shown.isNotEmpty()
    val empty = if (!hasShown) {
      base.isEmpty
    } else {
      val tr = shown[SID.TRANSLATE] ?: base.translate
      val ro = shown[SID.ROTATE] ?: base.rotate
      val sc = shown[SID.SCALE] ?: base.scale
      val tf = shown[SID.TRANSFORM] ?: base.transform
      val orig = TransformMath.effectiveOrigin(base.origin, shown)
      tr == StyleValue.Null && ro == StyleValue.Null && sc == StyleValue.Null && tf == StyleValue.Null && orig.isEmpty()
    }
    if (empty) {
      clearMatrix(view)
      clearProperties(view)
      return
    }
    val density = view.resources.displayMetrics.density
    val scratch = Transforms.uiScratch
    val nonIdentity = Transforms.composeIntoScratch(base, shown, view.width / density, view.height / density, density)
    if (!nonIdentity) {
      clearMatrix(view)
      viewProperties = true
      ViewTransformParts.IDENTITY.applyTo(view)
      return
    }
    if (TransformMath.decompose2D(scratch.mat9, scratch.parts)) {
      clearMatrix(view)
      viewProperties = true
      ViewTransformParts.applyPartsTo(view, scratch.parts)
      return
    }
    clearProperties(view)
    if (Build.VERSION.SDK_INT < 29) {
      CssPaint.report("transform needs Android 10 (API 29) or later")
      return
    }
    CssPaint.report("a transform with a skew or a perspective is drawn, but a press lands on the box where it is laid out")
    platformMatrix = true
    val m = animMatrix ?: Matrix().also { animMatrix = it }
    m.setValues(scratch.mat9)
    view.animationMatrix = m
  }

  private fun clearMatrix(view: View) {
    if (!platformMatrix) return
    if (Build.VERSION.SDK_INT >= 29) view.animationMatrix = null
    platformMatrix = false
    animMatrix = null
  }

  private fun clearProperties(view: View) {
    if (!viewProperties) return
    ViewTransformParts.IDENTITY.applyTo(view)
    if (Build.VERSION.SDK_INT >= 28) view.resetPivot()
    viewProperties = false
  }

  // MARK: Motion

  private var motion: ViewMotion? = null
  /**
   * What the styles in motion show now; a style not in it shows its model value. A view without
   * motion has no map of its own (the paint of a thousand views must not pay for motion none has).
   */
  private var shown: HashMap<Int, StyleValue> = NOTHING
  private var scratch: HashMap<Int, StyleValue> = NOTHING
  private var watchesAttach = false
  private var attachListener: View.OnAttachStateChangeListener? = null

  /** Takes the view's motion records, at the clock's time, before the paint batch they belong to. */
  fun motionRecords(records: List<MotionRecord>, view: View) {
    if (owner?.get() !== view) owner = WeakReference(view)
    val m = motion ?: ViewMotion(this).also { motion = it }
    m.records(records, MotionClock.now())
    if (!watchesAttach) {
      watchesAttach = true
      // A view that left its window is not sampled; back in it, it goes on where time brought it.
      val listener =
        object : View.OnAttachStateChangeListener {
          override fun onViewAttachedToWindow(v: View) {
            showMotion(v)
            CssPaintHost.onPaintSynced(v, this@ViewPaint)
          }

          override fun onViewDetachedFromWindow(v: View) {}
        }
      attachListener = listener
      view.addOnAttachStateChangeListener(listener)
    }
    // Records may come with no paint batch after them (a list of animations alone).
    showMotion(view)
  }

  /** Shows what the view's motion shows now, and tells the clock when it changes next. */
  fun showMotion(view: View) {
    if (motion == null) return
    MotionClock.wake(this, sampleInto(view, MotionClock.now()))
  }

  // MotionSchedule.Client: a frame of the clock.

  override val alive: Boolean get() = owner?.get()?.isAttachedToWindow == true

  override fun sample(now: Double): Double {
    val view = owner?.get() ?: return Wake.NEVER
    val wake = sampleInto(view, now)
    CssPaintHost.onPaintSynced(view, this)
    return wake
  }

  private fun sampleInto(view: View, now: Double): Double {
    val m = motion ?: return Wake.NEVER
    if (scratch === NOTHING) scratch = HashMap()
    val wake = m.sample(now, scratch)
    show(view, scratch)
    if (m.isEmpty) {
      motion = null
      if (shown.isEmpty()) shown = NOTHING
      detachAttachListener(view)
      CssPaint.untrackDynamicIfIdle(view, this)
    }
    return wake
  }

  private fun detachAttachListener(view: View) {
    if (!watchesAttach) return
    attachListener?.let { view.removeOnAttachStateChangeListener(it) }
    attachListener = null
    watchesAttach = false
  }

  /** Draws the styles in motion at `values`; what is no longer in it goes back to its model value. */
  private fun show(view: View, values: HashMap<Int, StyleValue>) {
    if (values.isEmpty() && shown.isEmpty()) return
    var boxChanged = false
    var alphaChanged = false
    var transformChanged = false
    var colorChanged = false
    var decorationChanged = false
    fun changed(style: Int) {
      when {
        BoxStyle.handles(style) -> boxChanged = true
        style == SID.OPACITY || style == SID.FILTER -> alphaChanged = true
        style == SID.COLOR -> colorChanged = true
        style == SID.TEXT_DECORATION_COLOR -> decorationChanged = true
        style == SID.TRANSFORM || style == SID.TRANSLATE || style == SID.ROTATE || style == SID.SCALE ||
          style == SID.TRANSFORM_ORIGIN || style == SID.PERSPECTIVE || style == SID.PERSPECTIVE_ORIGIN -> transformChanged = true
        // A style this painter doesn't draw (docs/internals/ANDROID.md): nothing to show.
        else -> {}
      }
    }
    for ((style, value) in values) if (shown[style] != value) changed(style)
    for (style in shown.keys) if (!values.containsKey(style)) changed(style)
    // The map just filled becomes what is shown; the other is filled at the next sample.
    val previous = shown
    shown = values
    scratch = previous
    if (alphaChanged) {
      applyAlpha(view)
      applyFilterShadow(view)
    }
    if (transformChanged) applyTransform(view)
    if (boxChanged) {
      val b = box ?: BoxStyle().also { box = it }
      b.show(shown, view)
    }
    if (colorChanged && view is TextView) {
      val t = text ?: LabelText().also { text = it }
      t.showColor(shown[SID.COLOR], view)
    }
    if (decorationChanged && view is TextView) text?.showDecorationColor(shown[SID.TEXT_DECORATION_COLOR], view)
  }

  // ViewMotion.Host: the model values, as they take part in mixing.

  private fun model(style: Int): StyleValue =
    when {
      style == SID.OPACITY -> opacity?.let { StyleValue.Number(it) } ?: StyleValue.Null
      style == SID.FILTER -> filter
      BoxStyle.handles(style) -> box?.model(style) ?: StyleValue.Null
      LabelText.handles(style) -> text?.model(style) ?: StyleValue.Null
      else -> transform?.value(style) ?: StyleValue.Null
    }

  override fun base(style: Int): StyleValue = resolved(style, model(style))

  override fun resolved(style: Int, value: StyleValue): StyleValue {
    if (value != StyleValue.Null) return value
    val view = owner?.get() ?: return value
    return when {
      // Not set is the view's own alpha: what it had before CSS first changed it.
      style == SID.OPACITY -> StyleValue.Number(platformAlpha ?: view.alpha)
      style == SID.TRANSFORM || style == SID.TRANSLATE || style == SID.ROTATE || style == SID.SCALE ->
        StyleValue.Transform3(emptyList())
      // An origin that is not set is the center.
      style == SID.TRANSFORM_ORIGIN || style == SID.PERSPECTIVE_ORIGIN -> {
        val d = view.resources.displayMetrics.density
        StyleValue.Numbers(listOf(view.width / d / 2, view.height / d / 2, 0f))
      }
      style == SID.BACKGROUND_COLOR -> StyleValue.Rgba(0, 0, 0, 0)
      style == SID.OUTLINE_COLOR || style in SID.BORDER_COLOR -> rgba(BoxStyle.fallbackColor(style, box, view))
      style == SID.COLOR -> rgba(text?.platformColor(view as? TextView) ?: (view as? TextView)?.currentTextColor ?: Color.BLACK)
      // `currentcolor`: the text's.
      style == SID.TEXT_DECORATION_COLOR -> base(SID.COLOR)
      style in SID.BORDER_RADIUS || style == SID.OUTLINE_WIDTH || style == SID.OUTLINE_OFFSET -> StyleValue.Number(0f)
      style == SID.BOX_SHADOW -> StyleValue.Shadows(emptyList())
      style == SID.FILTER -> StyleValue.Filters(emptyList())
      else -> value
    }
  }

  override fun argb(value: StyleValue): Int? {
    val view = owner?.get() ?: return null
    return Colors.color(value, Colors.traits(view))
  }

  private fun rgba(argb: Int) = StyleValue.Rgba(Color.red(argb), Color.green(argb), Color.blue(argb), Color.alpha(argb))

  private companion object {
    /** The styles in motion of a view that has none: shared, never written. */
    val NOTHING = HashMap<Int, StyleValue>(0)

    const val FLAG_TEXT = 1
    const val FLAG_TRANSFORM = 2
    const val FLAG_ALPHA = 4
    const val FLAG_VISIBILITY = 8
    const val FLAG_SCHEME = 16

    /** All visual/box/effect/transform/visibility/hit/stack/scheme style IDs reset on view recycle/handoff. */
    val RESET_STYLE_IDS: IntArray = intArrayOf(
      SID.BACKGROUND_COLOR,
      SID.OVERFLOW,
      SID.OVERFLOW_Y,
      SID.CORNER_SHAPE,
      SID.BOX_SHADOW,
      SID.BACKGROUND_IMAGE,
      SID.OUTLINE_WIDTH,
      SID.OUTLINE_STYLE,
      SID.OUTLINE_COLOR,
      SID.OUTLINE_OFFSET,
      SID.CLIP_PATH,
      SID.MASK_IMAGE,
      SID.OPACITY,
      SID.FILTER,
      SID.BACKDROP_FILTER,
      SID.MIX_BLEND_MODE,
      SID.COLOR_SCHEME,
      SID.TRANSFORM,
      SID.TRANSLATE,
      SID.ROTATE,
      SID.SCALE,
      SID.TRANSFORM_ORIGIN,
      SID.PERSPECTIVE,
      SID.PERSPECTIVE_ORIGIN,
      SID.BACKFACE_VISIBILITY,
      SID.TRANSFORM_STYLE,
      SID.VISIBILITY,
      SID.HIT,
      SID.STACK,
      SID.DIRECTION,
      SID.OBJECT_FIT,
      SID.OBJECT_POSITION,
      41, 42, 43, 44, // BORDER_WIDTH
      45, 46, 47, 48, // BORDER_COLOR
      49, 50, 51, 52, // BORDER_RADIUS
      89, 90, 91, 92, // BORDER_STYLE
    )
  }
}
