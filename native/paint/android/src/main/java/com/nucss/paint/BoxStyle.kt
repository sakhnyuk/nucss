// Box styles on Android: `background-color`, `background-image`, the per-side border longhands, the
// per-corner radii, `corner-shape`, `box-shadow`, `outline-*`, `overflow` / `overflow-y`, `mask-image`;
// `clip-path` is reported, not drawn. The logic of ios/Paint/BoxStyle.swift: the styles are
// kept as they come and the box is drawn once per batch (`finish`), after all its longhands arrived,
// and again on a new size or scheme.
//
// Drawing (docs/internals/ANDROID.md "The painter"): a `BoxDrawable` becomes the view's background, wrapping
// the view's own, and draws the outer shadows, that own background, the background color and
// layers, the border and the inset shadows; an `OutlineDrawable` becomes its foreground, a `MaskDrawable` over it
// (MaskDrawable.kt: the view gets a hardware layer while it is masked). NitroUI
// re-applies two things from its own props, so they go to those props (PaintBridge.kt):
// - `cornerRadius` (dp): a uniform circular radius, so NitroUI rounds its own background and clips
//   the children to it; 0 for radii back to zero or radii NitroUI can't draw (they differ, are
//   elliptical, or round only some corners: the box drawable draws them and clips the view's own
//   background to them); `null` while CSS never set a radius.
// - `clipsContent` (`clipsToBounds`) from `overflow` / `overflow-y`; `null` until one came.
//
// Native default: nothing is created until a box style draws something; each drawable wraps what
// the view had and gives it back when it is no longer needed, and when every box style is `null`
// again the view has its own background, foreground, corner radius and clipping back. If NitroUI
// set a new background meanwhile (it does when its gradient prop comes or goes) the new one is
// wrapped at the next `finish` or `boundsChanged`.
//
// Changes from the Swift:
// - No `CALayer`-drawable fast path: every painted box is the drawable (Android's background is one
//   drawable either way); the view's own corner radius and clipping are NitroUI's props.
// - Colors are resolved to ints for the view's scheme here and again in `resolveColors`.
// - `overflow` on our `View` (`CssViewGroup`) clips its children to the padding box with the inner radii, any radii
//   (`childClip`), as CSS does: a child's background stays off the border at the corners. SHORTCUT on NitroUI's own
//   views (not ours): NitroUI clips the children to one circular radius at the outer edge; with radii that differ or
//   are elliptical, to the rectangle (reported).
// - SHORTCUT, as on iOS: one clipping axis clips both (NitroUI has one `clipsToBounds`).
// - SHORTCUT: `overflow` with a corner radius makes NitroUI clip the whole view to its outline
//   (`clipToOutline`), which cuts the outer shadows and the outline (reported); iOS cuts the outer
//   shadows too.
// - Not drawn (reported once): `clip-path` (clipping a view and its children to a path needs the
//   view's outline, which NitroUI owns, or a view of its own) and `background-clip: text` (as on iOS).
// - Motion: the box's styles in a running transition or keyframe animation are drawn at the values
//   they have now (`show`), by the same drawing as the model's; the Swift animates its layers.
// - Dropped, as in the Swift: `visibility: hidden` of the box's own drawing, `backdrop-filter`.

package com.nucss.paint
import android.graphics.Color
import android.graphics.Path
import android.view.View
import com.nucss.paint.BoxGeometry as Geometry

