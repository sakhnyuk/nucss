package com.margelo.nitro.css

import android.content.Context
import android.content.res.Configuration
import android.content.res.Resources
import android.graphics.Color
import android.graphics.ColorSpace
import android.os.Build
import android.view.View
import com.margelo.nitro.css.paint.CssColorScheme
import com.margelo.nitro.css.paint.ChannelInstruction
import com.margelo.nitro.css.paint.ColorInSpace
import com.margelo.nitro.css.paint.ColorMath
import com.margelo.nitro.css.paint.ColorSetEntry
import com.margelo.nitro.css.paint.ColorSpaceCode
import com.margelo.nitro.css.paint.ColorWire
import com.margelo.nitro.css.paint.HueMethod
import com.margelo.nitro.css.paint.MaterialRoles
import com.margelo.nitro.css.paint.ProgramOp
import com.margelo.nitro.css.paint.StyleValue

/**
 * Color values on Android, the logic of `ios/Paint/Colors.swift`: roles, `ColorSet` per scheme,
 * `color-mix()` and relative colors evaluated with [ColorMath].
 *
 * Differences from iOS, by platform:
 * - A color is resolved when it is applied, for the scheme the view has then ([Traits]); a painted
 *   view is resolved again when the configuration changes (`CssPaint.traitsChanged`), where iOS
 *   hands UIKit a dynamic color.
 * - Roles are the stylesheet's semantic colors (`--label`, `--accent`, …) as Material 3 colors, the system's dynamic
 *   ones where it has them ([MaterialRoles]; docs/JS-VALUES.md). The `more` contrast entry of a `ColorSet` is never
 *   picked (no public high-contrast flag for apps before API 34); Android 14's own role colors follow the system's
 *   contrast setting.
 * - Colors are sRGB ints: a display-p3 color (`P3`, or an expression that leaves sRGB) is converted to
 *   sRGB, clipped; iOS draws it in display-p3.
 */
internal object Colors {
  /** What a color is resolved against: the scheme, and the role colors of the device in it (by `ColorRole` code). */
  class Traits(val dark: Boolean, val roles: IntArray)

  /** Per scheme, until the configuration changes ([invalidate]): every view of the app shares them. */
  private val cache = arrayOfNulls<Traits>(2)

  /** The application, once a view was seen: what the values JS reads are resolved with ([NucNative.resolveColor]). */
  @Volatile var appContext: Context? = null
    private set

  /** Active views with an explicit CSS `color-scheme` override; zero skips the ancestor walk in [traits]. */
  internal var colorSchemeOverrides: Int = 0

  fun traits(view: View): Traits {
    if (appContext == null) appContext = view.context.applicationContext
    // `color-scheme` of the view or its nearest ancestor that sets one (style 79): light or dark forced, or the
    // system's again.
    if (colorSchemeOverrides > 0) {
      var v: View? = view
      while (v != null) {
        when (CssPaint.existing(v)?.scheme) {
          CssColorScheme.LIGHT.code -> return traits(view.context, false)
          CssColorScheme.DARK.code -> return traits(view.context, true)
          CssColorScheme.FOLLOW.code -> break
        }
        v = v.parent as? View
      }
    }
    // The scheme of the view's context, not of `view.resources`: a View keeps the Resources it was created with,
    // and NitroUI moves its views to a recreated Activity (a night mode switch) behind a context wrapper whose
    // base is the current Activity.
    val night = view.context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
    return traits(view.context, night == Configuration.UI_MODE_NIGHT_YES)
  }

  fun traits(context: Context, dark: Boolean): Traits {
    val i = if (dark) 1 else 0
    return cache[i] ?: Traits(dark, MaterialRoles.colors(SystemColors(context.applicationContext), dark)).also { cache[i] = it }
  }

  /** The configuration changed: new dynamic colors, perhaps. */
  fun invalidate() {
    cache.fill(null)
  }

  /** The device's Material colors: its role colors (API 34+), its tonal palettes (API 31+). */
  private class SystemColors(private val context: Context) : MaterialRoles.Source {
    override fun role(m3: MaterialRoles.M3, dark: Boolean): Int? {
      if (Build.VERSION.SDK_INT < 34) return null
      val id =
        when (m3) {
          MaterialRoles.M3.PRIMARY -> if (dark) android.R.color.system_primary_dark else android.R.color.system_primary_light
          MaterialRoles.M3.ON_PRIMARY -> if (dark) android.R.color.system_on_primary_dark else android.R.color.system_on_primary_light
          MaterialRoles.M3.ON_SURFACE -> if (dark) android.R.color.system_on_surface_dark else android.R.color.system_on_surface_light
          MaterialRoles.M3.ON_SURFACE_VARIANT ->
            if (dark) android.R.color.system_on_surface_variant_dark else android.R.color.system_on_surface_variant_light
          MaterialRoles.M3.OUTLINE -> if (dark) android.R.color.system_outline_dark else android.R.color.system_outline_light
          MaterialRoles.M3.OUTLINE_VARIANT ->
            if (dark) android.R.color.system_outline_variant_dark else android.R.color.system_outline_variant_light
          MaterialRoles.M3.SURFACE -> if (dark) android.R.color.system_surface_dark else android.R.color.system_surface_light
          MaterialRoles.M3.SURFACE_BRIGHT ->
            if (dark) android.R.color.system_surface_bright_dark else android.R.color.system_surface_bright_light
          MaterialRoles.M3.SURFACE_CONTAINER ->
            if (dark) android.R.color.system_surface_container_dark else android.R.color.system_surface_container_light
          MaterialRoles.M3.SURFACE_CONTAINER_HIGH ->
            if (dark) android.R.color.system_surface_container_high_dark else android.R.color.system_surface_container_high_light
          MaterialRoles.M3.SURFACE_CONTAINER_HIGHEST ->
            if (dark) android.R.color.system_surface_container_highest_dark else android.R.color.system_surface_container_highest_light
          MaterialRoles.M3.ERROR -> if (dark) android.R.color.system_error_dark else android.R.color.system_error_light
        }
      return try {
        context.getColor(id)
      } catch (_: Resources.NotFoundException) {
        null
      }
    }

