package com.margelo.nitro.css

import android.os.Trace
import android.view.View
import java.nio.ByteBuffer

/**
 * The engine's painter hooks (NucNative), once the node's view is found: [CssPaint]. Each is a trace section
 * (Perfetto, `android.os.Trace`; nuc-bench, docs/internals/BENCH.md), named as the iOS painter's signposts; a section costs a
 * flag check unless a tool records the app.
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
