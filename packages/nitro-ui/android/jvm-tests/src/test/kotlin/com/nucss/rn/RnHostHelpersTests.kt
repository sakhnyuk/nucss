package com.nucss.rn

import com.nucss.motion.MotionLifecycleGate
import com.nucss.motion.MotionSchedule
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class RnHostHelpersTests {

  @Test
  fun preallocRequiresAnUnambiguousPhysicalOwner() {
    // Deliberately equal objects. Neither view nor manager equality is identity.
    data class Token(val value: Int)
    val full = PreallocOwners()
    val lite = com.nucss.rnlite.PreallocOwners()
    for (bind in listOf(full::bind, lite::bind)) {
      val manager = Token(1)
      val nextManager = Token(1)
      val view = Token(2)
      val other = Token(2)
      assertFalse(bind(view, manager, 1, 22, 1L, 0L)) // native claim rejected
      assertTrue(bind(view, manager, 1, 22, 1L, 1L))
      assertFalse(bind(view, manager, 1, 22, 1L, 1L)) // setter reentry
      assertFalse(bind(view, manager, 1, 22, 1L, 3L)) // Delete may still be queued
      assertFalse(bind(view, nextManager, 1, 22, 1L, 3L))
      assertFalse(bind(view, manager, 1, 22, 2L, 3L))
      assertTrue(bind(other, manager, 1, 22, 1L, 3L)) // remount
      assertTrue(bind(view, nextManager, 1, 22, 2L, 3L))
      assertFalse(bind(view, manager, 1, 22, 1L, 1L))
      assertTrue(bind(view, nextManager, 1, 24, 2L, 4L)) // recycled
      assertTrue(bind(view, nextManager, 11, 26, 3L, 5L))
    }
  }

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
  fun preallocatedCssViewNeverSkipsPreallocPatchWhenUpdateStatePassesNonNullProps() {
    val scope = CssViewCreateScope()
    var createdWithCommittedProps = false

    fun simulateCreateView(hasProps: Boolean, stateInitialized: Boolean) {
      scope.runCreateView {
        if (scope.inCreateView) {
          createdWithCommittedProps = scope.computeCreatedWithCommittedProps(
            hasInitialProps = hasProps,
            stateInitialized = stateInitialized,
          )
        }
      }
    }

    fun simulateUpdateStateMountItem(hasProps: Boolean, stateInitialized: Boolean) {
      // RN 0.88 SurfaceMountingManager.updateState passes non-null viewState.currentProps outside
      // createView; CssViewManager only writes createdWithCommittedProps inside createScope.inCreateView.
      if (scope.inCreateView) {
        createdWithCommittedProps = scope.computeCreatedWithCommittedProps(
          hasInitialProps = hasProps,
          stateInitialized = stateInitialized,
        )
      }
    }

    fun simulatePreallocDrainSkipsPatch(): Boolean {
      if (!createdWithCommittedProps) return false
      createdWithCommittedProps = false
      return true
    }

    // 1. Preallocated CssView: createView runs before shadowTreeWillCommit (stateInitialized == false),
    // then post-commit UpdateStateMountItem passes NON-NULL currentProps with stateInitialized == true.
    // Prealloc patch MUST NOT be skipped!
    simulateCreateView(hasProps = true, stateInitialized = false)
    assertFalse(createdWithCommittedProps)
    simulateUpdateStateMountItem(hasProps = true, stateInitialized = true)
    assertFalse(createdWithCommittedProps)
    assertFalse(simulatePreallocDrainSkipsPatch())

    // 2. Non-preallocated CssView: createView runs after shadowTreeWillCommit (hasProps=true, init=true),
    // followed by RN's same-batch Insert UpdateStateMountItem BEFORE didMountItems/drain.
    // The Insert UpdateStateMountItem must NOT clobber createdWithCommittedProps; first drain skips
    // the redundant duplicate patch once, and second drain does not skip.
    simulateCreateView(hasProps = true, stateInitialized = true)
    assertTrue(createdWithCommittedProps)
    simulateUpdateStateMountItem(hasProps = true, stateInitialized = true)
    assertTrue(createdWithCommittedProps)
    assertTrue(simulatePreallocDrainSkipsPatch())
    assertFalse(simulatePreallocDrainSkipsPatch())

    // 3. Create with null initialProps never skips even if stateInitialized is true.
    simulateCreateView(hasProps = false, stateInitialized = true)
    assertFalse(createdWithCommittedProps)
    assertFalse(simulatePreallocDrainSkipsPatch())

    // 4. Lazy null stateWrapper (`YogaPassthrough + NativePaint`): `updateState` is not invoked
    // during `createViewInstance`, leaving `createdWithCommittedProps == false` so preallocated
    // views never drop their patch, and a later `null -> CssPaint` UpdateStateMountItem outside
    // createView also leaves it false.
    createdWithCommittedProps = true // simulate recycled flag cleared by createViewInstance
    scope.runCreateView {
      createdWithCommittedProps = false
    }
    assertFalse(createdWithCommittedProps)
    assertFalse(simulatePreallocDrainSkipsPatch())
    simulateUpdateStateMountItem(hasProps = true, stateInitialized = true)
    assertFalse(createdWithCommittedProps)
  }

  @Test
  fun handleNullCssViewStateResetsPaintAndMotionRevsSoRedeliveryApplies() {
    var createdWithCommittedProps = true
    var hasCssPaint = true
    var lastPaintRev = 3L
    var lastMotionRev = 2L
    var resetPaintCalls = 0

    // Null state outside createView tears down active CssPaint and resets revisions to 0L
    // so re-delivering the same `paintRev` / `motionRev` is never discarded.
    handleNullCssViewState(
      inCreateView = false,
      hasCssPaint = hasCssPaint,
      clearCreatedWithCommittedProps = { createdWithCommittedProps = false },
      resetCssPaint = {
        resetPaintCalls += 1
        hasCssPaint = false
      },
      resetRevisions = {
        lastPaintRev = 0L
        lastMotionRev = 0L
      },
    )
    assertTrue(createdWithCommittedProps)
    assertEquals(1, resetPaintCalls)
    assertFalse(hasCssPaint)
    assertEquals(0L, lastPaintRev)
    assertEquals(0L, lastMotionRev)
    // Re-delivery with prior revision 3L passes monotonic gate `rev > lastPaintRev`.
    assertTrue(3L > lastPaintRev)
    assertTrue(2L > lastMotionRev)

    // Null state inside createView also clears `createdWithCommittedProps` without touching paint
    // when `hasCssPaint` is already false.
    handleNullCssViewState(
      inCreateView = true,
      hasCssPaint = hasCssPaint,
      clearCreatedWithCommittedProps = { createdWithCommittedProps = false },
      resetCssPaint = { resetPaintCalls += 1 },
      resetRevisions = {
        lastPaintRev = 0L
        lastMotionRev = 0L
      },
    )
    assertFalse(createdWithCommittedProps)
    assertEquals(1, resetPaintCalls)
  }

  @Suppress("unused")
  private class ModernSurfaceManagerStub {
    var lastTag: Int = -1
    var lastProps: Map<String, Any>? = null
    fun updatePropsSynchronously(tag: Int, props: Map<String, Any>) {
      lastTag = tag
      lastProps = props
    }
  }

  private class LegacySurfaceManagerStub

  @Test
  fun findUpdatePropsSynchronouslyResolvesOnRn83PlusAndFallsBackOnRn82() {
    val modernMethod = findPublicMethod(
      ModernSurfaceManagerStub::class.java,
      "updatePropsSynchronously",
      Int::class.javaPrimitiveType!!,
      Map::class.java,
    )
    assertTrue(modernMethod != null)
    val stub = ModernSurfaceManagerStub()
    val payload = mapOf("opacity" to 0.5)
    modernMethod!!.invoke(stub, 42, payload)
    assertEquals(42, stub.lastTag)
    assertEquals(payload, stub.lastProps)

    val legacyMethod = findPublicMethod(
      LegacySurfaceManagerStub::class.java,
      "updatePropsSynchronously",
      Int::class.javaPrimitiveType!!,
      Map::class.java,
    )
    assertTrue(legacyMethod == null)
  }
}
