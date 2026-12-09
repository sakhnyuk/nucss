package com.nucss.rnlite

import android.app.Activity
import android.content.ComponentCallbacks
import android.content.Context
import android.content.res.Configuration
import android.content.res.Resources
import android.os.Build
import android.view.View
import android.view.ViewTreeObserver
import android.view.WindowInsets
import com.facebook.react.bridge.LifecycleEventListener
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.bridge.UiThreadUtil
import java.lang.ref.WeakReference
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.cbrt
import kotlin.math.max
import kotlin.math.pow
import kotlin.math.roundToInt

/**
 * Android Material 3 Color Roles (`0..=25` matching `crates/css-schema/src/style.rs` &
 * `docs/JS-VALUES.md`) and non-destructive WindowInsets Safe Area observer.
 *
 * Role resolution hierarchy:
 * - API 34+: system Material 3 role colors (`android.R.color.system_<role>_light` / `_dark`)
 * - API 31–33: dynamic tonal palettes (`system_accent1_*`, `system_neutral1_*`, `system_neutral2_*`)
 *   with CIELAB (D65) tone interpolation for intermediate steps
 * - API 24–30: Material 3 baseline scheme + iOS 17 fixed colors for named hues (`16..=23`)
 *
 * Safe Area observation:
 * - NEVER replaces `decorView.setOnApplyWindowInsetsListener(...)` (preserves compatibility with
 *   `react-native-safe-area-context` and React Native edge-to-edge).
 * - Passively reads `decorView.rootWindowInsets` via `OnGlobalLayoutListener` +
 *   `ComponentCallbacks.onConfigurationChanged` with float deduplication and `WeakReference`s.
 */
internal object NucColorRoles {

  enum class M3(
    val palette: Palette,
    val lightTone: Int,
    val darkTone: Int,
    val baselineLight: Int,
    val baselineDark: Int,
  ) {
    PRIMARY(Palette.PRIMARY, 40, 80, 0xFF6750A4.toInt(), 0xFFD0BCFF.toInt()),
    ON_PRIMARY(Palette.PRIMARY, 100, 20, 0xFFFFFFFF.toInt(), 0xFF381E72.toInt()),
    ON_SURFACE(Palette.NEUTRAL, 10, 90, 0xFF1D1B20.toInt(), 0xFFE6E0E9.toInt()),
    ON_SURFACE_VARIANT(Palette.NEUTRAL_VARIANT, 30, 80, 0xFF49454F.toInt(), 0xFFCAC4D0.toInt()),
    OUTLINE(Palette.NEUTRAL_VARIANT, 50, 60, 0xFF79747E.toInt(), 0xFF938F99.toInt()),
    OUTLINE_VARIANT(Palette.NEUTRAL_VARIANT, 80, 30, 0xFFCAC4D0.toInt(), 0xFF49454F.toInt()),
    SURFACE(Palette.NEUTRAL, 98, 6, 0xFFFEF7FF.toInt(), 0xFF141218.toInt()),
    SURFACE_BRIGHT(Palette.NEUTRAL, 98, 24, 0xFFFEF7FF.toInt(), 0xFF3B383E.toInt()),
    SURFACE_CONTAINER(Palette.NEUTRAL, 94, 12, 0xFFF3EDF7.toInt(), 0xFF211F26.toInt()),
    SURFACE_CONTAINER_HIGH(Palette.NEUTRAL, 92, 17, 0xFFECE6F0.toInt(), 0xFF2B2930.toInt()),
    SURFACE_CONTAINER_HIGHEST(Palette.NEUTRAL, 90, 22, 0xFFE6E0E9.toInt(), 0xFF36343B.toInt()),
    ERROR(Palette.ERROR, 40, 80, 0xFFB3261E.toInt(), 0xFFF2B8B5.toInt()),
  }

  enum class Palette { PRIMARY, NEUTRAL, NEUTRAL_VARIANT, ERROR }

  private sealed interface Role {
    data class Material(val m3: M3, val alpha: Double = 1.0) : Role
    data class Fixed(val light: Int, val dark: Int) : Role
  }

