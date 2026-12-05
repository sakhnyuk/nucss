package com.margelo.nitro.css.paint

/**
 * The stylesheet's color roles (`ColorRole` codes, crates/css-schema/src/style.rs) as Material 3 colors: each role is
 * a Material 3 color role (docs/JS-VALUES.md, "Roles on Android"), taken from where the system has it —
 *
 * - API 34+: the system's own role colors (`android.R.color.system_<role>_light` / `_dark`), from the wallpaper;
 * - API 31–33: the role's tone of the system's dynamic tonal palettes (`system_accent1_*`, `system_neutral1_*`,
 *   `system_neutral2_*`). A palette has 13 steps (tones 100, 99, 95, 90, 80 … 10, 0); a tone between two steps
 *   (the surface containers' 94, 92, 6, 12, 17, 22, 24) is interpolated in CIELAB between them: a Material tone is
 *   CIELAB L*, and a palette's steps share its hue and chroma;
 * - below: Material 3's baseline scheme, the values of Compose Material 3's `ColorLightTokens` / `ColorDarkTokens`
 *   (androidx-main, tokens v0_210, read 2026-12-04).
 *
 * The roles named by a hue (`system-orange` … `system-pink`) keep the iOS 17 values: Material has no role for a named
 * hue, and `system-blue` stays blue whatever the wallpaper. `system-red` is Material's `error`, `system-gray` its
 * `outline`.
 *
 * Pure Kotlin (JVM tests): the system's colors come in through [Source].
 */
object MaterialRoles {
  /** The Material 3 roles the color roles use, each with its tonal palette and its tone in light and in dark. */
  enum class M3(val palette: Palette, val lightTone: Int, val darkTone: Int, val baselineLight: Int, val baselineDark: Int) {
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

  /** The tonal palettes: the system's dynamic ones (`system_accent1_*` …) where it has them. */
  enum class Palette { PRIMARY, NEUTRAL, NEUTRAL_VARIANT, ERROR }

  /** What a role is: a Material role at an opacity, or a fixed (light, dark) pair. */
  sealed interface Role {
    data class Material(val m3: M3, val alpha: Double = 1.0) : Role

    data class Fixed(val light: Int, val dark: Int) : Role
  }

  private fun rgba(r: Int, g: Int, b: Int, a: Double): Int = ((a * 255).toInt().coerceIn(0, 255) shl 24) or (r shl 16) or (g shl 8) or b

  /** By `ColorRole` code. */
  val ROLES: List<Role> =
    listOf(
      Role.Material(M3.ON_SURFACE), // 0 label
      Role.Material(M3.ON_SURFACE_VARIANT), // 1 secondary-label
      Role.Material(M3.ON_SURFACE, 0.38), // 2 tertiary-label: Material's disabled-content opacity
      Role.Material(M3.ON_SURFACE, 0.12), // 3 quaternary-label: Material's disabled-container opacity
      Role.Material(M3.ON_SURFACE_VARIANT), // 4 placeholder
      Role.Material(M3.PRIMARY), // 5 link
      Role.Material(M3.PRIMARY), // 6 accent
      Role.Material(M3.OUTLINE_VARIANT), // 7 separator
      Role.Material(M3.SURFACE), // 8 background
      Role.Material(M3.SURFACE_CONTAINER), // 9 secondary-background
      Role.Material(M3.SURFACE_CONTAINER_HIGH), // 10 tertiary-background
      Role.Material(M3.SURFACE_CONTAINER), // 11 grouped-background
      Role.Material(M3.SURFACE_BRIGHT), // 12 secondary-grouped-background
      Role.Material(M3.SURFACE_CONTAINER_HIGHEST), // 13 fill
      Role.Material(M3.SURFACE_CONTAINER_HIGH), // 14 secondary-fill
      Role.Material(M3.ERROR), // 15 system-red
      Role.Fixed(rgba(255, 149, 0, 1.0), rgba(255, 159, 10, 1.0)), // 16 system-orange
      Role.Fixed(rgba(255, 204, 0, 1.0), rgba(255, 214, 10, 1.0)), // 17 system-yellow
      Role.Fixed(rgba(52, 199, 89, 1.0), rgba(48, 209, 88, 1.0)), // 18 system-green
      Role.Fixed(rgba(48, 176, 199, 1.0), rgba(64, 200, 224, 1.0)), // 19 system-teal
      Role.Fixed(rgba(0, 122, 255, 1.0), rgba(10, 132, 255, 1.0)), // 20 system-blue
      Role.Fixed(rgba(88, 86, 214, 1.0), rgba(94, 92, 230, 1.0)), // 21 system-indigo
      Role.Fixed(rgba(175, 82, 222, 1.0), rgba(191, 90, 242, 1.0)), // 22 system-purple
      Role.Fixed(rgba(255, 45, 85, 1.0), rgba(255, 55, 95, 1.0)), // 23 system-pink
      Role.Material(M3.OUTLINE), // 24 system-gray
      Role.Material(M3.ON_PRIMARY), // 25 on-accent
    )

  /** Where the Material roles come from on this device. */
  interface Source {
    /** The system's own role color (API 34+), or `null` where it has none. */
    fun role(m3: M3, dark: Boolean): Int?

