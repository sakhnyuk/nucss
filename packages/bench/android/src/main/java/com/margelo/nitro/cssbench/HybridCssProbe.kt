package com.margelo.nitro.cssbench

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.ColorSpace
import android.graphics.HardwareRenderer
import android.graphics.Matrix
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.RenderNode
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.hardware.HardwareBuffer
import android.media.ImageReader
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.os.Trace
import android.text.Spanned
import android.util.Base64
import android.view.MotionEvent
import android.view.PixelCopy
import android.view.View
import android.view.ViewGroup
import android.view.ViewTreeObserver
import android.widget.HorizontalScrollView
import android.widget.ScrollView
import android.widget.TextView
import androidx.annotation.Keep
import androidx.annotation.RequiresApi
import androidx.core.view.ScrollingView
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.recyclerview.widget.RecyclerView
import com.facebook.proguard.annotations.DoNotStrip
import com.margelo.nitro.core.Promise
import com.margelo.nitro.css.BoxDrawable
import com.margelo.nitro.css.CssPaint
import com.margelo.nitro.css.paint.CssLineStyle
import com.margelo.nitro.css.view.CssHitTarget
import com.margelo.nitro.css.view.CssViewGroup
import com.margelo.nitro.renderer.AndroidHost
import com.margelo.nitro.renderer.HybridViewSpec
import com.margelo.nitro.renderer.NativeView
import com.margelo.nitro.renderer.ViewState
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.lang.ref.WeakReference
import java.util.concurrent.ForkJoinPool
import kotlin.math.floor

/**
 * nuc-bench's probe on Android (src/CssProbe.nitro.ts): what a `View` holds, as JSON, in dp like the layout; read by
 * `conformance/css/values.ts`'s `fromNative` (its Android branch). What nucss's painter draws is read from its
 * box drawable, the view's background (`BoxDrawable.spec`: the resolved colours, widths, radii and shadows it draws
 * with), as the iOS probe reads the painter's named layers; a transform from the view's animation matrix (API 29+).
 *
 * The package is compiled into NitroUI's runtime module with nucss (one Kotlin module), so it reads the
 * painter's internal types directly; an app built for users doesn't link this package.
 */
@DoNotStrip
@Keep
class HybridCssProbe : HybridCssProbeSpec() {
  init {
    ProbeNative.installHooks()
  }

  override fun read(view: HybridViewSpec): String {
    val android = (view as? NativeView)?.nativeState?.view ?: return "null"
    val density = android.resources.displayMetrics.density
    // The grid frames are snapped to (px per dp): what a frame read here is compared on (values.ts `snappedFrame`).
    // The API level: what a test expects of the platform may depend on it (a typeface's own fallbacks need 29).
    return describe(android, density).put("pixelScale", density.toDouble()).put("apiLevel", Build.VERSION.SDK_INT).toString()
  }

  override fun now(): Double = SystemClock.elapsedRealtimeNanos().toDouble()

  override fun argument(name: String): String = AndroidHost.activity.intent?.getStringExtra(name) ?: ""

  override fun engineTrace(): String = ProbeNative.takeTrace() ?: ""

  override fun systemColor(name: String): Double {
    val context = AndroidHost.context
    @Suppress("DiscouragedApi")
    val id = context.resources.getIdentifier(name, "color", "android")
    if (id == 0) return -1.0
    return (context.getColor(id).toLong() and 0xffffffffL).toDouble()
  }

