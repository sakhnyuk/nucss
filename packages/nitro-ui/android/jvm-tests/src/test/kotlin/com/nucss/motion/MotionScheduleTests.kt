// The clock's decisions (MotionSchedule.kt) with a fake platform: a frame is asked for only while
// somebody needs one, the engine's tick comes before the views' sampling at the same time, timers
// are replaced and cancelled, nothing runs while the app is not shown.

package com.nucss.motion
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

private class FakePlatform : MotionSchedule.Platform {
  var time = 100.0
  var framePosted = false
  val timers = HashMap<Int, Double>()
  val log = ArrayList<String>()

  override fun now() = time

  override fun postFrame() {
    check(!framePosted) { "a frame was asked for twice" }
    framePosted = true
    log.add("postFrame")
  }

  override fun cancelFrame() {
    framePosted = false
    log.add("cancelFrame")
  }

  override fun postTimer(kind: Int, delay: Double) {
    timers[kind] = time + delay
    log.add("postTimer $kind $delay")
  }

  override fun cancelTimer(kind: Int) {
    timers.remove(kind)
    log.add("cancelTimer $kind")
  }
}

private class FakeClient(private val log: MutableList<String>, private val name: String) : MotionSchedule.Client {
  /** What the next samples answer; the last answer repeats. */
  var answers = ArrayDeque<Double>()
  override var alive = true
  val sampled = ArrayList<Double>()

  override fun sample(now: Double): Double {
    sampled.add(now)
    log.add("sample $name $now")
    return if (answers.size > 1) answers.removeFirst() else answers.first()
  }
}

class MotionScheduleTests {
  private val platform = FakePlatform()
  private val ticks = ArrayList<Double>()
  private val schedule = MotionSchedule(platform) { now ->
    ticks.add(now)
    platform.log.add("tick $now")
  }

  /** Runs the frame the platform was asked for. */
  private fun frame(at: Double) {
    assertTrue(platform.framePosted, "no frame was asked for")
    platform.framePosted = false
    platform.time = at + 0.002
    schedule.frame(at)
  }

  private fun fire(kind: Int) {
    val at = platform.timers.remove(kind) ?: error("no timer $kind")
    platform.time = at
    schedule.timer(kind)
  }

  @Test
  fun nothingIsAskedForWhileNothingMoves() {
    assertTrue(schedule.isIdle)
    assertTrue(platform.log.isEmpty())
    schedule.engineSchedule(0, 0.0)
    assertTrue(platform.log.isEmpty())
    assertTrue(schedule.isIdle)
  }

  @Test
  fun theEngineGetsATickAtEveryFrameUntilItSaysStop() {
    schedule.engineSchedule(1, 0.0)
    frame(100.016)
    frame(100.033)
    assertEquals(listOf(100.016, 100.033), ticks)
    assertTrue(platform.framePosted)
    schedule.engineSchedule(0, 0.0)
    // The frame already asked for comes, finds nothing to do and asks for no other.
    frame(100.05)
    assertEquals(2, ticks.size)
    assertFalse(platform.framePosted)
    assertTrue(schedule.isIdle)
  }

  @Test
  fun theEnginesOneShotIsATimerAndANewerOneReplacesIt() {
    schedule.engineSchedule(2, 0.5)
    assertEquals(100.5, platform.timers[MotionSchedule.ENGINE_TIMER])
    assertFalse(platform.framePosted)
    schedule.engineSchedule(2, 0.1)
    assertEquals(100.1, platform.timers[MotionSchedule.ENGINE_TIMER])
    fire(MotionSchedule.ENGINE_TIMER)
    assertEquals(listOf(100.1), ticks)
    // A timer that was cancelled and fires anyway is ignored.
    schedule.engineSchedule(2, 1.0)
    schedule.engineSchedule(0, 0.0)
    schedule.timer(MotionSchedule.ENGINE_TIMER)
    assertEquals(1, ticks.size)
    assertTrue(schedule.isIdle)
  }

  @Test
  fun aOneShotStopsTheFramesAsOnIos() {
    schedule.engineSchedule(1, 0.0)
    schedule.engineSchedule(2, 0.2)
    frame(100.016)
    assertTrue(ticks.isEmpty(), "the engine no longer wants frames")
    assertFalse(platform.framePosted)
  }

  @Test
  fun aViewIsSampledAtEveryFrameWhileItMovesThenLeftAlone() {
    val view = FakeClient(platform.log, "a")
    view.answers = ArrayDeque(listOf(Wake.FRAMES, Wake.FRAMES, Wake.NEVER))
    schedule.wake(view, Wake.FRAMES)
    frame(100.016)
    frame(100.033)
    frame(100.05)
    assertEquals(listOf(100.016, 100.033, 100.05), view.sampled)
    assertFalse(platform.framePosted)
    assertTrue(schedule.isIdle)
  }