  private fun rgba(r: Int, g: Int, b: Int, a: Double): Int =
    ((a * 255.0).toInt().coerceIn(0, 255) shl 24) or (r shl 16) or (g shl 8) or b

  private val ROLES: List<Role> = listOf(
    Role.Material(M3.ON_SURFACE),                                      // 0  --label
    Role.Material(M3.ON_SURFACE_VARIANT),                              // 1  --secondary-label
    Role.Material(M3.ON_SURFACE, 0.38),                                // 2  --tertiary-label
    Role.Material(M3.ON_SURFACE, 0.12),                                // 3  --quaternary-label
    Role.Material(M3.ON_SURFACE_VARIANT),                              // 4  --placeholder
    Role.Material(M3.PRIMARY),                                         // 5  --link
    Role.Material(M3.PRIMARY),                                         // 6  --accent
    Role.Material(M3.OUTLINE_VARIANT),                                 // 7  --separator
    Role.Material(M3.SURFACE),                                         // 8  --background
    Role.Material(M3.SURFACE_CONTAINER),                               // 9  --secondary-background
    Role.Material(M3.SURFACE_CONTAINER_HIGH),                          // 10 --tertiary-background
    Role.Material(M3.SURFACE_CONTAINER),                               // 11 --grouped-background
    Role.Material(M3.SURFACE_BRIGHT),                                  // 12 --secondary-grouped-background
    Role.Material(M3.SURFACE_CONTAINER_HIGHEST),                       // 13 --fill
    Role.Material(M3.SURFACE_CONTAINER_HIGH),                          // 14 --secondary-fill
    Role.Material(M3.ERROR),                                           // 15 --system-red
    Role.Fixed(rgba(255, 149, 0, 1.0), rgba(255, 159, 10, 1.0)),       // 16 --system-orange
    Role.Fixed(rgba(255, 204, 0, 1.0), rgba(255, 214, 10, 1.0)),       // 17 --system-yellow
    Role.Fixed(rgba(52, 199, 89, 1.0), rgba(48, 209, 88, 1.0)),        // 18 --system-green
    Role.Fixed(rgba(48, 176, 199, 1.0), rgba(64, 200, 224, 1.0)),      // 19 --system-teal
    Role.Fixed(rgba(0, 122, 255, 1.0), rgba(10, 132, 255, 1.0)),       // 20 --system-blue
    Role.Fixed(rgba(88, 86, 214, 1.0), rgba(94, 92, 230, 1.0)),        // 21 --system-indigo
    Role.Fixed(rgba(175, 82, 222, 1.0), rgba(191, 90, 242, 1.0)),      // 22 --system-purple
    Role.Fixed(rgba(255, 45, 85, 1.0), rgba(255, 55, 95, 1.0)),        // 23 --system-pink
    Role.Material(M3.OUTLINE),                                         // 24 --system-gray
    Role.Material(M3.ON_PRIMARY),                                      // 25 --on-accent
  )

  private val STEPS: List<Pair<Int, Int>> = listOf(
    100 to 0, 99 to 10, 95 to 50, 90 to 100, 80 to 200, 70 to 300,
    60 to 400, 50 to 500, 40 to 600, 30 to 700, 20 to 800, 10 to 900, 0 to 1000,
  )

  fun resolveRoles(context: Context, dark: Boolean): IntArray {
    val appCtx = context.applicationContext ?: context
    return IntArray(ROLES.size) { code ->
      when (val role = ROLES[code]) {
        is Role.Fixed -> if (dark) role.dark else role.light
        is Role.Material -> withAlpha(resolveMaterial(appCtx, role.m3, dark), role.alpha)
      }
    }
  }

  private fun resolveMaterial(context: Context, m3: M3, dark: Boolean): Int {
    systemRoleColor(context, m3, dark)?.let { return it }
    val targetTone = if (dark) m3.darkTone else m3.lightTone
    dynamicToneColor(context, m3.palette, targetTone)?.let { return it }
    return if (dark) m3.baselineDark else m3.baselineLight
  }