class BoxStyle {
  companion object {
    val styles: Set<Int> =
      buildSet {
        addAll(
          listOf(
            SID.BACKGROUND_COLOR, SID.OVERFLOW, SID.OVERFLOW_Y, SID.CORNER_SHAPE, SID.BOX_SHADOW,
            SID.BACKGROUND_IMAGE, SID.OUTLINE_WIDTH, SID.OUTLINE_STYLE, SID.OUTLINE_COLOR, SID.OUTLINE_OFFSET,
            SID.CLIP_PATH, SID.MASK_IMAGE,
          ),
        )
        for (r in listOf(SID.BORDER_WIDTH, SID.BORDER_COLOR, SID.BORDER_RADIUS, SID.BORDER_STYLE)) addAll(r)
      }

    private val styleMask = BooleanArray(SID.MAX_SID + 1).apply { for (id in styles) this[id] = true }

    /** O(1) unboxed membership check for box style IDs. */
    fun handles(id: Int): Boolean = id in 0..SID.MAX_SID && styleMask[id]

    /** The color roles used as defaults: `label` (a border's `currentColor` stand-in) and `tint`. */
    private const val ROLE_LABEL = 0
    private const val ROLE_TINT = 6

    private val SOLID_STYLES = intArrayOf(0, 0, 0, 0)
    private val EMPTY_INTS = IntArray(0)
    private var cachedDefaultBorderColor = Color.BLACK
    private var cachedDefaultBorderColors = intArrayOf(Color.BLACK, Color.BLACK, Color.BLACK, Color.BLACK)

    private fun defaultBorderColors(color: Int): IntArray {
      if (color == cachedDefaultBorderColor) return cachedDefaultBorderColors
      cachedDefaultBorderColor = color
      val arr = intArrayOf(color, color, color, color)
      cachedDefaultBorderColors = arr
      return arr
    }

    private fun argbToRgba(argb: Int): StyleValue.Rgba =
      StyleValue.Rgba((argb shr 16) and 0xFF, (argb shr 8) and 0xFF, argb and 0xFF, (argb ushr 24) and 0xFF)

    /** A used radius: one length, or the horizontal and vertical ones. */
    fun radius(v: StyleValue): CornerRadius =
      when (v) {
        is StyleValue.Number -> CornerRadius(maxOf(v.value, 0f).toDouble())
        is StyleValue.Pair -> CornerRadius(v.first.toDouble(), v.second.toDouble())
        else -> CornerRadius.ZERO
      }

    private fun number(v: StyleValue): Double = if (v is StyleValue.Number) maxOf(v.value, 0f).toDouble() else 0.0

    /**
     * The color a border side or an outline is drawn in when none is set: the label color, or for
     * `outline-style: auto` the tint. What a color in motion starts from or ends at then.
     */
    fun fallbackColor(style: Int, box: BoxStyle?, view: View): Int {
      val auto = style == SID.OUTLINE_COLOR && box?.outlineStyle == CssLineStyle.AUTO.code
      return Colors.role(if (auto) ROLE_TINT else ROLE_LABEL, Colors.traits(view)) ?: Color.BLACK
    }

    /**
     * Whether an axis clips by CSS's computed values: beside `hidden` or `scroll`, a `visible` axis
     * is `auto` and clips too; only `clip` beside `visible` clips one axis.
     */
    private fun clipping(axis: Int, other: Int): Boolean {
      if (axis in 1..3) return true
      return axis == CssOverflow.VISIBLE.code && (other == CssOverflow.HIDDEN.code || other == CssOverflow.SCROLL.code)
    }
  }

  /** The uniform circular corner radius CSS gives the view, in dp, for NitroUI's `cornerRadius` prop; `null`: CSS never set one. */
  var cornerRadius: Float? = null
    private set

  /** Whether CSS clips the view's content (`overflow`), for NitroUI's `clipsToBounds`; `null`: never set. */
  var clipsContent: Boolean? = null
    private set

  private val widths = DoubleArray(4)
  /** The border colors as sent (resolved when drawn); `null` until a border color is set. */
  private var colorValues: Array<StyleValue>? = null
  /** Per corner, the horizontal and vertical radius; `null` until a radius is set. */
  private var radii: Array<CornerRadius>? = null
  private var radiiTouched = false
  /** Static sRGB `background-color` stored as packed ARGB (avoids `StyleValue.Rgba` allocation). */
  private var hasBackgroundArgb = false
  private var backgroundArgb = 0
  /** Non-sRGB / dynamic `background-color` as sent (`Null`: none or stored in [backgroundArgb]). */
  private var backgroundDynamic: StyleValue = StyleValue.Null
  /** `overflow-x` / `overflow-y`: `visible` 0, `hidden` 1, `clip` 2, `scroll` 3. */
  private var overflow = 0
  private var overflowY = 0
  /** NitroUI's `clipsToBounds` before the first `overflow` (`null`: none came yet). */
  private var platformClips: Boolean? = null
  /** `corner-shape: squircle`. */
  private var squircle = false
  /** `box-shadow`, the first on top. */
  private var shadows: List<Shadow> = emptyList()
  /** `border-*-style` per side (`LineStyle` codes; `null`: all solid). */
  private var borderStyles: IntArray? = null
  private var outlineWidth = 0.0
  private var outlineWidthSet = false
  /** `LineStyle`; `none` until a style comes. */
  var outlineStyle = CssLineStyle.NONE.code
    private set
  private var outlineColor: StyleValue = StyleValue.Null
  private var outlineOffset = 0.0
  /** `background-image`. */
  private var layers: List<Layer> = emptyList()
  /** `clip-path` is set (not drawn: reported). */
  private var clipPathSet = false
  /** `mask-image`, the first on top. */
  private var maskLayers: List<Layer> = emptyList()
  private val maskSet: Boolean get() = maskLayers.isNotEmpty()
  /** The view's foreground while a mask is drawn (it wraps the outline, which the mask covers too). */
  private var mask: MaskDrawable? = null
  /** The view's layer type before the mask gave it a hardware layer. */
  private var platformLayerType: Int? = null
  private var dirty = false
  /** The view's background while the box draws (it wraps the view's own). */
  private var box: BoxDrawable? = null
  /** The view's foreground while an outline is drawn. */
  private var outline: OutlineDrawable? = null

