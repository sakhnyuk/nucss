package com.nucss.rn

import com.nucss.motion.MotionLifecycleGate
import com.nucss.motion.MotionSchedule
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class RnHostHelpersTests {

  @Test
  fun platformClipsToBoundsDisabledWhileCssPaintOwnsView() {
    // Under CssPaint ownership, inline overflow flows through InlineCascade so BoxStyle.platformClips
    // must not latch true and stick after inline overflow is removed.
    assertFalse(shouldReportPlatformClipsToBounds(hasCssPaint = true, inlineClipsContent = true))
    assertFalse(shouldReportPlatformClipsToBounds(hasCssPaint = true, inlineClipsContent = false))

    // Pure ReactViewGroup (without CssPaint) still reports inline overflow clipping accurately.
    assertTrue(shouldReportPlatformClipsToBounds(hasCssPaint = false, inlineClipsContent = true))
    assertFalse(shouldReportPlatformClipsToBounds(hasCssPaint = false, inlineClipsContent = false))
  }

  @Test
  fun lifecycleRelayStartsSynchronouslyWhenAlreadyResumedAndAbsorbsAsyncResume() {
    val log = mutableListOf<String>()
    val relay = RnLifecycleRelay(
      alreadyResumed = true,
      beforeAttach = { log.add("beforeAttach") },
      onStart = { log.add("start") },
      onStop = { log.add("stop") },
    )
    assertFalse(relay.pausedByHost)
    assertEquals(listOf("start"), log)

    // ReactContext.addLifecycleEventListener posts onHostResume asynchronously when RESUMED.
    relay.onHostResume()
    assertEquals(listOf("start"), log)

    // Backgrounding pauses once; returning foreground resumes once.
    relay.onHostPause()
    relay.onHostPause()
    assertTrue(relay.pausedByHost)
    assertEquals(listOf("start", "stop"), log)

    relay.onHostResume()
    relay.onHostResume()
    assertFalse(relay.pausedByHost)
    assertEquals(listOf("start", "stop", "start"), log)

    relay.onHostDestroy()
    assertTrue(relay.pausedByHost)
    assertEquals(listOf("start", "stop", "start", "stop"), log)
  }

  @Test
  fun lifecycleRelayResumesScheduleOnReattachAfterPauseAndDestroy() {
    var framePosted = false
    var ticks = 0
    val platform = object : MotionSchedule.Platform {
      override fun now(): Double = 1.0
      override fun postFrame() { framePosted = true }
      override fun cancelFrame() { framePosted = false }
      override fun postTimer(kind: Int, delay: Double) {}
      override fun cancelTimer(kind: Int) {}
    }
    val schedule = MotionSchedule(platform) { ticks++ }
    val events = mutableListOf<String>()
    var currentRelay: RnLifecycleRelay? = null
    var currentDestroy: (() -> Unit)? = null
    var hostResumed = true

    val gate = MotionLifecycleGate(
      schedule = schedule,
      onAppShown = { events.add("start") },
      onRunEnded = { events.add("stop") },
      attach = { beforeAttach, onStart, onStop, onDestroy ->
        currentRelay = RnLifecycleRelay(
          alreadyResumed = hostResumed,
          beforeAttach = beforeAttach,
          onStart = onStart,
          onStop = onStop,
        )
        currentDestroy = onDestroy
        true
      },
    )

    // Initial attachment while RESUMED: starts once, absorbs async onHostResume.
    gate.watch()
    schedule.engineSchedule(1, 0.0)
    assertTrue(framePosted)
    assertEquals(listOf("start"), events)
    currentRelay!!.onHostResume()
    assertEquals(listOf("start"), events)

    // Activity pauses then destroys on the same ReactContext -> schedule is paused, gate resets.
    currentRelay!!.onHostPause()
    assertFalse(framePosted)
    currentRelay!!.onHostDestroy()
    currentDestroy!!()
    assertFalse(gate.watching)
    assertEquals(listOf("start", "stop"), events)

    // New Activity attaches on the same ReactContext while already RESUMED:
    // RnLifecycleRelay must invoke onStart() once so MotionSchedule resumes instead of staying paused.
    hostResumed = true
    gate.watch()
    assertTrue(gate.watching)
    assertTrue(framePosted)
    assertEquals(listOf("start", "stop", "start"), events)

    // Async onHostResume posted by addLifecycleEventListener is absorbed.
    currentRelay!!.onHostResume()
    assertEquals(listOf("start", "stop", "start"), events)

    // Verify schedule is truly active and ticks on the next frame.
    schedule.frame(1.016)
    assertEquals(1, ticks)
  }

  @Test
  fun lifecycleRelayPausesInitiallyWhenNotYetResumed() {
    val log = mutableListOf<String>()
    val relay = RnLifecycleRelay(
      alreadyResumed = false,
      beforeAttach = { log.add("beforeAttach") },
      onStart = { log.add("start") },
      onStop = { log.add("stop") },
    )
    assertTrue(relay.pausedByHost)
    assertEquals(listOf("beforeAttach"), log)

    relay.onHostResume()
    assertFalse(relay.pausedByHost)
    assertEquals(listOf("beforeAttach", "start"), log)

    relay.onHostDestroy()
    assertTrue(relay.pausedByHost)
    assertEquals(listOf("beforeAttach", "start", "stop"), log)
  }

  @Test
  fun configTraitsCoalescerFlushesOnceAcrossObserverThenViews() {
    val queue = ArrayList<Runnable>()
    var flushes = 0
    val coalescer = ConfigTraitsCoalescer(
      postFlush = { queue.add(it) },
      cancelFlush = { queue.remove(it) },
      onFlush = { flushes++ },
    )

    // Standard Android order: Application.onConfigurationChanged -> View.onConfigurationChanged * N.
    coalescer.onObserverConfigChanged(uiModeNightMask = 0x20)
    assertEquals(1, flushes)
    repeat(50) { coalescer.onViewConfigChanged(uiModeNightMask = 0x20, observerActive = true) }
    assertEquals(1, flushes)

    // Drain posted flag-reset runnable; still strictly 1 flush.
    val snapshot = queue.toList()
    queue.clear()
    snapshot.forEach { it.run() }
    assertEquals(1, flushes)
  }

  @Test
  fun configTraitsCoalescerFlushesOnceAcrossViewsThenObserver() {
    val queue = ArrayList<Runnable>()
    var flushes = 0
    val coalescer = ConfigTraitsCoalescer(
      postFlush = { queue.add(it) },
      cancelFlush = { queue.remove(it) },
      onFlush = { flushes++ },
    )

    // Reverse order: views fire before Application observer -> coalesced without stale sync reads.
    repeat(50) { coalescer.onViewConfigChanged(uiModeNightMask = 0x20, observerActive = true) }
    assertEquals(0, flushes)
    assertEquals(1, queue.size)

    coalescer.onObserverConfigChanged(uiModeNightMask = 0x20)
    assertEquals(1, flushes)

    val snapshot = queue.toList()
    queue.clear()
    snapshot.forEach { it.run() }
    assertEquals(1, flushes)
  }

  @Test
  fun configTraitsCoalescerHandlesStandaloneOrActivityOnlyConfigChanges() {
    val queue = ArrayList<Runnable>()
    var flushes = 0
    val coalescer = ConfigTraitsCoalescer(
      postFlush = { queue.add(it) },
      cancelFlush = { queue.remove(it) },
      onFlush = { flushes++ },
    )

    repeat(20) { coalescer.onViewConfigChanged(uiModeNightMask = 0x10, observerActive = false) }
    assertEquals(0, flushes)
    assertEquals(1, queue.size)

    val snapshot = queue.toList()
    queue.clear()
    snapshot.forEach { it.run() }
    assertEquals(1, flushes)
  }

  @Test
  fun preallocSkipOnlyMarksNonPreallocatedCssViewsCreatedWithInitializedState() {
    // 1. Preallocated CssView: createView runs before shadowTreeWillCommit (`stateInitialized == false`).
    assertFalse(shouldMarkCreatedWithCommittedProps(isCreate = true, stateInitialized = false))

    // 2. Subsequent UpdateStateMountItem (`props == null` -> `isCreate == false`) must never mark a
    // preallocated view as skippable, preventing missed prealloc patches when preMountItems ran before mount.
    assertFalse(shouldMarkCreatedWithCommittedProps(isCreate = false, stateInitialized = true))
    assertFalse(shouldMarkCreatedWithCommittedProps(isCreate = false, stateInitialized = false))

    // 3. Non-preallocated CssView: createView receives committed props + initialized state (`isCreate && stateInitialized`).
    assertTrue(shouldMarkCreatedWithCommittedProps(isCreate = true, stateInitialized = true))
  }
}