  // Copy the composited window, including siblings and ancestor clips. Never wait on the UI thread.
  override fun capture(view: HybridViewSpec): Promise<String> {
    val scene = (view as? NativeView)?.nativeState?.view ?: error("No native scene")
    check(scene.isAttachedToWindow) { "Detached scene" }
    val result = Promise<String>()
    val main = Handler(Looper.getMainLooper())
    val observer = scene.viewTreeObserver
    var settled = false
    lateinit var timeout: Runnable
    fun finish(outcome: Result<String>) {
      if (settled) return
      settled = true
      main.removeCallbacks(timeout)
      outcome.fold({ result.resolve(it) }, { result.reject(it) })
    }

    // Animation callbacks run before drawing. The first surface can still contain the launch
    // background. Request one draw and copy once its frame reaches the swap chain.
    var waiting = true
    var cancel: () -> Unit = {}
    val copy = Runnable {
      if (!waiting) return@Runnable
      waiting = false
      cancel()
      try {
        copyScene(scene, main) { outcome -> main.post { finish(outcome) } }
      } catch (error: Exception) {
        finish(Result.failure(error))
      }
    }
    if (Build.VERSION.SDK_INT >= 29 && scene.isHardwareAccelerated) {
      observer.registerFrameCommitCallback(copy)
      cancel = { if (observer.isAlive) observer.unregisterFrameCommitCallback(copy) }
    } else {
      // API 26–28 and software rendering lack commit callbacks. Wait for an actual draw, then
      // copy on the next animation frame, outside onDraw where removing the listener is legal.
      val listener = ViewTreeObserver.OnDrawListener { scene.postOnAnimation(copy) }
      observer.addOnDrawListener(listener)
      cancel = {
        if (observer.isAlive) observer.removeOnDrawListener(listener)
        scene.removeCallbacks(copy)
      }
    }
    timeout = Runnable {
      if (waiting) {
        waiting = false
        cancel()
      }
      finish(Result.failure(IllegalStateException("Timed out waiting for the scene or PixelCopy")))
    }
    main.postDelayed(timeout, 5000)
    scene.invalidate()
    return result
  }

