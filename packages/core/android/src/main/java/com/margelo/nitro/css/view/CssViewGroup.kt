package com.margelo.nitro.css.view

import android.content.Context
import android.graphics.Canvas
import android.graphics.Path
import android.view.MotionEvent
import android.view.View
import com.margelo.nitro.css.NodeViews
import com.margelo.nitro.css.NucNative
import com.margelo.nitro.renderer.NitroViewGroup
import com.margelo.nitro.renderer.ViewState
import com.nucss.paint.CssContainerView
import com.nucss.paint.CssHitTarget
import com.nucss.paint.DropShadowDrawer
import com.nucss.paint.ViewPaint
import kotlin.math.roundToInt

/**
 * The Android view of nucss's `View` (`HybridCssView`): NitroUI's container view group, which draws,
 * measures, lays out and dispatches touches as before, plus hit-testing by [cssHitMode] ([CssHitTarget]).
 *
 * NitroUI reaches a view's own gestures two ways: its recognizers watch every touch of the view's stream through
 * [observeTouch] (called by `NitroViewGroup.dispatchTouchEvent` before the children), and a tap makes the view
 * clickable, which its `onTouchEvent` answers. In mode 1 the view takes no touch on its own area: `onTouchEvent`
 * answers no, and its recognizers see a stream only once a child took it (as an element with `pointer-events: none`
 * still sees the events of a child that has them on the web, and an iOS recognizer those of its subviews). A stream
 * no child takes is not handled here and goes on to what is behind the view.
 *
 * Clipping its children: with [childClip] (the painter's, for `overflow` other than `visible`) the children are drawn
 * inside that path, the padding box with the inner radii (CSS Overflow 3 §3, CSS Backgrounds 3 §5.3): a child's
 * background doesn't cover the border at the corners, whatever the radii. NitroUI's own clip (its corner radius,
 * one circular radius at the outer edge) still applies under it.
 */
class CssViewGroup(context: Context) : NitroViewGroup(context), CssContainerView {
  override var cssHitMode: Int = 0

  /** When `true` (`inert`), this view and its subtree take no touches. */
  var isInert: Boolean = false

  /** Called when the view's size changes, for the inline values that follow it. */
  var resized: (() -> Unit)? = null

  override fun onAttachedToWindow() {
    super.onAttachedToWindow()
    // A sheet's dialog is a window of its own: the painter finds NitroUI's views in it through the root of each
    // CssViewGroup subtree; nested CssViewGroups share their parent's window.
    if (parent !is CssViewGroup) NodeViews.attached(this)
    NucNative.viewAttached()
  }

  /** Direct reference to this view's [ViewPaint], avoiding `WeakHashMap` lookups on the hot path. */
  override var viewPaint: ViewPaint? = null

  /** `filter: drop-shadow()` drawer when drawn without per-frame RenderEffect blur; `null`: none. */
  override var dropShadowDrawer: DropShadowDrawer? = null

  override fun draw(canvas: Canvas) {
    dropShadowDrawer?.drawBefore(canvas) { super.draw(it) }
    super.draw(canvas)
  }

  override fun onDescendantInvalidated(child: View, target: View) {
    dropShadowDrawer?.onDescendantInvalidated(target)
    super.onDescendantInvalidated(child, target)
  }

  override fun onViewAdded(child: View?) {
    super.onViewAdded(child)
    dropShadowDrawer?.markDirty()
  }

  override fun onViewRemoved(child: View?) {
    super.onViewRemoved(child)
    dropShadowDrawer?.markDirty()
  }

  override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
    super.onSizeChanged(w, h, oldw, oldh)
    dropShadowDrawer?.markDirty()
    resized?.invoke()
  }

  private var touchObserver: ((MotionEvent) -> Unit)? = null

  /** In mode 1, while the children are asked: NitroUI's dispatch must not call the observer before them. */
  private var askingChildren = false

  /** In mode 1: a child took the current stream. */
  private var childTook = false

  override var observeTouch: ((MotionEvent) -> Unit)?
    get() = if (askingChildren) null else touchObserver
    set(value) {
      touchObserver = value
    }

  override fun dispatchTouchEvent(event: MotionEvent): Boolean {
    if (isInert) return false
    if (cssHitMode and CssHitTarget.NOT_SUBTREE != 0) return false
    if (cssHitMode and CssHitTarget.NOT_SELF == 0) return super.dispatchTouchEvent(event)
    askingChildren = true
    val handled = try {
      super.dispatchTouchEvent(event)
    } finally {
      askingChildren = false
    }
    if (event.actionMasked == MotionEvent.ACTION_DOWN) childTook = handled
    if (childTook) touchObserver?.invoke(event)
    return handled
  }

  /** The path the children are clipped to, in the view's pixels; `null`: NitroUI's clip only. */
  override var childClip: Path? = null
    set(value) {
      if (field == value) return
      field = value
      invalidate()
    }

  override fun dispatchDraw(canvas: Canvas) {
    val clip = childClip
    if (clip == null) {
      super.dispatchDraw(canvas)
      return
    }
    val save = canvas.save()
    canvas.clipPath(clip)
    super.dispatchDraw(canvas)
    canvas.restoreToCount(save)
  }

  /**
   * NitroUI applies a frame outside Android's layout pass (`ViewState.setFrame`): it measures this view alone and lays
   * out its children at the sizes they were last measured at. A child whose box stays the same then skips its
   * `onLayout` while `layout` clears its layout request, so its own children's requests are left with no request
   * above them, and no layout pass answers them any more (NitroUI's splash screen then holds a new Activity's window:
   * black after a color scheme switch; docs/internals/NITRO-UI.md, gap 32). Such a child is measured at its size first, as
   * Android's own pass would measure it, so that it lays its children out. Inside Android's pass this view's
   * `onMeasure` measured the children already; a child that moves or resizes lays out its children anyway, and a new
   * one is measured by the frame NitroUI gives it next.
   */
  override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
    if (!isInLayout) {
      for (index in 0 until childCount) {
        val child = getChildAt(index)
        // A child never laid out yet (a new view) gets its own frame next, which measures and lays it out.
        if (!child.isLayoutRequested || !child.isLaidOut || child.visibility == View.GONE) continue
        val state = child.tag as? ViewState ?: continue
        val x = (state.layoutFrame.x * state.density).roundToInt()
        val y = (state.layoutFrame.y * state.density).roundToInt()
        val width = child.measuredWidth
        val height = child.measuredHeight
        if (child.left != x || child.top != y || child.width != width || child.height != height) continue
        child.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY))
      }
    }
    super.onLayout(changed, l, t, r, b)
  }

  override fun onTouchEvent(event: MotionEvent): Boolean {
    if (cssHitMode and CssHitTarget.NOT_SELF != 0) return false
    return super.onTouchEvent(event)
  }
}
