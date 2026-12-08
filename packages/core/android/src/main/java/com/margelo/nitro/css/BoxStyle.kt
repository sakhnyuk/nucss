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

package com.margelo.nitro.css

import android.graphics.Color
import android.view.View
import com.margelo.nitro.css.paint.ColorInSpace
import com.margelo.nitro.css.paint.ColorMath
import com.margelo.nitro.css.paint.ColorSpaceCode
import com.margelo.nitro.css.paint.CornerRadius
import com.margelo.nitro.css.paint.GradientRamp
import com.margelo.nitro.css.paint.CssLineStyle
import com.margelo.nitro.css.paint.CssOverflow
import com.margelo.nitro.css.paint.Layer
import com.margelo.nitro.css.paint.LayerImage
import com.margelo.nitro.css.paint.SID
import com.margelo.nitro.css.paint.Shadow
import com.margelo.nitro.css.paint.StyleValue
import com.margelo.nitro.css.paint.BoxPaths
import com.margelo.nitro.css.paint.BoxSpec
import com.margelo.nitro.css.view.CssViewGroup
import com.margelo.nitro.renderer.ViewState
import com.margelo.nitro.css.paint.BoxGeometry as Geometry

internal class BoxStyle {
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

    /** The color roles used as defaults: `label` (a border's `currentColor` stand-in) and `tint`. */
    private const val ROLE_LABEL = 0
    private const val ROLE_TINT = 6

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

  private val widths = MutableList(4) { 0.0 }
  /** The border colors as sent (resolved when drawn). */
  private val colorValues = MutableList<StyleValue>(4) { StyleValue.Null }
  /** Per corner, the horizontal and vertical radius. */
  private val radii = MutableList(4) { CornerRadius.ZERO }
  private var radiiTouched = false
  /** `background-color` as sent (`Null`: none). */
  private var background: StyleValue = StyleValue.Null
  /** `overflow-x` / `overflow-y`: `visible` 0, `hidden` 1, `clip` 2, `scroll` 3. */
  private var overflow = 0
  private var overflowY = 0
  /** NitroUI's `clipsToBounds` before the first `overflow` (`null`: none came yet). */
  private var platformClips: Boolean? = null
  /** `corner-shape: squircle`. */
  private var squircle = false
  /** `box-shadow`, the first on top. */
  private var shadows: List<Shadow> = emptyList()
  /** `border-*-style` per side (`LineStyle` codes; `solid` for `null`). */
  private val borderStyles = IntArray(4)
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

  private val shownBackground: StyleValue get() = motion[SID.BACKGROUND_COLOR] ?: background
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
  private val shownRadii: List<CornerRadius>
    get() = if (motion.isEmpty()) radii else List(4) { i -> motion[SID.BORDER_RADIUS.first + i]?.let(::radius) ?: radii[i] }

  private fun shownColor(side: Int): StyleValue = motion[SID.BORDER_COLOR.first + side] ?: colorValues[side]

