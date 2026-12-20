// The label's props are NitroUI's (MIT, Margelo), copied from
// packages/nitro-ui-renderer/android/src/main/java/com/margelo/nitro/renderer/HybridLabel.kt at 15814d51d052, with
// `text` replaced by the string assembled from `content` and the runs. See docs/internals/NITRO-UI.md, "Copied code".
// NitroUI is Copyright (c) 2026 Margelo, MIT: the licence is in this package's THIRD-PARTY-NOTICES.md.

package com.margelo.nitro.css

import android.graphics.Color
import android.graphics.Typeface
import android.text.SpannableString
import android.text.Spanned
import android.text.TextUtils
import android.util.TypedValue
import androidx.annotation.Keep
import com.facebook.proguard.annotations.DoNotStrip
import com.margelo.nitro.css.text.CssPropLineHeightSpan
import com.margelo.nitro.css.text.CssTextView
import com.margelo.nitro.css.text.RichTextEngine
import com.margelo.nitro.css.text.TextAssembly
import com.margelo.nitro.css.text.TextContentHolder
import com.margelo.nitro.css.text.TextPiece
import com.margelo.nitro.css.text.adopt
import com.margelo.nitro.css.text.cssTextMeasure
import com.margelo.nitro.css.text.release
import com.margelo.nitro.renderer.ActivityAttachment
import com.margelo.nitro.renderer.AndroidHost
import com.margelo.nitro.renderer.HybridViewSpec
import com.margelo.nitro.renderer.NativeView
import com.margelo.nitro.renderer.ViewOperations
import com.margelo.nitro.renderer.ViewState
import com.nucss.paint.CssFonts
import java.lang.ref.WeakReference
import kotlin.math.ceil

/**
 * The native side of `CssRichText` (src/CssRichText.nitro.ts): the label of a `Text` that has nested texts.
 *
 * NitroUI's label takes one string and no children. This class owns a `TextView` like it, with the same props and
 * the same measure function, and takes run children ([HybridCssTextRun]): it assembles the label's string from its
 * own `content` and theirs. Line breaking, truncation and drawing are the `TextView`'s.
 *
 * What depends on nucss's engine is not here: the runs' styles are laid over the label's string by the
 * package's painter, which learns the pieces through [RichTextEngine].
 */