  // Motion (docs/internals/MOTION.md, "Android"): the styles of the box in a running transition or keyframe
  // animation are drawn at the values their motion has now, over the model values above. Everything
  // below that draws reads the `shown…` values.

  /** The box's styles in motion and what each shows now; empty: the model is what is drawn. */
  private var motion: Map<Int, StyleValue> = emptyMap()

  private fun hasNonZeroWidth(): Boolean = widths[0] > 0.0 || widths[1] > 0.0 || widths[2] > 0.0 || widths[3] > 0.0

  private fun widthsList(): List<Double> =
    if (!hasNonZeroWidth()) Geometry.ZERO_WIDTHS else listOf(widths[0], widths[1], widths[2], widths[3])

  private fun colorValue(side: Int): StyleValue = colorValues?.get(side) ?: StyleValue.Null

  private fun radiusAt(corner: Int): CornerRadius = radii?.get(corner) ?: CornerRadius.ZERO

  private fun shownRadius(corner: Int): CornerRadius =
    if (motion.isEmpty()) radiusAt(corner) else motion[SID.BORDER_RADIUS.first + corner]?.let(::radius) ?: radiusAt(corner)

  private fun shownRadiiList(): List<CornerRadius> {
    if (!anyRadius) return Geometry.ZERO_RADII
    return listOf(shownRadius(0), shownRadius(1), shownRadius(2), shownRadius(3))
  }

  private val hasBackground: Boolean
    get() = motion[SID.BACKGROUND_COLOR]?.let { it != StyleValue.Null } ?: (hasBackgroundArgb || backgroundDynamic != StyleValue.Null)

  private fun shownBackgroundArgb(traits: Colors.Traits): Int? {
    val m = motion[SID.BACKGROUND_COLOR]
    if (m != null) return Colors.color(m, traits)
    if (hasBackgroundArgb) return backgroundArgb
    return Colors.color(backgroundDynamic, traits)
  }

  private val shownOutlineColor: StyleValue get() = motion[SID.OUTLINE_COLOR] ?: outlineColor
  private val shownOutlineWidth: Double get() = motion[SID.OUTLINE_WIDTH]?.let(::number) ?: outlineWidth
  private val shownOutlineOffset: Double
    get() = (motion[SID.OUTLINE_OFFSET] as? StyleValue.Number)?.value?.toDouble() ?: outlineOffset
  private val shownShadows: List<Shadow>
    get() =
      when (val v = motion[SID.BOX_SHADOW]) {
        null -> shadows
        is StyleValue.Shadows -> v.shadows
        else -> emptyList()
      }

  private fun shownColor(side: Int): StyleValue =
    if (motion.isEmpty()) colorValue(side) else motion[SID.BORDER_COLOR.first + side] ?: colorValue(side)

  /** Whether any active color/border/outline/shadow/layer depends on the current theme traits. */
  val needsTraits: Boolean
    get() {
      if (!hasBackgroundArgb && backgroundDynamic.isTraitDependent) return true
      val cv = colorValues
      for (i in 0 until 4) {
        val c = cv?.get(i) ?: StyleValue.Null
        if (c.isTraitDependent || (widths[i] > 0.0 && c == StyleValue.Null)) return true
      }
      if (hasOutline && (outlineColor == StyleValue.Null || outlineColor.isTraitDependent)) return true
      if (outlineColor.isTraitDependent) return true
      for (i in 0 until shadows.size) if (shadows[i].color.isTraitDependent) return true
      for (i in 0 until layers.size) {
        val stops = layers[i].stops
        for (j in 0 until stops.size) if (stops[j].color.isTraitDependent) return true
      }
      for (i in 0 until maskLayers.size) {
        val stops = maskLayers[i].stops
        for (j in 0 until stops.size) if (stops[j].color.isTraitDependent) return true
      }
      return false
    }