    /** The system's palette at one of its 13 steps (API 31+: `system_accent1_<step>` …), or `null`. */
    fun step(palette: Palette, step: Int): Int?
  }

  /** A device without dynamic colors: Material's baseline scheme. */
  object Baseline : Source {
    override fun role(m3: M3, dark: Boolean): Int = if (dark) m3.baselineDark else m3.baselineLight

    override fun step(palette: Palette, step: Int): Int? = null
  }

  /** The palettes' steps: tone → the step's resource number (`system_accent1_600` is tone 40). */
  val STEPS: List<Pair<Int, Int>> =
    listOf(100 to 0, 99 to 10, 95 to 50, 90 to 100, 80 to 200, 70 to 300, 60 to 400, 50 to 500, 40 to 600, 30 to 700, 20 to 800, 10 to 900, 0 to 1000)

  /** Every role's color, by `ColorRole` code, from [source] in the scheme [dark]. */
  fun colors(source: Source, dark: Boolean): IntArray =
    IntArray(ROLES.size) { code ->
      when (val r = ROLES[code]) {
        is Role.Fixed -> if (dark) r.dark else r.light
        is Role.Material -> withAlpha(material(source, r.m3, dark), r.alpha)
      }
    }

  /** One Material role: the system's own, else its tone of the system's palette, else the baseline. */
  fun material(source: Source, m3: M3, dark: Boolean): Int =
    source.role(m3, dark) ?: tone(source, m3.palette, if (dark) m3.darkTone else m3.lightTone) ?: Baseline.role(m3, dark)

  /** A tone of a palette: its step, or between the two steps around it in CIELAB; `null` without the palette. */
  fun tone(source: Source, palette: Palette, tone: Int): Int? {
    STEPS.firstOrNull { it.first == tone }?.let { return source.step(palette, it.second) }
    val above = STEPS.last { it.first > tone }
    val below = STEPS.first { it.first < tone }
    val a = source.step(palette, above.second) ?: return null
    val b = source.step(palette, below.second) ?: return null
    val t = (above.first - tone).toDouble() / (above.first - below.first)
    return Lab.mix(a, b, t)
  }

  private fun withAlpha(argb: Int, alpha: Double): Int =
    if (alpha >= 1.0) argb else (Math.round(((argb ushr 24) and 0xff) * alpha).toInt().coerceIn(0, 255) shl 24) or (argb and 0xffffff)

  /** CIELAB (D65) of opaque sRGB colors, for mixing two tones of a palette. */
  object Lab {
    private fun lin(c: Int): Double {
      val v = c / 255.0
      return if (v <= 0.04045) v / 12.92 else Math.pow((v + 0.055) / 1.055, 2.4)
    }

    private fun enc(v: Double): Int {
      val c = if (v <= 0.0031308) 12.92 * v else 1.055 * Math.pow(v, 1 / 2.4) - 0.055
      return Math.round(c.coerceIn(0.0, 1.0) * 255).toInt()
    }

    private const val XN = 0.95047
    private const val YN = 1.0
    private const val ZN = 1.08883

    private fun f(t: Double) = if (t > 216.0 / 24389.0) Math.cbrt(t) else (24389.0 / 27.0 * t + 16) / 116

    private fun fInv(t: Double) = if (t * t * t > 216.0 / 24389.0) t * t * t else (116 * t - 16) / (24389.0 / 27.0)

    fun of(argb: Int): DoubleArray {
      val r = lin((argb shr 16) and 0xff)
      val g = lin((argb shr 8) and 0xff)
      val b = lin(argb and 0xff)
      val x = 0.4124564 * r + 0.3575761 * g + 0.1804375 * b
      val y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b
      val z = 0.0193339 * r + 0.1191920 * g + 0.9503041 * b
      val fx = f(x / XN)
      val fy = f(y / YN)
      val fz = f(z / ZN)
      return doubleArrayOf(116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz))
    }

    fun toArgb(lab: DoubleArray): Int {
      val fy = (lab[0] + 16) / 116
      val fx = fy + lab[1] / 500
      val fz = fy - lab[2] / 200
      val x = XN * fInv(fx)
      val y = YN * fInv(fy)
      val z = ZN * fInv(fz)
      val r = 3.2404542 * x - 1.5371385 * y - 0.4985314 * z
      val g = -0.9692660 * x + 1.8760108 * y + 0.0415560 * z
      val b = 0.0556434 * x - 0.2040259 * y + 1.0572252 * z
      return (0xff shl 24) or (enc(r) shl 16) or (enc(g) shl 8) or enc(b)
    }

    /** `a` at `t` = 0, `b` at `t` = 1, opaque. */
    fun mix(a: Int, b: Int, t: Double): Int {
      val la = of(a)
      val lb = of(b)
      return toArgb(DoubleArray(3) { la[it] + (lb[it] - la[it]) * t })
    }

    /** CIE76 ΔE: how far apart two colors are (about 2.3 is just noticeable). */
    fun deltaE(a: Int, b: Int): Double {
      val la = of(a)
      val lb = of(b)
      return Math.sqrt((0..2).sumOf { (la[it] - lb[it]) * (la[it] - lb[it]) })
    }
  }
}