  private fun systemRoleColor(context: Context, m3: M3, dark: Boolean): Int? {
    if (Build.VERSION.SDK_INT < 34) return null
    val id = when (m3) {
      M3.PRIMARY -> if (dark) android.R.color.system_primary_dark else android.R.color.system_primary_light
      M3.ON_PRIMARY -> if (dark) android.R.color.system_on_primary_dark else android.R.color.system_on_primary_light
      M3.ON_SURFACE -> if (dark) android.R.color.system_on_surface_dark else android.R.color.system_on_surface_light
      M3.ON_SURFACE_VARIANT -> if (dark) android.R.color.system_on_surface_variant_dark else android.R.color.system_on_surface_variant_light
      M3.OUTLINE -> if (dark) android.R.color.system_outline_dark else android.R.color.system_outline_light
      M3.OUTLINE_VARIANT -> if (dark) android.R.color.system_outline_variant_dark else android.R.color.system_outline_variant_light
      M3.SURFACE -> if (dark) android.R.color.system_surface_dark else android.R.color.system_surface_light
      M3.SURFACE_BRIGHT -> if (dark) android.R.color.system_surface_bright_dark else android.R.color.system_surface_bright_light
      M3.SURFACE_CONTAINER -> if (dark) android.R.color.system_surface_container_dark else android.R.color.system_surface_container_light
      M3.SURFACE_CONTAINER_HIGH -> if (dark) android.R.color.system_surface_container_high_dark else android.R.color.system_surface_container_high_light
      M3.SURFACE_CONTAINER_HIGHEST -> if (dark) android.R.color.system_surface_container_highest_dark else android.R.color.system_surface_container_highest_light
      M3.ERROR -> if (dark) android.R.color.system_error_dark else android.R.color.system_error_light
    }
    return try {
      context.getColor(id)
    } catch (_: Resources.NotFoundException) {
      null
    }
  }

  private fun paletteStepColor(context: Context, palette: Palette, step: Int): Int? {
    if (Build.VERSION.SDK_INT < 31) return null
    val prefix = when (palette) {
      Palette.PRIMARY -> "system_accent1_"
      Palette.NEUTRAL -> "system_neutral1_"
      Palette.NEUTRAL_VARIANT -> "system_neutral2_"
      Palette.ERROR -> return null
    }
    @Suppress("DiscouragedApi")
    val id = context.resources.getIdentifier(prefix + step, "color", "android")
    if (id == 0) return null
    return try {
      context.getColor(id)
    } catch (_: Resources.NotFoundException) {
      null
    }
  }

  private fun dynamicToneColor(context: Context, palette: Palette, tone: Int): Int? {
    STEPS.firstOrNull { it.first == tone }?.let {
      return paletteStepColor(context, palette, it.second)
    }
    val above = STEPS.last { it.first > tone }
    val below = STEPS.first { it.first < tone }
    val a = paletteStepColor(context, palette, above.second) ?: return null
    val b = paletteStepColor(context, palette, below.second) ?: return null
    val t = (above.first - tone).toDouble() / (above.first - below.first)
    return Lab.mix(a, b, t)
  }

  private fun withAlpha(argb: Int, alpha: Double): Int {
    if (alpha >= 1.0) return argb
    val a = (((argb ushr 24) and 0xff) * alpha).roundToInt().coerceIn(0, 255)
    return (a shl 24) or (argb and 0x00ffffff)
  }

  private object Lab {
    private const val XN = 0.95047
    private const val YN = 1.0
    private const val ZN = 1.08883

    private fun lin(c: Int): Double {
      val v = c / 255.0
      return if (v <= 0.04045) v / 12.92 else ((v + 0.055) / 1.055).pow(2.4)
    }

    private fun enc(v: Double): Int {
      val c = if (v <= 0.0031308) 12.92 * v else 1.055 * v.pow(1.0 / 2.4) - 0.055
      return (c.coerceIn(0.0, 1.0) * 255.0).roundToInt()
    }

