package com.margelo.nitro.css.util

import java.lang.ref.ReferenceQueue
import java.lang.ref.WeakReference

/**
 * Objects (views) by identity, each with a record, held weakly: an object nothing else holds goes, its record with
 * it. Adding and finding take constant time whatever the size, so a list of views that each get one (every card of a
 * list a rule reads `:active` on) costs as much per view as one view; the entries of objects the collector cleared
 * are dropped as the collector reports them (a reference queue), not by walking the rest.
 *
 * Not thread-safe: the main thread uses it.
 */
internal class WeakRegistry<K : Any, V : Any> {
  /** A weak key compared by its object's identity; a cleared key equals only itself (so it can be removed). */
  private class Key<K : Any>(key: K, queue: ReferenceQueue<K>?) : WeakReference<K>(key, queue) {
    private val hash = System.identityHashCode(key)

    override fun hashCode(): Int = hash

    override fun equals(other: Any?): Boolean {
      if (this === other) return true
      if (other !is Key<*>) return false
      val mine = get() ?: return false
      return mine === other.get()
    }
  }

  private val queue = ReferenceQueue<K>()
  /** In the order the objects were added. */
  private val entries = LinkedHashMap<Key<K>, V>()

  /** Drops the entries of the objects the collector cleared since the last call. */
  private fun expunge() {
    while (true) {
      val cleared = queue.poll() ?: return
      entries.remove(cleared)
    }
  }

  /** Adds `key` with the record `make()` gives, unless it is there already; whether it was added. */
  fun add(key: K, make: () -> V): Boolean {
    expunge()
    if (entries.containsKey(Key(key, null))) return false
    entries[Key(key, queue)] = make()
    return true
  }

  /** Calls `block` with the record of every object still held, in the order they were added. */
  inline fun forEach(block: (V) -> Unit) {
    for (v in records) block(v)
  }

  /** The records of the objects still held, in the order they were added. */
  val records: List<V>
    get() {
      expunge()
      return entries.entries.filter { it.key.get() != null }.map { it.value }
    }

  val size: Int
    get() {
      expunge()
      return entries.size
    }
}
