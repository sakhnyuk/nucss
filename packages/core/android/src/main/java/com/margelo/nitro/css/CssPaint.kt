package com.margelo.nitro.css

import android.graphics.Color
import android.os.Build
import android.util.Log
import android.view.View
import android.widget.TextView
import com.margelo.nitro.css.motion.MotionRecord
import com.margelo.nitro.css.motion.MotionSchedule
import com.margelo.nitro.css.motion.ViewMotion
import com.margelo.nitro.css.motion.Wake
import com.margelo.nitro.css.motion.readMotion
import com.margelo.nitro.css.paint.CssDirection
import com.margelo.nitro.css.paint.PaintReport
import com.margelo.nitro.css.paint.SID
import com.margelo.nitro.css.view.CssHitTarget
import com.margelo.nitro.css.paint.StyleRecord
import com.margelo.nitro.css.paint.StyleValue
import com.margelo.nitro.css.paint.readRecords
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
internal object CssPaint {
  private val paints = WeakHashMap<View, ViewPaint>()

  init {
    PaintReport.sink = ::report
  }

  /** Applies a batch of records to a view. */
  fun apply(records: ByteBuffer, view: View) {
    val read = readRecords(records)
    read.error?.let { report("a batch stopped at $it after ${read.records.size} records") }
    if (read.records.isEmpty()) return
    val paint = paints.getOrPut(view) { ViewPaint(view) }
    paint.apply(read.records, view)
    // What is in motion shows where it is, over the model the batch just set.
    paint.showMotion(view)
    PaintBridge.sync(view, paint)
  }

  /**
   * Sets or removes (`null`) inline values of a view of ours (`HybridCssView`): its `style` prop's gradient and
   * shadows, drawn by this painter over the view's CSS ([ViewPaint.setInline]).
   */
  fun setInline(view: View, changes: List<Pair<Int, StyleValue?>>) {
    val paint = paints.getOrPut(view) { ViewPaint(view) }
    paint.setInline(changes, view)
    PaintBridge.sync(view, paint)
  }

  /**
   * A view's motion records (docs/internals/MOTION.md "Motion records"), immediately before the paint batch
   * they belong to: its transitions start from what it shows now.
   */
  fun motion(records: ByteBuffer, view: View) {
    val read = readMotion(records)
    read.error?.let { report("motion: $it after ${read.records.size} records") }
    if (read.records.isEmpty()) return
    val paint = paints.getOrPut(view) { ViewPaint(view) }
    paint.motionRecords(read.records, view)
    PaintBridge.sync(view, paint)
  }

  /** The view got a new size: size-dependent paint follows. */
  fun resized(view: View) {
    if (MotionStats.on) MotionStats.resized++
    val paint = paints[view] ?: return
    paint.resized(view)
    paint.showMotion(view)
    PaintBridge.sync(view, paint)
  }

  /** NitroUI set a label's text again: the CSS text styles go back over it. */
  fun textChanged(view: View) {
    val paint = paints[view] ?: return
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
    for ((view, paint) in paints.entries.toList()) {
      paint.traitsChanged(view)
      paint.showMotion(view)
    }
  }

  fun existing(view: View): ViewPaint? = paints[view]