@DoNotStrip
@Keep
class HybridCssRichText
private constructor(
  private val label: CssTextView,
  override val nativeState: ViewState,
) : HybridCssRichTextSpec(), NativeView, ViewOperations by nativeState, ActivityAttachment, TextContentHolder {
  init {
    nativeState.bind(this)
    AndroidHost.register(this)
    NucNative.install()
    NodeViews.add(this)
    NucNative.initText(NodeViews.nodeOf(this))
  }

  // Content.

  override val runs: MutableList<WeakReference<HybridCssTextRun>> = ArrayList()

  override var content: Array<String> = emptyArray()
    set(value) {
      if (field.contentEquals(value)) return
      field = value
      contentChanged()
    }

  /** The pieces of the label's string that are inside a run, as last assembled. */
  internal var pieces: List<TextPiece> = emptyList()
    private set

  private var string: String = ""

  /** The label's string, assembled again: a run's content changed, or a run came or went. */
  override fun contentChanged() {
    val (assembled, pieces) = TextAssembly.assemble(this)
    this.pieces = pieces
    RichTextEngine.setPieces(this, pieces)
    if (assembled == string) return
    string = assembled
    setContent(assembled)
    nativeState.layoutNode.markDirty()
  }

  override fun appendChild(child: HybridViewSpec) = adopt(child, null, this)

  override fun insertBefore(child: HybridViewSpec, beforeChild: HybridViewSpec) {
    if (child === beforeChild) return
    adopt(child, beforeChild, this)
  }

  override fun removeChild(child: HybridViewSpec) = release(child)

  // The label's props.

  override fun onActivityAttached(activity: androidx.fragment.app.FragmentActivity) {
    val metrics = label.resources.displayMetrics
    val pixels = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, fontSize.toFloat(), metrics)
    updateLineHeight()
    if (label.textSize == pixels) return
    label.setTextSize(TypedValue.COMPLEX_UNIT_PX, pixels)
    nativeState.layoutNode.markDirty()
  }

  override fun onActivityDetached() {}

  override var color: Double = 0x000000ff.toDouble()
    set(value) {
      val nativeColor = ViewState.colorToArgb(value)
      field = value
      label.setTextColor(nativeColor)
    }

  override var fontSize: Double = 17.0
    set(value) {
      require(value.isFinite() && value > 0) { "fontSize must be positive and finite." }
      field = value
      label.textSize = value.toFloat()
      nativeState.layoutNode.markDirty()
    }

  private var needsFontUpdate = false

  override var fontWeight: CssFontWeight = CssFontWeight.REGULAR
    set(value) {
      field = value
      needsFontUpdate = true
    }

  override var font: String? = null
    set(value) {
      field = value
      needsFontUpdate = true
    }

  override var lineHeight: Double? = null
    set(value) {
      if (value != null) {
        require(value.isFinite() && value > 0) { "lineHeight must be positive and finite." }
      }
      field = value
      updateLineHeight()
    }

  override var textAlign: CssTextAlignment?
    get() = label.paragraphAlignment
    set(value) {
      label.paragraphAlignment = value
    }

  override var numberOfLines: Double = 0.0
    set(value) {
      require(value.isFinite() && value >= 0 && value <= Int.MAX_VALUE && value % 1 == 0.0) {
        "numberOfLines must be a nonnegative integer."
      }
      field = value
      label.maxLines = if (value == 0.0) Int.MAX_VALUE else value.toInt()
      nativeState.layoutNode.markDirty()
    }

  override var ellipsizeMode: CssEllipsizeMode = CssEllipsizeMode.TAIL
    set(value) {
      field = value
      label.ellipsize = if (value == CssEllipsizeMode.TAIL) TextUtils.TruncateAt.END else null
      nativeState.layoutNode.markDirty()
    }

  override val lineCount: Double
    get() {
      // TextView lays out empty text as one line, and as one line per character without a width.
      if (label.text.isEmpty()) return 0.0
      val width = label.width - label.totalPaddingLeft - label.totalPaddingRight
      if (width <= 0) return 0.0
      // ViewState.setFrame measures the label at its frame, so its layout matches the drawn text.
      // Without an ellipsis the layout keeps every line and the view clips them at maxLines.
      return label.lineCount.coerceAtMost(label.maxLines).toDouble()
    }

  override fun afterUpdate() {
    nativeState.afterUpdate()
    if (needsFontUpdate) {
      applyFont()
      needsFontUpdate = false
      nativeState.layoutNode.markDirty()
    }
  }

  private fun applyFont() {
    val asset = font
    if (asset != null) {
      label.typeface = requireNotNull(CssFonts.assetTypeface(asset)) {
        "Font asset $asset is missing. Import the font file and rebuild the app."
      }
      return
    }
    if (fontWeight == CssFontWeight.REGULAR) {
      label.typeface = Typeface.DEFAULT
      return
    }
    check(android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P) {
      "Non-regular system font weights require Android 9 or later."
    }
    val weight =
      when (fontWeight) {
        CssFontWeight.REGULAR -> 400
        CssFontWeight.MEDIUM -> 500
        CssFontWeight.SEMIBOLD -> 600
        CssFontWeight.BOLD -> 700
      }
    label.typeface = Typeface.create(Typeface.DEFAULT, weight, false)
  }

  private var heightSpan: CssPropLineHeightSpan? = null

  private fun updateLineHeight() {
    val height = lineHeight
    val pixels =
      if (height == null) null
      else ceil(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, height.toFloat(), label.resources.displayMetrics)).toInt()
    if (heightSpan?.pixels == pixels) return
    heightSpan = pixels?.let(::CssPropLineHeightSpan)
    setContent(string)
    nativeState.layoutNode.markDirty()
  }

  private fun setContent(value: String) {
    val span = heightSpan
    if (span == null) {
      label.text = value
      return
    }
    val content = SpannableString(value)
    content.setSpan(span, 0, content.length, Spanned.SPAN_INCLUSIVE_INCLUSIVE)
    label.text = content
  }

  companion object : HybridCssRichTextSpec.Companion {
    override fun constructor(): HybridCssRichText {
      val label = CssTextView(AndroidHost.context)
      label.setTextColor(Color.BLACK)
      label.textSize = 17f
      label.includeFontPadding = false
      label.ellipsize = TextUtils.TruncateAt.END
      return HybridCssRichText(label, ViewState(label, cssTextMeasure(label)))
    }
  }
}