  /** The style as it was set by a paint batch (`Null`: not set), for the motion that starts from or ends at it. */
  fun model(style: Int): StyleValue =
    when (style) {
      SID.BACKGROUND_COLOR -> if (hasBackgroundArgb) argbToRgba(backgroundArgb) else backgroundDynamic
      SID.OUTLINE_COLOR -> outlineColor
      SID.OUTLINE_WIDTH -> if (outlineWidthSet) StyleValue.Number(outlineWidth.toFloat()) else StyleValue.Null
      SID.OUTLINE_OFFSET -> if (outlineOffset != 0.0) StyleValue.Number(outlineOffset.toFloat()) else StyleValue.Null
      SID.BOX_SHADOW -> if (shadows.isEmpty()) StyleValue.Null else StyleValue.Shadows(shadows)
      in SID.BORDER_COLOR -> colorValue(style - SID.BORDER_COLOR.first)
      in SID.BORDER_RADIUS -> {
        val r = radiusAt(style - SID.BORDER_RADIUS.first)
        if (r.x == r.y) StyleValue.Number(r.x.toFloat()) else StyleValue.Pair(r.x.toFloat(), r.y.toFloat())
      }
      in SID.BORDER_WIDTH -> StyleValue.Number(widths[style - SID.BORDER_WIDTH.first].toFloat())
      else -> StyleValue.Null
    }

  /**
   * Draws the box with its styles in motion at `values` (all of the view's styles in motion; the
   * box takes its own). A style no longer in it is drawn at its model value again.
   */
  fun show(values: Map<Int, StyleValue>, view: View) {
    var mine: HashMap<Int, StyleValue>? = null
    for ((style, value) in values) {
      if (!handles(style)) continue
      (mine ?: HashMap<Int, StyleValue>().also { mine = it })[style] = value
      // A radius in motion on a box whose CSS sets none: from now on the corner radius is CSS's.
      if (style in SID.BORDER_RADIUS) radiiTouched = true
    }
    motion = mine ?: emptyMap()
    update(view)
  }

  val clipsX: Boolean get() = clipping(overflow, overflowY)
  private val clipsY: Boolean get() = clipping(overflowY, overflow)

  /** Drawn: a width and a style other than `none` and `hidden`. */
  private val hasOutline: Boolean
    get() = shownOutlineWidth > 0 && outlineStyle != CssLineStyle.NONE.code && outlineStyle != CssLineStyle.HIDDEN.code

  /** No box style is set: the view shows its own. */
  private val isEmpty: Boolean
    get() = motion.isEmpty() && !hasBackgroundArgb && backgroundDynamic == StyleValue.Null && !hasNonZeroWidth() && !anyRadius &&
      shadows.isEmpty() && layers.isEmpty() && !hasOutline && !clipPathSet && !maskSet && overflow == 0 && overflowY == 0

  /** Every rounded corner the same circular radius, all four rounded: what NitroUI's `cornerRadius` draws. */
  private val uniformCircular: Boolean
    get() {
      val r0 = shownRadius(0)
      if (r0.isZero || r0.x != r0.y) return false
      for (i in 1 until 4) {
        val ri = shownRadius(i)
        if (ri.isZero || ri.x != r0.x || ri.y != r0.x) return false
      }
      return true
    }

  private val anyRadius: Boolean
    get() = !shownRadius(0).isZero || !shownRadius(1).isZero || !shownRadius(2).isZero || !shownRadius(3).isZero