  /** A view's `color-scheme` changed: the painted views of its subtree resolve their colors again. */
  fun schemeChanged(view: View) {
    fun walk(v: View) {
      if (v !== view) paints[v]?.let {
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
internal class ViewPaint(view: View) : ViewMotion.Host, MotionSchedule.Client {
  /** The view, for the clock's frames; not held (the paints are kept by their views). */
  private val owner = WeakReference(view)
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
  private val transform = Transforms.ViewTransform()
  /** The view's place among its siblings (`-nuc-stack`). */
  private val stack = Stacking()
  /** How the view takes presses (`-nuc-hit` bits: 1 not itself, 2 nor its subtree), for `:active` (HitTarget.kt). */
  var hit = 0
    private set
  /** `visibility: hidden` (or `collapse`): the view draws nothing of its own (Visibility.kt). */
  private var hidden = false
  private var concealment: Concealment? = null

  /** `transform-origin` as set, dp from the top left (empty: the centre): for nuc-bench's probe, which reads the matrix from the view. */
  val transformOrigin: List<Float> get() = transform.origin
  /** The transform is the view's animation matrix (a skew or a perspective: not hit-tested by Android). */
  private var platformMatrix: Boolean = false
  /** The transform is the view's translation, rotation and scale (pivot at its top left): Android hit-tests it. */
  private var viewProperties: Boolean = false
  /** `opacity` (`null`: the view's own alpha). */
  private var opacity: Float? = null
  /** `filter` as sent, and its `opacity()`. */
  private var filter: StyleValue = StyleValue.Null
  private var filterOpacity: Float = 1f
  private var platformAlpha: Float? = null
  /** `object-fit` (`CssObjectFit` code), applied through the image view's `resizeMode` prop. */
  var objectFit: Int? = null
    private set
  var objectFitTouched = false
    private set
  /** Whether a scroll view's CSS `direction` is `rtl`. */
  private var scrollRtl = false

  /**
   * The inline values of a view of ours (`HybridCssView`): its `style` prop's gradient and shadows, drawn by this
   * painter as CSS values are. They beat the view's CSS: the engine leaves these properties out of its batches (the
   * view's paint mask), and a batch's record for one that holds an inline value — the `null` of a CSS value going
   * away as the inline one comes — is dropped.
   */
  private val inline = HashMap<Int, StyleValue>()

  /** Sets (a value) or removes (`null`) inline values and draws them; a removed one draws as `null`. */
  fun setInline(changes: List<Pair<Int, StyleValue?>>, view: View) {
    val records = ArrayList<StyleRecord>()
    for ((id, value) in changes) {
      if (value != null) {
        if (inline[id] == value) continue
        inline[id] = value
        records.add(StyleRecord(id, value))
      } else if (inline.remove(id) != null) {
        records.add(StyleRecord(id, StyleValue.Null))
      }
    }
    if (records.isNotEmpty()) applyRecords(records, view)
  }

  fun apply(records: List<StyleRecord>, view: View) {
    applyRecords(if (inline.isEmpty()) records else records.filter { it.id !in inline }, view)
  }

  private fun applyRecords(records: List<StyleRecord>, view: View) {
    var textChanged = false
    var transformChanged = false
    var alphaChanged = false
    var visibilityChanged = false
    var schemeChanged = false
    for (r in records) {
      if (r.id in BoxStyle.styles) {
        val b = box ?: BoxStyle().also { box = it }
        b.apply(r.id, r.value, view)
        // A label's `text-overflow` follows its `overflow`.
        if ((r.id == SID.OVERFLOW || r.id == SID.OVERFLOW_Y) && text != null && view is TextView) textChanged = true
        continue
      }
      if (r.id == SID.DIRECTION) {
        if (view is TextView) {
          val t = text ?: LabelText().also { text = it }
          t.set(r.id, r.value)
          textChanged = true
        } else if (view is android.widget.ScrollView || view is android.widget.HorizontalScrollView) {
          val rtl = (r.value as? StyleValue.Keyword)?.code == CssDirection.RTL.code
          scrollRtl = rtl
          ScrollBox.syncDirection(view, rtl)
        }
        continue
      }
      if (r.id in LabelText.styles) {
        // A text style on anything but a label has nothing to draw (the engine sends the styles a
        // label inherits to the label itself).
        if (view !is TextView) continue
        val t = text ?: LabelText().also { text = it }
        t.set(r.id, r.value)
        textChanged = true
        continue
      }
      when (r.id) {
        SID.OPACITY -> {
          opacity = (r.value as? StyleValue.Number)?.value?.coerceIn(0f, 1f)
          alphaChanged = true
        }
        SID.FILTER -> {
          filter = r.value
          filterOpacity = Effects.filterOpacity(r.value, view)
          alphaChanged = true
        }
        SID.TRANSFORM, SID.TRANSLATE, SID.ROTATE, SID.SCALE, SID.TRANSFORM_ORIGIN, SID.PERSPECTIVE,
        SID.PERSPECTIVE_ORIGIN -> {
          transform.set(r.id, r.value)
          if (r.id == SID.PERSPECTIVE && r.value != StyleValue.Null) {
            CssPaint.report("perspective on a view's children isn't drawn on Android yet")
          }
          transformChanged = true
        }
        SID.OBJECT_FIT -> {
          objectFit = (r.value as? StyleValue.Keyword)?.code
          objectFitTouched = true
        }
        SID.COLOR_SCHEME -> {
          val next = (r.value as? StyleValue.Keyword)?.code
          if (next != scheme) {
            scheme = next
            schemeChanged = true
          }
        }
        SID.MIX_BLEND_MODE ->
          if (r.value != StyleValue.Null) CssPaint.report("mix-blend-mode isn't drawn on Android yet")
        SID.OBJECT_POSITION ->
          if (r.value != StyleValue.Null) CssPaint.report("object-position isn't drawn yet")
        SID.BACKDROP_FILTER ->
          if (r.value != StyleValue.Null) CssPaint.report("backdrop-filter isn't drawn yet")
        SID.TRANSFORM_STYLE, SID.BACKFACE_VISIBILITY ->
          if (r.value != StyleValue.Null) CssPaint.report("transform-style and backface-visibility aren't drawn yet")
        SID.VISIBILITY -> {
          // `collapse` comes as `hidden`; `visible` as `Null`.
          hidden = r.value != StyleValue.Null
          visibilityChanged = true
          alphaChanged = true
        }
        SID.PLACEHOLDER ->
          if (view is android.widget.EditText) (placeholder ?: PlaceholderStyle().also { placeholder = it }).set(r.value, view)
        SID.STACK -> stack.set((r.value as? StyleValue.IntValue)?.value, view)
        SID.HIT -> {
          hit = (r.value as? StyleValue.IntValue)?.value ?: 0
          applyHit(view)
        }
        else -> CssPaint.report("style #${r.id} isn't a painted style")
      }
    }
    if (alphaChanged) {
      applyAlpha(view)
      applyFilterShadow(view)
    }
    // The view and what it holds resolve their role colors in its scheme now (this batch's colors included: they
    // are applied below with the new traits).
    if (schemeChanged) CssPaint.schemeChanged(view)
    if (transformChanged) applyTransform(view)
    box?.finish(view)
    if (shadowState != null) applyFilterShadow(view)
    if (visibilityChanged) Accessibility.setCssHidden(view, hidden)
    if (visibilityChanged || hidden) conceal(view)
    if (textChanged && view is TextView) {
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
    InteractionLock.set(view, InteractionLock.CSS_HIT, hit and CssHitTarget.NOT_SUBTREE != 0)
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
    val t = if (shown.isEmpty()) transform else transform.with(shown)
    if (t.isEmpty) {
      clearMatrix(view)
      clearProperties(view)
      return
    }
    val density = view.resources.displayMetrics.density
    val matrix = t.androidMatrix(view.width / density, view.height / density, density)
    val parts = if (matrix == null) ViewTransformParts.IDENTITY else ViewTransformParts.of(matrix)
    if (parts != null) {
      clearMatrix(view)
      viewProperties = true
      parts.applyTo(view)
      return
    }
    clearProperties(view)
    if (Build.VERSION.SDK_INT < 29) {
      CssPaint.report("transform needs Android 10 (API 29) or later")
      return
    }
    CssPaint.report("a transform with a skew or a perspective is drawn, but a press lands on the box where it is laid out")
    platformMatrix = true
    view.animationMatrix = matrix
  }

  private fun clearMatrix(view: View) {
    if (!platformMatrix) return
    if (Build.VERSION.SDK_INT >= 29) view.animationMatrix = null
    platformMatrix = false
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

  /** Takes the view's motion records, at the clock's time, before the paint batch they belong to. */
  fun motionRecords(records: List<MotionRecord>, view: View) {
    val m = motion ?: ViewMotion(this).also { motion = it }
    m.records(records, MotionClock.now())
    if (!watchesAttach) {
      watchesAttach = true
      // A view that left its window is not sampled; back in it, it goes on where time brought it.
      view.addOnAttachStateChangeListener(
        object : View.OnAttachStateChangeListener {
          override fun onViewAttachedToWindow(v: View) {
            showMotion(v)
            PaintBridge.sync(v, this@ViewPaint)
          }

          override fun onViewDetachedFromWindow(v: View) {}
        },
      )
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

  override val alive: Boolean get() = owner.get()?.isAttachedToWindow == true

  override fun sample(now: Double): Double {
    val view = owner.get() ?: return Wake.NEVER
    val wake = sampleInto(view, now)
    PaintBridge.sync(view, this)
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
    }
    return wake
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
        style in BoxStyle.styles -> boxChanged = true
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
      style in BoxStyle.styles -> box?.model(style) ?: StyleValue.Null
      style in LabelText.styles -> text?.model(style) ?: StyleValue.Null
      else -> transform.value(style)
    }

  override fun base(style: Int): StyleValue = resolved(style, model(style))

  override fun resolved(style: Int, value: StyleValue): StyleValue {
    if (value != StyleValue.Null) return value
    val view = owner.get() ?: return value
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
    val view = owner.get() ?: return null
    return Colors.color(value, Colors.traits(view))
  }

  private fun rgba(argb: Int) = StyleValue.Rgba(Color.red(argb), Color.green(argb), Color.blue(argb), Color.alpha(argb))

  private companion object {
    /** The styles in motion of a view that has none: shared, never written. */
    val NOTHING = HashMap<Int, StyleValue>(0)
  }
}
