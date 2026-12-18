package com.margelo.nitro.css.text

import com.margelo.nitro.css.HybridCssRichText
import com.margelo.nitro.css.NodeViews
import com.margelo.nitro.css.NucNative

/**
 * What ties a text with runs ([HybridCssRichText]) to nucss's engine: the engine styles a run as an element
 * and needs to know which characters are its (`nuc_text_set_pieces`). Everything else of the class works without the
 * engine.
 */
internal object RichTextEngine {
  fun setPieces(text: HybridCssRichText, pieces: List<TextPiece>) {
    // The painter finds the label by its node.
    NodeViews.add(text)
    val starts = IntArray(pieces.size) { pieces[it].start }
    val ends = IntArray(pieces.size) { pieces[it].end }
    val runs = LongArray(pieces.size) { NodeViews.nodeOf(pieces[it].run) }
    NucNative.setTextPieces(NodeViews.nodeOf(text), starts, ends, runs)
  }
}