  /**
   * Zero-allocation fast path for primitive wire tags (0 Null, 1 Number, 3 Keyword, 4 Rgba).
   * Returns `true` if handled; `false` asks the caller to decode the full [StyleValue] and call [apply].
   */
  fun applyPrimitive(style: Int, tag: Int, floatVal: Float, intVal: Int, view: View): Boolean {
    when (style) {
      SID.BACKGROUND_COLOR -> when (tag) {
        0 -> {
          hasBackgroundArgb = false
          backgroundArgb = 0
          backgroundDynamic = StyleValue.Null
        }
        4 -> {
          hasBackgroundArgb = true
          backgroundArgb = intVal
          backgroundDynamic = StyleValue.Null
        }
        else -> return false
      }
      SID.OVERFLOW, SID.OVERFLOW_Y -> when (tag) {
        0, 3 -> {
          if (platformClips == null) platformClips = CssPaintHost.clipsToBounds(view)
          val k = if (tag == 3) intVal else 0
          if (style == SID.OVERFLOW) overflow = k else overflowY = k
        }
        else -> return false
      }
      SID.CORNER_SHAPE -> when (tag) {
        0 -> squircle = false
        3 -> squircle = intVal == 1
        else -> return false
      }
      SID.OUTLINE_WIDTH -> when (tag) {
        0 -> {
          outlineWidth = 0.0
          outlineWidthSet = false
        }
        1 -> {
          outlineWidth = maxOf(floatVal, 0f).toDouble()
          outlineWidthSet = true
        }
        else -> return false
      }
      SID.OUTLINE_STYLE -> when (tag) {
        0 -> outlineStyle = CssLineStyle.NONE.code
        3 -> outlineStyle = intVal
        else -> return false
      }
      SID.OUTLINE_OFFSET -> when (tag) {
        0 -> outlineOffset = 0.0
        1 -> outlineOffset = floatVal.toDouble()
        else -> return false
      }
      SID.BACKGROUND_IMAGE -> if (tag == 0) layers = emptyList() else return false
      SID.BOX_SHADOW -> if (tag == 0) shadows = emptyList() else return false
      SID.OUTLINE_COLOR -> if (tag == 0) outlineColor = StyleValue.Null else return false
      SID.CLIP_PATH -> if (tag == 0) clipPathSet = false else return false
      SID.MASK_IMAGE -> if (tag == 0) maskLayers = emptyList() else return false
      else -> when (style) {
        in SID.BORDER_WIDTH -> when (tag) {
          0 -> widths[style - SID.BORDER_WIDTH.first] = 0.0
          1 -> widths[style - SID.BORDER_WIDTH.first] = maxOf(floatVal, 0f).toDouble()
          else -> return false
        }
        in SID.BORDER_RADIUS -> when (tag) {
          0 -> {
            radii?.set(style - SID.BORDER_RADIUS.first, CornerRadius.ZERO)
            radiiTouched = true
          }
          1 -> {
            val rv = maxOf(floatVal, 0f).toDouble()
            val r = if (rv == 0.0) CornerRadius.ZERO else CornerRadius(rv)
            val arr = radii ?: if (r.isZero) null else Array(4) { CornerRadius.ZERO }.also { radii = it }
            if (arr != null) arr[style - SID.BORDER_RADIUS.first] = r
            radiiTouched = true
          }
          else -> return false
        }
        in SID.BORDER_STYLE -> when (tag) {
          0, 3 -> {
            val code = if (tag == 3) intVal else CssLineStyle.SOLID.code
            val arr = borderStyles ?: if (code == CssLineStyle.SOLID.code) null else IntArray(4).also { borderStyles = it }
            if (arr != null) arr[style - SID.BORDER_STYLE.first] = code
          }
          else -> return false
        }
        in SID.BORDER_COLOR -> if (tag == 0) colorValues?.set(style - SID.BORDER_COLOR.first, StyleValue.Null) else return false
        else -> return false
      }
    }
    dirty = true
    return true
  }

  fun apply(style: Int, value: StyleValue, view: View) {
    when (style) {
      SID.BACKGROUND_COLOR -> {
        if (value is StyleValue.Rgba) {
          hasBackgroundArgb = true
          backgroundArgb = Color.argb(value.a, value.r, value.g, value.b)
          backgroundDynamic = StyleValue.Null
        } else {
          hasBackgroundArgb = false
          backgroundArgb = 0
          backgroundDynamic = value
        }
      }
      SID.BACKGROUND_IMAGE -> layers = (value as? StyleValue.Layers)?.layers ?: emptyList()
      SID.OUTLINE_WIDTH -> {
        outlineWidth = number(value)
        outlineWidthSet = value is StyleValue.Number
      }
      SID.OUTLINE_STYLE -> outlineStyle = (value as? StyleValue.Keyword)?.code ?: CssLineStyle.NONE.code
      SID.OUTLINE_COLOR -> outlineColor = value
      SID.OUTLINE_OFFSET -> outlineOffset = (value as? StyleValue.Number)?.value?.toDouble() ?: 0.0
      SID.CLIP_PATH -> {
        clipPathSet = (value as? StyleValue.Path)?.path?.commands?.isNotEmpty() == true
        if (clipPathSet) CssPaint.report("clip-path isn't drawn on Android yet")
      }
      SID.MASK_IMAGE -> maskLayers = (value as? StyleValue.Layers)?.layers ?: emptyList()
      SID.OVERFLOW, SID.OVERFLOW_Y -> {
        if (platformClips == null) platformClips = CssPaintHost.clipsToBounds(view)
        val k = (value as? StyleValue.Keyword)?.code ?: 0
        if (style == SID.OVERFLOW) overflow = k else overflowY = k
      }
      SID.BOX_SHADOW -> shadows = (value as? StyleValue.Shadows)?.shadows ?: emptyList()
      SID.CORNER_SHAPE -> squircle = (value as? StyleValue.Keyword)?.code == 1
      else ->
        when (style) {
          in SID.BORDER_STYLE -> {
            val code = (value as? StyleValue.Keyword)?.code ?: CssLineStyle.SOLID.code
            val arr = borderStyles ?: if (code == CssLineStyle.SOLID.code) null else IntArray(4).also { borderStyles = it }
            if (arr != null) arr[style - SID.BORDER_STYLE.first] = code
          }
          in SID.BORDER_WIDTH -> widths[style - SID.BORDER_WIDTH.first] = number(value)
          in SID.BORDER_COLOR -> {
            val arr = colorValues ?: if (value == StyleValue.Null) null else Array<StyleValue>(4) { StyleValue.Null }.also { colorValues = it }
            if (arr != null) arr[style - SID.BORDER_COLOR.first] = value
          }
          in SID.BORDER_RADIUS -> {
            val r = radius(value)
            val arr = radii ?: if (r.isZero) null else Array(4) { CornerRadius.ZERO }.also { radii = it }
            if (arr != null) arr[style - SID.BORDER_RADIUS.first] = r
            radiiTouched = true
          }
          else -> return
        }
    }
    dirty = true
  }