  @Test
  fun theEngineTicksBeforeTheViewsAreSampledAtTheSameTime() {
    val view = FakeClient(platform.log, "a")
    view.answers = ArrayDeque(listOf(Wake.FRAMES))
    schedule.wake(view, Wake.FRAMES)
    schedule.engineSchedule(1, 0.0)
    platform.log.clear()
    frame(100.016)
    assertEquals(listOf("tick 100.016", "sample a 100.016", "postFrame"), platform.log)
  }

  @Test
  fun aDelayIsOneTimerNotFrames() {
    val view = FakeClient(platform.log, "a")
    view.answers = ArrayDeque(listOf(Wake.FRAMES, Wake.NEVER))
    schedule.wake(view, 100.3)
    assertFalse(platform.framePosted)
    assertEquals(100.3, platform.timers[MotionSchedule.CLIENT_TIMER]!!, 1e-9)
    fire(MotionSchedule.CLIENT_TIMER)
    assertTrue(view.sampled.isEmpty(), "sampled in a frame, at the frame's time")
    frame(100.31)
    frame(100.327)
    assertEquals(listOf(100.31, 100.327), view.sampled)
    assertTrue(schedule.isIdle)
  }

  @Test
  fun aViewThatIsNotDueIsNotSampledInAnotherViewsFrames() {
    val moving = FakeClient(platform.log, "moving")
    moving.answers = ArrayDeque(listOf(Wake.FRAMES))
    val waiting = FakeClient(platform.log, "waiting")
    waiting.answers = ArrayDeque(listOf(Wake.NEVER))
    schedule.wake(moving, Wake.FRAMES)
    schedule.wake(waiting, 100.04)
    assertTrue(platform.timers.isEmpty(), "frames are coming anyway")
    frame(100.016)
    frame(100.033)
    assertTrue(waiting.sampled.isEmpty())
    frame(100.05)
    assertEquals(listOf(100.05), waiting.sampled)
    assertEquals(3, moving.sampled.size)
  }

  @Test
  fun aViewThatStartsMovingInsideAFrameIsSampledInTheNext() {
    val later = FakeClient(platform.log, "later")
    later.answers = ArrayDeque(listOf(Wake.NEVER))
    val first = object : MotionSchedule.Client {
      override val alive = true
      override fun sample(now: Double): Double {
        // Its sampling starts another view, as the engine's tick does when it hands over records:
        // whoever starts a view has just shown it at this time.
        schedule.wake(later, Wake.FRAMES)
        assertEquals(now, schedule.now(), "inside a frame the time is the frame's")
        return Wake.NEVER
      }
    }
    schedule.wake(first, Wake.FRAMES)
    frame(100.016)
    assertTrue(later.sampled.isEmpty(), "not sampled twice at one time")
    frame(100.033)
    assertEquals(listOf(100.033), later.sampled)
    assertTrue(schedule.isIdle)
  }

  @Test
  fun aRunningViewThatGetsNewRecordsInsideAFrameIsNotSampledTwice() {
    val view = FakeClient(platform.log, "a")
    view.answers = ArrayDeque(listOf(Wake.FRAMES))
    var handsOverRecords = true
    lateinit var ticking: MotionSchedule
    ticking = MotionSchedule(platform) {
      // The engine's tick hands the view new records: its owner samples it and says so.
      if (handsOverRecords) ticking.wake(view, Wake.FRAMES)
    }
    ticking.wake(view, Wake.FRAMES)
    ticking.engineSchedule(1, 0.0)
    platform.framePosted = false
    ticking.frame(100.016)
    assertTrue(view.sampled.isEmpty(), "its owner sampled it at this frame's time")
    handsOverRecords = false
    platform.framePosted = false
    ticking.frame(100.033)
    assertEquals(listOf(100.033), view.sampled)
  }

  @Test
  fun aViewThatIsGoneIsDropped() {
    val view = FakeClient(platform.log, "a")
    view.answers = ArrayDeque(listOf(Wake.FRAMES))
    schedule.wake(view, Wake.FRAMES)
    frame(100.016)
    view.alive = false
    frame(100.033)
    assertEquals(1, view.sampled.size)
    assertFalse(platform.framePosted)
    assertTrue(schedule.isIdle)
  }

