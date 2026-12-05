package com.margelo.nitro.css.util

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class WeakRegistryTests {
  @Test
  fun anObjectIsAddedOnceWithItsRecord() {
    val r = WeakRegistry<Any, String>()
    val a = Any()
    val b = Any()
    assertTrue(r.add(a) { "a" })
    assertFalse(r.add(a) { "again" })
    assertTrue(r.add(b) { "b" })
    assertEquals(setOf("a", "b"), r.records.toSet())
    assertEquals(2, r.size)
  }

  @Test
  fun objectsAreTheirIdentityNotTheirValue() {
    val r = WeakRegistry<String, Int>()
    val a = String(charArrayOf('x'))
    val b = String(charArrayOf('x'))
    assertTrue(r.add(a) { 1 })
    assertTrue(r.add(b) { 2 })
    assertEquals(2, r.size)
  }

  /**
   * Every view of a list a rule reads `:active` on is added when it is made (a list of 1000 cards with
   * `.card:active`): adding must not walk what is there. Before, each add pruned and searched the whole list: a
   * mount of n views was n² steps, and the list kept the views of earlier mounts until the collector cleared them.
   */
  @Test
  fun addingManyIsLinear() {
    val r = WeakRegistry<Any, Int>()
    val keep = ArrayList<Any>()
    val n = 50_000
    val start = System.nanoTime()
    for (i in 0 until n) {
      val o = Any()
      keep.add(o)
      r.add(o) { i }
    }
    val ms = (System.nanoTime() - start) / 1e6
    assertEquals(n, r.size)
    // Linear: a few ms on any machine; the quadratic version took seconds (2.5 billion comparisons).
    assertTrue(ms < 500, "adding $n took $ms ms")
  }

  @Test
  fun anObjectNoLongerHeldGoes() {
    val r = WeakRegistry<Any, Int>()
    var o: Any? = Any()
    r.add(o!!) { 1 }
    o = null
    for (i in 0 until 50) {
      System.gc()
      if (r.size == 0) break
      Thread.sleep(10)
    }
    assertEquals(0, r.size)
    assertEquals(emptyList(), r.records)
  }
}