    private fun f(t: Double): Double =
      if (t > 216.0 / 24389.0) cbrt(t) else (24389.0 / 27.0 * t + 16.0) / 116.0

    private fun fInv(t: Double): Double =
      if (t * t * t > 216.0 / 24389.0) t * t * t else (116.0 * t - 16.0) / (24389.0 / 27.0)

    private fun of(argb: Int): DoubleArray {
      val r = lin((argb shr 16) and 0xff)
      val g = lin((argb shr 8) and 0xff)
      val b = lin(argb and 0xff)
      val x = 0.4124564 * r + 0.3575761 * g + 0.1804375 * b
      val y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b
      val z = 0.0193339 * r + 0.1191920 * g + 0.9503041 * b
      val fx = f(x / XN)
      val fy = f(y / YN)
      val fz = f(z / ZN)
      return doubleArrayOf(116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz))
    }

    private fun toArgb(lab: DoubleArray): Int {
      val fy = (lab[0] + 16.0) / 116.0
      val fx = fy + lab[1] / 500.0
      val fz = fy - lab[2] / 200.0
      val x = XN * fInv(fx)
      val y = YN * fInv(fy)
      val z = ZN * fInv(fz)
      val r = 3.2404542 * x - 1.5371385 * y - 0.4985314 * z
      val g = -0.9692660 * x + 1.8760108 * y + 0.0415560 * z
      val b = 0.0556434 * x - 0.2040259 * y + 1.0572252 * z
      return (0xff shl 24) or (enc(r) shl 16) or (enc(g) shl 8) or enc(b)
    }

    fun mix(a: Int, b: Int, t: Double): Int {
      val la = of(a)
      val lb = of(b)
      return toArgb(DoubleArray(3) { la[it] + (lb[it] - la[it]) * t })
    }
  }
}

/**
 * Observes Android configuration changes (dynamic Material 3 color roles) and WindowInsets
 * (non-destructively via `decorView.rootWindowInsets`) with `WeakReference`s and float deduplication.
 */
