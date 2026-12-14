package com.nucss.rnlite

import java.lang.ref.ReferenceQueue
import java.lang.ref.WeakReference

// UI thread only. A View can outlive its C++ emitter. A different native
// birth alone cannot prove that Delete and Insert ran on this physical View.
internal class PreallocOwners {
  private class Key(view: Any, queue: ReferenceQueue<Any>) : WeakReference<Any>(view, queue) {
    private val hash = System.identityHashCode(view)
    override fun hashCode(): Int = hash
    override fun equals(other: Any?): Boolean {
      if (this === other) return true
      val view = get() ?: return false
      return other is Key && view === other.get()
    }
  }

  private class Stamp(manager: Any, val surface: Int, val tag: Int, val generation: Long, val birth: Long) {
    val manager = WeakReference(manager)
  }

  private val collected = ReferenceQueue<Any>()
  private val stamps = HashMap<Key, Stamp>()

  fun bind(view: Any, manager: Any, surface: Int, tag: Int, generation: Long, birth: Long): Boolean {
    if (birth <= 0 || generation <= 0) return false
    while (true) {
      val key = collected.poll() as? Key ?: break
      stamps.remove(key)
    }
    val key = Key(view, collected)
    val old = stamps[key]
    if (old != null && old.surface == surface && old.tag == tag) {
      // Reentry, a second birth on the same binding, or a manager lookup
      // switching between direct and indirect paths cannot authorize reuse.
      if (old.generation == generation && old.birth == birth) return false
      if (generation <= old.generation || old.manager.get() === manager) return false
    }
    // Recycling to another verified tag is normal. Bind before any callback.
    stamps[key] = Stamp(manager, surface, tag, generation, birth)
    return true
  }
}
