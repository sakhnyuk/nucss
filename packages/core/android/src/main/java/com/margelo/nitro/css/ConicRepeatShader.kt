// AGSL RuntimeShader (Android 13+, API 33) for `repeating-conic-gradient`: draws any number of periods in one GPU pass
// with zero bitmap memory, zero wedge paths and 4-sample angular anti-aliasing (matching Chrome on thin bands,
// hard stops and non-dividing 12 o'clock seams).

package com.margelo.nitro.css

import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import android.util.Log
import android.util.LruCache
import androidx.annotation.RequiresApi
import com.margelo.nitro.css.paint.ConicPeriod
import com.margelo.nitro.css.paint.ConicShaderKey
import com.margelo.nitro.css.paint.GradientPlan
import com.margelo.nitro.css.paint.MAX_AGSL_STOPS

internal object ConicRepeatShader {
  private const val MAX_CACHED_SHADERS = 32

  // Android's RuntimeShader has no `setColorUniform(name, int[])` overload (API 33–36 SDK) and AGSL forbids
  // `layout(color)` on uniform arrays. Both `uColors` and `uAvgColor` stay premultiplied sRGB `float4` so
  // `mix(c, uAvgColor, ...)` stays in one color space, matching Android's sRGB LinearGradient/SweepGradient.
  private const val SOURCE = """
    const float TWO_PI = 6.28318530718;
    const float INV_TWO_PI = 0.15915494309;
    uniform float2 uCenter;
    uniform float uFromTurns;
    uniform float uFirst;
    uniform float uPeriod;
    uniform int uCount;
    uniform float uStops[32];
    uniform float4 uColors[32];
    uniform float4 uAvgColor;

    float4 sampleAtTurn(float turn) {
      float u = fract((turn - uFirst) / uPeriod);
      if (u <= uStops[0]) return uColors[0];
      float4 last = uColors[0];
      for (int i = 0; i < 31; i++) {
        if (i + 1 >= uCount) break;
        float p0 = uStops[i];
        float p1 = uStops[i + 1];
        last = uColors[i + 1];
        if (u <= p1) {
          float span = p1 - p0;
          if (span <= 1e-6) return uColors[i + 1];
          float t = clamp((u - p0) / span, 0.0, 1.0);
          return mix(uColors[i], uColors[i + 1], t);
        }
      }
      return last;
    }

    half4 main(float2 fragCoord) {
      float2 d = fragCoord - uCenter;
      float r = length(d);
      if (r < 0.001) return half4(uAvgColor);
      float dTurn = 1.0 / (TWO_PI * max(r, 0.5));
      float dU = dTurn / uPeriod;
      if (dU >= 0.75) return half4(uAvgColor);
      float baseTurn = fract(atan(d.x, -d.y) * INV_TWO_PI - uFromTurns);
      float4 c = 0.25 * (
        sampleAtTurn(fract(baseTurn - 0.375 * dTurn)) +
        sampleAtTurn(fract(baseTurn - 0.125 * dTurn)) +
        sampleAtTurn(fract(baseTurn + 0.125 * dTurn)) +
        sampleAtTurn(fract(baseTurn + 0.375 * dTurn))
      );
      if (dU > 0.35) {
        c = mix(c, uAvgColor, smoothstep(0.35, 0.75, dU));
      }
      return half4(c);
    }
  """

  private var forceBitmapCached: Boolean? = null
  private val shaderCache = LruCache<ConicShaderKey, Shader>(MAX_CACHED_SHADERS)

  /** Test/benchmark toggle (`adb shell setprop log.tag.NucConicBitmap DEBUG`) to exercise the bitmap cache path on API 33+. */
  fun forceBitmap(): Boolean =
    forceBitmapCached ?: Log.isLoggable("NucConicBitmap", Log.DEBUG).also { forceBitmapCached = it }

  /** Re-reads the `NucConicBitmap` log property (tests). */
  internal fun resetForceBitmap() {
    forceBitmapCached = null
  }

  /** Drops cached compiled RuntimeShaders (memory trim or tests). */
  fun clear() = shaderCache.evictAll()

  /** Builds or reuses a cached RuntimeShader for [plan] on API 33+ when its single period fits in [MAX_AGSL_STOPS]; `null` otherwise. */
  fun create(plan: GradientPlan.Wedges, scale: Float): Shader? {
    if (Build.VERSION.SDK_INT < 33) return null
    val period = plan.period ?: return null
    if (!period.fitsAgsl) return null
    val key = ConicShaderKey(scale, plan.cx, plan.cy, plan.fromDegrees, period)
    shaderCache.get(key)?.let { return it }
    return createApi33(plan, period, scale).also { shaderCache.put(key, it) }
  }

  @RequiresApi(33)
  private fun createApi33(plan: GradientPlan.Wedges, period: ConicPeriod, scale: Float): Shader {
    val shader = RuntimeShader(SOURCE)
    shader.setFloatUniform("uCenter", (plan.cx * scale).toFloat(), (plan.cy * scale).toFloat())
    shader.setFloatUniform("uFromTurns", (plan.fromDegrees / 360.0).toFloat())
    shader.setFloatUniform("uFirst", period.first.toFloat())
    shader.setFloatUniform("uPeriod", period.period.toFloat())
    val count = period.positions.size
    shader.setIntUniform("uCount", count)

    val stops = FloatArray(MAX_AGSL_STOPS)
    val colors = FloatArray(MAX_AGSL_STOPS * 4)
    for (i in 0 until count) {
      stops[i] = period.positions[i]
      packPremul(period.colors[i], colors, i * 4)
    }
    shader.setFloatUniform("uStops", stops)
    shader.setFloatUniform("uColors", colors)

    val avg = FloatArray(4)
    packPremul(period.averageColor, avg, 0)
    shader.setFloatUniform("uAvgColor", avg[0], avg[1], avg[2], avg[3])
    return shader
  }

  /** Converts straight ARGB int to premultiplied sRGB floats `[r*a, g*a, b*a, a]` in `0..1`. */
  private fun packPremul(argb: Int, out: FloatArray, offset: Int) {
    val a = ((argb ushr 24) and 0xFF) / 255f
    out[offset] = (((argb shr 16) and 0xFF) / 255f) * a
    out[offset + 1] = (((argb shr 8) and 0xFF) / 255f) * a
    out[offset + 2] = ((argb and 0xFF) / 255f) * a
    out[offset + 3] = a
  }
}
