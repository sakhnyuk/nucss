package com.margelo.nitro.css

import android.os.Trace
import android.view.View
import com.nucss.paint.CssPaint
import java.nio.ByteBuffer

/**
 * The engine's per-node painter hooks ([NucNative]), once the node's view is found: [CssPaint].
 * Batched deliveries go through [NucNative.paintBatch] under one `nucss paint` trace section per
 * batch; these per-node wrappers remain for motion-interleaved and fallback deliveries.
 */
internal object Painter {
  fun paint(view: View, records: ByteBuffer): Boolean {
    Trace.beginSection("nucss paint")
    try {
      CssPaint.apply(records, view)
    } finally {
      Trace.endSection()
    }
    return true
  }

  fun resized(view: View) {
    Trace.beginSection("nucss resized")
    try {
      CssPaint.resized(view)
    } finally {
      Trace.endSection()
    }
  }

  fun textChanged(view: View) = CssPaint.textChanged(view)
}