  /** The style as it was set by a paint batch (`Null`: not set), for the motion that starts from or ends at it. */
  fun model(style: Int): StyleValue =
    when (style) {
      SID.BACKGROUND_COLOR -> background
      SID.OUTLINE_COLOR -> outlineColor
      SID.OUTLINE_WIDTH -> if (outlineWidthSet) StyleValue.Number(outlineWidth.toFloat()) else StyleValue.Null
      SID.OUTLINE_OFFSET -> if (outlineOffset != 0.0) StyleValue.Number(outlineOffset.toFloat()) else StyleValue.Null
      SID.BOX_SHADOW -> if (shadows.isEmpty()) StyleValue.Null else StyleValue.Shadows(shadows)
      in SID.BORDER_COLOR -> colorValues[style - SID.BORDER_COLOR.first]
      in SID.BORDER_RADIUS -> {
        val r = radii[style - SID.BORDER_RADIUS.first]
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
      if (style !in styles) continue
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
    get() = motion.isEmpty() && background == StyleValue.Null && widths.all { it == 0.0 } && radii.all { it.isZero } &&
      shadows.isEmpty() && layers.isEmpty() && !hasOutline && !clipPathSet && !maskSet && overflow == 0 && overflowY == 0

  /** Every rounded corner the same circular radius, all four rounded: what NitroUI's `cornerRadius` draws. */
  private val uniformCircular: Boolean
    get() = shownRadii.let { r -> r.all { !it.isZero && it.x == it.y && it == r[0] } }

  private val anyRadius: Boolean get() = shownRadii.any { !it.isZero }

  fun apply(style: Int, value: StyleValue, view: View) {
    when (style) {
      SID.BACKGROUND_COLOR -> background = value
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
        if (platformClips == null) platformClips = (view.tag as? ViewState)?.clipsToBounds ?: false
        val k = (value as? StyleValue.Keyword)?.code ?: 0
        if (style == SID.OVERFLOW) overflow = k else overflowY = k
      }
      SID.BOX_SHADOW -> shadows = (value as? StyleValue.Shadows)?.shadows ?: emptyList()
      SID.CORNER_SHAPE -> squircle = (value as? StyleValue.Keyword)?.code == 1
      else ->
        when (style) {
          in SID.BORDER_STYLE ->
            borderStyles[style - SID.BORDER_STYLE.first] = (value as? StyleValue.Keyword)?.code ?: CssLineStyle.SOLID.code
          in SID.BORDER_WIDTH -> widths[style - SID.BORDER_WIDTH.first] = number(value)
          in SID.BORDER_COLOR -> colorValues[style - SID.BORDER_COLOR.first] = value
          in SID.BORDER_RADIUS -> {
            radii[style - SID.BORDER_RADIUS.first] = radius(value)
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

  /** Our view whose children are clipped to the padding box (`CssViewGroup.childClip`); `null`: none. */
  private var clipping: CssViewGroup? = null

  /**
   * Our `View` clips its children to the padding box with the inner radii (CSS Overflow 3 §3), not to the outer edge
   * as NitroUI's container does: a child's background stays off the border at rounded corners.
   */
  private fun updateChildClip(view: View) {
    val group = view as? CssViewGroup
    val clips = clipsContent == true && (widths.any { it > 0 } || anyRadius)
    if (group == null || !clips || view.width <= 0 || view.height <= 0) {
      clipping?.childClip = null
      clipping = null
      return
    }
    val d = view.resources.displayMetrics.density
    val g = Geometry(view.width / d.toDouble(), view.height / d.toDouble(), widths.toList(), shownRadii.toList())
    group.childClip = AndroidPathSink.path(BoxPaths.innerShape(g, squircle), d)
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
    val drawsBox = shownBackground != StyleValue.Null || widths.any { it > 0 } || shownShadows.isNotEmpty() || layers.isNotEmpty() || clipPlatform
    if (drawsBox) installBox(view).spec = boxSpec(traits, density, clipPlatform) else removeBox(view)
    if (hasOutline) installOutline(view).spec = outlineSpec(traits, density) else removeOutline(view)
    if (maskSet) installMask(view).spec = maskSpec(traits, density) else removeMask(view)
    updateChildClip(view)
    ScrollBox.sync(view, widths)
    reportLimits(view)
  }

  private fun maskSpec(traits: Colors.Traits, density: Float): MaskSpec =
    MaskSpec(
      density = density,
      widths = widths.toList(),
      radii = shownRadii.toList(),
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
    val d = view.resources.displayMetrics.density
    val r = shownRadii
    if (view.width <= 0 || view.height <= 0) return r[0].x.toFloat()
    return Geometry.fit(r, view.width / d.toDouble(), view.height / d.toDouble())[0].x.toFloat()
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
    if (anyRadius && !uniformCircular && view !is CssViewGroup) {
      CssPaint.report("overflow: radii that differ or are elliptical clip the children to the rectangle on Android")
    }
    if (uniformCircular && (shownShadows.any { !it.inset } || hasOutline)) {
      CssPaint.report("overflow with a border radius cuts the view's outer box-shadow and outline on Android (clipToOutline)")
    }
  }

  private fun boxSpec(traits: Colors.Traits, density: Float, clipPlatform: Boolean): BoxSpec {
    val label = Colors.role(ROLE_LABEL, traits) ?: Color.BLACK
    val shadows = shownShadows
    return BoxSpec(
      density = density,
      widths = widths.toList(),
      radii = shownRadii.toList(),
      continuous = squircle,
      clipPlatform = clipPlatform,
      background = Colors.color(shownBackground, traits),
      borderStyles = borderStyles.copyOf(),
      borderColors = IntArray(4) { Colors.color(shownColor(it), traits) ?: label },
      shadows = shadows,
      shadowColors = IntArray(shadows.size) { Colors.color(shadows[it].color, traits) ?: Color.BLACK },
      layers = layers,
      layerStops = layers.map { layer -> layer.stops.map { GradientRamp.Stop(it.position.toDouble(), stopColor(it.color, traits)) } },
      imageGenerations = layers.mapNotNull { (it.image as? LayerImage.Image)?.let { img -> CssImages.loadedGeneration(img.index.toInt()) } },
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
      radii = shownRadii.toList(),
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
    ScrollBox.sync(view, List(4) { 0.0 })
    removeBox(view)
    removeOutline(view)
    removeMask(view)
    clipping?.childClip = null
    clipping = null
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
