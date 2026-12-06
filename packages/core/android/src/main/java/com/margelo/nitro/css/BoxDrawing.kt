// The Canvas pieces of the Android box painter: what `ios/Paint` does with `CAShapeLayer`s (the border
// pieces of BorderStyles.swift's `BorderPainting`), layer shadows (Shadows.swift) and
// `CAGradientLayer`s repeated by replicator layers (Backgrounds.swift's `LayersPainter`). Each is
// built once for a box size and a set of styles (paths and paints made then) and drawn without
// allocating.
//
// - A path is a `BoxPath` of the platform-independent painter (dp) replayed into an
//   `android.graphics.Path` times the density.
// - A shadow is its shape filled in its color and blurred: on Android 12 (API 31) and later in a
//   `RenderNode` with a blur `RenderEffect` (decal edges), as NitroUI's own `BoxShadowRenderer` draws
//   box shadows; before that with a `BlurMaskFilter` on the paint (hardware-accelerated since API 28).
//   CSS's blur radius is twice the Gaussian's deviation; Android's blur radius is converted to a
//   deviation as Skia does (`0.57735 r + 0.5`), so the radius passed is `(σ − 0.5) / 0.57735`, as
//   NitroUI's `androidBlurRadius`. SHORTCUT: on a hardware canvas before API 28 the mask filter is
//   ignored by the platform: the shadow is drawn sharp (reported once).
// - A gradient tile is a shader (`LinearGradient`, `RadialGradient` scaled to its ellipse,
//   `SweepGradient` turned to CSS's start angle) over a rectangle, drawn once per tile instance
//   (the Swift's replicator layers); at most `TileRun.TILE_LIMIT` instances per layer.
// - `background-blend-mode` is the paint's `BlendMode` (API 29); before API 29 the layer is drawn
//   normally (reported once). The painter isolates the background in a layer while one blends.
// - An image tile is a drawable of the stylesheet's image (CssImages.kt) with the tile's bounds, drawn once per
//   instance. A mask layer composes with the ones under it by `mask-composite` (Porter-Duff: `add` source-over,
//   `subtract` source-out, `intersect` source-in, `exclude` xor, in a layer of its own); `mask-mode: luminance`
//   takes a gradient's stops' luminance as their alpha, and an image's from a bitmap of it.

package com.margelo.nitro.css

import android.graphics.BlendMode
import android.graphics.BlurMaskFilter
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Bitmap
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.RenderEffect
import android.graphics.RenderNode
import android.graphics.Shader
import android.graphics.SweepGradient
import android.graphics.drawable.Drawable
import android.view.View
import android.os.Build
import androidx.annotation.RequiresApi
import com.margelo.nitro.css.paint.BorderPiece
import com.margelo.nitro.css.paint.BoxPath
import com.margelo.nitro.css.paint.GradientPlan
import com.margelo.nitro.css.paint.GradientRamp
import com.margelo.nitro.css.paint.CssBlendMode
import com.margelo.nitro.css.paint.CssLayerClip
import com.margelo.nitro.css.paint.CssLayerRepeat
import com.margelo.nitro.css.paint.CssMaskComposite
import com.margelo.nitro.css.paint.CssMaskMode
import com.margelo.nitro.css.paint.Layer
import com.margelo.nitro.css.paint.LayerBoxes
import com.margelo.nitro.css.paint.LayerImage
import com.margelo.nitro.css.paint.TileRun
import com.margelo.nitro.css.paint.PathSink
import com.margelo.nitro.css.paint.PiecePaint
import kotlin.math.ceil
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.roundToInt

/** Replays [BoxPath]s into an Android path, times a scale (dp to pixels). */
internal class AndroidPathSink(private val path: Path) : PathSink {
  override fun moveTo(x: Double, y: Double) = path.moveTo(x.toFloat(), y.toFloat())

  override fun lineTo(x: Double, y: Double) = path.lineTo(x.toFloat(), y.toFloat())