  @Test
  fun aViewWhoseMotionEndsOutsideAFrameLeaves() {
    val view = FakeClient(platform.log, "a")
    view.answers = ArrayDeque(listOf(Wake.FRAMES))
    schedule.wake(view, 100.5)
    schedule.wake(view, Wake.NEVER)
    assertTrue(platform.timers.isEmpty())
    assertTrue(schedule.isIdle)
  }

  @Test
  fun nothingRunsWhileTheAppIsNotShown() {
    val view = FakeClient(platform.log, "a")
    view.answers = ArrayDeque(listOf(Wake.FRAMES))
    schedule.wake(view, Wake.FRAMES)
    schedule.engineSchedule(2, 0.4)
    schedule.pause()
    assertFalse(platform.framePosted)
    assertTrue(platform.timers.isEmpty())
    // What the engine asks for meanwhile waits too.
    schedule.engineSchedule(2, 0.1)
    assertTrue(platform.timers.isEmpty())
    platform.time = 160.0
    schedule.resume()
    assertTrue(platform.framePosted, "the view goes on")
    assertEquals(160.0, platform.timers[MotionSchedule.ENGINE_TIMER], "the engine's wake is overdue")
    fire(MotionSchedule.ENGINE_TIMER)
    assertEquals(listOf(160.0), ticks)
    frame(160.016)
    assertEquals(listOf(160.016), view.sampled)
  }

  @Test
  fun outsideAFrameTheTimeIsTheClocks() {
    platform.time = 123.5
    assertEquals(123.5, schedule.now())
  }

  @Test
  fun lifecycleGatePreventsReentryWhenOnStartFiresSynchronously() {
    var attachCalls = 0
    var appShownCalls = 0
    lateinit var gate: MotionLifecycleGate
    gate = MotionLifecycleGate(
      schedule = schedule,
      onAppShown = {
        appShownCalls++
        // Mirrors MotionBridge.appShown() -> relayout -> engineSchedule -> watchLifecycle().
        gate.watch()
        schedule.engineSchedule(1, 0.0)
      },
      onRunEnded = {},
      attach = { beforeAttach, onStart, _, _ ->
        attachCalls++
        beforeAttach()
        onStart()
        true
      },
    )

    gate.watch()
    assertTrue(gate.watching)
    assertEquals(1, attachCalls, "synchronous onStart re-entry must not attach a second observer")
    assertEquals(1, appShownCalls)
    assertTrue(platform.framePosted, "engine schedule requested during synchronous onStart must run after resume")
  }

  @Test
  fun lifecycleGateDoesNotResumeStoppedClockWhenNoHostAttaches() {
    val view = FakeClient(platform.log, "a")
    view.answers = ArrayDeque(listOf(Wake.FRAMES))
    schedule.wake(view, Wake.FRAMES)

    var stopCb: (() -> Unit)? = null
    var destroyCb: (() -> Unit)? = null
    var hostAvailable = true
    var runEndedCalls = 0
    val gate = MotionLifecycleGate(
      schedule = schedule,
      onAppShown = {},
      onRunEnded = { runEndedCalls++ },
      attach = { beforeAttach, onStart, onStop, onDestroy ->
        if (!hostAvailable) return@MotionLifecycleGate false
        beforeAttach()
        stopCb = onStop
        destroyCb = onDestroy
        onStart()
        true
      },
    )

    gate.watch()
    assertTrue(platform.framePosted)

    // Activity stops and is destroyed: schedule is paused and watching resets.
    stopCb!!.invoke()
    assertFalse(platform.framePosted)
    assertEquals(1, runEndedCalls)
    destroyCb!!.invoke()
    assertFalse(gate.watching)

    // No activity yet: another watch() must NOT resume the paused schedule in the background.
    hostAvailable = false
    gate.watch()
    assertFalse(gate.watching)
    assertFalse(platform.framePosted, "failed attach must not resume a paused clock")
  }

  @Test
  fun lifecycleGateDoesNotThrashScheduleWithoutHost() {
    val view = FakeClient(platform.log, "a")
    view.answers = ArrayDeque(listOf(Wake.FRAMES))
    schedule.wake(view, Wake.FRAMES)
    val logBefore = platform.log.toList()

    var attachCalls = 0
    val gate = MotionLifecycleGate(
      schedule = schedule,
      onAppShown = {},
      onRunEnded = {},
      attach = { _, _, _, _ ->
        attachCalls++
        false
      },
    )

    gate.watch()
    gate.watch()
    assertFalse(gate.watching)
    assertEquals(2, attachCalls)
    assertTrue(platform.framePosted, "active frame must stay posted")
    assertEquals(logBefore, platform.log, "failed attach must not cancel/repost frames or timers")
  }
}