  /**
   * Borders and corners are drawn once per batch, after all their longhands arrived: a half-applied
   * set of sides is not a box CSS would draw.
   */
  fun finish(view: View) {
    if (!dirty) {
      rewrap(view)
      return
    }
    dirty = false
    update(view)
  }

  /** The view's size changed: radii that may not fit follow it (the drawables rebuild for their bounds). */
  fun boundsChanged(view: View) {
    if (box == null && outline == null && cornerRadius == null && clipping == null) return
    if (!isEmpty) cornerRadius = cornerRadiusFor(view)
    updateChildClip(view)
    rewrap(view)
  }

  /** Our container whose children are clipped to the padding box (`CssContainerView.childClip`); `null`: none. */
  private var clipping: CssContainerView? = null
  private var cachedClipPath: Path? = null
  private var clipCache: ChildClipCache? = null

  /**
   * Our `View` clips its children to the padding box with the inner radii (CSS Overflow 3 §3), not to the outer edge
   * as NitroUI's container does: a child's background stays off the border at rounded corners.
   */
  private fun updateChildClip(view: View) {
    val group = view as? CssContainerView
    val clips = clipsContent == true && (hasNonZeroWidth() || anyRadius)
    val w = view.width
    val h = view.height
    if (group == null || !clips || w <= 0 || h <= 0) {
      clipping?.childClip = null
      clipping = null
      cachedClipPath = null
      clipCache?.clear()
      return
    }
    val d = view.resources.displayMetrics.density
    val w0 = widths[0]
    val w1 = widths[1]
    val w2 = widths[2]
    val w3 = widths[3]
    val r0 = shownRadius(0)
    val r1 = shownRadius(1)
    val r2 = shownRadius(2)
    val r3 = shownRadius(3)
    if (clipping === group && group.childClip === cachedClipPath &&
      clipCache?.matches(w, h, d, squircle, w0, w1, w2, w3, r0, r1, r2, r3) == true
    ) {
      return
    }
    val g = Geometry(w / d.toDouble(), h / d.toDouble(), widthsList(), shownRadiiList())
    val path = AndroidPathSink.path(BoxPaths.innerShape(g, squircle), d)
    (clipCache ?: ChildClipCache().also { clipCache = it }).update(w, h, d, squircle, w0, w1, w2, w3, r0, r1, r2, r3)
    cachedClipPath = path
    group.childClip = path
    clipping = group
  }

  /** The scheme changed: every color is resolved again. */
  fun resolveColors(view: View) {
    if (box == null && outline == null && mask == null) return
    update(view)
  }

  /** An image the box's or the mask's layers wait for arrived (CssImages.kt): drawn again. */
  fun imagesArrived(view: View) {
    if (box == null && mask == null) return
    update(view)
  }

  // Drawing

  private fun update(view: View) {
    if (isEmpty) {
      restorePlatform(view)
      return
    }
    cornerRadius = cornerRadiusFor(view)
    clipsContent = clipsFor()
    val traits = Colors.traits(view)
    val density = view.resources.displayMetrics.density
    val clipPlatform = anyRadius && (!uniformCircular || squircle)
    val drawsBox = hasBackground || hasNonZeroWidth() || shownShadows.isNotEmpty() || layers.isNotEmpty() || clipPlatform
    if (drawsBox) installBox(view).spec = boxSpec(traits, density, clipPlatform) else removeBox(view)
    if (hasOutline) installOutline(view).spec = outlineSpec(traits, density) else removeOutline(view)
    if (maskSet) installMask(view).spec = maskSpec(traits, density) else removeMask(view)
    updateChildClip(view)
    if (view is android.widget.ScrollView || view is android.widget.HorizontalScrollView) {
      ScrollBox.sync(view, widthsList())
    }
    reportLimits(view)
  }