  override fun cubicTo(x1: Double, y1: Double, x2: Double, y2: Double, x: Double, y: Double) =
    path.cubicTo(x1.toFloat(), y1.toFloat(), x2.toFloat(), y2.toFloat(), x.toFloat(), y.toFloat())

  override fun close() = path.close()

  companion object {
    /** `p` in pixels into `into` (rewound first). */
    fun fill(into: Path, p: BoxPath, scale: Float, fillType: Path.FillType = Path.FillType.WINDING): Path {
      into.rewind()
      into.fillType = fillType
      p.replay(AndroidPathSink(into), scale.toDouble())
      return into
    }

    fun path(p: BoxPath, scale: Float, fillType: Path.FillType = Path.FillType.WINDING): Path = fill(Path(), p, scale, fillType)
  }
}

/** One border or outline piece: a path filled even-odd, or a centerline stroked with a dash pattern. */
internal class PieceDraw(piece: BorderPiece, scale: Float) {
  private val path: Path
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG)

  init {
    paint.color = piece.color
    when (val p = piece.paint) {
      PiecePaint.Fill -> {
        path = AndroidPathSink.path(piece.path, scale, Path.FillType.EVEN_ODD)
        paint.style = Paint.Style.FILL
      }
      is PiecePaint.Stroke -> {
        path = AndroidPathSink.path(piece.path, scale)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = (p.width * scale).toFloat()
        // A dot is a dash of no length with round caps (Skia draws its caps).
        paint.pathEffect = DashPathEffect(floatArrayOf((p.dash[0] * scale).toFloat(), (p.dash[1] * scale).toFloat()), 0f)
        paint.strokeCap = if (p.round) Paint.Cap.ROUND else Paint.Cap.BUTT
        paint.strokeJoin = Paint.Join.ROUND
      }
    }
  }

  fun draw(canvas: Canvas) = canvas.drawPath(path, paint)
}

/**
 * One `box-shadow`: its shape (pixels) filled in its color, blurred by `sigma` (pixels). `limit`
 * bounds what is ever shown of it (an inset shadow's padding box; the frame around its hole reaches
 * far outside), else the shape's own bounds.
 */
internal class ShadowDraw(private val path: Path, color: Int, private val sigma: Float, limit: RectF?) {
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
  /** The blurred shape's bounds: the shape (or the limit) grown by 4σ, as NitroUI's renderer. */
  private val effectBounds = RectF()
  /** A `RenderNode` (API 31), recorded at the first hardware draw. */
  private var node: Any? = null
  private var masked = false

  init {
    paint.color = color
    paint.style = Paint.Style.FILL
    if (limit != null) effectBounds.set(limit) else path.computeBounds(effectBounds, true)
    val margin = ceil(4f * sigma)
    effectBounds.inset(-margin, -margin)
  }

  /** Android's blur radius for the deviation `sigma` (Skia: σ = 0.57735 r + 0.5). */
  private val radius: Float get() = ((sigma - 0.5f) / 0.57735f).coerceAtLeast(0f)

  fun draw(canvas: Canvas) {
    if (radius <= 0f) {
      canvas.drawPath(path, paint)
      return
    }
    if (Build.VERSION.SDK_INT >= 31 && canvas.isHardwareAccelerated) {
      drawNode(canvas)
      return
    }
    if (!masked) {
      paint.maskFilter = BlurMaskFilter(radius, BlurMaskFilter.Blur.NORMAL)
      masked = true
    }
    if (Build.VERSION.SDK_INT < 28 && canvas.isHardwareAccelerated) {
      CssPaint.report("box-shadow blur needs Android 9 (API 28) on a hardware canvas: drawn sharp")
    }
    canvas.drawPath(path, paint)
  }

  @RequiresApi(31)
  private fun drawNode(canvas: Canvas) {
    val n = (node as? RenderNode) ?: record().also { node = it }
    canvas.drawRenderNode(n)
  }