    override fun step(palette: MaterialRoles.Palette, step: Int): Int? {
      if (Build.VERSION.SDK_INT < 31) return null
      val prefix =
        when (palette) {
          MaterialRoles.Palette.PRIMARY -> "system_accent1_"
          MaterialRoles.Palette.NEUTRAL -> "system_neutral1_"
          MaterialRoles.Palette.NEUTRAL_VARIANT -> "system_neutral2_"
          MaterialRoles.Palette.ERROR -> return null
        }
      @Suppress("DiscouragedApi")
      val id = context.resources.getIdentifier(prefix + step, "color", "android")
      return if (id == 0) null else context.getColor(id)
    }
  }

  /** A color style value as an ARGB int; `null` for `null` (the platform's) or an unknown role. */
  fun color(v: StyleValue, traits: Traits): Int? =
    when (v) {
      is StyleValue.Rgba -> Color.argb(v.a, v.r, v.g, v.b)
      is StyleValue.P3 -> p3(v.r.toDouble(), v.g.toDouble(), v.b.toDouble(), v.a.toDouble())
      is StyleValue.ColorRole -> role(v.code, traits)
      is StyleValue.ColorSet -> color(ColorSetEntry.pick(v.entries, scheme(traits), ColorSetEntry.NO_PREFERENCE), traits)
      is StyleValue.Mix,
      is StyleValue.From -> resolve(v, traits) ?: Color.TRANSPARENT
      else -> null
    }

  private fun scheme(traits: Traits): Int = if (traits.dark) ColorSetEntry.DARK else ColorSetEntry.LIGHT

  private fun p3(r: Double, g: Double, b: Double, a: Double): Int {
    val c = Color.valueOf(r.toFloat(), g.toFloat(), b.toFloat(), a.toFloat(), ColorSpace.get(ColorSpace.Named.DISPLAY_P3))
    return c.convert(ColorSpace.get(ColorSpace.Named.SRGB)).toArgb()
  }

  fun role(code: Int, traits: Traits): Int? = traits.roles.getOrNull(code)

  /** `Mix` and `From` (and any color) under `traits`, through [ColorMath]. */
  private fun resolve(v: StyleValue, traits: Traits): Int? {
    val c = channels(v, traits) ?: return null
    return when (val w = ColorMath.toWire(c.space, c.channels)) {
      is ColorWire.Rgba -> Color.argb(w.a, w.r, w.g, w.b)
      is ColorWire.P3 -> p3(w.r, w.g, w.b, w.a)
    }
  }

  private fun channels(v: StyleValue, traits: Traits): ColorInSpace? =
    when (v) {
      is StyleValue.Rgba -> ColorInSpace(ColorSpaceCode.SRGB, ColorMath.srgb8(v.r, v.g, v.b, v.a))
      is StyleValue.P3 ->
        ColorInSpace(ColorSpaceCode.DISPLAY_P3, ColorMath.p3(v.r.toDouble(), v.g.toDouble(), v.b.toDouble(), v.a.toDouble()))
      is StyleValue.ColorRole -> role(v.code, traits)?.let { srgbOf(it) }
      is StyleValue.ColorSet -> channels(ColorSetEntry.pick(v.entries, scheme(traits), ColorSetEntry.NO_PREFERENCE), traits)
      is StyleValue.Mix -> {
        val m = v.mix
        val a = channels(m.a, traits)
        val b = channels(m.b, traits)
        if (a == null || b == null) null
        else {
          val space = ColorSpaceCode.fromWire(m.space)
          val out = ColorMath.mix(space, HueMethod.fromWire(m.hue), a, b, m.share.toDouble(), m.alpha.toDouble())
          ColorInSpace(space, out)
        }
      }
      is StyleValue.From -> {
        val f = v.from
        channels(f.origin, traits)?.let { origin -> ColorMath.relative(f.model, origin, f.channels.map { p -> p.map(::program) }) }
      }
      else -> null
    }

  private fun srgbOf(argb: Int): ColorInSpace =
    ColorInSpace(ColorSpaceCode.SRGB, ColorMath.srgb8(Color.red(argb), Color.green(argb), Color.blue(argb), Color.alpha(argb)))

  private fun program(i: ChannelInstruction): ProgramOp =
    when (i) {
      is ChannelInstruction.Channel -> ProgramOp.Channel(i.index)
      is ChannelInstruction.Number -> ProgramOp.Number(i.value)
      is ChannelInstruction.Apply -> ProgramOp.Op(i.op.code)
    }
}