internal class NucAndroidEnvironmentObserver(
  private val reactContext: ReactApplicationContext,
  private val onColorRoles: (dark: Boolean, roles: IntArray) -> Unit,
  private val onSafeAreaInsets: (top: Float, right: Float, bottom: Float, left: Float) -> Unit,
) : LifecycleEventListener, ComponentCallbacks {

  private val started = AtomicBoolean(false)

  private var decorViewRef: WeakReference<View>? = null
  private var globalLayoutListener: ViewTreeObserver.OnGlobalLayoutListener? = null

  private var hasInsets = false
  private var lastTop = 0f
  private var lastRight = 0f
  private var lastBottom = 0f
  private var lastLeft = 0f

  fun start() {
    if (!started.compareAndSet(false, true)) {
      syncColorRoles()
      UiThreadUtil.runOnUiThread { attachToCurrentActivity() }
      return
    }
    syncColorRoles()
    try {
      reactContext.applicationContext.registerComponentCallbacks(this)
    } catch (_: Throwable) {
      // Ignore if applicationContext is unavailable in headless environments.
    }
    reactContext.addLifecycleEventListener(this)
    UiThreadUtil.runOnUiThread { attachToCurrentActivity() }
  }

  fun stop() {
    if (!started.compareAndSet(true, false)) return
    try {
      reactContext.applicationContext.unregisterComponentCallbacks(this)
    } catch (_: Throwable) {
      // Ignore unregister errors.
    }
    try {
      reactContext.removeLifecycleEventListener(this)
    } catch (_: Throwable) {
      // Ignore lifecycle listener removal errors.
    }
    UiThreadUtil.runOnUiThread { detachDecorObserver() }
  }

  private fun syncColorRoles() {
    if (!started.get()) return
    val ctx = reactContext.applicationContext ?: reactContext
    try {
      onColorRoles(false, NucColorRoles.resolveRoles(ctx, dark = false))
      onColorRoles(true, NucColorRoles.resolveRoles(ctx, dark = true))
    } catch (_: Throwable) {
      // Ignore transient resource resolution failures during teardown.
    }
  }

  private fun attachToCurrentActivity() {
    if (!started.get()) return
    val activity: Activity = reactContext.currentActivity ?: return
    val decorView = activity.window?.decorView ?: return

    if (decorViewRef?.get() !== decorView) {
      detachDecorObserver()
      val weakDecor = WeakReference(decorView)
      val listener = ViewTreeObserver.OnGlobalLayoutListener {
        val v = weakDecor.get()
        if (v != null && started.get()) {
          readAndPushSafeArea(v)
        }
      }
      decorViewRef = weakDecor
      globalLayoutListener = listener
      decorView.viewTreeObserver.addOnGlobalLayoutListener(listener)
    }
    readAndPushSafeArea(decorView)
  }

  private fun detachDecorObserver() {
    val decorView = decorViewRef?.get()
    val listener = globalLayoutListener
    if (decorView != null && listener != null) {
      val vto = decorView.viewTreeObserver
      if (vto.isAlive) {
        vto.removeOnGlobalLayoutListener(listener)
      }
    }
    decorViewRef = null
    globalLayoutListener = null
  }

  private fun readAndPushSafeArea(decorView: View) {
    val insets = decorView.rootWindowInsets ?: return
    val density = decorView.resources.displayMetrics.density
    if (density <= 0f) return

    val topPx: Int
    val rightPx: Int
    val bottomPx: Int
    val leftPx: Int

    if (Build.VERSION.SDK_INT >= 30) {
      val sys = insets.getInsets(
        WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout(),
      )
      topPx = sys.top
      rightPx = sys.right
      bottomPx = sys.bottom
      leftPx = sys.left
    } else if (Build.VERSION.SDK_INT >= 28) {
      @Suppress("DEPRECATION")
      val cutout = insets.displayCutout
      @Suppress("DEPRECATION")
      topPx = max(insets.systemWindowInsetTop, cutout?.safeInsetTop ?: 0)
      @Suppress("DEPRECATION")
      rightPx = max(insets.systemWindowInsetRight, cutout?.safeInsetRight ?: 0)
      @Suppress("DEPRECATION")
      bottomPx = max(insets.systemWindowInsetBottom, cutout?.safeInsetBottom ?: 0)
      @Suppress("DEPRECATION")
      leftPx = max(insets.systemWindowInsetLeft, cutout?.safeInsetLeft ?: 0)
    } else {
      @Suppress("DEPRECATION")
      topPx = insets.systemWindowInsetTop
      @Suppress("DEPRECATION")
      rightPx = insets.systemWindowInsetRight
      @Suppress("DEPRECATION")
      bottomPx = insets.systemWindowInsetBottom
      @Suppress("DEPRECATION")
      leftPx = insets.systemWindowInsetLeft
    }

    val top = topPx / density
    val right = rightPx / density
    val bottom = bottomPx / density
    val left = leftPx / density

    if (hasInsets && top == lastTop && right == lastRight &&
      bottom == lastBottom && left == lastLeft
    ) {
      return
    }
    hasInsets = true
    lastTop = top
    lastRight = right
    lastBottom = bottom
    lastLeft = left
    onSafeAreaInsets(top, right, bottom, left)
  }

  override fun onHostResume() {
    syncColorRoles()
    UiThreadUtil.runOnUiThread { attachToCurrentActivity() }
  }

  override fun onHostPause() {
    // Keep observer attached while paused; cleaned up on destroy/uninstall.
  }

  override fun onHostDestroy() {
    detachDecorObserver()
  }

  override fun onConfigurationChanged(newConfig: Configuration) {
    syncColorRoles()
    UiThreadUtil.runOnUiThread {
      val decorView = decorViewRef?.get()
      if (decorView != null && started.get()) {
        readAndPushSafeArea(decorView)
      } else {
        attachToCurrentActivity()
      }
    }
  }

  override fun onLowMemory() {
    // No caches to clear.
  }
}