  private fun maskSpec(traits: Colors.Traits, density: Float): MaskSpec =
    MaskSpec(
      density = density,
      widths = widthsList(),
      radii = shownRadiiList(),
      continuous = squircle,
      layers = maskLayers,
      layerStops = maskLayers.map { layer -> layer.stops.map { GradientRamp.Stop(it.position.toDouble(), stopColor(it.color, traits)) } },
      imageGenerations = maskLayers.mapNotNull { (it.image as? LayerImage.Image)?.let { img -> CssImages.loadedGeneration(img.index.toInt()) } },
    )

  /** The mask as the view's foreground, over the outline; the view draws into a hardware layer of its own. */
  private fun installMask(view: View): MaskDrawable {
    val current = view.foreground
    mask?.let { if (current === it) return it }
    val d = mask ?: MaskDrawable(null).also { mask = it }
    d.drawable = current
    view.foreground = d
    d.adopt()
    if (platformLayerType == null) {
      platformLayerType = view.layerType
      view.setLayerType(View.LAYER_TYPE_HARDWARE, null)
    }
    return d
  }

  private fun removeMask(view: View) {
    val d = mask ?: return
    mask = null
    val inner = d.drawable
    d.drawable = null
    if (view.foreground === d) view.foreground = inner
    platformLayerType?.let { view.setLayerType(it, null) }
    platformLayerType = null
  }

  /** The radius for NitroUI's `cornerRadius` prop (see the file's comment). */
  private fun cornerRadiusFor(view: View): Float? {
    if (!radiiTouched) return null
    if (!uniformCircular) return 0f
    // Radii that don't fit the box scale down as CSS says (the engine sends used radii; this keeps a
    // stale one from drawing a pill of the wrong size).
    val r0 = shownRadius(0).x
    if (view.width <= 0 || view.height <= 0) return r0.toFloat()
    val d = view.resources.displayMetrics.density.toDouble()
    val sum = r0 + r0
    var f = 1.0
    if (sum > 0.0) {
      val fw = (view.width / d) / sum
      if (fw < f) f = fw
      val fh = (view.height / d) / sum
      if (fh < f) f = fh
    }
    return if (f < 1.0) (r0 * f).toFloat() else r0.toFloat()
  }

  private fun clipsFor(): Boolean? {
    val platform = platformClips ?: return null
    if (overflow == 0 && overflowY == 0) return platform
    return clipsX || clipsY
  }

  private fun reportLimits(view: View) {
    if (clipsContent != true) return
    if (clipsX != clipsY) CssPaint.report("overflow: one clipping axis clips both on Android (NitroUI has one clipsToBounds)")
    // Our `View` clips its children to its own path, whatever the radii.
    if (anyRadius && !uniformCircular && view !is CssContainerView) {
      CssPaint.report("overflow: radii that differ or are elliptical clip the children to the rectangle on Android")
    }
    if (uniformCircular && (shownShadows.any { !it.inset } || hasOutline)) {
      CssPaint.report("overflow with a border radius cuts the view's outer box-shadow and outline on Android (clipToOutline)")
    }
  }

  private fun boxSpec(traits: Colors.Traits, density: Float, clipPlatform: Boolean): BoxSpec {
    val label = Colors.role(ROLE_LABEL, traits) ?: Color.BLACK
    val shadows = shownShadows
    val stylesArr = borderStyles?.copyOf() ?: SOLID_STYLES
    val colorsArr =
      if (colorValues == null && motion.isEmpty()) defaultBorderColors(label)
      else IntArray(4) { Colors.color(shownColor(it), traits) ?: label }
    val shadowColorsArr =
      if (shadows.isEmpty()) EMPTY_INTS
      else IntArray(shadows.size) { Colors.color(shadows[it].color, traits) ?: Color.BLACK }
    val layerStops =
      if (layers.isEmpty()) emptyList()
      else layers.map { layer -> layer.stops.map { GradientRamp.Stop(it.position.toDouble(), stopColor(it.color, traits)) } }
    val imageGens =
      if (layers.isEmpty()) emptyList()
      else layers.mapNotNull { (it.image as? LayerImage.Image)?.let { img -> CssImages.loadedGeneration(img.index.toInt()) } }
    return BoxSpec(
      density = density,
      widths = widthsList(),
      radii = shownRadiiList(),
      continuous = squircle,
      clipPlatform = clipPlatform,
      background = shownBackgroundArgb(traits),
      borderStyles = stylesArr,
      borderColors = colorsArr,
      shadows = shadows,
      shadowColors = shadowColorsArr,
      layers = layers,
      layerStops = layerStops,
      imageGenerations = imageGens,
    )
  }