  @RequiresApi(31)
  private fun record(): RenderNode {
    val pixels = Rect()
    effectBounds.roundOut(pixels)
    val n = RenderNode("css box-shadow")
    n.setPosition(pixels)
    n.setRenderEffect(RenderEffect.createBlurEffect(radius, radius, Shader.TileMode.DECAL))
    val c = n.beginRecording()
    c.translate(-pixels.left.toFloat(), -pixels.top.toFloat())
    c.clipRect(effectBounds)
    c.drawPath(path, paint)
    n.endRecording()
    return n
  }
}

/**
 * One `background-image` layer: clipped to its box (`clipPath`, or `clipRect` for square corners),
 * its tile's shader drawn at each instance (pixels).
 */
internal class LayerDraw(
  private val clipPath: Path?,
  private val clipRect: RectF,
  plan: GradientPlan,
  /** The tile's size and the first instance's origin, pixels. */
  private val tileWidth: Float,
  private val tileHeight: Float,
  private val x0: Float,
  private val y0: Float,
  /** From one instance to the next (size plus spacing), pixels. */
  private val stepX: Float,
  private val stepY: Float,
  private val countX: Int,
  private val countY: Int,
  blend: Int,
  /** Pixels per dp, the unit of a gradient's plan. A constructor property: `init` makes the gradient's shader with it. */
  private val scale: Float,
  /** An image tile: a drawable of the stylesheet's image, or a bitmap of its luminance; `null` for a gradient. */
  private val image: Drawable? = null,
  private val imageBitmap: Bitmap? = null,
  /** A mask layer over the ones under it (`CssMaskComposite`); `null`: source-over. */
  composite: PorterDuff.Mode? = null,
) {
  private val compositePaint: Paint? = composite?.let { mode -> Paint().also { it.xfermode = PorterDuffXfermode(mode) } }
  private val bitmapPaint = Paint(Paint.FILTER_BITMAP_FLAG)
  /**
   * Not anti-aliased: neighbouring tiles at fractional pixels would each cover part of the pixel
   * between them and leave a seam; the clip to the layer's box keeps its rounded corners smooth.
   */
  private val paint = Paint()
  /** A repeating conic gradient's wedges in the tile's pixels, each with its color; `null` for another tile. */
  private val wedges: List<Pair<Path, Int>>? = (plan as? GradientPlan.Wedges)?.let { wedgesOf(it, scale, tileWidth, tileHeight) }
  private val wedgePaint = Paint(Paint.ANTI_ALIAS_FLAG).also { it.style = Paint.Style.FILL }
  private val drawn: Boolean
  /** Whether this layer blends with the ones under it (the painter isolates the background then). */
  val blends: Boolean

  init {
    paint.style = Paint.Style.FILL
    drawn = when {
      image != null || imageBitmap != null -> true
      else -> drawsPlan(plan)
    }
    blends = image == null && imageBitmap == null && blend != CssBlendMode.NORMAL.code && CssBlendMode.fromCode(blend) != null
    if (blends) {
      if (Build.VERSION.SDK_INT >= 29) setBlend(blend) else CssPaint.report("background-blend-mode needs Android 10 (API 29): drawn normal")
    }
  }

  private fun drawsPlan(plan: GradientPlan): Boolean =
    when (plan) {
      GradientPlan.Empty -> false
      is GradientPlan.Solid -> {
        paint.color = plan.color
        true
      }
      is GradientPlan.Wedges -> true
      else -> {
        paint.shader = shader(plan, scale)
        true
      }
    }

  @RequiresApi(29)
  private fun setBlend(code: Int) {
    paint.blendMode = when (CssBlendMode.fromCode(code)) {
      CssBlendMode.MULTIPLY -> BlendMode.MULTIPLY
      CssBlendMode.SCREEN -> BlendMode.SCREEN
      CssBlendMode.OVERLAY -> BlendMode.OVERLAY
      CssBlendMode.DARKEN -> BlendMode.DARKEN
      CssBlendMode.LIGHTEN -> BlendMode.LIGHTEN
      CssBlendMode.COLOR_DODGE -> BlendMode.COLOR_DODGE
      CssBlendMode.COLOR_BURN -> BlendMode.COLOR_BURN
      CssBlendMode.HARD_LIGHT -> BlendMode.HARD_LIGHT
      CssBlendMode.SOFT_LIGHT -> BlendMode.SOFT_LIGHT
      CssBlendMode.DIFFERENCE -> BlendMode.DIFFERENCE
      CssBlendMode.EXCLUSION -> BlendMode.EXCLUSION
      CssBlendMode.HUE -> BlendMode.HUE
      CssBlendMode.SATURATION -> BlendMode.SATURATION
      CssBlendMode.COLOR -> BlendMode.COLOR
      CssBlendMode.LUMINOSITY -> BlendMode.LUMINOSITY
      CssBlendMode.PLUS_LIGHTER -> BlendMode.PLUS
      else -> BlendMode.SRC_OVER
    }
  }

  fun draw(canvas: Canvas) {
    if (!drawn || countX <= 0 || countY <= 0) return
    // A mask layer that doesn't add: drawn in a layer of its own, composed with what is under it.
    val save = if (compositePaint != null) canvas.saveLayer(null, compositePaint) else canvas.save()
    if (clipPath != null) canvas.clipPath(clipPath) else canvas.clipRect(clipRect)
    image?.setBounds(0, 0, ceil(tileWidth).toInt(), ceil(tileHeight).toInt())
    for (j in 0 until countY) {
      for (i in 0 until countX) {
        val x = x0 + i * stepX
        val y = y0 + j * stepY
        canvas.translate(x, y)
        when {
          image != null -> image.draw(canvas)
          imageBitmap != null -> canvas.drawBitmap(imageBitmap, null, RectF(0f, 0f, tileWidth, tileHeight), bitmapPaint)
          wedges != null -> drawWedges(canvas, wedges)
          else -> canvas.drawRect(0f, 0f, tileWidth, tileHeight, paint)
        }
        canvas.translate(-x, -y)
      }
    }
    canvas.restoreToCount(save)
  }

  /** A tile of wedges: in a layer of its own when it blends, so the wedges blend as one image with what is under them. */
  private fun drawWedges(canvas: Canvas, wedges: List<Pair<Path, Int>>) {
    val save = if (blends) canvas.saveLayer(0f, 0f, tileWidth, tileHeight, paint) else canvas.save()
    canvas.clipRect(0f, 0f, tileWidth, tileHeight)
    for ((path, color) in wedges) {
      wedgePaint.color = color
      canvas.drawPath(path, wedgePaint)
    }
    canvas.restoreToCount(save)
  }

  companion object {
    /**
     * The draws of `layers` (the first on top) in drawing order, for a box of `boxes` at `d` pixels per dp: the
     * background's, or a mask's (`mask`: composed by `mask-composite`, a luminance mask's stops and images as alpha).
     * `view` is drawn again when an image it waits for arrives.
     */
    fun build(
      layers: List<Layer>,
      layerStops: List<List<GradientRamp.Stop>>,
      boxes: LayerBoxes,
      d: Float,
      view: View?,
      mask: Boolean,
    ): List<LayerDraw> {
      val out = ArrayList<LayerDraw>()
      for (i in layers.indices.reversed()) {
        val layer = layers[i]
        if (layer.clip == CssLayerClip.TEXT.code) {
          // `background-clip: text` needs the glyphs of a text as a mask; not drawn, as on iOS.
          CssPaint.report("background-clip: text draws nothing here")
          continue
        }
        val t = layer.tile
        if (!(t.width > 0 && t.height > 0)) continue
        val luminance = mask && layer.mode == CssMaskMode.LUMINANCE.code
        val tileW = (t.width * d).toFloat()
        val tileH = (t.height * d).toFloat()
        var image: Drawable? = null
        var bitmap: Bitmap? = null
        val source = layer.image
        if (source is LayerImage.Image) {
          if (luminance) {
            bitmap = CssImages.luminance(source.index.toInt(), ceil(tileW).toInt(), ceil(tileH).toInt(), view) ?: continue
          } else {
            image = CssImages.drawable(source.index.toInt(), view) ?: continue
          }
        }
        val (area, radii) = boxes.box(layer.clip)
        val clipPath = if (radii.all { it.isZero }) null else AndroidPathSink.path(boxes.path(layer.clip), d)
        val clipRect = RectF((area.x * d).toFloat(), (area.y * d).toFloat(), ((area.x + area.width) * d).toFloat(), ((area.y + area.height) * d).toFloat())
        val stops = if (luminance) layerStops[i].map { GradientRamp.luminance(it) } else layerStops[i]
        val plan = GradientPlan.make(layer, stops, t.width.toDouble(), t.height.toDouble())
        val sx = layer.spacingX.toDouble()
        val sy = layer.spacingY.toDouble()
        val x = TileRun.instances(t.x.toDouble(), t.width.toDouble(), sx, area.x, area.x + area.width, layer.repeatX == CssLayerRepeat.REPEAT.code)
        val y = TileRun.instances(t.y.toDouble(), t.height.toDouble(), sy, area.y, area.y + area.height, layer.repeatY == CssLayerRepeat.REPEAT.code)
        val (runs, cut) = TileRun.both(x, y)
        if (cut) CssPaint.report("a layer of ${x.count.toLong() * y.count} tiles is drawn with its first ${TileRun.TILE_LIMIT}")
        val (rx, ry) = runs
        // The bottom layer composes with nothing.
        val composite = if (!mask || i == layers.size - 1) null else when (CssMaskComposite.fromCode(layer.composite)) {
          CssMaskComposite.SUBTRACT -> PorterDuff.Mode.SRC_OUT
          CssMaskComposite.INTERSECT -> PorterDuff.Mode.SRC_IN
          CssMaskComposite.EXCLUDE -> PorterDuff.Mode.XOR
          else -> null
        }
        out.add(
          LayerDraw(
            clipPath = clipPath,
            clipRect = clipRect,
            plan = plan,
            tileWidth = tileW,
            tileHeight = tileH,
            x0 = ((t.x + rx.first * (t.width + sx)) * d).toFloat(),
            y0 = ((t.y + ry.first * (t.height + sy)) * d).toFloat(),
            stepX = ((t.width + sx) * d).toFloat(),
            stepY = ((t.height + sy) * d).toFloat(),
            countX = rx.count,
            countY = ry.count,
            blend = if (mask) CssBlendMode.NORMAL.code else layer.blend,
            scale = d,
            image = image,
            imageBitmap = bitmap,
            composite = composite,
          ),
        )
      }
      return out
    }

    /**
     * The wedges of a repeating conic gradient over a tile of `w` × `h` pixels at `s` pixels per dp: a wedge per run
     * of one color, a color change in steps of half a degree at most (the colors between as the shader interpolates
     * them: straight sRGB). A wedge reaches past the corners, and over the start of the next one when that one is
     * opaque, so no seam shows between them.
     */
    fun wedgesOf(plan: GradientPlan.Wedges, s: Float, w: Float, h: Float): List<Pair<Path, Int>> {
      val cx = (plan.cx * s).toFloat()
      val cy = (plan.cy * s).toFloat()
      val reach = listOf(0f to 0f, w to 0f, w to h, 0f to h).maxOf { hypot(it.first - cx, it.second - cy) } + 1f
      val oval = RectF(cx - reach, cy - reach, cx + reach, cy + reach)
      val r = plan.ramp
      // The runs, as [from, to) shares of a turn with a color.
      val runs = ArrayList<Triple<Double, Double, Int>>()
      if (r.size == 1) runs.add(Triple(0.0, 1.0, r.colors[0]))
      for (k in 1 until r.size) {
        val a = r.positions[k - 1]
        val span = r.positions[k] - a
        if (!(span > 1e-12)) continue
        val ca = r.colors[k - 1]
        val cz = r.colors[k]
        if (ca == cz) {
          runs.add(Triple(a, a + span, ca))
          continue
        }
        val steps = max(ceil(span * 720).toInt(), 1)
        for (i in 0 until steps) {
          val t = (i + 0.5) / steps
          runs.add(Triple(a + span * i / steps, a + span * (i + 1) / steps, mixArgb(ca, cz, t)))
        }
      }
      // Up, clockwise: Android's arcs start at 3 o'clock and turn clockwise on the screen.
      fun angle(p: Double) = (plan.fromDegrees - 90 + 360 * p).toFloat()
      val overlap = 0.1 / 360
      val out = ArrayList<Pair<Path, Int>>(runs.size)
      for ((k, run) in runs.withIndex()) {
        val (p0, p1, color) = run
        val next = runs.getOrNull(k + 1)
        val end = if (next != null && (next.third ushr 24) == 0xFF) p1 + overlap else p1
        val path = Path()
        path.moveTo(cx, cy)
        // An arc of a whole turn or more is taken modulo 360 degrees: in halves.
        val mid = (p0 + end) / 2
        path.arcTo(oval, angle(p0), angle(mid) - angle(p0), false)
        path.arcTo(oval, angle(mid), angle(end) - angle(mid), false)
        path.close()
        out.add(path to color)
      }
      return out
    }

    /** The color a share `t` of the way from `a` to `b`, by channel of straight ARGB. */
    private fun mixArgb(a: Int, b: Int, t: Double): Int {
      var out = 0
      for (shift in intArrayOf(24, 16, 8, 0)) {
        val ca = (a ushr shift) and 0xFF
        val cb = (b ushr shift) and 0xFF
        out = out or ((ca + (cb - ca) * t).roundToInt().coerceIn(0, 255) shl shift)
      }
      return out
    }

    /** The plan's shader in the tile's pixels. */
    fun shader(plan: GradientPlan, s: Float): Shader? =
      when (plan) {
        is GradientPlan.Linear ->
          LinearGradient(
            (plan.x0 * s).toFloat(), (plan.y0 * s).toFloat(), (plan.x1 * s).toFloat(), (plan.y1 * s).toFloat(), plan.colors,
            plan.positions, if (plan.repeat) Shader.TileMode.REPEAT else Shader.TileMode.CLAMP,
          )
        is GradientPlan.Radial -> {
          val cx = (plan.cx * s).toFloat()
          val cy = (plan.cy * s).toFloat()
          val g = RadialGradient(
            cx, cy, (plan.rx * s).toFloat(), plan.colors, plan.positions,
            if (plan.repeat) Shader.TileMode.REPEAT else Shader.TileMode.CLAMP,
          )
          if (plan.ry != plan.rx) {
            val m = Matrix()
            m.setScale(1f, (plan.ry / plan.rx).toFloat(), cx, cy)
            g.setLocalMatrix(m)
          }
          g
        }
        is GradientPlan.Conic -> {
          val cx = (plan.cx * s).toFloat()
          val cy = (plan.cy * s).toFloat()
          val g = SweepGradient(cx, cy, plan.colors, plan.positions)
          // Android's sweep starts at 3 o'clock, clockwise on the screen; CSS's at 12 o'clock.
          val m = Matrix()
          m.setRotate((plan.fromDegrees - 90).toFloat(), cx, cy)
          g.setLocalMatrix(m)
          g
        }
        else -> null
      }
  }
}
