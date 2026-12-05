package com.margelo.nitro.css.view

/**
 * A view the painter can take out of hit-testing (`pointer-events`, `visibility`, `display: contents`): our own view
 * classes. [cssHitMode] holds the engine's `-nuc-hit` bits:
 *
 * - 0: a target as Android decides;
 * - 1: not a target itself, its children are: a touch on its own area is not taken (no gesture of its own, no click),
 *   so it goes to whatever is behind it;
 * - 3: the whole subtree is no target.
 *
 * Only the painter sets it. NitroUI's `isUserInteractionEnabled` (`View.isEnabled`) is separate and wins.
 */
interface CssHitTarget {
  var cssHitMode: Int

  companion object {
    /** The view itself is no target. */
    const val NOT_SELF = 1

    /** Its children are no targets either. */
    const val NOT_SUBTREE = 2
  }
}