  /** A stop's color for the gradient math: exact for sRGB and display-p3, else the resolved int. */
  private fun stopColor(v: StyleValue, traits: Colors.Traits): ColorInSpace =
    when (v) {
      is StyleValue.Rgba -> ColorInSpace(ColorSpaceCode.SRGB, ColorMath.srgb8(v.r, v.g, v.b, v.a))
      is StyleValue.P3 -> ColorInSpace(ColorSpaceCode.DISPLAY_P3, ColorMath.p3(v.r.toDouble(), v.g.toDouble(), v.b.toDouble(), v.a.toDouble()))
      else ->
        Colors.color(v, traits)?.let {
          ColorInSpace(ColorSpaceCode.SRGB, ColorMath.srgb8(Color.red(it), Color.green(it), Color.blue(it), Color.alpha(it)))
        } ?: GradientRamp.TRANSPARENT
    }

  private fun outlineSpec(traits: Colors.Traits, density: Float): OutlineSpec {
    // The color sent; for `auto` without one the platform's ring color (the tint), else the label color.
    val fallback = Colors.role(if (outlineStyle == CssLineStyle.AUTO.code) ROLE_TINT else ROLE_LABEL, traits) ?: Color.BLACK
    return OutlineSpec(
      density = density,
      radii = shownRadiiList(),
      continuous = squircle,
      width = shownOutlineWidth,
      offset = shownOutlineOffset,
      style = outlineStyle,
      color = Colors.color(shownOutlineColor, traits) ?: fallback,
    )
  }

  /** The box drawable as the view's background, wrapping whatever background the view has now. */
  private fun installBox(view: View): BoxDrawable {
    val current = view.background
    box?.let { if (current === it) return it }
    val d = box ?: BoxDrawable(null).also { box = it }
    d.drawable = current
    view.background = d
    d.adopt()
    return d
  }

  private fun removeBox(view: View) {
    val d = box ?: return
    box = null
    val own = d.drawable
    d.drawable = null
    // Only while it is still the view's: NitroUI may have set a background of its own meanwhile.
    if (view.background === d) view.background = own
  }

  private fun installOutline(view: View): OutlineDrawable {
    // Under the mask, when there is one: the mask covers the outline too.
    val m = mask?.takeIf { view.foreground === it }
    val current = m?.drawable ?: view.foreground
    outline?.let { if (current === it) return it }
    val d = outline ?: OutlineDrawable(null).also { outline = it }
    d.drawable = current
    if (m != null) {
      m.drawable = d
      m.adopt()
    } else {
      view.foreground = d
    }
    d.adopt()
    return d
  }

  private fun removeOutline(view: View) {
    val d = outline ?: return
    outline = null
    val own = d.drawable
    d.drawable = null
    val m = mask
    if (m != null && m.drawable === d) {
      m.drawable = own
      m.adopt()
    } else if (view.foreground === d) {
      view.foreground = own
    }
  }

  /** Someone set the view's background or foreground meanwhile (NitroUI's gradient prop): wrap the new one. */
  private fun rewrap(view: View) {
    box?.let { if (view.background !== it) installBox(view) }
    val m = mask
    if (m != null) {
      if (view.foreground !== m) installMask(view)
    } else {
      outline?.let { if (view.foreground !== it) installOutline(view) }
    }
  }

  /** Every box style is `null` again: the drawables go and the view's own come back. */
  private fun restorePlatform(view: View) {
    if (view is android.widget.ScrollView || view is android.widget.HorizontalScrollView) {
      ScrollBox.sync(view, Geometry.ZERO_WIDTHS)
    }
    removeBox(view)
    removeOutline(view)
    removeMask(view)
    clipping?.childClip = null
    clipping = null
    cachedClipPath = null
    clipCache?.clear()
    cornerRadius = if (radiiTouched) 0f else null
    clipsContent = platformClips
    restored = true
  }

  /** The values a restore handed back are one-time writes: once PaintBridge applied them, NitroUI's props are its own again. */
  private var restored = false

  /** Called by PaintBridge after it applied [cornerRadius] and [clipsContent]. */
  fun synced() {
    if (!restored) return
    restored = false
    cornerRadius = null
    clipsContent = null
  }
}