  private fun copyScene(scene: View, main: Handler, finish: (Result<String>) -> Unit) {
    val window = AndroidHost.activity.window
    check(scene.isAttachedToWindow && scene.rootView === window.decorView) { "Wrong capture window" }
    val location = IntArray(2)
    scene.getLocationInWindow(location)
    val rect = Rect()
    check(scene.getLocalVisibleRect(rect) && rect == Rect(0, 0, scene.width, scene.height)) { "Clipped scene: $rect" }
    rect.offset(location[0], location[1])
    val density = scene.resources.displayMetrics.density.toDouble()
    val bitmap = Bitmap.createBitmap(rect.width(), rect.height(), Bitmap.Config.ARGB_8888)
    try {
      PixelCopy.request(window, rect, bitmap, { status ->
        ForkJoinPool.commonPool().execute {
          val outcome = runCatching {
            check(status == PixelCopy.SUCCESS) { "PixelCopy failed: $status" }
            val bytes = ByteArrayOutputStream()
            check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, bytes)) { "PNG encoding failed" }
            val bounds = JSONArray().put(location[0]).put(location[1]).put(bitmap.width).put(bitmap.height)
            JSONObject().put("scale", density).put("window", bounds)
              .put("png", Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP)).toString()
          }
          bitmap.recycle()
          finish(outcome)
        }
      }, main)
    } catch (error: Exception) {
      bitmap.recycle()
      throw error
    }
  }

  override fun sample(view: HybridViewSpec, x: Double, y: Double): Double {
    val android = (view as? NativeView)?.nativeState?.view ?: return -1.0
    if (x < 0.0 || y < 0.0 || android.width <= 0 || android.height <= 0) return -1.0
    val density = android.resources.displayMetrics.density
    // Round half-up to the nearest device-pixel index (`floor(x * density + 0.5)`) so a boundary coordinate `x`
    // samples a pixel whose center is >= x (matching iOS HybridCssProbe's translate(-x), which samples x + 0.5/scale),
    // instead of truncating with toInt() which lands before `x` when frac(x * density) > 0.5 (e.g. 2.625x).
    var px = floor(x * density + 0.5).toInt()
    var py = floor(y * density + 0.5).toInt()
    if (px == android.width && x * density < android.width) px = android.width - 1
    if (py == android.height && y * density < android.height) py = android.height - 1
    if (px !in 0 until android.width || py !in 0 until android.height) return -1.0
    val color = drawn(android).getPixel(px, py)
    return (color.toLong() and 0xffffffffL).toDouble()
  }

  /**
   * The last view drawn for `sample`, at the frame it was drawn in (`View.getDrawingTime`): the pixels of one view read
   * one after another (a scan of its text) come from one drawing until the window draws a new frame.
   */
  private var last: Triple<WeakReference<View>, Long, Bitmap>? = null

  private fun drawn(view: View): Bitmap {
    val frame = view.drawingTime
    last?.let { (v, time, bitmap) ->
      if (v.get() === view && time == frame && bitmap.width == view.width && bitmap.height == view.height) return bitmap
      bitmap.recycle()
    }
    val bitmap = draw(view)
    last = Triple(WeakReference(view), frame, bitmap)
    return bitmap
  }

  /**
   * The view drawn as the screen draws it: its display list rendered by the GPU (HWUI's renderer, as a window's
   * content) into a buffer of the view's size. A software canvas draws some things otherwise (a gradient of many
   * stops exactly, where the GPU samples a color table), so it is the fallback only before Android 10.
   */
  private fun draw(view: View): Bitmap {
    if (Build.VERSION.SDK_INT < 29 || !view.isHardwareAccelerated) {
      val bitmap = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
      view.draw(Canvas(bitmap))
      return bitmap
    }
    return drawnByGpu(view)
  }

  @RequiresApi(29)
  private fun drawnByGpu(view: View): Bitmap {
    val reader = ImageReader.newInstance(
      view.width, view.height, PixelFormat.RGBA_8888, 1,
      HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE or HardwareBuffer.USAGE_GPU_COLOR_OUTPUT,
    )
    val node = RenderNode("css-probe")
    val renderer = HardwareRenderer()
    try {
      node.setPosition(0, 0, view.width, view.height)
      val canvas = node.beginRecording()
      try {
        view.draw(canvas)
      } finally {
        node.endRecording()
      }
      renderer.setSurface(reader.surface)
      renderer.setContentRoot(node)
      renderer.createRenderRequest().setWaitForPresent(true).syncAndDraw()
      val image = reader.acquireNextImage()
      try {
        val buffer = image.hardwareBuffer ?: error("no hardware buffer")
        try {
          val wrapped = Bitmap.wrapHardwareBuffer(buffer, ColorSpace.get(ColorSpace.Named.SRGB)) ?: error("no bitmap")
          return wrapped.copy(Bitmap.Config.ARGB_8888, false)
        } finally {
          buffer.close()
        }
      } finally {
        image.close()
      }
    } finally {
      renderer.destroy()
      node.discardDisplayList()
      reader.close()
    }
  }

  /** The view's measure function (NitroUI's label for a text), called directly by the engine on its node. */
  override fun measure(view: HybridViewSpec, width: Double, widthMode: Double, height: Double, heightMode: Double): DoubleArray {
    // The node's address, as the bits of a double (`layoutNodePtr`).
    val node = view.layoutNodePtr.toRawBits()
    val size = ProbeNative.measure(node, width.toFloat(), widthMode.toInt(), height.toFloat(), heightMode.toInt())
    return DoubleArray(size.size) { size[it].toDouble() }
  }

  override fun press(root: HybridViewSpec, x: Double, y: Double, down: Boolean): Boolean {
    val r = (root as? NativeView)?.nativeState?.view ?: return false
    val window = AndroidHost.activity.window
    val density = r.resources.displayMetrics.density
    val at = IntArray(2)
    r.getLocationOnScreen(at)
    val decor = IntArray(2)
    window.decorView.getLocationOnScreen(decor)
    val t = SystemClock.uptimeMillis()
    val action = if (down) MotionEvent.ACTION_DOWN else MotionEvent.ACTION_UP
    // In the window's coordinates, which are the screen's for a window at the screen's origin.
    val e = MotionEvent.obtain(t, t, action, at[0] - decor[0] + (x * density).toFloat(), at[1] - decor[1] + (y * density).toFloat(), 0)
    window.callback.dispatchTouchEvent(e)
    e.recycle()
    return true
  }

  override fun hit(root: HybridViewSpec, x: Double, y: Double, candidates: Array<HybridViewSpec>): Double {
    val r = (root as? NativeView)?.nativeState?.view ?: return -1.0
    val views = candidates.map { (it as? NativeView)?.nativeState?.view }
    val density = r.resources.displayMetrics.density
    var landed = -1
    views.forEachIndexed { i, v ->
      v?.setOnTouchListener { _, e ->
        if (e.actionMasked == MotionEvent.ACTION_DOWN && landed == -1) landed = i
        true
      }
    }
    val t = SystemClock.uptimeMillis()
    val px = (x * density).toFloat()
    val py = (y * density).toFloat()
    for (action in intArrayOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_CANCEL)) {
      val e = MotionEvent.obtain(t, t, action, px, py, 0)
      r.dispatchTouchEvent(e)
      e.recycle()
    }
    views.forEach { it?.setOnTouchListener(null) }
    return landed.toDouble()
  }

  override fun setHitMode(view: HybridViewSpec, mode: Double): Boolean {
    val target = (view as? NativeView)?.nativeState?.view as? CssHitTarget ?: return false
    target.cssHitMode = mode.toInt()
    return true
  }

  /** iOS's trait collections have no counterpart here. */
  override fun addColorAppearanceTrait(view: HybridViewSpec): Boolean = false

  override fun accessibility(view: HybridViewSpec): String {
    val v = (view as? NativeView)?.nativeState?.view ?: return "null"
    val raw = v.createAccessibilityNodeInfo()
    val info = AccessibilityNodeInfoCompat.wrap(raw)
    val actions = info.actionList.map { it.id }.toSet()
    val range = info.rangeInfo?.let {
      JSONArray(listOf(it.min.toDouble(), it.max.toDouble(), it.current.toDouble()))
    }
    val out = JSONObject()
      .put("platform", "android")
      .put("className", info.className?.toString() ?: JSONObject.NULL)
      .put("roleDescription", info.roleDescription?.toString() ?: JSONObject.NULL)
      .put("contentDescription", info.contentDescription?.toString() ?: JSONObject.NULL)
      .put("stateDescription", info.stateDescription?.toString() ?: JSONObject.NULL)
      .put("hintText", info.hintText?.toString() ?: JSONObject.NULL)
      .put("isHeading", info.isHeading)
      .put("isEnabled", info.isEnabled)
      .put("isClickable", info.isClickable)
      .put("hasClickAction", actions.contains(AccessibilityNodeInfoCompat.ACTION_CLICK))
      .put("isCheckable", info.isCheckable)
      .put("isChecked", info.isChecked)
      .put("isSelected", info.isSelected)
      .put("hasExpandAction", actions.contains(AccessibilityNodeInfoCompat.ACTION_EXPAND))
      .put("hasCollapseAction", actions.contains(AccessibilityNodeInfoCompat.ACTION_COLLAPSE))
      .put("range", range ?: JSONObject.NULL)
      .put("isContentInvalid", info.isContentInvalid)
      .put("isEditable", info.isEditable)
      .put("paneTitle", info.paneTitle?.toString() ?: JSONObject.NULL)
      .put("importantForAccessibility", v.importantForAccessibility)
      .put("isImportantForAccessibility", v.isImportantForAccessibility)
      .put("liveRegion", v.accessibilityLiveRegion)
      .put("screenReaderFocusable", if (Build.VERSION.SDK_INT >= 28) v.isScreenReaderFocusable else info.isScreenReaderFocusable)
      .put("hasDelegate", ViewCompat.getAccessibilityDelegate(v) != null)
      .put("hasFocus", v.hasFocus() || v.findFocus() != null)
      .put("isVisibleToUser", info.isVisibleToUser)
      .put("width", v.width)
      .put("height", v.height)
      .put("viewId", System.identityHashCode(v))
      .put("viewEnabled", v.isEnabled)
    return out.toString()
  }

  /**
   * Into the app's external files directory (`/sdcard/Android/data/<package>/files`), which `adb pull` reads also from
   * a Release app (`run-as` needs a debuggable one); the internal files directory if there is none.
   */
  /**
   * The platform's scrollers behind a view, (for y, for x): the view itself or the first scrolling view below it (a
   * list in a wrapper) — a `ScrollView` with, for x, a `HorizontalScrollView` it holds; a `HorizontalScrollView`; or
   * another scrolling view (`ScrollingView`: a `RecyclerView`), which scrolls both.
   */
  private fun scrollers(view: HybridViewSpec): Pair<View?, View?> {
    val root = (view as? NativeView)?.nativeState?.view ?: return null to null
    val queue = ArrayDeque(listOf(root))
    while (queue.isNotEmpty()) {
      val v = queue.removeFirst()
      when (v) {
        is ScrollView -> return v to (0 until v.childCount).map { v.getChildAt(it) }.firstOrNull { it is HorizontalScrollView }
        is HorizontalScrollView -> return null to v
        is ScrollingView -> return v to v
      }
      if (v is ViewGroup) for (i in 0 until v.childCount) queue.add(v.getChildAt(i))
    }
    return null to null
  }

  /** How far a platform scroller can go along its axis, px: its child's size past its own inside its padding. */
  private fun range(scroller: View?, horizontal: Boolean): Int {
    if (scroller is ScrollingView && scroller !is ScrollView && scroller !is HorizontalScrollView) {
      return if (horizontal) maxOf(0, scroller.computeHorizontalScrollRange() - scroller.computeHorizontalScrollExtent())
      else maxOf(0, scroller.computeVerticalScrollRange() - scroller.computeVerticalScrollExtent())
    }
    val child = (scroller as? ViewGroup)?.takeIf { it.childCount > 0 }?.getChildAt(0) ?: return 0
    return if (horizontal) maxOf(0, child.width - (scroller.width - scroller.paddingLeft - scroller.paddingRight))
    else maxOf(0, child.height - (scroller.height - scroller.paddingTop - scroller.paddingBottom))
  }

  private fun offset(scroller: View?, horizontal: Boolean): Int = when {
    scroller == null -> 0
    scroller is ScrollingView && scroller !is ScrollView && scroller !is HorizontalScrollView ->
      if (horizontal) scroller.computeHorizontalScrollOffset() else scroller.computeVerticalScrollOffset()
    horizontal -> scroller.scrollX
    else -> scroller.scrollY
  }

  override fun scrollState(view: HybridViewSpec): DoubleArray {
    val (vertical, horizontal) = scrollers(view)
    if (vertical == null && horizontal == null) return DoubleArray(0)
    val density = (vertical ?: horizontal)!!.resources.displayMetrics.density.toDouble()
    val pans = { s: View?, h: Boolean ->
      if (s != null && s.isEnabled && (if (h) s.canScrollHorizontally(1) || s.canScrollHorizontally(-1) else s.canScrollVertically(1) || s.canScrollVertically(-1))) 1.0 else 0.0
    }
    return doubleArrayOf(
      offset(horizontal, true) / density, offset(vertical, false) / density,
      range(horizontal, true) / density, range(vertical, false) / density,
      pans(horizontal, true), pans(vertical, false),
    )
  }

  override fun scrollTo(view: HybridViewSpec, x: Double, y: Double, beyond: Boolean): Boolean {
    val (vertical, horizontal) = scrollers(view)
    if (vertical == null && horizontal == null) return false
    val density = (vertical ?: horizontal)!!.resources.displayMetrics.density
    if (vertical != null && vertical === horizontal) {
      // A list scrolls by a distance, not to a place.
      vertical.scrollBy(Math.round(x * density).toInt() - offset(vertical, true), Math.round(y * density).toInt() - offset(vertical, false))
      return true
    }
    // The platform scrollers clamp `scrollTo` to their range themselves.
    vertical?.scrollTo(vertical.scrollX, Math.round(y * density).toInt())
    horizontal?.scrollTo(Math.round(x * density).toInt(), horizontal.scrollY)
    return true
  }

  override fun scrollAnimated(view: HybridViewSpec, x: Double, y: Double): Boolean {
    val (vertical, horizontal) = scrollers(view)
    if (vertical == null && horizontal == null) return false
    val density = (vertical ?: horizontal)!!.resources.displayMetrics.density
    if (vertical != null && vertical === horizontal) {
      // A list (NitroUI's `List`) scrolls by a distance, animated as a fling would: it lays out the cells ahead of
      // where it goes before they are in the window, as a finger's scroll does.
      (vertical as? RecyclerView)?.smoothScrollBy(Math.round(x * density).toInt() - offset(vertical, true), Math.round(y * density).toInt() - offset(vertical, false))
      return vertical is RecyclerView
    }
    (vertical as? ScrollView)?.smoothScrollTo(vertical.scrollX, Math.round(y * density).toInt())
    (horizontal as? HorizontalScrollView)?.smoothScrollTo(Math.round(x * density).toInt(), horizontal.scrollY)
    return true
  }

  override fun write(name: String, contents: String): String {
    val context = AndroidHost.context
    val dir = context.getExternalFilesDir(null) ?: context.filesDir
    val file = File(dir, name)
    // Whole or not at all: a host script polls for the file.
    val partial = File(dir, "$name.partial")
    partial.writeText(contents)
    if (!partial.renameTo(file)) {
      file.delete()
      partial.renameTo(file)
    }
    return file.path
  }

  /** Whether each open section was begun as a trace section (tracing may start or stop in between). */
  private val sections = ArrayList<Boolean>()

  override fun section(name: String, begin: Boolean) {
    if (begin) {
      val on = Trace.isEnabled()
      sections.add(on)
      // Section names are limited to 127 characters.
      if (on) Trace.beginSection(name.take(127))
    } else if (sections.isNotEmpty() && sections.removeAt(sections.size - 1)) {
      Trace.endSection()
    }
  }

  override fun pendingLayout(view: HybridViewSpec): String {
    val root = (view as? NativeView)?.nativeState?.view ?: return "[]"
    val out = JSONArray()
    fun walk(v: View) {
      if (v.visibility == View.GONE) return
      if (v.isLayoutRequested) {
        val o = JSONObject().put("class", v.javaClass.simpleName)
        if (v is TextView) o.put("text", v.text.toString())
        out.put(o)
      }
      if (v is ViewGroup) for (i in 0 until v.childCount) walk(v.getChildAt(i))
    }
    walk(root)
    return out.toString()
  }

  override fun colorSchemeChanged() = CssPaint.traitsChanged()

  /** A typeface's CSS weight (API 28+); before, bold or not. */
  private fun weight(t: Typeface?): Int =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) t?.weight ?: 400 else if (t?.isBold == true) 700 else 400

  private fun color(argb: Int): JSONObject =
    JSONObject()
      .put("rgba", JSONArray(listOf((argb shr 16 and 0xff) / 255.0, (argb shr 8 and 0xff) / 255.0, (argb and 0xff) / 255.0, (argb ushr 24) / 255.0)))
      .put("space", "sRGB")

  /** What nucss's box drawable draws, or `null` when the view's background is not one. */
  private fun box(v: View): JSONObject? {
    val spec = (v.background as? BoxDrawable)?.spec ?: return null
    val out =
      JSONObject()
        .put("background", spec.background?.let(::color) ?: JSONObject.NULL)
        .put("widths", JSONArray(spec.widths))
        .put("styles", JSONArray(spec.borderStyles.map { CssLineStyle.fromCode(it)?.name?.lowercase() ?: "?" }))
        .put("colors", JSONArray(spec.borderColors.map(::color)))
        .put("radii", JSONArray(spec.radii.map { JSONArray(listOf(it.x, it.y)) }))
        .put("layers", spec.layers.size)
    val shadows =
      spec.shadows.mapIndexed { i, s ->
        JSONObject()
          .put("x", s.x.toDouble())
          .put("y", s.y.toDouble())
          .put("blur", s.blur.toDouble())
          .put("spread", s.spread.toDouble())
          .put("inset", s.inset)
          .put("color", color(spec.shadowColors[i]))
      }
    return out.put("shadows", JSONArray(shadows))
  }

  /** NitroUI's own background (its `style` prop): a colour and a corner radius, in dp. */
  private fun platform(v: View, density: Float): JSONObject {
    val out = JSONObject()
    val own = (v.background as? BoxDrawable)?.drawable ?: v.background
    when (own) {
      is ColorDrawable -> out.put("background", color(own.color))
      is GradientDrawable -> own.color?.defaultColor?.let { out.put("background", color(it)) }
    }
    (v.tag as? ViewState)?.let { out.put("cornerRadius", it.cornerRadius) }
    out.put("clipToOutline", v.clipToOutline)
    return out
  }

  /**
   * The view's matrix in dp from its top left (x, y and w rows of the plane z = 0), or `null` for none: its translation,
   * rotation and scale (`getMatrix`), then its animation matrix, as the render node composes them.
   */
  private fun plane(v: View, density: Float): JSONArray? {
    val m = Matrix(v.matrix)
    if (Build.VERSION.SDK_INT >= 29) v.animationMatrix?.let(m::preConcat)
    if (m.isIdentity) return null
    val px = FloatArray(9).also(m::getValues)
    // S⁻¹ · M · S with S = scale(density): translations in dp, the perspective row per dp.
    val d = density.toDouble()
    val dp =
      doubleArrayOf(
        px[0].toDouble(), px[1].toDouble(), px[2] / d,
        px[3].toDouble(), px[4].toDouble(), px[5] / d,
        px[6] * d, px[7] * d, px[8].toDouble(),
      )
    return JSONArray(dp.toList())
  }

  private fun describe(v: View, density: Float): JSONObject {
    val dp = { px: Number -> px.toDouble() / density }
    val out =
      JSONObject()
        .put("class", v.javaClass.simpleName)
        .put("frame", JSONArray(listOf(dp(v.left), dp(v.top), dp(v.width), dp(v.height))))
        .put("bounds", JSONArray(listOf(0.0, 0.0, dp(v.width), dp(v.height))))
        .put("center", JSONArray(listOf(dp(v.left + v.width / 2.0), dp(v.top + v.height / 2.0))))
        .put("alpha", v.alpha.toDouble())
    val android =
      JSONObject()
        .put("platform", platform(v, density))
        .put("box", box(v) ?: JSONObject.NULL)
        .put("elevation", dp(v.elevation))
        .put("rotation", v.rotation.toDouble())
        .put("scale", JSONArray(listOf(v.scaleX.toDouble(), v.scaleY.toDouble())))
        .put("translation", JSONArray(listOf(dp(v.translationX), dp(v.translationY))))
    plane(v, density)?.let { android.put("matrix", it) }
    CssPaint.existing(v)?.transformOrigin?.takeIf { it.isNotEmpty() }?.let { o -> android.put("origin", JSONArray(o.map { it.toDouble() })) }
    out.put("android", android)
    if (v is TextView) {
      val textLayout = v.layout ?: run { if (v.width > 0) v.onPreDraw(); v.layout }
      out.put(
        "text",
        JSONObject()
          .put("string", v.text.toString())
          .put("pointSize", dp(v.textSize))
          .put("cssWeight", weight(v.typeface))
          .put("weight", 0)
          .put("italic", v.typeface?.isItalic ?: false)
          .put("color", color(v.currentTextColor))
          .put("alignment", v.textAlignment)
          .put("textDirection", v.textDirection)
          .put("paragraphDirection", textLayout?.getParagraphDirection(0) ?: 0)
          // The spans of the text shown (0: a plain string; nucss's own text carries its marker span).
          .put("spans", (v.text as? Spanned)?.let { it.getSpans(0, it.length, Any::class.java).size } ?: 0)
          .put("runs", textRuns(v, density)),
      )
    }
    if (v is ViewGroup && v.childCount > 0) {
      out.put("children", JSONArray((0 until v.childCount).map { describe(v.getChildAt(it), density) }))
    }
    if (v is CssViewGroup) {
      v.dropShadowDrawer?.takeIf { it.active }?.let { d ->
        out.put("dropShadowPath", d.lastPath)
        out.put("dropShadowAnalyticalDraws", d.analyticalDraws)
        out.put("dropShadowAnalyticalBlurs", d.analyticalBlurs)
        out.put("dropShadowDynamicDraws", d.dynamicDraws)
      }
    }
    return out
  }

  /**
   * A label's text by range of equal character styles, as it is drawn: the label's paint with the spans of the range
   * applied. Where a text's runs (nested texts) show; the fields of the iOS probe's `runs`.
   */
  private fun textRuns(v: TextView, density: Float): JSONArray {
    val out = JSONArray()
    val text = v.text ?: return out
    val spanned = text as? Spanned
    var at = 0
    while (at < text.length) {
      val end = spanned?.nextSpanTransition(at, text.length, android.text.style.CharacterStyle::class.java) ?: text.length
      val paint = android.text.TextPaint(v.paint)
      paint.color = v.currentTextColor
      spanned?.getSpans(at, end, android.text.style.CharacterStyle::class.java)?.forEach { it.updateDrawState(paint) }
      val run =
        JSONObject()
          .put("start", at)
          .put("end", end)
          .put("pointSize", (paint.textSize / density).toDouble())
          .put("weight", weight(paint.typeface))
          .put("italic", paint.typeface?.isItalic ?: false)
          .put("color", color(paint.color))
      if (paint.bgColor != 0) run.put("background", color(paint.bgColor))
      // A line in a color of its own is drawn only with a thickness (the TextPaint's fields, not the font's getter).
      val ownLine = Build.VERSION.SDK_INT >= 29 && paint.underlineColor != 0 && paint.underlineThickness > 0f
      if (paint.isUnderlineText || ownLine) run.put("underline", true)
      if (paint.isStrikeThruText) run.put("strike", true)
      out.put(run)
      at = end
    }
    return out
  }

  companion object : HybridCssProbeSpec.Companion {
    override fun constructor() = HybridCssProbe()
  }
}

/**
 * The engine's trace, in an engine built with its `trace` feature (`android/jni/ProbeJni.cpp`, linked into NitroUI's
 * runtime library with the engine): its stage-wide phases become `android.os.Trace` sections (`nucss engine
 * <phase>`), its phase report is taken as JSON. In an engine built for users there is nothing to find: both are no-ops.
 */
@DoNotStrip
@Keep
internal object ProbeNative {
  private var installed = false

  fun installHooks() {
    if (installed) return
    installed = true
    installHooksNative()
  }

  @JvmStatic private external fun installHooksNative()

  /** The engine's phases and counters since the last call, or `null` without a `trace` engine. */
  @JvmStatic external fun takeTrace(): String?

  /** `nuc_node_measure` on the node at `node`: `[width, height]`, or empty for a node without a measure function. */
  @JvmStatic external fun measure(node: Long, width: Float, widthMode: Int, height: Float, heightMode: Int): FloatArray
}
